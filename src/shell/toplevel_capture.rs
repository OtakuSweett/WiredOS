//! Native Wayland `hyprland_toplevel_export_manager_v1` window thumbnail capture.
//!
//! Captures live toplevel contents directly from Hyprland over `$WAYLAND_DISPLAY`
//! using `wl_shm` + `memfd_create` with zero external process invocations.

use std::collections::HashMap;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom, Write};
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::os::unix::net::UnixStream;
use std::time::Duration;

use nix::sys::socket::{ControlMessage, MsgFlags, sendmsg};

const WL_DISPLAY_ID: u32 = 1;
const WL_DISPLAY_SYNC: u16 = 0;
const WL_DISPLAY_GET_REGISTRY: u16 = 1;

const WL_REGISTRY_BIND: u16 = 0;
const WL_REGISTRY_GLOBAL_EVENT: u16 = 0;

const WL_SHM_CREATE_POOL: u16 = 0;
const WL_SHM_POOL_CREATE_BUFFER: u16 = 0;
const WL_SHM_POOL_DESTROY: u16 = 1;
const WL_BUFFER_DESTROY: u16 = 0;

const EXPORT_MGR_CAPTURE_TOPLEVEL: u16 = 0;
const EXPORT_MGR_DESTROY: u16 = 1;

const EXPORT_FRAME_COPY: u16 = 0;
const EXPORT_FRAME_DESTROY: u16 = 1;

const FRAME_EVENT_BUFFER: u16 = 0;
const FRAME_EVENT_FLAGS: u16 = 2;
const FRAME_EVENT_READY: u16 = 3;
const FRAME_EVENT_FAILED: u16 = 4;
const FRAME_EVENT_BUFFER_DONE: u16 = 6;

const WL_SHM_FORMAT_ARGB8888: u32 = 0;
const WL_SHM_FORMAT_XRGB8888: u32 = 1;
const WL_SHM_FORMAT_ABGR8888: u32 = 0x3432_4241;
const WL_SHM_FORMAT_XBGR8888: u32 = 0x3432_4258;

#[derive(Clone, Debug)]
pub struct CaptureTarget {
    pub address: String,
    pub handle: u32,
    pub max_w: i32,
    pub max_h: i32,
}

#[derive(Clone, Debug)]
pub struct CapturedThumbnail {
    pub address: String,
    pub rgba: Vec<u8>,
    pub width: i32,
    pub height: i32,
}

/// Parses a Hyprland hex window address (`0x55fa...`) into the 32-bit handle
/// expected by `hyprland_toplevel_export_manager_v1::capture_toplevel`.
pub fn parse_toplevel_handle(address: &str) -> Option<u32> {
    let hex = address.trim().trim_start_matches("0x");
    if hex.is_empty() {
        return None;
    }
    let val = u64::from_str_radix(hex, 16).ok()?;
    Some((val & 0xffff_ffff) as u32)
}

fn wl_msg(obj: u32, op: u16, payload: &[u8]) -> Vec<u8> {
    let size = ((8 + payload.len()) as u32) << 16 | u32::from(op);
    let mut out = Vec::with_capacity(8 + payload.len());
    out.extend_from_slice(&obj.to_ne_bytes());
    out.extend_from_slice(&size.to_ne_bytes());
    out.extend_from_slice(payload);
    out
}

fn wl_string(s: &str) -> Vec<u8> {
    let bytes = s.as_bytes();
    let len = (bytes.len() + 1) as u32;
    let pad = (4 - (bytes.len() + 1) % 4) % 4;
    let mut out = Vec::with_capacity(4 + bytes.len() + 1 + pad);
    out.extend_from_slice(&len.to_ne_bytes());
    out.extend_from_slice(bytes);
    out.push(0);
    out.resize(out.len() + pad, 0);
    out
}

fn read_u32(buf: &[u8], off: usize) -> u32 {
    u32::from_ne_bytes([buf[off], buf[off + 1], buf[off + 2], buf[off + 3]])
}

fn create_memfd(size: usize) -> Option<File> {
    let name = c"wiredos-thumb";
    // SAFETY: `name` is a valid NUL-terminated C string; `MFD_CLOEXEC` is valid.
    let fd = unsafe { libc::memfd_create(name.as_ptr(), libc::MFD_CLOEXEC) };
    if fd < 0 {
        return None;
    }
    // SAFETY: `fd` is a newly created, owned file descriptor.
    let owned = unsafe { OwnedFd::from_raw_fd(fd) };
    let file = File::from(owned);
    if file.set_len(size as u64).is_err() {
        return None;
    }
    Some(file)
}

