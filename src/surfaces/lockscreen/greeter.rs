//! Transporte IPC (`socketpair(AF_UNIX)`) y utilidades del modo greeter

#![allow(dead_code)]

use super::*;
use std::fs::File;
use std::io::{self, Read, Write};
use std::os::fd::{FromRawFd, RawFd};

pub const TAG_AUTH: u8 = 0x01;
pub const TAG_POWEROFF: u8 = 0x02;
pub const TAG_REBOOT: u8 = 0x03;
pub const TAG_SUSPEND: u8 = 0x04;
pub const TAG_AUTH_SESSION: u8 = 0x05;
pub const TAG_AUTH_OK: u8 = 0x81;
pub const TAG_AUTH_ERR: u8 = 0x82;
pub const TAG_POWER_ERR: u8 = 0x83;
pub const TAG_SESSION_LIST: u8 = 0x84;
/// `SessionList` entry flags (bitmask), mirrored from `wiredos-dm::proto`.
pub const SESSION_FLAG_X11: u8 = 0x01;
pub const SESSION_FLAG_UWSM: u8 = 0x02;
const MAX_MSG_LEN: usize = 512;
const MAX_SESSIONS: usize = 64;
const MAX_SESSION_ID_LEN: usize = 64;
const MAX_SESSION_NAME_LEN: usize = 128;
const MAX_SESSION_COMMENT_LEN: usize = 256;

/// One session advertised by `wiredos-dm` (display-only).
#[derive(Clone, Debug)]
pub struct SessionItem {
    pub id: String,
    pub name: String,
    pub comment: String,
    pub flags: u8,
}

impl SessionItem {
    /// Badge shown next to the session name.
    pub fn badge(&self) -> &'static str {
        if self.flags & SESSION_FLAG_X11 != 0 {
            "X11"
        } else if self.flags & SESSION_FLAG_UWSM != 0 {
            "Wayland · UWSM"
        } else {
            "Wayland"
        }
    }
}

/// Backend selector for `LockScreenSurface`.
/// - `Lockscreen`: in-session lockscreen with direct PAM & MPRIS player.
/// - `Greeter`: isolated Display Manager greeter communicating with
///   `wiredos-dm` over an inherited `socketpair(AF_UNIX)` FD.
#[derive(Clone)]
pub enum LockBackend {
    Lockscreen,
    Greeter {
        transport: Rc<GreeterTransport>,
        default_user: String,
        preview: bool,
    },
}

impl LockBackend {
    pub fn is_greeter(&self) -> bool {
        matches!(self, Self::Greeter { .. })
    }

    pub fn is_preview(&self) -> bool {
        matches!(self, Self::Greeter { preview: true, .. })
    }
}

pub struct GreeterTransport {
    tx: RefCell<Option<File>>,
    rx: RefCell<Option<mpsc::Receiver<DmReply>>>,
}

#[derive(Clone, Debug)]
pub(super) enum DmReply {
    AuthOk,
    AuthErr(String),
    PowerErr(String),
    /// Discovered sessions + preselect index (last used), sent by the DM
    /// right after the greeter connects.
    SessionList(Vec<SessionItem>, u16),
}

impl GreeterTransport {
    pub fn from_raw_fd(fd: Option<RawFd>) -> Rc<Self> {
        let (tx_opt, rx_opt) = if let Some(raw) = fd {
            // SAFETY: `wiredos-dm` passes a valid open AF_UNIX socketpair FD via inheritance.
            let sock_r = unsafe { File::from_raw_fd(raw) };
            match sock_r.try_clone() {
                Ok(sock_w) => {
                    let (tx, rx) = mpsc::channel::<DmReply>();
                    thread::spawn(move || {
                        let mut reader = sock_r;
                        while let Ok(reply) = read_dm_reply(&mut reader) {
                            if tx.send(reply).is_err() {
                                break;
                            }
                        }
                    });
                    (Some(sock_w), Some(rx))
                }
                Err(_) => (None, None),
            }
        } else {
            (None, None)
        };
        Rc::new(Self {
            tx: RefCell::new(tx_opt),
            rx: RefCell::new(rx_opt),
        })
    }

