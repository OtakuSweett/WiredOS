//! Aplicación de wallpapers: Matugen nativo, presets de color, modo
//! light/dark y comando IPC `apply_wallpaper_command`.

use super::config::{
    expand_home, is_video, resolve_wallpaper_path, set_wallpaper_cache_value, wallpaper_cache_path,
    wallpaper_cache_string, wallpaper_search_dirs, write_wallpaper_cache,
};
use super::runtime::set_runtime_tint_override;
use super::*;

#[derive(Debug, Clone, Deserialize, Default, PartialEq, Eq)]
#[serde(default)]
pub struct WallpaperCommandPayload {
    pub path: String,
    pub scheme: Option<String>,
    pub oled: Option<bool>,
    pub tint: Option<bool>,
    pub monitor: Option<String>,
}

pub fn set_wallpaper(path: &Path, monitor: Option<&str>, sync_all: bool) -> std::io::Result<()> {
    if !path.is_file() {
        return Err(std::io::Error::new(
            std::io::ErrorKind::NotFound,
            "wallpaper file not found",
        ));
    }
    let cache_path = wallpaper_cache_path();
    if let Some(parent) = cache_path.parent() {
        fs::create_dir_all(parent)?;
    }
    let mut data: serde_json::Map<String, serde_json::Value> = fs::read_to_string(&cache_path)
        .ok()
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default();
    if sync_all {
        data.insert(
            "currentWall".into(),
            serde_json::Value::String(path.to_string_lossy().into_owned()),
        );
        data.insert("perScreenWallpapers".into(), serde_json::json!({}));
    } else if let Some(name) = monitor {
        let mut per_screen = data
            .get("perScreenWallpapers")
            .and_then(|v| v.as_object())
            .cloned()
            .unwrap_or_default();
        per_screen.insert(
            name.to_string(),
            serde_json::Value::String(path.to_string_lossy().into_owned()),
        );
        data.insert(
            "perScreenWallpapers".into(),
            serde_json::Value::Object(per_screen),
        );
    } else {
        data.insert(
            "currentWall".into(),
            serde_json::Value::String(path.to_string_lossy().into_owned()),
        );
    }
    write_wallpaper_cache(&cache_path, &data)?;
    if !is_video(path) {
        run_matugen(path, &data);
    }
    Ok(())
}

pub fn set_matugen_scheme(scheme: &str) -> std::io::Result<()> {
    const SCHEMES: &[&str] = &[
        "scheme-content",
        "scheme-expressive",
        "scheme-fidelity",
        "scheme-fruit-salad",
        "scheme-monochrome",
        "scheme-neutral",
        "scheme-rainbow",
        "scheme-tonal-spot",
    ];
    if !SCHEMES.contains(&scheme) {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "unknown Matugen scheme",
        ));
    }
    let path = wallpaper_cache_path();
    let mut data: serde_json::Map<String, serde_json::Value> = fs::read_to_string(&path)
        .ok()
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default();
    data.insert(
        "matugenScheme".into(),
        serde_json::Value::String(scheme.to_owned()),
    );
    // color preset (the preset-change handler re-runs Matugen otherwise, so
    // the net effect is scheme written + preset cleared + Matugen re-run).
    if !wallpaper_cache_string("activeColorPreset").is_empty() {
        data.insert(
            "activeColorPreset".into(),
            serde_json::Value::String(String::new()),
        );
    }
    write_wallpaper_cache(&path, &data)?;
    if let Some(wallpaper) = resolve_wallpaper_path() {
        run_matugen(&wallpaper, &data);
    }
    Ok(())
}

/// (`~/.config/wiredos/colors`).
//
// The functions below form the SchemeSelector color-preset backend (parity
// `setColorPreset`/`runMatugenForCurrentWallpaper`). The consuming UI module
// (`src/surfaces/scheme_selector.rs`) is still pending, so the entry points
// are intentionally unreferenced until it lands.
fn color_presets_user_dir() -> PathBuf {
    let home = crate::shared::paths::home_dir()
        .to_string_lossy()
        .into_owned();
    PathBuf::from(home).join(".config/wiredos/colors")
}

/// resolved with the same precedence as `PresetService::new` (runtime shell
/// root → manifest → installed prefix).
fn color_presets_official_dir() -> PathBuf {
    let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("resources/assets/colors");
    if let Some(root) = std::env::var_os("WIREDOS_SHELL") {
        let candidate = PathBuf::from(root).join("assets/colors");
        if candidate.is_dir() {
            return candidate;
        }
    }
    if manifest.is_dir() {
        return manifest;
    }
    let installed = PathBuf::from("/usr/share/wiredos/resources/assets/colors");
    if installed.is_dir() {
        return installed;
    }
    manifest
}

/// -mindepth 1 -maxdepth 1 -type d`, deduplicated + sorted names. Kernel-first
/// directory scan (no `find` subprocess).
pub fn scan_color_presets() -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    for dir in [color_presets_official_dir(), color_presets_user_dir()] {
        let Ok(entries) = fs::read_dir(dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_dir() {
                continue;
            }
            let Some(name) = path.file_name().and_then(|f| f.to_str()) else {
                continue;
            };
            if !names.iter().any(|existing| existing.as_str() == name) {
                names.push(name.to_owned());
            }
        }
    }
    names.sort();
    names
}