fn send_fd_msg(stream: &UnixStream, msg_bytes: &[u8], fd: i32) -> std::io::Result<()> {
    let iov = [std::io::IoSlice::new(msg_bytes)];
    let fds = [fd];
    let cmsg = [ControlMessage::ScmRights(&fds)];
    sendmsg::<()>(stream.as_raw_fd(), &iov, &cmsg, MsgFlags::empty(), None)?;
    Ok(())
}

struct WaylandReader {
    stream: UnixStream,
    buf: Vec<u8>,
}

impl WaylandReader {
    fn new(stream: UnixStream) -> Self {
        Self {
            stream,
            buf: Vec::with_capacity(8192),
        }
    }

    fn next_event(&mut self) -> Option<(u32, u16, Vec<u8>)> {
        loop {
            if self.buf.len() >= 8 {
                let obj = read_u32(&self.buf, 0);
                let sop = read_u32(&self.buf, 4);
                let size = (sop >> 16) as usize;
                let op = (sop & 0xffff) as u16;
                if size >= 8 && self.buf.len() >= size {
                    let payload = self.buf[8..size].to_vec();
                    self.buf.drain(..size);
                    return Some((obj, op, payload));
                }
            }
            let mut tmp = [0u8; 4096];
            match self.stream.read(&mut tmp) {
                Ok(0) | Err(_) => return None,
                Ok(n) => self.buf.extend_from_slice(&tmp[..n]),
            }
        }
    }
}

/// Converts a raw `wl_shm` pixel buffer into tightly-packed RGBA8888 and
/// downscales with bilinear/box sampling to at most `(max_w, max_h)`.
#[allow(clippy::too_many_arguments)]
pub fn convert_and_downscale(
    raw: &[u8],
    width: u32,
    height: u32,
    stride: u32,
    format: u32,
    y_invert: bool,
    max_w: i32,
    max_h: i32,
) -> Option<(Vec<u8>, i32, i32)> {
    if width == 0 || height == 0 || stride < width * 4 {
        return None;
    }
    let w = width as usize;
    let h = height as usize;
    let st = stride as usize;
    if raw.len() < (h - 1) * st + w * 4 {
        return None;
    }

    let dst_w = (max_w.max(1) as usize).min(w);
    let dst_h = (max_h.max(1) as usize).min(h);
    let mut out = vec![0u8; dst_w * dst_h * 4];

    for dy in 0..dst_h {
        let sy = ((dy * h) / dst_h).min(h - 1);
        let src_row = if y_invert { h - 1 - sy } else { sy };
        let row_off = src_row * st;
        for dx in 0..dst_w {
            let sx = ((dx * w) / dst_w).min(w - 1);
            let p = row_off + sx * 4;
            let (r, g, b, a) = match format {
                WL_SHM_FORMAT_ARGB8888 => (raw[p + 2], raw[p + 1], raw[p], raw[p + 3]),
                WL_SHM_FORMAT_XRGB8888 => (raw[p + 2], raw[p + 1], raw[p], 255),
                WL_SHM_FORMAT_ABGR8888 => (raw[p], raw[p + 1], raw[p + 2], raw[p + 3]),
                WL_SHM_FORMAT_XBGR8888 => (raw[p], raw[p + 1], raw[p + 2], 255),
                _ => (raw[p + 2], raw[p + 1], raw[p], 255),
            };
            let dp = (dy * dst_w + dx) * 4;
            out[dp] = r;
            out[dp + 1] = g;
            out[dp + 2] = b;
            out[dp + 3] = a;
        }
    }

    Some((out, dst_w as i32, dst_h as i32))
}

