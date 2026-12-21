//! Unified configuration & defaults for WiredOS-Shell.

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct WiredConfig {
    pub bar: BarConfig,
    pub compositor: CompositorConfig,
    pub desktop: DesktopConfig,
    pub dock: DockConfig,
    pub general: GeneralConfig,
    pub lockscreen: LockscreenConfig,
    pub notch: NotchConfig,
    pub overview: OverviewConfig,
    pub performance: PerformanceConfig,
    pub prefix: PrefixConfig,
    pub system: SystemConfig,
    pub theme: ThemeConfig,
    pub weather: WeatherConfig,
    pub workspaces: WorkspacesConfig,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct BarConfig {
    pub position: String,
    pub height: i32,
    pub margin: i32,
    pub show_tray: bool,
    pub show_battery: bool,
}
impl Default for BarConfig {
    fn default() -> Self {
        Self {
            position: "top".into(),
            height: 34,
            margin: 6,
            show_tray: true,
            show_battery: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct CompositorConfig {
    pub animations: bool,
    pub active_border_color: Vec<String>,
    pub border_angle: i64,
    pub inactive_border_color: Vec<String>,
    pub inactive_border_angle: i64,
    pub border_size: i32,
    pub rounding: i32,
    pub sync_roundness: bool,
    pub sync_border_width: bool,
    pub sync_border_color: bool,
    pub sync_shadow_opacity: bool,
    pub sync_shadow_color: bool,
    pub gaps_in: i32,
    pub gaps_out: i32,
    pub active_opacity: f64,
    pub inactive_opacity: f64,
    pub shadow_enabled: bool,
    pub shadow_range: i32,
    pub shadow_render_power: i32,
    pub shadow_sharp: bool,
    pub shadow_ignore_window: bool,
    pub shadow_color: String,
    pub shadow_color_inactive: String,
    pub shadow_opacity: f64,
    pub shadow_offset: String,
    pub shadow_scale: f64,
    #[serde(alias = "blur")]
    pub blur_enabled: bool,
    pub blur_size: i32,
    pub blur_passes: i32,
    pub blur_ignore_opacity: bool,
    pub blur_explicit_ignore_alpha: bool,
    pub blur_ignore_alpha_value: f64,
    pub blur_new_optimizations: bool,
    pub blur_xray: bool,
    pub blur_noise: f64,
    pub blur_contrast: f64,
    pub blur_brightness: f64,
    pub blur_vibrancy: f64,
    pub blur_vibrancy_darkness: f64,
    pub blur_special: bool,
    pub blur_popups: bool,
    pub blur_popups_ignorealpha: f64,
    pub blur_input_methods: bool,
    pub blur_input_methods_ignorealpha: f64,
}
impl Default for CompositorConfig {
    fn default() -> Self {
        Self {
            animations: true,
            active_border_color: vec!["primary".into()],
            border_angle: 45,
            inactive_border_color: vec!["surface".into()],
            inactive_border_angle: 45,
            border_size: 2,
            rounding: 16,
            sync_roundness: true,
            sync_border_width: false,
            sync_border_color: false,
            sync_shadow_opacity: false,
            sync_shadow_color: false,
            gaps_in: 2,
            gaps_out: 4,
            active_opacity: 1.0,
            inactive_opacity: 1.0,
            shadow_enabled: true,
            shadow_range: 8,
            shadow_render_power: 3,
            shadow_sharp: false,
            shadow_ignore_window: true,
            shadow_color: "shadow".into(),
            shadow_color_inactive: "shadow".into(),
            shadow_opacity: 0.5,
            shadow_offset: "0 0".into(),
            shadow_scale: 1.0,
            blur_enabled: true,
            blur_size: 4,
            blur_passes: 2,
            blur_ignore_opacity: true,
            blur_explicit_ignore_alpha: false,
            blur_ignore_alpha_value: 0.2,
            blur_new_optimizations: true,
            blur_xray: false,
            blur_noise: 0.0,
            blur_contrast: 1.0,
            blur_brightness: 1.0,
            blur_vibrancy: 0.0,
            blur_vibrancy_darkness: 0.0,
            blur_special: true,
            blur_popups: false,
            blur_popups_ignorealpha: 0.2,
            blur_input_methods: false,
            blur_input_methods_ignorealpha: 0.2,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct DesktopConfig {
    pub enabled: bool,
    pub icon_size: i32,
    pub spacing_vertical: i32,
    pub text_color: String,
    pub blur_wallpaper_on_overview: bool,
    pub show_corners: bool,
    pub corner_radius: i32,
}
impl Default for DesktopConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            icon_size: 40,
            spacing_vertical: 16,
            text_color: "overBackground".into(),
            blur_wallpaper_on_overview: true,
            show_corners: true,
            corner_radius: 16,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DesktopSurfaceConfig {
    pub enabled: bool,
    pub icon_size: i32,
    pub spacing_vertical: i32,
    pub text_color: String,
    pub show_background: bool,
    pub bar_position: String,
}

impl Default for DesktopSurfaceConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            icon_size: 40,
            spacing_vertical: 16,
            text_color: "overBackground".into(),
            show_background: true,
            bar_position: "top".into(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct DockConfig {
    pub enabled: bool,
    pub icon_size: i32,
    pub auto_hide: bool,
}
impl Default for DockConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            icon_size: 32,
            auto_hide: true,
        }
    }
}

#[allow(unused_imports)]
pub use crate::shared::app_launch::TerminalConfig;

fn default_terminal_binary() -> String {
    "kitty".into()
}

fn default_terminal_command_template() -> String {
    "$TERMINAL -e $COMMAND".into()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct GeneralConfig {
    pub font_family: String,
    pub font_size: i32,
    pub dnd: bool,
    #[serde(default = "default_terminal_binary")]
    pub terminal: String,
    #[serde(default, rename = "terminalAdvanced", alias = "terminal_advanced")]
    pub terminal_advanced: bool,
    #[serde(
        default = "default_terminal_command_template",
        rename = "terminalCommand",
        alias = "terminal_command"
    )]
    pub terminal_command: String,
}
impl Default for GeneralConfig {
    fn default() -> Self {
        Self {
            font_family: "Inter".into(),
            font_size: 13,
            dnd: false,
            terminal: default_terminal_binary(),
            terminal_advanced: false,
            terminal_command: default_terminal_command_template(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct LockscreenConfig {
    pub show_avatar: bool,
    pub clock_24h: bool,
}
impl Default for LockscreenConfig {
    fn default() -> Self {
        Self {
            show_avatar: true,
            clock_24h: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct NotchConfig {
    pub width: i32,
    pub height: i32,
    pub show_media: bool,
}
impl Default for NotchConfig {
    fn default() -> Self {
        Self {
            width: 185,
            height: 28,
            show_media: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NotchSurfaceConfig {
    pub theme: String,
    pub position: String,
    pub hover_region_height: i32,
    pub closed_height: i32,
    pub expanded_height: i32,
    pub keep_hidden: bool,
    pub disable_hover_expansion: bool,
    pub open_on_hover: bool,
    pub roundness: i32,
    pub show_background: bool,
    pub blur_transition: bool,
    pub bar_position: String,
    pub bar_pinned_on_startup: bool,
    pub bar_available_on_fullscreen: bool,
    pub bar_frame_enabled: bool,
    pub bar_frame_thickness: i32,
}

impl Default for NotchSurfaceConfig {
    fn default() -> Self {
        Self {
            theme: "default".into(),
            position: "top".into(),
            hover_region_height: 8,
            closed_height: 44,
            expanded_height: 44,
            keep_hidden: false,
            disable_hover_expansion: true,
            open_on_hover: false,
            roundness: 16,
            show_background: true,
            blur_transition: true,
            bar_position: "top".into(),
            bar_pinned_on_startup: true,
            bar_available_on_fullscreen: false,
            bar_frame_enabled: false,
            bar_frame_thickness: 6,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct OverviewConfig {
    pub columns: i32,
    pub rows: i32,
}
impl Default for OverviewConfig {
    fn default() -> Self {
        Self {
            columns: 5,
            rows: 2,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct PerformanceConfig {
    pub game_mode: bool,
    pub poll_interval_ms: u64,
}
impl Default for PerformanceConfig {
    fn default() -> Self {
        Self {
            game_mode: false,
            poll_interval_ms: 2000,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct PrefixConfig {
    pub screenshot_dir: String,
    pub notes_dir: String,
}
impl Default for PrefixConfig {
    fn default() -> Self {
        let home = std::env::var("HOME").unwrap_or_else(|_| "/tmp".into());
        Self {
            screenshot_dir: format!("{}/Pictures/Screenshots", home),
            notes_dir: format!("{}/.local/share/wiredos/notes", home),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct PomodoroConfig {
    pub work_time: u32,
    pub rest_time: u32,
    pub auto_start: bool,
    pub sync_spotify: bool,
}

impl Default for PomodoroConfig {
    fn default() -> Self {
        Self {
            work_time: 1500,
            rest_time: 300,
            auto_start: false,
            sync_spotify: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct IdleGeneralConfig {
    pub lock_cmd: String,
    pub before_sleep_cmd: String,
    pub after_sleep_cmd: String,
}

impl Default for IdleGeneralConfig {
    fn default() -> Self {
        Self {
            lock_cmd: "wiredos lock".into(),
            before_sleep_cmd: "loginctl lock-session".into(),
            after_sleep_cmd: "wiredos screen on".into(),
        }
    }
}

impl IdleGeneralConfig {
    pub fn uses_internal_sleep_lock(&self) -> bool {
        let cmd = self.before_sleep_cmd.trim();
        cmd == "loginctl lock-session" || cmd == "loginctl lock-sessions" || cmd == "wiredos lock"
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct IdleListenerConfig {
    pub timeout: u64,
    #[serde(default)]
    pub on_timeout: Option<String>,
    #[serde(default)]
    pub on_resume: Option<String>,
}

impl Default for IdleListenerConfig {
    fn default() -> Self {
        Self {
            timeout: 60,
            on_timeout: None,
            on_resume: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct IdleConfig {
    pub general: IdleGeneralConfig,
    pub listeners: Vec<IdleListenerConfig>,
}

impl Default for IdleConfig {
    fn default() -> Self {
        Self {
            general: IdleGeneralConfig::default(),
            listeners: vec![
                IdleListenerConfig {
                    timeout: 150,
                    on_timeout: Some("wiredos brightness 10 -s".into()),
                    on_resume: Some("wiredos brightness -r".into()),
                },
                IdleListenerConfig {
                    timeout: 300,
                    on_timeout: Some("loginctl lock-session".into()),
                    on_resume: None,
                },
                IdleListenerConfig {
                    timeout: 330,
                    on_timeout: Some("wiredos screen off".into()),
                    on_resume: Some("wiredos screen on".into()),
                },
                IdleListenerConfig {
                    timeout: 1800,
                    on_timeout: Some("wiredos suspend".into()),
                    on_resume: None,
                },
            ],
        }
    }
}

fn default_true() -> bool {
    true
}

fn default_system_disks() -> Vec<String> {
    vec!["/".into()]
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct SystemConfig {
    pub power_profile: String,
    pub night_light_temp: i32,
    pub pomodoro: PomodoroConfig,
    pub idle: IdleConfig,
    #[serde(default = "default_system_disks")]
    pub disks: Vec<String>,
    #[serde(
        default = "default_true",
        rename = "updateServiceEnabled",
        alias = "update_service_enabled"
    )]
    pub update_service_enabled: bool,
}
impl Default for SystemConfig {
    fn default() -> Self {
        Self {
            power_profile: "balanced".into(),
            night_light_temp: 4500,
            pomodoro: PomodoroConfig::default(),
            idle: IdleConfig::default(),
            disks: default_system_disks(),
            update_service_enabled: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct ThemeConfig {
    pub dark_mode: bool,
    pub accent: String,
    pub preset: String,
    pub animation_duration_ms: u32,
    pub reduced_motion: bool,
}
impl Default for ThemeConfig {
    fn default() -> Self {
        Self {
            dark_mode: true,
            accent: "#cba6f7".into(),
            preset: "WiredOS Dark".into(),
            animation_duration_ms: 300,
            reduced_motion: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct WeatherConfig {
    pub enabled: bool,
    pub location: String,
    pub unit: String,
}
impl Default for WeatherConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            location: String::new(),
            unit: "C".into(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct LainPanelConfig {
    pub enabled: bool,
    pub position: String,
    pub width: i32,
    pub margin: i32,
    pub opacity: f64,
    pub show_clock: bool,
    pub show_status: bool,
}

impl Default for LainPanelConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            position: "bottom-right".to_owned(),
            width: 340,
            margin: 28,
            opacity: 0.92,
            show_clock: true,
            show_status: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct BarWorkspacesConfig {
    pub shown: i32,
    pub show_app_icons: bool,
    pub always_show_numbers: bool,
    pub show_numbers: bool,
    pub dynamic: bool,
}

impl Default for BarWorkspacesConfig {
    fn default() -> Self {
        Self {
            shown: 10,
            show_app_icons: true,
            always_show_numbers: false,
            show_numbers: false,
            dynamic: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct WorkspacesConfig {
    pub count: i32,
    pub per_monitor: i32,
}
impl Default for WorkspacesConfig {
    fn default() -> Self {
        Self {
            count: 10,
            per_monitor: 10,
        }
    }
}

/// Shared cache of parsed JSON config files, keyed by path and invalidated by
/// mtime. Hot paths (e.g. the 80 ms frame-sync pump) read config on every tick;
/// re-reading + re-parsing the same unchanged file each time is pure waste
/// (theme.json alone is ~10 KB). A `stat()` is orders of magnitude cheaper than
/// a parse, so a cache hit costs almost nothing. Poison-safe: a poisoned lock
/// simply skips the cache and re-reads.
fn config_json_cache() -> &'static std::sync::Mutex<
    std::collections::HashMap<PathBuf, (std::time::SystemTime, serde_json::Value)>,
> {
    static CACHE: std::sync::OnceLock<
        std::sync::Mutex<
            std::collections::HashMap<PathBuf, (std::time::SystemTime, serde_json::Value)>,
        >,
    > = std::sync::OnceLock::new();
    CACHE.get_or_init(Default::default)
}

/// Read + parse a JSON file, caching the result by path and invalidating it when
/// the file mtime changes. Returns `None` on any I/O/parse error (same contract
/// as the previous uncached readers).
fn read_json_cached(path: &std::path::Path) -> Option<serde_json::Value> {
    let mtime = std::fs::metadata(path).ok()?.modified().ok()?;
    if let Ok(cache) = config_json_cache().lock()
        && let Some((cached_mtime, value)) = cache.get(path)
        && *cached_mtime == mtime
    {
        return Some(value.clone());
    }
    let raw = std::fs::read_to_string(path).ok()?;
    let value = serde_json::from_str::<serde_json::Value>(&raw).ok()?;
    // Only cache when the file did not change mid-read, so we never pin a stale
    // value under a fresh mtime.
    if std::fs::metadata(path).and_then(|m| m.modified()).ok() == Some(mtime)
        && let Ok(mut cache) = config_json_cache().lock()
    {
        cache.insert(path.to_path_buf(), (mtime, value.clone()));
    }
    Some(value)
}

impl WiredConfig {
    pub fn qml_theme_path() -> PathBuf {
        let base = std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".config")))
            .unwrap_or_else(|| PathBuf::from("/tmp"));
        base.join("wiredos/config/theme.json")
    }

    /// Valor completo de `theme.json` (cacheado por mtime). `None` si el
    /// fichero no existe o no parsea.
    pub fn qml_theme_root() -> Option<serde_json::Value> {
        read_json_cached(&Self::qml_theme_path())
    }

    pub fn qml_theme_value(key: &str) -> Option<serde_json::Value> {
        Self::qml_theme_root().and_then(|value| value.get(key).cloned())
    }

    pub fn qml_theme_bool(key: &str, default: bool) -> bool {
        Self::qml_theme_value(key)
            .and_then(|value| value.as_bool())
            .unwrap_or(default)
    }

    pub fn qml_theme_integer(key: &str, default: i32) -> i32 {
        Self::qml_theme_value(key)
            .and_then(|value| value.as_i64())
            .map(|value| value.clamp(0, 1000) as i32)
            .unwrap_or(default)
    }

    pub fn qml_theme_string(key: &str, default: &str) -> String {
        Self::qml_theme_value(key)
            .and_then(|value| value.as_str().map(str::to_owned))
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| default.to_owned())
    }

    /// Read a property from a domain file such as `config/bar.json`.
    pub fn qml_module_value(module: &str, key: &str) -> Option<serde_json::Value> {
        if !matches!(
            module,
            "bar"
                | "brightness"
                | "dock"
                | "notch"
                | "lockscreen"
                | "general"
                | "desktop"
                | "compositor"
                | "overview"
                | "theme"
                | "system"
                | "weather"
                | "workspaces"
                | "performance"
        ) {
            return None;
        }
        let theme_path = Self::qml_theme_path();
        let base = theme_path.parent()?;
        read_json_cached(&base.join(format!("{module}.json")))
            .and_then(|value| value.get(key).cloned())
    }

    pub fn qml_module_string(module: &str, key: &str, default: &str) -> String {
        Self::qml_module_value(module, key)
            .and_then(|value| value.as_str().map(str::to_owned))
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| default.to_owned())
    }

    pub fn qml_module_bool(module: &str, key: &str, default: bool) -> bool {
        Self::qml_module_value(module, key)
            .and_then(|value| value.as_bool())
            .unwrap_or(default)
    }

    pub fn qml_module_integer(module: &str, key: &str, default: i32) -> i32 {
        Self::qml_module_value(module, key)
            .and_then(|value| value.as_i64())
            .map(|value| value.clamp(0, 1000) as i32)
            .unwrap_or(default)
    }

    pub fn qml_module_string_list(module: &str, key: &str, default: &[&str]) -> Vec<String> {
        match Self::qml_module_value(module, key) {
            Some(serde_json::Value::Array(items)) => items
                .into_iter()
                .filter_map(|v| v.as_str().map(str::to_owned))
                .collect(),
            _ => default.iter().map(|s| (*s).to_owned()).collect(),
        }
    }

    pub fn update_service_enabled() -> bool {
        Self::qml_module_bool("system", "updateServiceEnabled", true)
    }

    pub fn notch_mpris_per_monitor() -> bool {
        Self::qml_module_bool("notch", "mprisPerMonitor", false)
    }

    pub fn system_disks() -> Vec<String> {
        Self::qml_module_string_list("system", "disks", &["/"])
    }

    pub fn qml_config_dir() -> Option<PathBuf> {
        Self::qml_theme_path()
            .parent()
            .map(std::path::Path::to_path_buf)
    }

    /// `$XDG_DATA_HOME/wiredos` or `$HOME/.local/share/wiredos`. NOTE: this
    /// is the DATA dir, deliberately separate from `qml_config_dir()` —
    /// pinned apps must NOT live in `config/wiredos/config/`.
    pub fn qml_data_dir() -> Option<PathBuf> {
        let base = std::env::var_os("XDG_DATA_HOME")
            .map(PathBuf::from)
            .or_else(|| {
                std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".local/share"))
            })?;
        Some(base.join("wiredos"))
    }

    pub fn read_qml_module_object_at(
        base: &std::path::Path,
        module: &str,
    ) -> serde_json::Map<String, serde_json::Value> {
        let path = base.join(format!("{module}.json"));
        std::fs::read_to_string(&path)
            .ok()
            .and_then(|raw| {
                serde_json::from_str::<serde_json::Map<String, serde_json::Value>>(&raw).ok()
            })
            .unwrap_or_default()
    }

    pub fn write_qml_module_object_at(
        base: &std::path::Path,
        module: &str,
        data: &serde_json::Map<String, serde_json::Value>,
    ) -> std::io::Result<()> {
        std::fs::create_dir_all(base)?;
        let path = base.join(format!("{module}.json"));
        let bytes = serde_json::to_vec_pretty(data)
            .map_err(|error| std::io::Error::new(std::io::ErrorKind::InvalidData, error))?;
        let temporary = path.with_extension("json.tmp");
        std::fs::write(&temporary, bytes)?;
        std::fs::rename(temporary, path)
    }

    pub fn set_qml_module_value(
        module: &str,
        key: &str,
        value: serde_json::Value,
    ) -> std::io::Result<()> {
        if !matches!(
            module,
            "bar"
                | "brightness"
                | "dock"
                | "notch"
                | "lockscreen"
                | "general"
                | "desktop"
                | "compositor"
                | "overview"
                | "theme"
                | "system"
                | "weather"
                | "workspaces"
        ) {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "unknown configuration module",
            ));
        }
        let base = Self::qml_config_dir().ok_or_else(|| {
            std::io::Error::new(std::io::ErrorKind::InvalidInput, "invalid config path")
        })?;
        let mut data = Self::read_qml_module_object_at(&base, module);
        data.insert(key.to_owned(), value);
        Self::write_qml_module_object_at(&base, module, &data)
    }

    pub fn pinned_apps_file_exists() -> bool {
        // config dir.
        Self::qml_data_dir().is_some_and(|dir| dir.join("pinnedapps.json").is_file())
    }

    pub fn load_pinned_apps_ids() -> Vec<String> {
        // list<string>; missing file/keys yield the empty default.
        let Some(dir) = Self::qml_data_dir() else {
            return Vec::new();
        };
        Self::read_qml_module_object_at(&dir, "pinnedapps")
            .get("apps")
            .and_then(|v| v.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|v| v.as_str().map(str::to_owned))
                    .collect()
            })
            .unwrap_or_default()
    }

    pub fn save_pinned_apps_ids(apps: &[String]) -> std::io::Result<()> {
        // `pinnedAppsLoader.writeAdapter()` writes `{"apps": [...]}` to the
        // data dir (atomic tmp+rename via `write_qml_module_object_at`).
        let dir = Self::qml_data_dir().ok_or_else(|| {
            std::io::Error::new(std::io::ErrorKind::InvalidInput, "invalid data path")
        })?;
        let mut data = serde_json::Map::new();
        data.insert("apps".to_owned(), serde_json::json!(apps));
        Self::write_qml_module_object_at(&dir, "pinnedapps", &data)
    }

    pub fn is_app_pinned(pinned: &[String], app_id: &str) -> bool {
        let needle = app_id.to_lowercase();
        !needle.is_empty() && pinned.iter().any(|id| id.to_lowercase() == needle)
    }

    pub fn toggle_pinned_app_id(pinned: &[String], app_id: &str) -> Vec<String> {
        let trimmed = app_id.trim();
        if trimmed.is_empty() {
            return pinned.to_vec();
        }
        if Self::is_app_pinned(pinned, trimmed) {
            let needle = trimmed.to_lowercase();
            pinned
                .iter()
                .filter(|id| id.to_lowercase() != needle)
                .cloned()
                .collect()
        } else {
            let mut next = pinned.to_vec();
            next.push(trimmed.to_owned());
            next
        }
    }

    pub fn set_qml_theme_value(key: &str, value: serde_json::Value) -> std::io::Result<()> {
        let path = Self::qml_theme_path();
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let mut theme: serde_json::Map<String, serde_json::Value> = std::fs::read_to_string(&path)
            .ok()
            .and_then(|raw| serde_json::from_str(&raw).ok())
            .unwrap_or_default();
        theme.insert(key.to_string(), value);
        let payload = serde_json::to_vec_pretty(&theme)
            .map_err(|error| std::io::Error::new(std::io::ErrorKind::InvalidData, error))?;
        let temporary = path.with_extension("json.tmp");
        std::fs::write(&temporary, payload)?;
        std::fs::rename(temporary, path)
    }

    pub fn load_bar_workspaces() -> BarWorkspacesConfig {
        let mut cfg = BarWorkspacesConfig::default();
        if let Some(shown) = Self::qml_module_value("workspaces", "shown").and_then(|v| v.as_i64())
        {
            cfg.shown = shown.clamp(1, 30) as i32;
        }
        cfg.show_app_icons =
            Self::qml_module_bool("workspaces", "showAppIcons", cfg.show_app_icons);
        cfg.always_show_numbers =
            Self::qml_module_bool("workspaces", "alwaysShowNumbers", cfg.always_show_numbers);
        cfg.show_numbers = Self::qml_module_bool("workspaces", "showNumbers", cfg.show_numbers);
        cfg.dynamic = Self::qml_module_bool("workspaces", "dynamic", cfg.dynamic);
        cfg
    }

    pub fn load_pomodoro() -> PomodoroConfig {
        Self::qml_module_value("system", "pomodoro")
            .and_then(|v| serde_json::from_value(v).ok())
            .unwrap_or_default()
    }

    pub fn load_idle_config() -> IdleConfig {
        Self::qml_module_value("system", "idle")
            .and_then(|v| serde_json::from_value(v).ok())
            .unwrap_or_default()
    }

    pub fn save_pomodoro(pomodoro: &PomodoroConfig) -> std::io::Result<()> {
        let value = serde_json::to_value(pomodoro)
            .map_err(|error| std::io::Error::new(std::io::ErrorKind::InvalidData, error))?;
        Self::set_qml_module_value("system", "pomodoro", value)
    }

    pub fn load_lain_panel() -> LainPanelConfig {
        Self::qml_theme_value("lainPanel")
            .and_then(|v| serde_json::from_value::<LainPanelConfig>(v).ok())
            .unwrap_or_default()
    }

    pub fn qml_show_background() -> bool {
        let sr_bar = Self::qml_theme_value("srBarBg");
        let fallback = Self::qml_theme_bool("showBackground", true);
        Self::show_background_from_bar_value(sr_bar.as_ref(), fallback)
    }

    pub fn show_background_from_bar_value(
        sr_bar_bg: Option<&serde_json::Value>,
        fallback: bool,
    ) -> bool {
        if let Some(op) =
            sr_bar_bg.and_then(|v| v.get("opacity").and_then(serde_json::Value::as_f64))
        {
            return op > 0.0;
        }
        fallback
    }

    pub fn load_desktop_surface_config() -> DesktopSurfaceConfig {
        let bar_pos_raw = Self::qml_module_string("bar", "position", "top");
        let bar_position = if matches!(bar_pos_raw.as_str(), "top" | "bottom" | "left" | "right") {
            bar_pos_raw
        } else {
            "top".to_owned()
        };
        DesktopSurfaceConfig {
            enabled: Self::qml_module_bool("desktop", "enabled", false),
            icon_size: Self::qml_module_integer("desktop", "iconSize", 40).clamp(16, 128),
            spacing_vertical: Self::qml_module_integer("desktop", "spacingVertical", 16)
                .clamp(0, 64),
            text_color: Self::qml_module_string("desktop", "textColor", "overBackground"),
            show_background: Self::qml_show_background(),
            bar_position,
        }
    }

    pub fn load_notch_surface_config() -> NotchSurfaceConfig {
        let show_bg = Self::qml_show_background();
        let fallback_h = if show_bg { 44 } else { 40 };
        let theme_raw = Self::qml_module_string("notch", "theme", "default");
        let theme = if theme_raw == "island" {
            "island".to_owned()
        } else {
            "default".to_owned()
        };
        let pos_raw = Self::qml_module_string("notch", "position", "top");
        let position = if pos_raw == "bottom" {
            "bottom".to_owned()
        } else {
            "top".to_owned()
        };
        let closed_height = Self::qml_module_value("notch", "closedHeight")
            .and_then(|v| v.as_i64())
            .map(|v| v.clamp(20, 200) as i32)
            .unwrap_or(fallback_h);
        let expanded_height = Self::qml_module_value("notch", "expandedHeight")
            .and_then(|v| v.as_i64())
            .map(|v| v.clamp(20, 200) as i32)
            .unwrap_or(fallback_h);
        let blur_transition = Self::qml_module_value("performance", "blurTransition")
            .and_then(|v| v.as_bool())
            .unwrap_or(true);
        let bar_pos_raw = Self::qml_module_string("bar", "position", "top");
        let bar_position = if matches!(bar_pos_raw.as_str(), "top" | "bottom" | "left" | "right") {
            bar_pos_raw
        } else {
            "top".to_owned()
        };
        NotchSurfaceConfig {
            theme,
            position,
            hover_region_height: Self::qml_module_integer("notch", "hoverRegionHeight", 8)
                .clamp(0, 64),
            closed_height,
            expanded_height,
            keep_hidden: Self::qml_module_bool("notch", "keepHidden", false),
            disable_hover_expansion: Self::qml_module_bool("notch", "disableHoverExpansion", true),
            open_on_hover: Self::qml_module_bool("notch", "openOnHover", false),
            roundness: Self::qml_theme_integer("roundness", 16),
            show_background: show_bg,
            blur_transition,
            bar_position,
            bar_pinned_on_startup: Self::qml_module_bool("bar", "pinnedOnStartup", true),
            bar_available_on_fullscreen: Self::qml_module_bool(
                "bar",
                "availableOnFullscreen",
                false,
            ),
            bar_frame_enabled: Self::qml_module_bool("bar", "frameEnabled", false),
            bar_frame_thickness: Self::qml_module_integer("bar", "frameThickness", 6).clamp(0, 40),
        }
    }

    #[cfg_attr(not(test), allow(dead_code))]
    pub fn validate(&mut self) {
        self.bar.height = self.bar.height.clamp(24, 64);
        self.compositor.rounding = self.compositor.rounding.clamp(0, 32);
        self.desktop.corner_radius = self.desktop.corner_radius.clamp(0, 32);
        self.dock.icon_size = self.dock.icon_size.clamp(16, 64);
        self.workspaces.count = self.workspaces.count.clamp(1, 20);
        self.performance.poll_interval_ms = self.performance.poll_interval_ms.clamp(250, 30000);
    }
}

#[cfg(test)]
#[path = "../../test/config/tests.rs"]
mod tests;