/// `light.json`/`dark.json` (official first, then user) to
/// `bash -c cp`).
pub fn apply_color_preset(name: &str) -> std::io::Result<()> {
    if name.is_empty() {
        return Ok(());
    }
    let mode = if crate::shell::config::WiredConfig::qml_theme_bool("lightMode", false) {
        "light.json"
    } else {
        "dark.json"
    };
    let official = color_presets_official_dir().join(name).join(mode);
    let user = color_presets_user_dir().join(name).join(mode);
    let source = if official.is_file() { official } else { user };
    if !source.is_file() {
        return Err(std::io::Error::new(
            std::io::ErrorKind::NotFound,
            "color preset palette missing",
        ));
    }
    let dest = crate::shared::paths::home_dir().join(".cache/wiredos/colors.json");
    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::copy(source, dest)?;
    Ok(())
}

/// (101-107): persist `activeColorPreset`; a non-empty name applies the
/// preset, an empty one re-runs Matugen for the current wallpaper.
pub fn set_active_color_preset(name: &str) -> std::io::Result<()> {
    set_wallpaper_cache_value(
        "activeColorPreset",
        serde_json::Value::String(name.to_owned()),
    )?;
    if name.is_empty() {
        rerun_matugen_for_current_wallpaper();
    } else {
        apply_color_preset(name)?;
    }
    Ok(())
}

/// color preset is active; otherwise regenerates the palette for the current
/// wallpaper.
pub fn rerun_matugen_for_current_wallpaper() {
    if !wallpaper_cache_string("activeColorPreset").is_empty() {
        return;
    }
    let Some(wallpaper) = resolve_wallpaper_path() else {
        return;
    };
    let data: serde_json::Map<String, serde_json::Value> =
        fs::read_to_string(wallpaper_cache_path())
            .ok()
            .and_then(|raw| serde_json::from_str(&raw).ok())
            .unwrap_or_default();
    run_matugen(&wallpaper, &data);
}

/// flag and re-run Matugen (the preset palette depends on light/dark mode).
pub fn set_light_mode(light: bool) -> std::io::Result<()> {
    crate::shell::config::WiredConfig::set_qml_theme_value(
        "lightMode",
        serde_json::Value::Bool(light),
    )?;
    rerun_matugen_for_current_wallpaper();
    Ok(())
}

fn run_matugen(path: &Path, data: &serde_json::Map<String, serde_json::Value>) {
    let scheme = data
        .get("matugenScheme")
        .and_then(|v| v.as_str())
        .unwrap_or("scheme-tonal-spot")
        .to_owned();
    let light_mode = crate::shell::config::WiredConfig::qml_theme_bool("lightMode", false);
    let wall_path = path.to_path_buf();
    let cache_path = crate::shared::paths::home_dir().join(".cache/wiredos/colors.json");
    std::thread::spawn(move || {
        if let Err(error) = crate::theme::theme_gen::generate_colors_to_cache(
            &wall_path,
            &scheme,
            light_mode,
            &cache_path,
        ) {
            eprintln!("[WiredOS] native palette generation failed: {error}");
            return;
        }
        let _ = crate::shell::ipc_server::send_ipc_command("reload");
    });
}

pub fn focused_monitor_name() -> Option<String> {
    if let Some(hypr) = crate::shared::hypr_ipc::HyprIpc::new() {
        return hypr.focused_monitor().ok()?.and_then(|monitor| {
            monitor
                .get("name")
                .and_then(serde_json::Value::as_str)
                .map(str::to_owned)
        });
    }
    if let Some(niri) = crate::shared::niri_ipc::NiriIpc::new() {
        let raw_o = niri.outputs();
        let raw_w = niri.workspaces();
        return crate::shared::niri_ipc::NiriIpc::normalize_outputs(&raw_o, &raw_w)
            .into_iter()
            .find(|m| {
                m.get("focused")
                    .and_then(serde_json::Value::as_bool)
                    .unwrap_or(false)
            })
            .and_then(|m| {
                m.get("name")
                    .and_then(serde_json::Value::as_str)
                    .map(str::to_owned)
            });
    }
    let sway = crate::shared::sway_ipc::SwayIpc::new()?;
    let raw_o = sway.outputs();
    let raw_w = sway.workspaces();
    crate::shared::sway_ipc::SwayIpc::normalize_outputs(&raw_o, &raw_w)
        .into_iter()
        .find(|m| {
            m.get("focused")
                .and_then(serde_json::Value::as_bool)
                .unwrap_or(false)
        })
        .and_then(|m| {
            m.get("name")
                .and_then(serde_json::Value::as_str)
                .map(str::to_owned)
        })
}

