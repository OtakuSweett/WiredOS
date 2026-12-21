use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DesktopApp {
    pub id: String,
    pub name: String,
    pub icon: String,
    pub comment: String,
    #[serde(rename = "genericName")]
    pub generic_name: String,
    #[serde(rename = "execString")]
    pub exec_string: String,
    pub categories: Vec<String>,
    pub keywords: Vec<String>,
    #[serde(rename = "runInTerminal")]
    pub run_in_terminal: bool,
    #[serde(rename = "usageScore")]
    pub usage_score: i32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub score: Option<i32>,
}

// Shared with daemon `apps.guessIcon` and upcoming dock/overview/workspaces icon-guess passes.
const ICON_SUBSTITUTIONS: &[(&str, &str)] = &[
    ("code-url-handler", "visual-studio-code"),
    ("Code", "visual-studio-code"),
    ("gnome-tweaks", "org.gnome.tweaks"),
    ("pavucontrol-qt", "pavucontrol"),
    ("wps", "wps-office2019-kprometheus"),
    ("wpsoffice", "wps-office2019-kprometheus"),
    ("footclient", "foot"),
    ("zen", "zen-browser"),
];

pub fn validate_icon_with<F>(icon_name: &str, icon_exists: F) -> String
where
    F: Fn(&str) -> bool,
{
    if icon_name.is_empty() {
        return "image-missing".to_string();
    }
    if icon_name.starts_with('/') {
        if Path::new(icon_name).is_file() || icon_exists(icon_name) {
            return icon_name.to_string();
        }
        return "image-missing".to_string();
    }
    if !icon_name.contains("image-missing") && icon_exists(icon_name) {
        return icon_name.to_string();
    }
    "image-missing".to_string()
}

pub fn get_icon_from_desktop_entry<'a>(
    apps: &'a [DesktopApp],
    class_name: &str,
) -> Option<&'a str> {
    if class_name.is_empty() {
        return None;
    }
    let normalized = class_name.to_lowercase();
    for app in apps {
        let executable_lower = app
            .exec_string
            .split_whitespace()
            .next()
            .unwrap_or("")
            .to_lowercase();
        let fallback_icon = if app.icon.is_empty() {
            "application-x-executable"
        } else {
            app.icon.as_str()
        };
        if executable_lower == normalized {
            return Some(fallback_icon);
        }
        if !app.name.is_empty() && app.name.to_lowercase() == normalized {
            return Some(fallback_icon);
        }
        if app
            .keywords
            .iter()
            .any(|kw| kw.to_lowercase() == normalized)
        {
            return Some(fallback_icon);
        }
    }
    None
}

fn apply_regex_substitutions(value: &str) -> Option<String> {
    if let Some(app_id) = value.strip_prefix("steam_app_")
        && !app_id.is_empty()
        && app_id.chars().all(|c| c.is_ascii_digit())
    {
        return Some(format!("steam_icon_{app_id}"));
    }
    if let Some(idx) = value.find("Minecraft")
        && !value[idx..].contains('\n')
    {
        return Some(format!("{}minecraft", &value[..idx]));
    }
    if value.contains("polkit") && !value.contains('\n') {
        return Some("system-lock-screen".to_string());
    }
    if let Some(gcr_pos) = value.find("gcr") {
        let rest = &value[gcr_pos + 3..];
        let mut chars = rest.chars();
        if let Some(sep) = chars.next()
            && sep != '\n'
            && chars.as_str().starts_with("prompter")
        {
            let end = gcr_pos + 3 + sep.len_utf8() + "prompter".len();
            return Some(format!(
                "{}system-lock-screen{}",
                &value[..gcr_pos],
                &value[end..]
            ));
        }
    }
    None
}

fn collapse_whitespace_to_dashes(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut in_ws = false;
    for ch in input.chars() {
        if ch.is_whitespace() {
            if !in_ws {
                out.push('-');
                in_ws = true;
            }
        } else {
            in_ws = false;
            out.push(ch);
        }
    }
    out
}

