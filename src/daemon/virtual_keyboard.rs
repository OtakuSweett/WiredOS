use nix::sys::socket::{ControlMessage, MsgFlags, sendmsg};
use std::collections::HashMap;
use std::ffi::CString;
use std::io::{Error, ErrorKind, IoSlice, Read, Result, Write};
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::time::{Duration, Instant};

const WL_DISPLAY_ID: u32 = 1;
const WL_REGISTRY_ID: u32 = 2;
const INITIAL_SYNC_ID: u32 = 3;
const SEAT_ID: u32 = 4;
const VKM_ID: u32 = 5;
const VKB_ID: u32 = 6;
const FINAL_SYNC_ID: u32 = 7;

const WL_DISPLAY_SYNC: u16 = 0;
const WL_DISPLAY_GET_REGISTRY: u16 = 1;
const WL_DISPLAY_ERROR_EVENT: u16 = 0;
const WL_REGISTRY_BIND: u16 = 0;
const WL_REGISTRY_GLOBAL_EVENT: u16 = 0;
const WL_CALLBACK_DONE_EVENT: u16 = 0;
const VKM_CREATE_VIRTUAL_KEYBOARD: u16 = 0;
const VKB_KEYMAP: u16 = 0;
const VKB_KEY: u16 = 1;
const VKB_MODIFIERS: u16 = 2;
const VKB_DESTROY: u16 = 3;
const XKB_KEYMAP_FORMAT_V1: u32 = 1;
const CTRL_MOD_MASK: u32 = 1 << 2;

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
struct GlobalRef {
    name: u32,
    version: u32,
}

#[derive(Debug, Default)]
struct RegistryState {
    seat: Option<GlobalRef>,
    virtual_keyboard_manager: Option<GlobalRef>,
    sync_done: bool,
    display_error: Option<String>,
}

fn wayland_socket_path() -> Result<PathBuf> {
    let display = std::env::var_os("WAYLAND_DISPLAY")
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| "wayland-0".into());
    let display_path = PathBuf::from(&display);
    if display_path.is_absolute() {
        return Ok(display_path);
    }
    let runtime = std::env::var_os("XDG_RUNTIME_DIR").ok_or_else(|| {
        Error::new(
            ErrorKind::NotFound,
            "XDG_RUNTIME_DIR is not set for Wayland virtual keyboard",
        )
    })?;
    Ok(PathBuf::from(runtime).join(display_path))
}

fn encode_msg(object_id: u32, opcode: u16, payload: &[u8]) -> Vec<u8> {
    let size = (8 + payload.len()) as u32;
    let mut out = Vec::with_capacity(size as usize);
    out.extend_from_slice(&object_id.to_ne_bytes());
    out.extend_from_slice(&((size << 16) | u32::from(opcode)).to_ne_bytes());
    out.extend_from_slice(payload);
    out
}

fn encode_u32(val: u32) -> [u8; 4] {
    val.to_ne_bytes()
}

fn encode_str(s: &str) -> Vec<u8> {
    let bytes = s.as_bytes();
    let len_with_nul = bytes.len() + 1;
    let pad = (4 - (len_with_nul % 4)) % 4;
    let mut out = Vec::with_capacity(4 + len_with_nul + pad);
    out.extend_from_slice(&(len_with_nul as u32).to_ne_bytes());
    out.extend_from_slice(bytes);
    out.push(0);
    out.resize(out.len() + pad, 0);
    out
}

fn encode_bind(global: GlobalRef, iface: &str, max_ver: u32, new_id: u32) -> Vec<u8> {
    let mut payload = Vec::new();
    payload.extend_from_slice(&encode_u32(global.name));
    payload.extend_from_slice(&encode_str(iface));
    payload.extend_from_slice(&encode_u32(global.version.min(max_ver)));
    payload.extend_from_slice(&encode_u32(new_id));
    encode_msg(WL_REGISTRY_ID, WL_REGISTRY_BIND, &payload)
}

fn read_u32(slice: &[u8], offset: usize) -> Option<u32> {
    slice
        .get(offset..offset + 4)
        .and_then(|b| b.try_into().ok())
        .map(u32::from_ne_bytes)
}

