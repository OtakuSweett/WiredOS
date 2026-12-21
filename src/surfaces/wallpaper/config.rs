//! Rutas, modo per-screen, caché JSON y escaneo de wallpapers del

use super::apply::set_wallpaper;
use super::*;

pub fn resolve_wallpaper_path() -> Option<PathBuf> {
    resolve_wallpaper_path_for_monitor(None)
}

pub fn resolve_wallpaper_path_for_monitor(monitor: Option<&str>) -> Option<PathBuf> {
    let home = crate::shared::paths::home_dir()
        .to_string_lossy()
        .into_owned();
    let cache_json = PathBuf::from(&home).join(".cache/wiredos/wallpapers.json");
    if let Ok(raw) = fs::read_to_string(&cache_json)
        && let Ok(val) = serde_json::from_str::<serde_json::Value>(&raw)
    {
        if let Some(screen_path) =
            monitor.and_then(|screen| val.get("perScreenWallpapers")?.get(screen)?.as_str())
        {
            let path = PathBuf::from(screen_path);
            if path.is_file() {
                return Some(path);
            }
        }
        if let Some(wall) = val.get("currentWall").and_then(|v| v.as_str()) {
            let p = PathBuf::from(wall);
            if p.is_file() {
                return Some(p);
            }
        }
        if let Some(path) = val.get("wallPath").and_then(|v| v.as_str()) {
            let dir = expand_home(path, &home);
            if let Some(first) = scan_wallpapers(&dir).into_iter().next() {
                return Some(first);
            }
        }
    }
    for dir in wallpaper_search_dirs(&home) {
        if let Some(first) = scan_wallpapers(&dir).into_iter().next() {
            return Some(first);
        }
    }
    None
}

pub fn is_per_screen(monitor: &str) -> bool {
    if monitor.is_empty() {
        return false;
    }
    let path = wallpaper_cache_path();
    let Some(data) = fs::read_to_string(path)
        .ok()
        .and_then(|raw| serde_json::from_str::<serde_json::Value>(&raw).ok())
    else {
        return false;
    };
    let Some(mon_wall) = data
        .get("perScreenWallpapers")
        .and_then(|m| m.get(monitor))
        .and_then(serde_json::Value::as_str)
    else {
        return false;
    };
    // If every per-screen entry matches `currentWall`, the cache came from a
    // global broadcast (`apply_wallpaper_command`) rather than a per-monitor
    // override; don't trap the Dashboard toggle in single-monitor mode.
    let current_wall = data.get("currentWall").and_then(serde_json::Value::as_str);
    if current_wall == Some(mon_wall) {
        return false;
    }
    true
}

/// Mirrors WallpapersTab.togglePerScreenMode: enabling pins the current
/// global wallpaper to this monitor; disabling removes only that override.
pub fn set_per_screen_mode(
    monitor: &str,
    enabled: bool,
    current: Option<&Path>,
) -> std::io::Result<()> {
    if monitor.is_empty() {
        return Ok(());
    }
    if enabled {
        let wallpaper = current
            .map(Path::to_path_buf)
            .or_else(resolve_wallpaper_path)
            .ok_or_else(|| {
                std::io::Error::new(std::io::ErrorKind::NotFound, "no current wallpaper")
            })?;
        return set_wallpaper(&wallpaper, Some(monitor), false);
    }
    let path = wallpaper_cache_path();
    let mut data: serde_json::Map<String, serde_json::Value> = fs::read_to_string(&path)
        .ok()
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default();
    let mut overrides = data
        .get("perScreenWallpapers")
        .and_then(|value| value.as_object())
        .cloned()
        .unwrap_or_default();
    overrides.remove(monitor);
    data.insert(
        "perScreenWallpapers".into(),
        serde_json::Value::Object(overrides),
    );
    write_wallpaper_cache(&path, &data)
}

pub(super) fn wallpaper_cache_path() -> PathBuf {
    let home = crate::shared::paths::home_dir()
        .to_string_lossy()
        .into_owned();
    PathBuf::from(home).join(".cache/wiredos/wallpapers.json")
}

