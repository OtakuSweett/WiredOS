//! Loginable user discovery and `last-user` persistence for `wiredos-dm`.

use crate::proto::validate_username;
use std::collections::BTreeSet;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

const DEFAULT_UID_MIN: u32 = 1000;
const DEFAULT_UID_MAX: u32 = 60000;

/// Returns the default path where the last successfully authenticated user is stored.
pub fn last_user_path() -> PathBuf {
    PathBuf::from("/var/lib/wiredos-dm/last-user")
}

/// Parses `UID_MIN` and `UID_MAX` from `/etc/login.defs` content.
pub fn parse_uid_range(login_defs: &str) -> (u32, u32) {
    let mut uid_min = DEFAULT_UID_MIN;
    let mut uid_max = DEFAULT_UID_MAX;
    for raw in login_defs.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let mut parts = line.split_whitespace();
        let Some(key) = parts.next() else {
            continue;
        };
        let Some(val) = parts.next() else {
            continue;
        };
        if key == "UID_MIN"
            && let Ok(n) = val.parse::<u32>()
        {
            uid_min = n;
        } else if key == "UID_MAX"
            && let Ok(n) = val.parse::<u32>()
        {
            uid_max = n;
        }
    }
    if uid_min > uid_max {
        (DEFAULT_UID_MIN, DEFAULT_UID_MAX)
    } else {
        (uid_min, uid_max)
    }
}

fn is_login_shell(shell: &str) -> bool {
    let s = shell.trim();
    if s.is_empty() {
        return false;
    }
    const BLOCKED: &[&str] = &["/nologin", "/false", "/sync", "/halt", "/shutdown"];
    !BLOCKED.iter().any(|suffix| s.ends_with(suffix))
}

/// Parses `/etc/passwd` content and returns sorted, deduplicated, case-preserved
/// loginable usernames in `[uid_min, uid_max]`.
pub fn parse_loginable_users(passwd: &str, uid_min: u32, uid_max: u32) -> Vec<String> {
    let mut out = BTreeSet::new();
    for line in passwd.lines() {
        let mut parts = line.split(':');
        let Some(name) = parts.next() else {
            continue;
        };
        let Some(_pw) = parts.next() else {
            continue;
        };
        let Some(uid_str) = parts.next() else {
            continue;
        };
        let Ok(uid) = uid_str.parse::<u32>() else {
            continue;
        };
        let Some(_gid) = parts.next() else {
            continue;
        };
        let Some(_gecos) = parts.next() else {
            continue;
        };
        let Some(_home) = parts.next() else {
            continue;
        };
        let Some(shell) = parts.next() else {
            continue;
        };
        if uid < uid_min || uid > uid_max || name == "nobody" {
            continue;
        }
        if !validate_username(name) || !is_login_shell(shell) {
            continue;
        }
        out.insert(name.to_string());
    }
    out.into_iter().collect()
}

/// Discovers loginable users from `/etc/login.defs` and `/etc/passwd`.
pub fn list_loginable_users() -> Vec<String> {
    let (uid_min, uid_max) = fs::read_to_string("/etc/login.defs")
        .map(|s| parse_uid_range(&s))
        .unwrap_or((DEFAULT_UID_MIN, DEFAULT_UID_MAX));
    fs::read_to_string("/etc/passwd")
        .map(|s| parse_loginable_users(&s, uid_min, uid_max))
        .unwrap_or_default()
}

/// Reads and validates a persisted username from `path`.
pub fn read_last_user_from(path: &Path) -> Option<String> {
    let raw = fs::read_to_string(path).ok()?;
    let trimmed = raw.trim();
    if validate_username(trimmed) {
        Some(trimmed.to_string())
    } else {
        None
    }
}

/// Reads the persisted last-user from `/var/lib/wiredos-dm/last-user`.
pub fn read_last_user() -> Option<String> {
    read_last_user_from(&last_user_path())
}

/// Atomically writes a validated username to `path`.
pub fn write_last_user_to(path: &Path, user: &str) -> io::Result<()> {
    if !validate_username(user) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "invalid username",
        ));
    }
    let parent = path.parent().ok_or_else(|| {
        io::Error::new(io::ErrorKind::InvalidInput, "last-user path has no parent")
    })?;
    fs::create_dir_all(parent)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(parent, fs::Permissions::from_mode(0o755));
    }
    let tmp = parent.join(format!(".last-user.tmp.{}", std::process::id()));
    fs::write(&tmp, format!("{user}\n"))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(&tmp, fs::Permissions::from_mode(0o644));
    }
    fs::rename(&tmp, path)
}

/// Best-effort persistence of the last authenticated user.
pub fn write_last_user(user: &str) {
    let _ = write_last_user_to(&last_user_path(), user);
}

/// Picks the initial preselected user:
/// 1. `last_user` if still present in `users`.
/// 2. The sole user if `users.len() == 1`.
/// 3. `None` otherwise (caller prompts for username).
pub fn select_initial_user(users: &[String], last_user: Option<&str>) -> Option<String> {
    if let Some(last) = last_user
        && users.iter().any(|u| u == last)
    {
        return Some(last.to_string());
    }
    if users.len() == 1 {
        return Some(users[0].clone());
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_uid_range_respects_login_defs() {
        let defs = "# comment\nUID_MIN\t 1000\nUID_MAX 50000\n";
        assert_eq!(parse_uid_range(defs), (1000, 50000));
        assert_eq!(parse_uid_range(""), (1000, 60000));
        assert_eq!(
            parse_uid_range("UID_MIN 5000\nUID_MAX 1000\n"),
            (1000, 60000)
        );
    }

    #[test]
    fn parse_passwd_filters_and_preserves_case() {
        let passwd = "\
root:x:0:0:root:/root:/bin/bash
malformed_line
nobody:x:65534:65534:Nobody:/:/usr/bin/nologin
svc:x:1001:1001:svc:/:/usr/bin/nologin
badsh:x:1002:1002:bad:/:/bin/false
DemoUser:x:1000:1000:Demo:/home/DemoUser:/bin/zsh
DemoUser:x:1000:1000:Dup:/home/DemoUser:/bin/zsh
alice:x:1003:1003:Alice:/home/alice:/bin/bash
";
        let users = parse_loginable_users(passwd, 1000, 60000);
        assert_eq!(users, vec!["DemoUser", "alice"]);
    }

    #[test]
    fn select_initial_user_cases() {
        let one = vec!["DemoUser".to_string()];
        let many = vec!["DemoUser".to_string(), "alice".to_string()];
        assert_eq!(
            select_initial_user(&many, Some("alice")).as_deref(),
            Some("alice")
        );
        assert_eq!(select_initial_user(&many, Some("stale")), None);
        assert_eq!(select_initial_user(&one, None).as_deref(), Some("DemoUser"));
        assert_eq!(select_initial_user(&many, None), None);
        assert_eq!(select_initial_user(&[], None), None);
    }

    #[test]
    fn last_user_roundtrip_and_validation() {
        let dir = std::env::temp_dir().join(format!("wiredos-last-user-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let path = dir.join("last-user");
        assert!(read_last_user_from(&path).is_none());
        write_last_user_to(&path, "DemoUser").expect("write valid");
        assert_eq!(read_last_user_from(&path).as_deref(), Some("DemoUser"));
        assert!(write_last_user_to(&path, "../root").is_err());
        let _ = fs::remove_dir_all(&dir);
    }
}
