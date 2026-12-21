//! Session discovery for `wiredos-dm`: parses freedesktop `.desktop` session
//! files from the standard directories without hardcoding any compositor.
//!
//! Scan order (first match wins on duplicates):
//! 1. `/usr/share/wayland-sessions`      → Wayland sessions
//! 2. `/usr/local/share/wayland-sessions` → Wayland sessions (local admin)
//! 3. `/usr/share/xsessions`             → X11 sessions (badge `X11`)
//!
//! A session is kept only when it has `Name=`, `Exec=` and is not
//! `NoDisplay=true`; `TryExec=` filters out sessions whose executable is
//! missing. UWSM-managed sessions (`Exec=uwsm start ...`) are flagged so the
//! greeter can show a `Wayland · UWSM` badge.

use std::path::{Path, PathBuf};

/// Standard session directories, in scan order.
pub const SESSION_DIRS: [(&str, SessionType); 3] = [
    ("/usr/share/wayland-sessions", SessionType::Wayland),
    ("/usr/local/share/wayland-sessions", SessionType::Wayland),
    ("/usr/share/xsessions", SessionType::X11),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SessionType {
    Wayland,
    X11,
}

impl SessionType {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Wayland => "wayland",
            Self::X11 => "x11",
        }
    }
}

/// One discoverable session, ready to launch.
#[derive(Clone, Debug)]
pub struct SessionEntry {
    /// Stable id: `.desktop` filename stem (e.g. `hyprland-uwsm`).
    pub id: String,
    pub name: String,
    pub comment: String,
    /// `Exec=` argv with `.desktop` field codes stripped and quoting handled.
    pub exec: Vec<String>,
    /// Raw `DesktopNames=` value (e.g. `Hyprland`, `niri`).
    pub desktop_names: String,
    pub session_type: SessionType,
    /// True when UWSM manages the session (`uwsm start ...`).
    pub uwsm: bool,
}

impl SessionEntry {
    /// Human-readable protocol/session badge: `Wayland · UWSM`, `Wayland` or `X11`.
    pub fn badge(&self) -> String {
        match self.session_type {
            SessionType::Wayland if self.uwsm => "Wayland · UWSM".to_string(),
            SessionType::Wayland => "Wayland".to_string(),
            SessionType::X11 => "X11".to_string(),
        }
    }

    /// First `DesktopNames` token used for `XDG_*_DESKTOP` env vars; falls back
    /// to the id when the field is absent.
    pub fn desktop_name(&self) -> String {
        self.desktop_names
            .split([':', ';', ' '])
            .find(|s| !s.is_empty())
            .unwrap_or(&self.id)
            .to_string()
    }
}

/// Splits an `Exec=`/`TryExec=` command line into argv, honoring double
/// quotes and backslash escapes, and stripping `.desktop` field codes
/// (`%f`, `%U`, `%k`, `%%`, ...). Field codes that expand to a file list are
/// dropped; `%%` becomes a literal `%`.
pub fn parse_exec(line: &str) -> Vec<String> {
    let mut argv: Vec<String> = Vec::new();
    let mut cur = String::new();
    let mut has_cur = false;
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' => {
                has_cur = true;
                loop {
                    match chars.next() {
                        Some('"') | None => break,
                        Some('\\') => {
                            if let Some(esc) = chars.next() {
                                cur.push(esc);
                            }
                        }
                        Some(c2) => cur.push(c2),
                    }
                }
            }
            '\\' => {
                has_cur = true;
                if let Some(esc) = chars.next() {
                    cur.push(esc);
                }
            }
            '%' => {
                // .desktop field code: `%` + one char (or `%%` -> literal %).
                match chars.next() {
                    Some('%') => {
                        has_cur = true;
                        cur.push('%');
                    }
                    Some(_) => {} // drop the field code entirely
                    None => {}
                }
            }
            c if c.is_whitespace() => {
                if has_cur {
                    argv.push(std::mem::take(&mut cur));
                    has_cur = false;
                }
            }
            _ => {
                has_cur = true;
                cur.push(c);
            }
        }
    }
    if has_cur {
        argv.push(cur);
    }
    argv
}

/// True when the `TryExec` program resolves: absolute/relative paths are
/// checked directly, bare names are searched in `path_env` (colon-separated).
pub fn try_exec_ok(try_exec: &str, path_env: &str) -> bool {
    let name = try_exec.trim();
    if name.is_empty() {
        return true;
    }
    let candidates: Vec<PathBuf> = if name.contains('/') {
        vec![PathBuf::from(name)]
    } else {
        path_env
            .split(':')
            .filter(|d| !d.is_empty())
            .map(|d| Path::new(d).join(name))
            .collect()
    };
    candidates.iter().any(|p| p.is_file())
}

