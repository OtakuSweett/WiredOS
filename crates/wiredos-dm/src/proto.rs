//! Binary IPC protocol between `wiredos-dm` (root PAM supervisor) and
//! `wiredos-greeter` (unprivileged Wayland greeter) over an inherited
//! `socketpair(AF_UNIX, SOCK_STREAM)`.
//!
//! Frame format (little-endian):
//! - Client -> DM:
//!   - `0x01` `AUTH`: `[u8 tag][u16 user_len][u16 pass_len][user][pass]`
//!   - `0x02` `POWEROFF`: `[u8 tag]`
//!   - `0x03` `REBOOT`: `[u8 tag]`
//!   - `0x04` `SUSPEND`: `[u8 tag]`
//!   - `0x05` `AUTH_SESSION`: `[u8 tag][u16 user_len][u16 pass_len][u16 sess_len][user][pass][session_id]`
//! - DM -> Client:
//!   - `0x81` `AUTH_OK`: `[u8 tag]`
//!   - `0x82` `AUTH_ERR`: `[u8 tag][u16 msg_len][msg]`
//!   - `0x83` `POWER_ERR`: `[u8 tag][u16 msg_len][msg]`
//!   - `0x84` `SESSION_LIST`: `[u8 tag][u16 count][u16 preselect]` followed by
//!     `count` × `[u16 id_len][u16 name_len][u16 comment_len][u8 flags][id][name][comment]`

use std::io::{self, Read, Write};
use std::sync::atomic::{Ordering, compiler_fence};

pub const TAG_AUTH: u8 = 0x01;
pub const TAG_POWEROFF: u8 = 0x02;
pub const TAG_REBOOT: u8 = 0x03;
pub const TAG_SUSPEND: u8 = 0x04;
pub const TAG_AUTH_SESSION: u8 = 0x05;

pub const TAG_AUTH_OK: u8 = 0x81;
pub const TAG_AUTH_ERR: u8 = 0x82;
pub const TAG_POWER_ERR: u8 = 0x83;
pub const TAG_SESSION_LIST: u8 = 0x84;

pub const MAX_USER_LEN: usize = 128;
pub const MAX_PASS_LEN: usize = 1024;
pub const MAX_MSG_LEN: usize = 512;
pub const MAX_SESSIONS: usize = 64;
pub const MAX_SESSION_ID_LEN: usize = 64;
pub const MAX_SESSION_NAME_LEN: usize = 128;
pub const MAX_SESSION_COMMENT_LEN: usize = 256;

/// `SessionList` entry flags (bitmask in the `flags` byte).
pub const SESSION_FLAG_X11: u8 = 0x01;
pub const SESSION_FLAG_UWSM: u8 = 0x02;

/// One session advertised by the DM to the greeter (display-only; the DM owns
/// the launch details).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SessionListItem {
    pub id: String,
    pub name: String,
    pub comment: String,
    pub flags: u8,
}

/// Overwrites sensitive bytes with zeros using volatile writes so the compiler
/// cannot optimize the wipe away.
pub fn zeroize(bytes: &mut [u8]) {
    for b in bytes {
        // SAFETY: `b` is a valid mutable reference to an initialized byte.
        unsafe { std::ptr::write_volatile(b, 0) };
    }
    compiler_fence(Ordering::SeqCst);
}

/// Wrapper for sensitive byte buffers that wipes its contents on drop.
pub struct SecretBytes(Vec<u8>);

impl SecretBytes {
    pub fn new(bytes: Vec<u8>) -> Self {
        Self(bytes)
    }

    pub fn as_slice(&self) -> &[u8] {
        &self.0
    }
}

impl Drop for SecretBytes {
    fn drop(&mut self) {
        zeroize(&mut self.0);
    }
}

pub enum ClientMsg {
    Auth {
        user: String,
        password: SecretBytes,
    },
    Poweroff,
    Reboot,
    Suspend,
    /// Auth carrying the greeter-selected session id (from `SessionList`).
    AuthSession {
        user: String,
        password: SecretBytes,
        session_id: String,
    },
}