pub fn import_external_wallpaper(src: &Path, target_dir: &Path, stamp_ms: u128) -> PathBuf {
    let target_str = target_dir.to_string_lossy();
    let trimmed_target = target_str.trim_end_matches('/');
    if trimmed_target.is_empty() {
        return src.to_path_buf();
    }
    let src_str = src.to_string_lossy();
    if src_str == trimmed_target || src_str.starts_with(&format!("{trimmed_target}/")) {
        return src.to_path_buf();
    }
    let base = src
        .file_name()
        .and_then(|n| n.to_str())
        .filter(|n| !n.is_empty())
        .unwrap_or("wallpaper");
    let safe: String = base
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-') {
                c
            } else {
                '_'
            }
        })
        .collect();
    let clean_target = Path::new(trimmed_target);
    let dst = clean_target.join(format!("cli_{stamp_ms}_{safe}"));
    if fs::create_dir_all(clean_target).is_ok() && fs::copy(src, &dst).is_ok() {
        return dst;
    }
    src.to_path_buf()
}

pub fn collect_all_screen_names(
    connected_screens: &[String],
    per_screen_keys: impl IntoIterator<Item = String>,
) -> Vec<String> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for name in connected_screens
        .iter()
        .map(String::as_str)
        .chain(std::iter::empty())
    {
        if !name.is_empty() && seen.insert(name.to_owned()) {
            out.push(name.to_owned());
        }
    }
    for name in per_screen_keys {
        if !name.is_empty() && seen.insert(name.clone()) {
            out.push(name);
        }
    }
    out
}

pub fn configured_wallpaper_dir() -> Option<PathBuf> {
    let home = crate::shared::paths::home_dir()
        .to_string_lossy()
        .into_owned();
    let cache_json = wallpaper_cache_path();
    if let Ok(raw) = fs::read_to_string(&cache_json)
        && let Ok(val) = serde_json::from_str::<serde_json::Value>(&raw)
        && let Some(path) = val.get("wallPath").and_then(|v| v.as_str())
    {
        let dir = expand_home(path, &home);
        if !dir.as_os_str().is_empty() {
            return Some(dir);
        }
    }
    wallpaper_search_dirs(&home)
        .into_iter()
        .find(|d| d.is_dir())
}

pub fn apply_wallpaper_command(
    payload: &WallpaperCommandPayload,
    connected_screens: &[String],
) -> std::io::Result<PathBuf> {
    if payload.path.trim().is_empty() {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "WallpaperCommandService: missing path",
        ));
    }
    if let Some(scheme) = payload.scheme.as_deref().filter(|s| !s.is_empty()) {
        let _ = set_matugen_scheme(scheme);
    }
    if payload.oled.is_some() {
        crate::theme::set_runtime_oled_override(payload.oled);
    }
    if payload.tint.is_some() {
        set_runtime_tint_override(payload.tint);
        // persisting it here also lets `main.rs` decide at startup whether
        // GL-env sanitization may run (glvnd caches its EGL vendor list at
        // load time, so an empty vendor var poisons the whole process).
        let _ = set_wallpaper_cache_value(
            "tintEnabled",
            serde_json::Value::Bool(payload.tint.unwrap_or(false)),
        );
    }

    let now_ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis());
    let src_path = Path::new(payload.path.trim());
    let resolved = configured_wallpaper_dir().map_or_else(
        || src_path.to_path_buf(),
        |dir| import_external_wallpaper(src_path, &dir, now_ms),
    );

    let monitor = payload.monitor.as_deref().map_or("", str::trim);
    if monitor.is_empty() {
        apply_wallpaper_to_all_screens_at(
            &wallpaper_cache_path(),
            &resolved,
            connected_screens,
            true,
        )?;
    } else {
        set_wallpaper(&resolved, Some(monitor), false)?;
    }
    Ok(resolved)
}

pub(super) fn apply_wallpaper_to_all_screens_at(
    cache_path: &Path,
    path: &Path,
    connected_screens: &[String],
    trigger_matugen: bool,
) -> std::io::Result<()> {
    if !path.is_file() {
        return Err(std::io::Error::new(
            std::io::ErrorKind::NotFound,
            "wallpaper file not found",
        ));
    }
    let mut data: serde_json::Map<String, serde_json::Value> = fs::read_to_string(cache_path)
        .ok()
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default();
    let per_screen_keys: Vec<String> = data
        .get("perScreenWallpapers")
        .and_then(|v| v.as_object())
        .map(|obj| obj.keys().cloned().collect())
        .unwrap_or_default();
    let screens = collect_all_screen_names(connected_screens, per_screen_keys);
    let wall_str = path.to_string_lossy().into_owned();
    data.insert(
        "currentWall".into(),
        serde_json::Value::String(wall_str.clone()),
    );
    if !screens.is_empty() {
        let mut per_screen = data
            .get("perScreenWallpapers")
            .and_then(|v| v.as_object())
            .cloned()
            .unwrap_or_default();
        for screen in screens {
            per_screen.insert(screen, serde_json::Value::String(wall_str.clone()));
        }
        data.insert(
            "perScreenWallpapers".into(),
            serde_json::Value::Object(per_screen),
        );
    }
    write_wallpaper_cache(cache_path, &data)?;
    if trigger_matugen && !is_video(path) {
        run_matugen(path, &data);
    }
    Ok(())
}