fn read_wl_str(slice: &[u8], offset: usize) -> Option<(&str, usize)> {
    let len = read_u32(slice, offset)? as usize;
    if len == 0 {
        return None;
    }
    let start = offset + 4;
    let end = start.checked_add(len)?;
    let raw = slice.get(start..end)?;
    let text = std::str::from_utf8(raw.strip_suffix(b"\0")?).ok()?;
    let aligned = (len + 3) & !3;
    Some((text, 4 + aligned))
}

fn process_events(buf: &mut Vec<u8>, sync_target: u32, state: &mut RegistryState) {
    let mut cursor = 0;
    while cursor + 8 <= buf.len() {
        let oid = read_u32(buf, cursor).unwrap_or(0);
        let word = read_u32(buf, cursor + 4).unwrap_or(0);
        let size = (word >> 16) as usize;
        let opcode = (word & 0xffff) as u16;
        if size < 8 || cursor + size > buf.len() {
            break;
        }
        let body = &buf[cursor + 8..cursor + size];
        if oid == WL_DISPLAY_ID && opcode == WL_DISPLAY_ERROR_EVENT {
            let err_oid = read_u32(body, 0).unwrap_or(0);
            let code = read_u32(body, 4).unwrap_or(0);
            let msg = read_wl_str(body, 8).map(|(s, _)| s).unwrap_or("unknown");
            state.display_error = Some(format!(
                "wayland display error (object {err_oid}, code {code}): {msg}"
            ));
        } else if oid == WL_REGISTRY_ID && opcode == WL_REGISTRY_GLOBAL_EVENT {
            if let (Some(name), Some((iface, str_bytes))) =
                (read_u32(body, 0), read_wl_str(body, 4))
                && let Some(version) = read_u32(body, 4 + str_bytes)
            {
                if iface == "wl_seat" && state.seat.is_none() {
                    state.seat = Some(GlobalRef { name, version });
                } else if iface == "zwp_virtual_keyboard_manager_v1"
                    && state.virtual_keyboard_manager.is_none()
                {
                    state.virtual_keyboard_manager = Some(GlobalRef { name, version });
                }
            }
        } else if oid == sync_target && opcode == WL_CALLBACK_DONE_EVENT {
            state.sync_done = true;
        }
        cursor += size;
    }
    if cursor > 0 {
        buf.drain(..cursor);
    }
}

fn roundtrip(stream: &mut UnixStream, sync_id: u32, state: &mut RegistryState) -> Result<()> {
    state.sync_done = false;
    stream.write_all(&encode_msg(
        WL_DISPLAY_ID,
        WL_DISPLAY_SYNC,
        &encode_u32(sync_id),
    ))?;
    stream.flush()?;

    let mut read_buf = Vec::new();
    let mut chunk = [0u8; 4096];
    let deadline = Instant::now() + Duration::from_secs(2);
    while !state.sync_done && state.display_error.is_none() {
        if Instant::now() >= deadline {
            return Err(Error::new(
                ErrorKind::TimedOut,
                "timed out waiting for Wayland virtual keyboard sync",
            ));
        }
        let n = stream.read(&mut chunk)?;
        if n == 0 {
            return Err(Error::new(
                ErrorKind::UnexpectedEof,
                "Wayland socket closed during sync",
            ));
        }
        read_buf.extend_from_slice(&chunk[..n]);
        process_events(&mut read_buf, sync_id, state);
    }
    if let Some(err) = state.display_error.take() {
        return Err(Error::other(err));
    }
    Ok(())
}

fn create_keymap_memfd(keymap: &str) -> Result<(OwnedFd, u32)> {
    let name =
        CString::new("wiredos-vkb-keymap").map_err(|e| Error::new(ErrorKind::InvalidInput, e))?;
    // SAFETY: valid nul-terminated name pointer; closed via OwnedFd on return/drop.
    let raw_fd = unsafe { libc::memfd_create(name.as_ptr(), libc::MFD_CLOEXEC) };
    if raw_fd < 0 {
        return Err(Error::last_os_error());
    }
    // SAFETY: `raw_fd` is newly created and owned uniquely here.
    let fd = unsafe { OwnedFd::from_raw_fd(raw_fd) };
    let mut bytes = keymap.as_bytes().to_vec();
    bytes.push(0);
    let mut file = std::fs::File::from(fd);
    file.write_all(&bytes)?;
    file.flush()?;
    let size = u32::try_from(bytes.len())
        .map_err(|_| Error::new(ErrorKind::InvalidInput, "keymap too large"))?;
    Ok((OwnedFd::from(file), size))
}