pub fn guess_icon_with<F>(apps: &[DesktopApp], raw: &str, icon_exists: F) -> String
where
    F: Fn(&str) -> bool,
{
    if raw.is_empty() {
        return "image-missing".to_string();
    }
    if let Some(icon) = get_icon_from_desktop_entry(apps, raw) {
        return icon.to_string();
    }
    if let Some((_, replacement)) = ICON_SUBSTITUTIONS.iter().find(|(k, _)| *k == raw) {
        return (*replacement).to_string();
    }
    if let Some(replaced) = apply_regex_substitutions(raw)
        && replaced != raw
    {
        return replaced;
    }
    if icon_exists(raw) {
        return raw.to_string();
    }
    let extension_guess = raw.rsplit('.').next().unwrap_or("").to_lowercase();
    if !extension_guess.is_empty() && icon_exists(&extension_guess) {
        return extension_guess;
    }
    let dashed_guess = collapse_whitespace_to_dashes(&raw.to_lowercase());
    if !dashed_guess.is_empty() && icon_exists(&dashed_guess) {
        return dashed_guess;
    }
    raw.to_string()
}

pub fn application_dirs() -> Vec<PathBuf> {
    let home = crate::shared::paths::home_dir()
        .to_string_lossy()
        .into_owned();
    let mut dirs = Vec::new();
    if let Ok(xdg_data) = std::env::var("XDG_DATA_HOME")
        && !xdg_data.trim().is_empty()
    {
        dirs.push(PathBuf::from(xdg_data).join("applications"));
    }
    let local_apps = PathBuf::from(&home).join(".local/share/applications");
    if !dirs.contains(&local_apps) {
        dirs.push(local_apps);
    }
    dirs.push(PathBuf::from("/usr/local/share/applications"));
    dirs.push(PathBuf::from("/usr/share/applications"));
    dirs.push(PathBuf::from("/var/lib/flatpak/exports/share/applications"));
    dirs.push(PathBuf::from(&home).join(".local/share/flatpak/exports/share/applications"));
    dirs
}

fn try_exec_available(try_exec: &str) -> bool {
    if try_exec.is_empty() {
        return true;
    }
    let path = Path::new(try_exec);
    if path.is_absolute() {
        return path.is_file();
    }
    std::env::var_os("PATH")
        .map(|paths| std::env::split_paths(&paths).any(|dir| dir.join(try_exec).is_file()))
        .unwrap_or(false)
}

fn current_desktops() -> Vec<String> {
    std::env::var("XDG_CURRENT_DESKTOP")
        .unwrap_or_default()
        .split(':')
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|s| !s.is_empty())
        .collect()
}

pub fn parse_desktop_file(path: &Path) -> Option<DesktopApp> {
    parse_desktop_file_for_desktops(path, &current_desktops())
}