/// key of `~/.cache/wiredos/wallpapers.json`.
pub fn wallpaper_cache_string(key: &str) -> String {
    fs::read_to_string(wallpaper_cache_path())
        .ok()
        .and_then(|raw| serde_json::from_str::<serde_json::Value>(&raw).ok())
        .and_then(|value| {
            value
                .get(key)
                .and_then(serde_json::Value::as_str)
                .map(str::to_owned)
        })
        .unwrap_or_default()
}

/// (the `wallpaperConfig.adapter.writeAdapter()` counterpart).
pub fn set_wallpaper_cache_value(key: &str, value: serde_json::Value) -> std::io::Result<()> {
    let path = wallpaper_cache_path();
    let mut data: serde_json::Map<String, serde_json::Value> = fs::read_to_string(&path)
        .ok()
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default();
    data.insert(key.to_string(), value);
    write_wallpaper_cache(&path, &data)
}

pub(super) fn write_wallpaper_cache(
    path: &Path,
    data: &serde_json::Map<String, serde_json::Value>,
) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let tmp = path.with_extension("json.tmp");
    let payload = serde_json::to_vec_pretty(data)
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
    fs::write(&tmp, payload)?;
    fs::rename(tmp, path)
}

pub fn list_wallpapers() -> Vec<PathBuf> {
    let home = crate::shared::paths::home_dir()
        .to_string_lossy()
        .into_owned();
    let cache_json = PathBuf::from(&home).join(".cache/wiredos/wallpapers.json");
    if let Ok(raw) = fs::read_to_string(cache_json)
        && let Ok(val) = serde_json::from_str::<serde_json::Value>(&raw)
        && let Some(path) = val.get("wallPath").and_then(|v| v.as_str())
    {
        let dir = expand_home(path, &home);
        if dir.is_dir() {
            return scan_wallpapers(&dir);
        }
    }
    wallpaper_search_dirs(&home)
        .into_iter()
        .find_map(|dir| {
            let paths = scan_wallpapers(&dir);
            (!paths.is_empty()).then_some(paths)
        })
        .unwrap_or_default()
}

pub fn wallpaper_target_for_mode(per_screen: bool, monitor: &str) -> (Option<&str>, bool) {
    if per_screen && !monitor.is_empty() {
        (Some(monitor), false)
    } else {
        (None, true)
    }
}

pub(super) fn wallpaper_search_dirs(home: &str) -> Vec<PathBuf> {
    vec![
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("resources/assets/wallpapers_example"),
        PathBuf::from(home).join("Pictures/Wallpapers"),
        PathBuf::from(home).join(".local/share/wiredos/wallpapers"),
    ]
}

pub(super) fn expand_home(path: &str, home: &str) -> PathBuf {
    if path == "~" {
        PathBuf::from(home)
    } else if let Some(rest) = path.strip_prefix("~/") {
        PathBuf::from(home).join(rest)
    } else {
        PathBuf::from(path)
    }
}

fn scan_wallpapers(root: &Path) -> Vec<PathBuf> {
    if !root.is_dir() {
        return Vec::new();
    }
    let mut pending = vec![root.to_path_buf()];
    let mut seen = HashSet::new();
    let mut files = Vec::new();
    while let Some(dir) = pending.pop() {
        let canonical = dir.canonicalize().unwrap_or_else(|_| dir.clone());
        if !seen.insert(canonical) {
            continue;
        }
        let Ok(entries) = fs::read_dir(dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path
                .file_name()
                .and_then(|s| s.to_str())
                .is_some_and(|n| n.starts_with('.'))
            {
                continue;
            }
            if path.is_dir() {
                pending.push(path);
            } else if path.is_file()
                && path
                    .extension()
                    .and_then(|s| s.to_str())
                    .is_some_and(|ext| {
                        matches!(
                            ext.to_ascii_lowercase().as_str(),
                            "jpg"
                                | "jpeg"
                                | "png"
                                | "webp"
                                | "tif"
                                | "tiff"
                                | "gif"
                                | "mp4"
                                | "webm"
                                | "mov"
                                | "avi"
                                | "mkv"
                        )
                    })
            {
                files.push(path);
            }
        }
    }
    files.sort();
    files
}

pub(super) fn is_video(path: &Path) -> bool {
    path.extension()
        .and_then(|s| s.to_str())
        .is_some_and(|ext| {
            matches!(
                ext.to_ascii_lowercase().as_str(),
                "mp4" | "webm" | "mov" | "avi" | "mkv"
            )
        })
}