pub enum ServerMsg {
    AuthOk,
    AuthErr(String),
    PowerErr(String),
    /// Discovered sessions + index the greeter should preselect (last used).
    SessionList {
        sessions: Vec<SessionListItem>,
        preselect: u16,
    },
}

pub fn read_client_msg<R: Read>(r: &mut R) -> io::Result<ClientMsg> {
    let mut tag = [0u8; 1];
    r.read_exact(&mut tag)?;
    match tag[0] {
        TAG_AUTH => {
            let mut hdr = [0u8; 4];
            r.read_exact(&mut hdr)?;
            let user_len = u16::from_le_bytes([hdr[0], hdr[1]]) as usize;
            let pass_len = u16::from_le_bytes([hdr[2], hdr[3]]) as usize;
            if user_len == 0 || user_len > MAX_USER_LEN || pass_len > MAX_PASS_LEN {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "invalid auth frame length",
                ));
            }
            let mut user_buf = vec![0u8; user_len];
            r.read_exact(&mut user_buf)?;
            let mut pass_buf = vec![0u8; pass_len];
            if let Err(e) = r.read_exact(&mut pass_buf) {
                zeroize(&mut pass_buf);
                return Err(e);
            }
            let user = String::from_utf8(user_buf).map_err(|_| {
                zeroize(&mut pass_buf);
                io::Error::new(io::ErrorKind::InvalidData, "invalid utf8 username")
            })?;
            Ok(ClientMsg::Auth {
                user,
                password: SecretBytes::new(pass_buf),
            })
        }
        TAG_POWEROFF => Ok(ClientMsg::Poweroff),
        TAG_REBOOT => Ok(ClientMsg::Reboot),
        TAG_SUSPEND => Ok(ClientMsg::Suspend),
        TAG_AUTH_SESSION => {
            let mut hdr = [0u8; 6];
            r.read_exact(&mut hdr)?;
            let user_len = u16::from_le_bytes([hdr[0], hdr[1]]) as usize;
            let pass_len = u16::from_le_bytes([hdr[2], hdr[3]]) as usize;
            let sess_len = u16::from_le_bytes([hdr[4], hdr[5]]) as usize;
            if user_len == 0
                || user_len > MAX_USER_LEN
                || pass_len > MAX_PASS_LEN
                || sess_len == 0
                || sess_len > MAX_SESSION_ID_LEN
            {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "invalid auth-session frame length",
                ));
            }
            let mut user_buf = vec![0u8; user_len];
            r.read_exact(&mut user_buf)?;
            let mut pass_buf = vec![0u8; pass_len];
            let mut sess_buf = vec![0u8; sess_len];
            if let Err(e) = r
                .read_exact(&mut pass_buf)
                .and_then(|_| r.read_exact(&mut sess_buf))
            {
                zeroize(&mut pass_buf);
                return Err(e);
            }
            let user = String::from_utf8(user_buf).map_err(|_| {
                zeroize(&mut pass_buf);
                io::Error::new(io::ErrorKind::InvalidData, "invalid utf8 username")
            })?;
            let session_id = String::from_utf8(sess_buf)
                .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "invalid utf8 session"))?;
            Ok(ClientMsg::AuthSession {
                user,
                password: SecretBytes::new(pass_buf),
                session_id,
            })
        }
        _ => Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "unknown client message tag",
        )),
    }
}