pub fn parse_desktop_file_for_desktops(path: &Path, desktops: &[String]) -> Option<DesktopApp> {
    let content = fs::read_to_string(path).ok()?;
    let mut in_desktop_entry = false;
    let mut name = String::new();
    let mut icon = String::new();
    let mut comment = String::new();
    let mut generic_name = String::new();
    let mut exec = String::new();
    let mut try_exec = String::new();
    let mut categories = Vec::new();
    let mut keywords = Vec::new();
    let mut only_show_in = Vec::new();
    let mut not_show_in = Vec::new();
    let mut terminal = false;
    let mut no_display = false;
    let mut hidden = false;

    for line in content.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            in_desktop_entry = line == "[Desktop Entry]";
            continue;
        }
        if !in_desktop_entry || line.starts_with('#') {
            continue;
        }
        if let Some((k, v)) = line.split_once('=') {
            let key = k.trim();
            let val = v.trim();
            match key {
                "Name" if name.is_empty() => name = val.to_string(),
                "Icon" if icon.is_empty() => icon = val.to_string(),
                "Comment" if comment.is_empty() => comment = val.to_string(),
                "GenericName" if generic_name.is_empty() => generic_name = val.to_string(),
                "Exec" if exec.is_empty() => exec = val.to_string(),
                "TryExec" if try_exec.is_empty() => try_exec = val.to_string(),
                "Terminal" => terminal = val.eq_ignore_ascii_case("true"),
                "NoDisplay" => no_display = val.eq_ignore_ascii_case("true"),
                "Hidden" => hidden = val.eq_ignore_ascii_case("true"),
                "OnlyShowIn" => {
                    only_show_in = val
                        .split(';')
                        .map(|s| s.trim().to_ascii_lowercase())
                        .filter(|s| !s.is_empty())
                        .collect();
                }
                "NotShowIn" => {
                    not_show_in = val
                        .split(';')
                        .map(|s| s.trim().to_ascii_lowercase())
                        .filter(|s| !s.is_empty())
                        .collect();
                }
                "Categories" => {
                    categories = val
                        .split(';')
                        .map(|s| s.trim().to_string())
                        .filter(|s| !s.is_empty())
                        .collect();
                }
                "Keywords" => {
                    keywords = val
                        .split(';')
                        .map(|s| s.trim().to_string())
                        .filter(|s| !s.is_empty())
                        .collect();
                }
                _ => {}
            }
        }
    }

    if !desktops.is_empty() {
        if !only_show_in.is_empty() && !desktops.iter().any(|d| only_show_in.contains(d)) {
            return None;
        }
        if !not_show_in.is_empty() && desktops.iter().any(|d| not_show_in.contains(d)) {
            return None;
        }
    }

    if hidden || no_display || name.is_empty() || exec.is_empty() || !try_exec_available(&try_exec)
    {
        return None;
    }

    let id = path.file_name()?.to_string_lossy().to_string();
    if icon.is_empty() {
        icon = "application-x-executable".to_string();
    }

    Some(DesktopApp {
        id,
        name,
        icon,
        comment,
        generic_name,
        exec_string: exec,
        categories,
        keywords,
        run_in_terminal: terminal,
        usage_score: 0,
        score: None,
    })
}

fn collect_desktop_files(dir: &Path, depth: u8, out: &mut Vec<PathBuf>) {
    if depth > 3 || !dir.exists() {
        return;
    }
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_desktop_files(&path, depth + 1, out);
        } else if path.extension().and_then(|e| e.to_str()) == Some("desktop") {
            out.push(path);
        }
    }
}

pub fn scan_desktop_apps() -> Vec<DesktopApp> {
    scan_desktop_apps_in_dirs(&application_dirs())
}

pub fn scan_desktop_apps_in_dirs(dirs: &[PathBuf]) -> Vec<DesktopApp> {
    scan_desktop_apps_in_dirs_for_desktops(dirs, &current_desktops())
}

pub fn scan_desktop_apps_in_dirs_for_desktops(
    dirs: &[PathBuf],
    desktops: &[String],
) -> Vec<DesktopApp> {
    let mut seen_ids = HashSet::new();
    let mut apps = Vec::new();
    for dir in dirs {
        let mut files = Vec::new();
        collect_desktop_files(dir, 0, &mut files);
        for path in files {
            if let Some(app) = parse_desktop_file_for_desktops(&path, desktops)
                && seen_ids.insert(app.id.clone())
            {
                apps.push(app);
            }
        }
    }
    apps.sort_by_key(|a| a.name.to_lowercase());
    apps
}