/// Parses one `.desktop` file. Returns `None` when it is not a usable session
/// (missing `Name`/`Exec`, `NoDisplay=true`, or failing `TryExec`).
pub fn parse_desktop_file(path: &Path, session_type: SessionType) -> Option<SessionEntry> {
    let content = std::fs::read_to_string(path).ok()?;
    let mut in_desktop_entry = false;
    let mut name: Option<String> = None;
    let mut comment = String::new();
    let mut exec_line: Option<String> = None;
    let mut try_exec: Option<String> = None;
    let mut desktop_names = String::new();

    for line in content.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') || line.starts_with(';') {
            continue;
        }
        if line.starts_with('[') {
            in_desktop_entry = line == "[Desktop Entry]";
            continue;
        }
        if !in_desktop_entry {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        match key.trim() {
            "Name" if name.is_none() => name = Some(value.trim().to_string()),
            "Comment" => comment = value.trim().to_string(),
            "Exec" if exec_line.is_none() => exec_line = Some(value.trim().to_string()),
            "TryExec" if try_exec.is_none() => try_exec = Some(value.trim().to_string()),
            "DesktopNames" => desktop_names = value.trim().to_string(),
            "NoDisplay" if value.trim() == "true" => return None,
            _ => {}
        }
    }

    let name = name?;
    if name.is_empty() {
        return None;
    }
    let exec = parse_exec(&exec_line?);
    if exec.is_empty() {
        return None;
    }
    if let Some(te) = try_exec.as_deref()
        && !try_exec_ok(
            te,
            &std::env::var("PATH").unwrap_or_else(|_| "/usr/bin:/bin".into()),
        )
    {
        return None;
    }

    let id = path.file_stem()?.to_string_lossy().into_owned();
    let uwsm = exec.first().map(String::as_str) == Some("uwsm");
    Some(SessionEntry {
        id,
        name,
        comment,
        exec,
        desktop_names,
        session_type,
        uwsm,
    })
}

/// Scans the given directories (in order) for sessions. Duplicate `Exec`
/// argvs are kept only from the first directory that provides them.
pub fn scan_sessions(dirs: &[(PathBuf, SessionType)]) -> Vec<SessionEntry> {
    let mut out: Vec<SessionEntry> = Vec::new();
    let mut seen_exec: Vec<Vec<String>> = Vec::new();
    for (dir, session_type) in dirs {
        let Ok(entries) = std::fs::read_dir(dir) else {
            continue;
        };
        let mut paths: Vec<PathBuf> = entries
            .filter_map(|e| e.ok())
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|x| x == "desktop"))
            .collect();
        paths.sort();
        for path in paths {
            let Some(entry) = parse_desktop_file(&path, *session_type) else {
                continue;
            };
            if seen_exec.contains(&entry.exec) {
                continue;
            }
            seen_exec.push(entry.exec.clone());
            out.push(entry);
        }
    }
    out
}

/// Scans the standard freedesktop session directories.
pub fn scan_default() -> Vec<SessionEntry> {
    let dirs: Vec<(PathBuf, SessionType)> = SESSION_DIRS
        .iter()
        .map(|(d, t)| (PathBuf::from(d), *t))
        .collect();
    scan_sessions(&dirs)
}

/// Path of the persistent last-used-session file (never under `$HOME`).
pub fn last_session_path() -> PathBuf {
    PathBuf::from("/var/lib/wiredos-dm/last-session")
}

/// Reads the last-used session id, if present and well-formed.
pub fn read_last_session_from(path: &Path) -> Option<String> {
    let id = std::fs::read_to_string(path).ok()?;
    let id = id.trim().to_string();
    if id.is_empty() || id.len() > 64 {
        return None;
    }
    if !id
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '_' || c == '-')
    {
        return None;
    }
    Some(id)
}

pub fn read_last_session() -> Option<String> {
    read_last_session_from(&last_session_path())
}