fn send_keymap(stream: &UnixStream, vkb_id: u32, keymap: &str) -> Result<()> {
    let (memfd, size) = create_keymap_memfd(keymap)?;
    let mut payload = Vec::with_capacity(8);
    payload.extend_from_slice(&encode_u32(XKB_KEYMAP_FORMAT_V1));
    payload.extend_from_slice(&encode_u32(size));
    let msg = encode_msg(vkb_id, VKB_KEYMAP, &payload);
    let iov = [IoSlice::new(&msg)];
    let fds = [memfd.as_raw_fd()];
    let cmsg = [ControlMessage::ScmRights(&fds)];
    sendmsg::<()>(stream.as_raw_fd(), &iov, &cmsg, MsgFlags::empty(), None)
        .map_err(|e| Error::from_raw_os_error(e as i32))?;
    Ok(())
}

fn key_event(vkb_id: u32, time_ms: u32, evdev_code: u32, pressed: bool) -> Vec<u8> {
    let mut payload = Vec::with_capacity(12);
    payload.extend_from_slice(&encode_u32(time_ms));
    payload.extend_from_slice(&encode_u32(evdev_code));
    payload.extend_from_slice(&encode_u32(u32::from(pressed)));
    encode_msg(vkb_id, VKB_KEY, &payload)
}

fn modifiers_event(vkb_id: u32, depressed: u32) -> Vec<u8> {
    let mut payload = Vec::with_capacity(16);
    payload.extend_from_slice(&encode_u32(depressed));
    payload.extend_from_slice(&encode_u32(0));
    payload.extend_from_slice(&encode_u32(0));
    payload.extend_from_slice(&encode_u32(0));
    encode_msg(vkb_id, VKB_MODIFIERS, &payload)
}

fn char_keysym(ch: char) -> String {
    match ch {
        '\t' => "Tab".to_string(),
        '\n' | '\r' => "Return".to_string(),
        c if (c as u32) < 0x0100 => format!("0x{:04x}", c as u32),
        c => format!("0x{:08x}", 0x0100_0000 | (c as u32)),
    }
}

fn build_text_keymap(text: &str) -> Result<(String, Vec<u32>)> {
    let mut code_by_char: HashMap<char, u32> = HashMap::new();
    let mut entries: Vec<(u32, char)> = Vec::new();
    let mut next_xkb_code = 9u32;
    let mut sequence = Vec::with_capacity(text.chars().count());

    for ch in text.chars() {
        let evdev = if let Some(&existing) = code_by_char.get(&ch) {
            existing
        } else {
            if next_xkb_code > 255 {
                return Err(Error::new(
                    ErrorKind::InvalidInput,
                    "too many unique characters for single virtual keyboard keymap",
                ));
            }
            let xkb_code = next_xkb_code;
            next_xkb_code += 1;
            let evdev_code = xkb_code - 8;
            code_by_char.insert(ch, evdev_code);
            entries.push((xkb_code, ch));
            evdev_code
        };
        sequence.push(evdev);
    }

    let mut keycodes = String::new();
    let mut symbols = String::new();
    for (xkb_code, ch) in entries {
        keycodes.push_str(&format!("    <K{xkb_code}> = {xkb_code};\n"));
        symbols.push_str(&format!(
            "    key <K{xkb_code}> {{ [ {} ] }};\n",
            char_keysym(ch)
        ));
    }

    let keymap = format!(
        "xkb_keymap {{\n\
xkb_keycodes \"(unnamed)\" {{\n\
    minimum = 8;\n\
    maximum = 255;\n\
{keycodes}}};\n\
xkb_types \"(unnamed)\" {{\n\
    virtual_modifiers Dummy;\n\
    type \"ONE_LEVEL\" {{\n\
        modifiers= none;\n\
        level_name[Level1]= \"Any\";\n\
    }};\n\
}};\n\
xkb_compatibility \"(unnamed)\" {{\n\
    interpret Any+AnyOf(all) {{ action= SetMods(modifiers=modMapMods); }};\n\
}};\n\
xkb_symbols \"(unnamed)\" {{\n\
{symbols}}};\n\
}};\n"
    );
    Ok((keymap, sequence))
}