/// Captures live thumbnails for all `targets` over a single Wayland connection.
pub fn capture_windows(targets: &[CaptureTarget]) -> Vec<CapturedThumbnail> {
    if targets.is_empty() {
        return Vec::new();
    }
    let runtime_dir = match std::env::var("XDG_RUNTIME_DIR") {
        Ok(v) if !v.is_empty() => v,
        _ => return Vec::new(),
    };
    let display = std::env::var("WAYLAND_DISPLAY").unwrap_or_else(|_| "wayland-0".into());
    let sock_path = std::path::Path::new(&runtime_dir).join(display);
    let mut stream = match UnixStream::connect(sock_path) {
        Ok(s) => s,
        Err(_) => return Vec::new(),
    };
    let _ = stream.set_read_timeout(Some(Duration::from_millis(350)));
    let _ = stream.set_write_timeout(Some(Duration::from_millis(350)));

    let registry_id = 2u32;
    let sync_id = 3u32;
    let mut init_pkt = Vec::new();
    init_pkt.extend_from_slice(&wl_msg(
        WL_DISPLAY_ID,
        WL_DISPLAY_GET_REGISTRY,
        &registry_id.to_ne_bytes(),
    ));
    init_pkt.extend_from_slice(&wl_msg(
        WL_DISPLAY_ID,
        WL_DISPLAY_SYNC,
        &sync_id.to_ne_bytes(),
    ));
    if stream.write_all(&init_pkt).is_err() {
        return Vec::new();
    }

    let reader_stream = match stream.try_clone() {
        Ok(s) => s,
        Err(_) => return Vec::new(),
    };
    let mut reader = WaylandReader::new(reader_stream);

    let mut globals: HashMap<String, (u32, u32)> = HashMap::new();
    while let Some((obj, op, payload)) = reader.next_event() {
        if obj == registry_id && op == WL_REGISTRY_GLOBAL_EVENT && payload.len() >= 12 {
            let name = read_u32(&payload, 0);
            let slen = read_u32(&payload, 4) as usize;
            if slen > 0 && 8 + slen <= payload.len() {
                let iface = String::from_utf8_lossy(&payload[8..8 + slen - 1]).into_owned();
                let padded = (slen + 3) & !3;
                if 8 + padded + 4 <= payload.len() {
                    let ver = read_u32(&payload, 8 + padded);
                    globals.insert(iface, (name, ver));
                }
            }
        } else if obj == sync_id && op == 0 {
            break;
        }
    }

    let Some(&(shm_name, _)) = globals.get("wl_shm") else {
        return Vec::new();
    };
    let Some(&(mgr_name, mgr_ver)) = globals.get("hyprland_toplevel_export_manager_v1") else {
        return Vec::new();
    };

    let shm_id = 4u32;
    let mgr_id = 5u32;
    let mut next_id = 6u32;

    let mut bind_pkt = Vec::new();
    let mut p1 = Vec::new();
    p1.extend_from_slice(&shm_name.to_ne_bytes());
    p1.extend_from_slice(&wl_string("wl_shm"));
    p1.extend_from_slice(&1u32.to_ne_bytes());
    p1.extend_from_slice(&shm_id.to_ne_bytes());
    bind_pkt.extend_from_slice(&wl_msg(registry_id, WL_REGISTRY_BIND, &p1));

    let mut p2 = Vec::new();
    p2.extend_from_slice(&mgr_name.to_ne_bytes());
    p2.extend_from_slice(&wl_string("hyprland_toplevel_export_manager_v1"));
    p2.extend_from_slice(&mgr_ver.min(2).to_ne_bytes());
    p2.extend_from_slice(&mgr_id.to_ne_bytes());
    bind_pkt.extend_from_slice(&wl_msg(registry_id, WL_REGISTRY_BIND, &p2));

    if stream.write_all(&bind_pkt).is_err() {
        return Vec::new();
    }

    let mut results = Vec::with_capacity(targets.len());

    for target in targets {
        let frame_id = next_id;
        next_id += 1;

        let mut cap_payload = Vec::with_capacity(12);
        cap_payload.extend_from_slice(&frame_id.to_ne_bytes());
        cap_payload.extend_from_slice(&0i32.to_ne_bytes()); // overlay_cursor = 0
        cap_payload.extend_from_slice(&target.handle.to_ne_bytes());
        let cap_pkt = wl_msg(mgr_id, EXPORT_MGR_CAPTURE_TOPLEVEL, &cap_payload);
        if stream.write_all(&cap_pkt).is_err() {
            break;
        }

        let mut chosen_buf: Option<(u32, u32, u32, u32)> = None;
        let mut failed = false;
        let mut buffer_done = false;
        while let Some((obj, op, payload)) = reader.next_event() {
            if obj != frame_id {
                continue;
            }
            match op {
                FRAME_EVENT_BUFFER if payload.len() >= 16 => {
                    let fmt = read_u32(&payload, 0);
                    let w = read_u32(&payload, 4);
                    let h = read_u32(&payload, 8);
                    let stride = read_u32(&payload, 12);
                    if chosen_buf.is_none()
                        || matches!(
                            fmt,
                            WL_SHM_FORMAT_ARGB8888
                                | WL_SHM_FORMAT_XRGB8888
                                | WL_SHM_FORMAT_ABGR8888
                                | WL_SHM_FORMAT_XBGR8888
                        )
                    {
                        chosen_buf = Some((fmt, w, h, stride));
                    }
                }
                FRAME_EVENT_FAILED => {
                    failed = true;
                    break;
                }
                FRAME_EVENT_BUFFER_DONE => {
                    buffer_done = true;
                    break;
                }
                _ => {}
            }
        }

        if failed || !buffer_done {
            let _ = stream.write_all(&wl_msg(frame_id, EXPORT_FRAME_DESTROY, &[]));
            continue;
        }

        let Some((fmt, w, h, stride)) = chosen_buf else {
            let _ = stream.write_all(&wl_msg(frame_id, EXPORT_FRAME_DESTROY, &[]));
            continue;
        };
        let byte_size = (stride as usize).saturating_mul(h as usize);
        if byte_size == 0 || byte_size > 64 * 1024 * 1024 {
            let _ = stream.write_all(&wl_msg(frame_id, EXPORT_FRAME_DESTROY, &[]));
            continue;
        }

        let Some(mut memfd) = create_memfd(byte_size) else {
            let _ = stream.write_all(&wl_msg(frame_id, EXPORT_FRAME_DESTROY, &[]));
            continue;
        };

        let pool_id = next_id;
        let buf_id = next_id + 1;
        next_id += 2;

        let mut pool_payload = Vec::with_capacity(8);
        pool_payload.extend_from_slice(&pool_id.to_ne_bytes());
        pool_payload.extend_from_slice(&(byte_size as i32).to_ne_bytes());
        let pool_pkt = wl_msg(shm_id, WL_SHM_CREATE_POOL, &pool_payload);
        if send_fd_msg(&stream, &pool_pkt, memfd.as_raw_fd()).is_err() {
            let _ = stream.write_all(&wl_msg(frame_id, EXPORT_FRAME_DESTROY, &[]));
            continue;
        }

        let mut buf_payload = Vec::with_capacity(24);
        buf_payload.extend_from_slice(&buf_id.to_ne_bytes());
        buf_payload.extend_from_slice(&0i32.to_ne_bytes()); // offset
        buf_payload.extend_from_slice(&(w as i32).to_ne_bytes());
        buf_payload.extend_from_slice(&(h as i32).to_ne_bytes());
        buf_payload.extend_from_slice(&(stride as i32).to_ne_bytes());
        buf_payload.extend_from_slice(&fmt.to_ne_bytes());

        let mut copy_payload = Vec::with_capacity(8);
        copy_payload.extend_from_slice(&buf_id.to_ne_bytes());
        copy_payload.extend_from_slice(&1i32.to_ne_bytes()); // ignore_damage = 1

        let mut pkt = Vec::new();
        pkt.extend_from_slice(&wl_msg(pool_id, WL_SHM_POOL_CREATE_BUFFER, &buf_payload));
        pkt.extend_from_slice(&wl_msg(frame_id, EXPORT_FRAME_COPY, &copy_payload));
        if stream.write_all(&pkt).is_err() {
            let _ = stream.write_all(&wl_msg(frame_id, EXPORT_FRAME_DESTROY, &[]));
            continue;
        }

        let mut flags = 0u32;
        let mut ready = false;
        while let Some((obj, op, payload)) = reader.next_event() {
            if obj != frame_id {
                continue;
            }
            match op {
                FRAME_EVENT_FLAGS if payload.len() >= 4 => {
                    flags = read_u32(&payload, 0);
                }
                FRAME_EVENT_READY => {
                    ready = true;
                    break;
                }
                FRAME_EVENT_FAILED => break,
                _ => {}
            }
        }

        let mut cleanup = Vec::new();
        cleanup.extend_from_slice(&wl_msg(frame_id, EXPORT_FRAME_DESTROY, &[]));
        cleanup.extend_from_slice(&wl_msg(buf_id, WL_BUFFER_DESTROY, &[]));
        cleanup.extend_from_slice(&wl_msg(pool_id, WL_SHM_POOL_DESTROY, &[]));
        let _ = stream.write_all(&cleanup);

        if ready {
            let mut raw = vec![0u8; byte_size];
            if memfd.seek(SeekFrom::Start(0)).is_ok() && memfd.read_exact(&mut raw).is_ok() {
                let y_invert = (flags & 1) != 0;
                if let Some((rgba, dw, dh)) = convert_and_downscale(
                    &raw,
                    w,
                    h,
                    stride,
                    fmt,
                    y_invert,
                    target.max_w,
                    target.max_h,
                ) {
                    results.push(CapturedThumbnail {
                        address: target.address.clone(),
                        rgba,
                        width: dw,
                        height: dh,
                    });
                }
            }
        }
    }

    let _ = stream.write_all(&wl_msg(mgr_id, EXPORT_MGR_DESTROY, &[]));
    results
}

#[cfg(test)]
#[path = "../../test/toplevel_capture/tests.rs"]
mod tests;