/// Persists the last-used session id; failures (read-only `/var`, ...) are
/// non-fatal — the selector simply won't preselect next time.
pub fn write_last_session(id: &str) {
    let path = last_session_path();
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let _ = std::fs::write(path, id.as_bytes());
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write_tmp(name: &str, content: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("wiredos-dm-sessions-test-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let path = dir.join(name);
        std::fs::write(&path, content).expect("write tmp desktop");
        path
    }

    const HYPR: &str = r#"
[Desktop Entry]
Name=Hyprland
Comment=An intelligent dynamic tiling Wayland compositor
Exec=Hyprland
Type=Application
DesktopNames=Hyprland
"#;

    #[test]
    fn parses_full_session_entry() {
        let path = write_tmp("a-hyprland.desktop", HYPR);
        let e = parse_desktop_file(&path, SessionType::Wayland).expect("parse");
        assert_eq!(e.id, "a-hyprland");
        assert_eq!(e.name, "Hyprland");
        assert_eq!(
            e.comment,
            "An intelligent dynamic tiling Wayland compositor"
        );
        assert_eq!(e.exec, vec!["Hyprland".to_string()]);
        assert_eq!(e.desktop_names, "Hyprland");
        assert_eq!(e.desktop_name(), "Hyprland");
        assert!(!e.uwsm);
        assert_eq!(e.badge(), "Wayland");
    }

    #[test]
    fn uwsm_and_x11_badges() {
        let uwsm = write_tmp(
            "b-uwsm.desktop",
            "[Desktop Entry]\nName=Hyprland (uwsm-managed)\nExec=uwsm start -e -D Hyprland hyprland.desktop\nTryExec=uwsm\nDesktopNames=Hyprland\n",
        );
        let e = parse_desktop_file(&uwsm, SessionType::Wayland).expect("parse uwsm");
        assert!(e.uwsm);
        assert_eq!(e.badge(), "Wayland · UWSM");
        assert_eq!(
            e.exec,
            vec![
                "uwsm".to_string(),
                "start".to_string(),
                "-e".to_string(),
                "-D".to_string(),
                "Hyprland".to_string(),
                "hyprland.desktop".to_string()
            ]
        );

        let x11 = write_tmp(
            "c-x.desktop",
            "[Desktop Entry]\nName=X11 Session\nExec=startx\n",
        );
        let e = parse_desktop_file(&x11, SessionType::X11).expect("parse x11");
        assert_eq!(e.badge(), "X11");
        assert_eq!(e.session_type, SessionType::X11);
    }

    #[test]
    fn rejects_nodisplay_and_missing_fields() {
        let nodisplay = write_tmp(
            "d-hide.desktop",
            "[Desktop Entry]\nName=Hidden\nExec=hidden\nNoDisplay=true\n",
        );
        assert!(parse_desktop_file(&nodisplay, SessionType::Wayland).is_none());

        let no_name = write_tmp("e-noname.desktop", "[Desktop Entry]\nExec=foo\n");
        assert!(parse_desktop_file(&no_name, SessionType::Wayland).is_none());

        let no_exec = write_tmp("f-noexec.desktop", "[Desktop Entry]\nName=Foo\n");
        assert!(parse_desktop_file(&no_exec, SessionType::Wayland).is_none());

        let other_group = write_tmp(
            "g-other.desktop",
            "[Desktop Entry]\nName=Real\nExec=real\n[Other]\nName=Fake\nExec=fake\n",
        );
        let e = parse_desktop_file(&other_group, SessionType::Wayland).expect("parse");
        assert_eq!(e.name, "Real");
    }

    #[test]
    fn try_exec_filters_missing_executable() {
        let dir = std::env::temp_dir();
        let bad = write_tmp(
            "h-bad.desktop",
            "[Desktop Entry]\nName=Bad\nExec=bad\nTryExec=/definitely/not/here-xyz\n",
        );
        assert!(parse_desktop_file(&bad, SessionType::Wayland).is_none());

        let good = write_tmp(
            "i-good.desktop",
            "[Desktop Entry]\nName=Good\nExec=good\nTryExec=/bin/sh\n",
        );
        assert!(parse_desktop_file(&good, SessionType::Wayland).is_some());

        // Bare name resolved through PATH (fake env with /bin only).
        assert!(try_exec_ok("sh", "/bin"));
        assert!(!try_exec_ok("definitely-not-here-xyz", "/bin"));
        let _ = dir;
    }

    #[test]
    fn exec_field_codes_and_quoting() {
        assert_eq!(
            parse_exec("foo %U bar %% baz %k"),
            vec!["foo", "bar", "%", "baz"]
        );
        assert_eq!(
            parse_exec(r#"sh -c "echo hello world""#),
            vec!["sh", "-c", "echo hello world"]
        );
        assert_eq!(parse_exec("  spaced   out  "), vec!["spaced", "out"]);
        assert!(parse_exec("").is_empty());
    }

    #[test]
    fn scan_dedupes_and_orders() {
        let dir = std::env::temp_dir().join(format!("wiredos-dm-scan-test-{}", std::process::id()));
        let local = dir.join("local");
        let _ = std::fs::create_dir_all(&dir);
        let _ = std::fs::create_dir_all(&local);
        std::fs::write(dir.join("1-first.desktop"), HYPR).unwrap();
        // Duplicate Exec in the second directory must be skipped.
        std::fs::write(local.join("2-dup.desktop"), HYPR).unwrap();
        std::fs::write(
            local.join("3-second.desktop"),
            "[Desktop Entry]\nName=Niri\nExec=niri-session\nDesktopNames=niri\n",
        )
        .unwrap();

        let sessions = scan_sessions(&[
            (dir.clone(), SessionType::Wayland),
            (local, SessionType::Wayland),
        ]);
        assert_eq!(sessions.len(), 2);
        assert_eq!(sessions[0].id, "1-first");
        assert_eq!(sessions[1].id, "3-second");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn last_session_roundtrip_and_validation() {
        let dir = std::env::temp_dir().join(format!("wiredos-dm-last-test-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let path = dir.join("last-session");
        assert!(read_last_session_from(&path).is_none());
        std::fs::write(&path, b"hyprland-uwsm\n").unwrap();
        assert_eq!(
            read_last_session_from(&path).as_deref(),
            Some("hyprland-uwsm")
        );
        std::fs::write(&path, b"../etc/passwd").unwrap();
        assert!(read_last_session_from(&path).is_none());
        std::fs::write(&path, b"").unwrap();
        assert!(read_last_session_from(&path).is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