    pub(super) fn send_auth(&self, user: &str, password: &[u8]) -> bool {
        let mut borrow = self.tx.borrow_mut();
        let Some(w) = borrow.as_mut() else {
            return false;
        };
        send_auth_frame(w, user, password).is_ok()
    }

    /// Auth carrying the greeter-selected session id (`0x05` frame).
    pub(super) fn send_auth_session(&self, user: &str, password: &[u8], session_id: &str) -> bool {
        let mut borrow = self.tx.borrow_mut();
        let Some(w) = borrow.as_mut() else {
            return false;
        };
        send_auth_session_frame(w, user, password, session_id).is_ok()
    }

    pub(super) fn send_power(&self, tag: u8) -> bool {
        let mut borrow = self.tx.borrow_mut();
        let Some(w) = borrow.as_mut() else {
            return false;
        };
        w.write_all(&[tag]).and_then(|()| w.flush()).is_ok()
    }

    pub(super) fn try_recv(&self) -> Result<DmReply, mpsc::TryRecvError> {
        let mut borrow = self.rx.borrow_mut();
        match borrow.as_mut() {
            Some(rx) => rx.try_recv(),
            None => Err(mpsc::TryRecvError::Disconnected),
        }
    }
}

fn send_auth_frame(w: &mut File, user: &str, password: &[u8]) -> io::Result<()> {
    let user_b = user.as_bytes();
    if user_b.is_empty() || user_b.len() > 128 || password.len() > 1024 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "invalid auth length",
        ));
    }
    w.write_all(&[TAG_AUTH])?;
    w.write_all(&(user_b.len() as u16).to_le_bytes())?;
    w.write_all(&(password.len() as u16).to_le_bytes())?;
    w.write_all(user_b)?;
    w.write_all(password)?;
    w.flush()
}

fn send_auth_session_frame(
    w: &mut File,
    user: &str,
    password: &[u8],
    session_id: &str,
) -> io::Result<()> {
    let user_b = user.as_bytes();
    let sess_b = session_id.as_bytes();
    if user_b.is_empty()
        || user_b.len() > 128
        || password.len() > 1024
        || sess_b.is_empty()
        || sess_b.len() > MAX_SESSION_ID_LEN
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "invalid auth-session length",
        ));
    }
    w.write_all(&[TAG_AUTH_SESSION])?;
    w.write_all(&(user_b.len() as u16).to_le_bytes())?;
    w.write_all(&(password.len() as u16).to_le_bytes())?;
    w.write_all(&(sess_b.len() as u16).to_le_bytes())?;
    w.write_all(user_b)?;
    w.write_all(password)?;
    w.write_all(sess_b)?;
    w.flush()
}