pub fn write_server_msg<W: Write>(w: &mut W, msg: &ServerMsg) -> io::Result<()> {
    match msg {
        ServerMsg::AuthOk => {
            w.write_all(&[TAG_AUTH_OK])?;
        }
        ServerMsg::AuthErr(text) => {
            let bytes = text.as_bytes();
            let len = bytes.len().min(MAX_MSG_LEN);
            w.write_all(&[TAG_AUTH_ERR])?;
            w.write_all(&(len as u16).to_le_bytes())?;
            w.write_all(&bytes[..len])?;
        }
        ServerMsg::PowerErr(text) => {
            let bytes = text.as_bytes();
            let len = bytes.len().min(MAX_MSG_LEN);
            w.write_all(&[TAG_POWER_ERR])?;
            w.write_all(&(len as u16).to_le_bytes())?;
            w.write_all(&bytes[..len])?;
        }
        ServerMsg::SessionList {
            sessions,
            preselect,
        } => {
            let count = sessions.len().min(MAX_SESSIONS);
            w.write_all(&[TAG_SESSION_LIST])?;
            w.write_all(&(count as u16).to_le_bytes())?;
            w.write_all(&preselect.to_le_bytes())?;
            for s in &sessions[..count] {
                let id = s.id.as_bytes();
                let name = s.name.as_bytes();
                let comment = s.comment.as_bytes();
                let id_len = id.len().min(MAX_SESSION_ID_LEN);
                let name_len = name.len().min(MAX_SESSION_NAME_LEN);
                let comment_len = comment.len().min(MAX_SESSION_COMMENT_LEN);
                w.write_all(&(id_len as u16).to_le_bytes())?;
                w.write_all(&(name_len as u16).to_le_bytes())?;
                w.write_all(&(comment_len as u16).to_le_bytes())?;
                w.write_all(&[s.flags])?;
                w.write_all(&id[..id_len])?;
                w.write_all(&name[..name_len])?;
                w.write_all(&comment[..comment_len])?;
            }
        }
    }
    w.flush()
}