/// Watches all existing `application_dirs()` with Linux `inotify` and invokes
/// `on_change` after a 250 ms debounce window whenever `.desktop` files or
/// subdirectories are created, modified, deleted, or moved.
/// Missing directories are skipped without error or busy-waiting.
pub fn start_desktop_watcher<F>(on_change: F)
where
    F: Fn() + Send + 'static,
{
    let dirs = application_dirs();
    let _ = std::thread::Builder::new()
        .name("desktop-watcher".to_owned())
        .spawn(move || {
            use std::ffi::CString;
            use std::os::unix::ffi::OsStrExt;
            let fd = unsafe { libc::inotify_init1(libc::IN_NONBLOCK | libc::IN_CLOEXEC) };
            if fd < 0 {
                return;
            }
            let mask = libc::IN_CREATE
                | libc::IN_DELETE
                | libc::IN_MODIFY
                | libc::IN_CLOSE_WRITE
                | libc::IN_MOVED_FROM
                | libc::IN_MOVED_TO
                | libc::IN_ATTRIB;
            let mut watch_count = 0usize;
            for dir in &dirs {
                if !dir.is_dir() {
                    continue;
                }
                if let Ok(cpath) = CString::new(dir.as_os_str().as_bytes()) {
                    let wd = unsafe { libc::inotify_add_watch(fd, cpath.as_ptr(), mask) };
                    if wd >= 0 {
                        watch_count += 1;
                    }
                }
            }
            if watch_count == 0 {
                unsafe { libc::close(fd) };
                return;
            }
            let mut buf = [0u8; 4096];
            let mut pending = false;
            loop {
                let timeout_ms = if pending { 250 } else { -1 };
                let mut pfd = libc::pollfd {
                    fd,
                    events: libc::POLLIN,
                    revents: 0,
                };
                let rc = unsafe { libc::poll(&mut pfd, 1, timeout_ms) };
                if rc < 0 {
                    let err = std::io::Error::last_os_error();
                    if err.kind() == std::io::ErrorKind::Interrupted {
                        continue;
                    }
                    break;
                }
                if rc == 0 {
                    if pending {
                        pending = false;
                        on_change();
                    }
                    continue;
                }
                // Drain all queued inotify events.
                loop {
                    let n = unsafe { libc::read(fd, buf.as_mut_ptr().cast(), buf.len()) };
                    if n <= 0 {
                        break;
                    }
                    pending = true;
                }
            }
            unsafe { libc::close(fd) };
        });
}

pub fn fuzzy_query_apps(apps: &[DesktopApp], query: &str) -> Vec<DesktopApp> {
    let mut sorted_all = apps.to_vec();
    sorted_all.sort_by(|a, b| {
        if b.usage_score != a.usage_score {
            b.usage_score.cmp(&a.usage_score)
        } else {
            a.name.to_lowercase().cmp(&b.name.to_lowercase())
        }
    });

    if query.is_empty() {
        return sorted_all;
    }

    let q = query.to_lowercase();
    let mut scored: Vec<(i32, DesktopApp)> = Vec::new();

    for app in &sorted_all {
        let mut match_score = 0;
        let name_lower = app.name.to_lowercase();
        let exec_lower = app.exec_string.to_lowercase();
        let id_lower = app.id.to_lowercase();

        if name_lower == q {
            match_score += 120;
        } else if name_lower.starts_with(&q) {
            match_score += 90;
        } else if name_lower.contains(&q) {
            match_score += 65;
        }

        if id_lower.starts_with(&q) {
            match_score += 55;
        }

        if exec_lower.contains(&q) {
            match_score += 45;
        }

        if !app.generic_name.is_empty() && app.generic_name.to_lowercase().contains(&q) {
            match_score += 30;
        }

        if !app.comment.is_empty() && app.comment.to_lowercase().contains(&q) {
            match_score += 25;
        }

        if app.keywords.iter().any(|kw| kw.to_lowercase().contains(&q)) {
            match_score += 20;
        }

        if match_score > 0 {
            let total = match_score + app.usage_score;
            let mut app_clone = app.clone();
            app_clone.score = Some(match_score);
            scored.push((total, app_clone));
        }
    }

    scored.sort_by(|a, b| {
        if b.0 != a.0 {
            b.0.cmp(&a.0)
        } else {
            a.1.name.to_lowercase().cmp(&b.1.name.to_lowercase())
        }
    });

    scored.into_iter().take(15).map(|(_, app)| app).collect()
}

#[cfg(test)]
#[path = "../../test/app_search/tests.rs"]
mod tests;