fn read_dm_reply(r: &mut File) -> io::Result<DmReply> {
    let mut tag = [0u8; 1];
    r.read_exact(&mut tag)?;
    match tag[0] {
        TAG_AUTH_OK => Ok(DmReply::AuthOk),
        TAG_AUTH_ERR | TAG_POWER_ERR => {
            let mut len_b = [0u8; 2];
            r.read_exact(&mut len_b)?;
            let len = (u16::from_le_bytes(len_b) as usize).min(MAX_MSG_LEN);
            let mut buf = vec![0u8; len];
            r.read_exact(&mut buf)?;
            let msg = String::from_utf8_lossy(&buf).into_owned();
            if tag[0] == TAG_AUTH_ERR {
                Ok(DmReply::AuthErr(msg))
            } else {
                Ok(DmReply::PowerErr(msg))
            }
        }
        TAG_SESSION_LIST => {
            let mut hdr = [0u8; 4];
            r.read_exact(&mut hdr)?;
            let count = (u16::from_le_bytes([hdr[0], hdr[1]]) as usize).min(MAX_SESSIONS);
            let preselect = u16::from_le_bytes([hdr[2], hdr[3]]);
            let mut sessions = Vec::with_capacity(count);
            for _ in 0..count {
                // Entry layout: [u16 id_len][u16 name_len][u16 comment_len]
                // [u8 flags][id][name][comment] — mirrors `wiredos-dm` proto.
                let mut len_b = [0u8; 7];
                r.read_exact(&mut len_b)?;
                let id_len =
                    (u16::from_le_bytes([len_b[0], len_b[1]]) as usize).min(MAX_SESSION_ID_LEN);
                let name_len =
                    (u16::from_le_bytes([len_b[2], len_b[3]]) as usize).min(MAX_SESSION_NAME_LEN);
                let comment_len = (u16::from_le_bytes([len_b[4], len_b[5]]) as usize)
                    .min(MAX_SESSION_COMMENT_LEN);
                let flags = len_b[6];
                let mut id = vec![0u8; id_len];
                let mut name = vec![0u8; name_len];
                let mut comment = vec![0u8; comment_len];
                r.read_exact(&mut id)?;
                r.read_exact(&mut name)?;
                r.read_exact(&mut comment)?;
                sessions.push(SessionItem {
                    id: String::from_utf8_lossy(&id).into_owned(),
                    name: String::from_utf8_lossy(&name).into_owned(),
                    comment: String::from_utf8_lossy(&comment).into_owned(),
                    flags,
                });
            }
            Ok(DmReply::SessionList(sessions, preselect))
        }
        _ => Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "unknown reply tag from wiredos-dm",
        )),
    }
}

pub(super) fn load_greeter_palette() -> ThemePalette {
    let etc_colors = PathBuf::from("/etc/wiredos/colors.json");
    if etc_colors.is_file() {
        ThemePalette::load_from_path_with_flags(
            &etc_colors,
            WiredConfig::qml_theme_bool("lightMode", false),
            WiredConfig::qml_theme_bool("oledMode", false),
        )
    } else {
        ThemePalette::load()
    }
}

pub(super) fn load_greeter_wallpaper() -> Option<Pixbuf> {
    let candidates = [
        "/etc/wiredos/wallpaper.png",
        "/etc/wiredos/wallpaper.jpg",
        "/etc/wiredos/wallpaper.jpeg",
        "/etc/wiredos/wallpaper.webp",
    ];
    candidates
        .iter()
        .map(PathBuf::from)
        .find(|p| p.is_file())
        .and_then(|p| crate::surfaces::dashboard::load_pixbuf_any_format(&p))
}

pub(super) fn load_greeter_avatar(user: &str) -> Option<Pixbuf> {
    let candidates = [
        PathBuf::from(format!("/etc/wiredos/avatars/{user}.png")),
        PathBuf::from("/etc/wiredos/avatar.png"),
        PathBuf::from(format!("/var/lib/AccountsService/icons/{user}")),
    ];
    candidates
        .iter()
        .find(|p| p.is_file())
        .and_then(|p| crate::surfaces::dashboard::load_pixbuf_any_format(p))
}