pub fn validate_username(user: &str) -> bool {
    let bytes = user.as_bytes();
    if bytes.is_empty() || bytes.len() > 32 {
        return false;
    }
    let first_ok = bytes[0].is_ascii_alphabetic() || bytes[0] == b'_';
    let rest_ok = bytes[1..]
        .iter()
        .all(|&b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-' || b == b'.');
    first_ok && rest_ok
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    fn encode_auth(user: &str, pass: &[u8]) -> Vec<u8> {
        let mut buf = Vec::new();
        buf.push(TAG_AUTH);
        buf.extend_from_slice(&(user.len() as u16).to_le_bytes());
        buf.extend_from_slice(&(pass.len() as u16).to_le_bytes());
        buf.extend_from_slice(user.as_bytes());
        buf.extend_from_slice(pass);
        buf
    }

    #[test]
    fn roundtrip_auth_and_zeroize() {
        let wire = encode_auth("alice", b"s3cr3t!");
        let mut cur = Cursor::new(wire);
        let msg = read_client_msg(&mut cur).expect("decode auth");
        match msg {
            ClientMsg::Auth { user, password } => {
                assert_eq!(user, "alice");
                assert_eq!(password.as_slice(), b"s3cr3t!");
            }
            _ => panic!("expected Auth"),
        }

        let mut raw = b"sensitive".to_vec();
        zeroize(&mut raw);
        assert!(raw.iter().all(|&b| b == 0));
    }

    #[test]
    fn reject_oversized_or_invalid_username() {
        let bad = encode_auth("", b"pass");
        assert!(read_client_msg(&mut Cursor::new(bad)).is_err());

        let too_long = "a".repeat(MAX_USER_LEN + 1);
        let bad2 = encode_auth(&too_long, b"pass");
        assert!(read_client_msg(&mut Cursor::new(bad2)).is_err());

        assert!(validate_username("alice"));
        assert!(validate_username("DemoUser"));
        assert!(validate_username("user_1"));
        assert!(validate_username("a.b-c"));
        assert!(validate_username("_wiredos"));
        assert!(!validate_username(""));
        assert!(!validate_username("../root"));
        assert!(!validate_username("-flag"));
        assert!(!validate_username("a:b"));
        assert!(!validate_username("a b"));
        assert!(!validate_username("user\n"));
        assert!(!validate_username("user\0bad"));
        assert!(!validate_username(&"a".repeat(33)));
    }

    #[test]
    fn power_tags_and_server_encoding() {
        for (tag, expected) in [(TAG_POWEROFF, 0), (TAG_REBOOT, 1), (TAG_SUSPEND, 2)] {
            let msg = read_client_msg(&mut Cursor::new([tag])).expect("decode power");
            match (msg, expected) {
                (ClientMsg::Poweroff, 0) | (ClientMsg::Reboot, 1) | (ClientMsg::Suspend, 2) => {}
                _ => panic!("tag mismatch"),
            }
        }

        let mut out = Vec::new();
        write_server_msg(&mut out, &ServerMsg::AuthOk).expect("write ok");
        assert_eq!(out, vec![TAG_AUTH_OK]);

        out.clear();
        write_server_msg(&mut out, &ServerMsg::AuthErr("bad".into())).expect("write err");
        assert_eq!(out[0], TAG_AUTH_ERR);
        assert_eq!(u16::from_le_bytes([out[1], out[2]]), 3);
        assert_eq!(&out[3..], b"bad");
    }

    fn encode_auth_session(user: &str, pass: &[u8], session: &str) -> Vec<u8> {
        let mut buf = Vec::new();
        buf.push(TAG_AUTH_SESSION);
        buf.extend_from_slice(&(user.len() as u16).to_le_bytes());
        buf.extend_from_slice(&(pass.len() as u16).to_le_bytes());
        buf.extend_from_slice(&(session.len() as u16).to_le_bytes());
        buf.extend_from_slice(user.as_bytes());
        buf.extend_from_slice(pass);
        buf.extend_from_slice(session.as_bytes());
        buf
    }

    #[test]
    fn auth_session_roundtrip() {
        let wire = encode_auth_session("alice", b"s3cr3t!", "hyprland-uwsm");
        let mut cur = Cursor::new(wire);
        let msg = read_client_msg(&mut cur).expect("decode auth-session");
        match msg {
            ClientMsg::AuthSession {
                user,
                password,
                session_id,
            } => {
                assert_eq!(user, "alice");
                assert_eq!(password.as_slice(), b"s3cr3t!");
                assert_eq!(session_id, "hyprland-uwsm");
            }
            _ => panic!("expected AuthSession"),
        }

        // Empty session id is rejected.
        let bad = encode_auth_session("alice", b"p", "");
        assert!(read_client_msg(&mut Cursor::new(bad)).is_err());
    }

    #[test]
    fn session_list_roundtrip() {
        let msg = ServerMsg::SessionList {
            sessions: vec![
                SessionListItem {
                    id: "hyprland".into(),
                    name: "Hyprland".into(),
                    comment: "Tiling compositor".into(),
                    flags: 0,
                },
                SessionListItem {
                    id: "hyprland-uwsm".into(),
                    name: "Hyprland (uwsm-managed)".into(),
                    comment: String::new(),
                    flags: SESSION_FLAG_UWSM,
                },
                SessionListItem {
                    id: "x11-session".into(),
                    name: "X11".into(),
                    comment: String::new(),
                    flags: SESSION_FLAG_X11,
                },
            ],
            preselect: 1,
        };
        let mut out = Vec::new();
        write_server_msg(&mut out, &msg).expect("write list");
        assert_eq!(out[0], TAG_SESSION_LIST);
        assert_eq!(u16::from_le_bytes([out[1], out[2]]), 3);
        assert_eq!(u16::from_le_bytes([out[3], out[4]]), 1);

        // First entry header: id_len("hyprland")=8, name_len("Hyprland")=8,
        // comment_len("Tiling compositor")=17, flags=0.
        let mut c = std::io::Cursor::new(&out[5..]);
        let mut b = [0u8; 7];
        std::io::Read::read_exact(&mut c, &mut b).unwrap();
        assert_eq!(u16::from_le_bytes([b[0], b[1]]), 8);
        assert_eq!(u16::from_le_bytes([b[2], b[3]]), 8);
        assert_eq!(u16::from_le_bytes([b[4], b[5]]), 17);
        assert_eq!(b[6], 0);
    }
}