fn build_ctrl_v_keymap() -> &'static str {
    "xkb_keymap {\n\
xkb_keycodes \"(unnamed)\" {\n\
    minimum = 8;\n\
    maximum = 255;\n\
    <K9> = 9;\n\
    <K10> = 10;\n\
};\n\
xkb_types \"(unnamed)\" {\n\
    virtual_modifiers Dummy;\n\
    type \"ONE_LEVEL\" {\n\
        modifiers= none;\n\
        level_name[Level1]= \"Any\";\n\
    };\n\
};\n\
xkb_compatibility \"(unnamed)\" {\n\
    interpret Any+AnyOf(all) {\n\
        action= SetMods(modifiers=modMapMods);\n\
    };\n\
};\n\
xkb_symbols \"(unnamed)\" {\n\
    key <K9> { [ Control_L ] };\n\
    modifier_map Control { <K9> };\n\
    key <K10> { [ v ] };\n\
};\n\
};\n"
}

fn with_virtual_keyboard<F>(send_keys: F) -> Result<()>
where
    F: FnOnce(&mut UnixStream, u32) -> Result<()>,
{
    let mut stream = UnixStream::connect(wayland_socket_path()?)?;
    stream.set_read_timeout(Some(Duration::from_secs(2)))?;
    stream.set_write_timeout(Some(Duration::from_secs(2)))?;

    stream.write_all(&encode_msg(
        WL_DISPLAY_ID,
        WL_DISPLAY_GET_REGISTRY,
        &encode_u32(WL_REGISTRY_ID),
    ))?;
    let mut state = RegistryState::default();
    roundtrip(&mut stream, INITIAL_SYNC_ID, &mut state)?;

    let seat = state
        .seat
        .ok_or_else(|| Error::new(ErrorKind::Unsupported, "wl_seat global missing"))?;
    let vkm = state.virtual_keyboard_manager.ok_or_else(|| {
        Error::new(
            ErrorKind::Unsupported,
            "zwp_virtual_keyboard_manager_v1 global missing",
        )
    })?;

    let mut init_pkt = Vec::new();
    init_pkt.extend_from_slice(&encode_bind(seat, "wl_seat", 1, SEAT_ID));
    init_pkt.extend_from_slice(&encode_bind(
        vkm,
        "zwp_virtual_keyboard_manager_v1",
        1,
        VKM_ID,
    ));
    let mut create_payload = Vec::with_capacity(8);
    create_payload.extend_from_slice(&encode_u32(SEAT_ID));
    create_payload.extend_from_slice(&encode_u32(VKB_ID));
    init_pkt.extend_from_slice(&encode_msg(
        VKM_ID,
        VKM_CREATE_VIRTUAL_KEYBOARD,
        &create_payload,
    ));
    stream.write_all(&init_pkt)?;

    send_keys(&mut stream, VKB_ID)?;
    stream.write_all(&encode_msg(VKB_ID, VKB_DESTROY, &[]))?;
    roundtrip(&mut stream, FINAL_SYNC_ID, &mut state)
}

pub fn send_ctrl_v() -> Result<()> {
    with_virtual_keyboard(|stream, vkb_id| {
        send_keymap(stream, vkb_id, build_ctrl_v_keymap())?;
        let mut pkt = Vec::new();
        pkt.extend_from_slice(&key_event(vkb_id, 1, 1, true));
        pkt.extend_from_slice(&modifiers_event(vkb_id, CTRL_MOD_MASK));
        pkt.extend_from_slice(&key_event(vkb_id, 2, 2, true));
        pkt.extend_from_slice(&key_event(vkb_id, 3, 2, false));
        pkt.extend_from_slice(&key_event(vkb_id, 4, 1, false));
        pkt.extend_from_slice(&modifiers_event(vkb_id, 0));
        stream.write_all(&pkt)
    })
}

pub fn type_text(text: &str) -> Result<()> {
    if text.is_empty() {
        return Ok(());
    }
    let (keymap, sequence) = build_text_keymap(text)?;
    with_virtual_keyboard(|stream, vkb_id| {
        send_keymap(stream, vkb_id, &keymap)?;
        let mut pkt = Vec::new();
        let mut ts = 1u32;
        for evdev_code in sequence {
            pkt.extend_from_slice(&key_event(vkb_id, ts, evdev_code, true));
            ts += 1;
            pkt.extend_from_slice(&key_event(vkb_id, ts, evdev_code, false));
            ts += 1;
        }
        stream.write_all(&pkt)
    })
}

#[cfg(test)]
#[path = "../../test/virtual_keyboard/tests.rs"]
mod tests;