/// Draws crisp, font-independent Cairo vector icons for the greeter power
/// buttons (never falls back to tofu/squares regardless of fontconfig).
pub(super) fn draw_greeter_power_icon(
    cr: &gtk4::cairo::Context,
    w: f64,
    h: f64,
    tag: u8,
    color_hex: &str,
) {
    let (r, g, b) = parse_hex_rgb(color_hex);
    let cx = w * 0.5;
    let cy = h * 0.5;
    let rad = (w.min(h) * 0.28).max(4.0);
    let _ = cr.save();
    cr.set_source_rgba(r, g, b, 0.95);
    cr.set_line_width(1.9);
    cr.set_line_cap(gtk4::cairo::LineCap::Round);
    cr.set_line_join(gtk4::cairo::LineJoin::Round);
    match tag {
        TAG_POWEROFF => {
            // Power circle with top gap + vertical bar
            let gap = 0.62;
            cr.new_sub_path();
            cr.arc(
                cx,
                cy + 0.5,
                rad,
                -std::f64::consts::FRAC_PI_2 + gap,
                1.5 * std::f64::consts::PI - gap,
            );
            let _ = cr.stroke();
            cr.move_to(cx, cy - rad - 1.5);
            cr.line_to(cx, cy + 0.5);
            let _ = cr.stroke();
        }
        TAG_REBOOT => {
            // Circular arrow (~290 degrees) + arrowhead
            let start = -0.35;
            let end = std::f64::consts::TAU - 1.1;
            cr.new_sub_path();
            cr.arc(cx, cy, rad, start, end);
            let _ = cr.stroke();
            let ax = cx + rad * end.cos();
            let ay = cy + rad * end.sin();
            cr.move_to(ax - 3.2, ay - 2.6);
            cr.line_to(ax, ay);
            cr.line_to(ax + 3.0, ay - 1.2);
            let _ = cr.stroke();
        }
        TAG_SUSPEND => {
            // Crescent moon
            cr.new_sub_path();
            cr.arc(cx, cy, rad, 0.35, std::f64::consts::TAU - 1.15);
            let _ = cr.stroke();
            cr.new_sub_path();
            cr.arc(cx + rad * 0.42, cy - rad * 0.35, rad * 0.72, 1.35, 3.65);
            let _ = cr.stroke();
        }
        _ => {}
    }
    let _ = cr.restore();
}

pub(super) fn greeter_power_css(p: &ThemePalette, roundness: i32) -> String {
    let btn_r = lockscreen_capsule_radius(40.0, roundness).round() as i32;
    let sr_bg = p.styled_rect_config("bg");
    let sr_primary = p.styled_rect_config("primary");
    let bg_fg = &sr_bg.item_color;
    let primary_fg = &sr_primary.item_color;
    let (r, g, b) = parse_hex_rgb(&p.background);
    let (or, og, ob) = parse_hex_rgb(&p.outline_variant);
    let (pr, pg, pb) = parse_hex_rgb(&p.primary);
    let (er, eg, eb) = parse_hex_rgb(&p.error);
    let (oe_r, oe_g, oe_b) = parse_hex_rgb(&p.over_error);
    let bg_rgba = format!(
        "rgba({}, {}, {}, 0.72)",
        (r * 255.0).round() as u8,
        (g * 255.0).round() as u8,
        (b * 255.0).round() as u8
    );
    let bd_rgba = format!(
        "rgba({}, {}, {}, 0.45)",
        (or * 255.0).round() as u8,
        (og * 255.0).round() as u8,
        (ob * 255.0).round() as u8
    );
    let primary_hex = format!(
        "#{:02x}{:02x}{:02x}",
        (pr * 255.0).round() as u8,
        (pg * 255.0).round() as u8,
        (pb * 255.0).round() as u8
    );
    let err_hex = format!(
        "#{:02x}{:02x}{:02x}",
        (er * 255.0).round() as u8,
        (eg * 255.0).round() as u8,
        (eb * 255.0).round() as u8
    );
    let over_err_hex = format!(
        "#{:02x}{:02x}{:02x}",
        (oe_r * 255.0).round() as u8,
        (oe_g * 255.0).round() as u8,
        (oe_b * 255.0).round() as u8
    );
    format!(
        r#"
.greeter-power-pill {{
    background: {bg_rgba};
    border: 1px solid {bd_rgba};
    border-radius: {btn_r}px;
    padding: 4px 6px;
}}
.greeter-power-btn,
.greeter-power-btn label {{
    min-width: 34px;
    min-height: 34px;
    padding: 0px;
    border-radius: {btn_r}px;
    border: none;
    background: transparent;
    color: {bg_fg};
    font-family: 'Phosphor-Bold', 'Symbols Nerd Font', 'JetBrainsMono Nerd Font', sans-serif;
    font-size: 18px;
}}
.greeter-power-btn:hover,
.greeter-power-btn:hover label {{
    background: {primary_hex};
    color: {primary_fg};
}}
.greeter-power-btn.danger:hover,
.greeter-power-btn.danger:hover label {{
    background: {err_hex};
    color: {over_err_hex};
}}
.greeter-session-pill {{
    background: {bg_rgba};
    border: 1px solid {bd_rgba};
    border-radius: {btn_r}px;
    padding: 4px 12px;
}}
.greeter-session-name {{
    color: {bg_fg};
    font-size: 13px;
    font-weight: 600;
}}
.greeter-session-badge {{
    color: {primary_hex};
    font-size: 11px;
    font-weight: 700;
}}
.greeter-session-row {{
    background: transparent;
    border: none;
    border-radius: {btn_r}px;
    padding: 6px 10px;
    color: {bg_fg};
    font-size: 13px;
}}
.greeter-session-row:hover {{
    background: {bd_rgba};
}}
.greeter-session-row.selected {{
    background: {primary_hex};
    color: {primary_fg};
}}
"#
    )
}

/// Local session scan used ONLY by `--preview` mode (no `wiredos-dm` socket
/// available). Mirrors the `wiredos-dm` discovery semantics (standard
/// freedesktop directories, `TryExec` filtering, UWSM/X11 badges) so the
/// preview shows real system sessions instead of placeholders.
pub(super) fn preview_sessions() -> Vec<SessionItem> {
    const DIRS: [(&str, u8); 3] = [
        ("/usr/share/wayland-sessions", 0),
        ("/usr/local/share/wayland-sessions", 0),
        ("/usr/share/xsessions", SESSION_FLAG_X11),
    ];
    let path_env = std::env::var("PATH").unwrap_or_else(|_| "/usr/bin:/bin".to_string());
    let mut out: Vec<SessionItem> = Vec::new();
    for (dir, type_flag) in DIRS {
        let Ok(entries) = std::fs::read_dir(dir) else {
            continue;
        };
        let mut paths: Vec<_> = entries
            .filter_map(|e| e.ok())
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|x| x == "desktop"))
            .collect();
        paths.sort();
        for path in paths {
            let Ok(content) = std::fs::read_to_string(&path) else {
                continue;
            };
            let mut in_entry = false;
            let mut name = String::new();
            let mut comment = String::new();
            let mut exec = String::new();
            let mut try_exec: Option<String> = None;
            let mut hidden = false;
            for line in content.lines() {
                let line = line.trim();
                if line.starts_with('[') {
                    in_entry = line == "[Desktop Entry]";
                    continue;
                }
                if !in_entry {
                    continue;
                }
                if let Some((k, v)) = line.split_once('=') {
                    match k.trim() {
                        "Name" if name.is_empty() => name = v.trim().to_string(),
                        "Comment" => comment = v.trim().to_string(),
                        "Exec" if exec.is_empty() => exec = v.trim().to_string(),
                        "TryExec" => try_exec = Some(v.trim().to_string()),
                        "NoDisplay" if v.trim() == "true" => hidden = true,
                        _ => {}
                    }
                }
            }
            if hidden || name.is_empty() || exec.is_empty() {
                continue;
            }
            if let Some(te) = try_exec.as_deref() {
                let ok = if te.contains('/') {
                    std::path::Path::new(te).is_file()
                } else {
                    path_env
                        .split(':')
                        .filter(|d| !d.is_empty())
                        .any(|d| std::path::Path::new(d).join(te).is_file())
                };
                if !ok {
                    continue;
                }
            }
            let Some(id) = path.file_stem().map(|s| s.to_string_lossy().into_owned()) else {
                continue;
            };
            let uwsm = exec.split_whitespace().next() == Some("uwsm");
            let mut flags = type_flag;
            if uwsm {
                flags |= SESSION_FLAG_UWSM;
            }
            out.push(SessionItem {
                id,
                name,
                comment,
                flags,
            });
        }
    }
    out
}
