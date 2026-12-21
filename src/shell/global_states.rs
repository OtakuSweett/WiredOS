//! Global cross-monitor state, layout switching, native avatar chooser, and transactional
use crate::shared::hypr_ipc::HyprIpc;
use crate::shell::config::WiredConfig;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::{Rc, Weak};

pub const FALLBACK_LAYOUTS: &[&str] = &["dwindle", "master", "scrolling", "monocle"];
pub const NIRI_LAYOUTS: &[&str] = &["scrolling"];

pub const SIMPLE_THEME_PROPS: &[&str] = &[
    "roundness",
    "oledMode",
    "lightMode",
    "font",
    "fontSize",
    "monoFont",
    "monoFontSize",
    "tintIcons",
    "enableCorners",
    "animDuration",
    "shadowOpacity",
    "shadowColor",
    "shadowXOffset",
    "shadowYOffset",
    "shadowBlur",
];

pub const SR_VARIANT_SCALAR_PROPS: &[&str] = &[
    "gradientType",
    "gradientAngle",
    "gradientCenterX",
    "gradientCenterY",
    "halftoneDotMin",
    "halftoneDotMax",
    "halftoneStart",
    "halftoneEnd",
    "halftoneDotColor",
    "halftoneBackgroundColor",
    "itemColor",
    "opacity",
];

pub const SHELL_SECTIONS: &[(&str, &[&str])] = &[
    (
        "bar",
        &[
            "position",
            "launcherIcon",
            "launcherIconTint",
            "launcherIconFullTint",
            "launcherIconSize",
            "enableFirefoxPlayer",
            "screenList",
            "frameEnabled",
            "frameThickness",
            "pinnedOnStartup",
            "hoverToReveal",
            "hoverRegionHeight",
            "showPinButton",
            "availableOnFullscreen",
            "coverOnFullscreen",
            "pillStyle",
            "use12hFormat",
            "containBar",
            "keepBarShadow",
            "keepBarBorder",
        ],
    ),
    (
        "notch",
        &["theme", "position", "hoverRegionHeight", "keepHidden"],
    ),
    (
        "workspaces",
        &[
            "shown",
            "showAppIcons",
            "alwaysShowNumbers",
            "showNumbers",
            "dynamic",
        ],
    ),
    (
        "overview",
        &["rows", "columns", "scale", "workspaceSpacing"],
    ),
    (
        "dock",
        &[
            "enabled",
            "theme",
            "position",
            "height",
            "iconSize",
            "spacing",
            "margin",
            "hoverRegionHeight",
            "pinnedOnStartup",
            "hoverToReveal",
            "availableOnFullscreen",
            "showRunningIndicators",
            "showPinButton",
            "showOverviewButton",
            "screenList",
            "keepHidden",
        ],
    ),
    ("lockscreen", &["position"]),
    (
        "desktop",
        &["enabled", "iconSize", "spacingVertical", "textColor"],
    ),
    ("system", &["idle", "ocr"]),
];

pub const SYSTEM_IDLE_GENERAL_PROPS: &[&str] = &["lock_cmd", "before_sleep_cmd", "after_sleep_cmd"];

pub const COMPOSITOR_PROPS: &[&str] = &[
    "syncBorderWidth",
    "borderSize",
    "syncRoundness",
    "rounding",
    "gapsIn",
    "gapsOut",
    "borderAngle",
    "inactiveBorderAngle",
    "syncBorderColor",
    "activeBorderColor",
    "inactiveBorderColor",
    "shadowEnabled",
    "syncShadowColor",
    "syncShadowOpacity",
    "shadowRange",
    "shadowRenderPower",
    "shadowScale",
    "shadowOpacity",
    "shadowSharp",
    "shadowIgnoreWindow",
    "blurEnabled",
    "blurSize",
    "blurPasses",
    "blurXray",
    "blurNewOptimizations",
    "blurIgnoreOpacity",
    "blurNoise",
    "blurContrast",
    "blurBrightness",
    "blurVibrancy",
    "blurVibrancyDarkness",
    "blurSpecial",
    "blurPopups",
    "blurPopupsIgnorealpha",
    "blurInputMethods",
    "blurInputMethodsIgnorealpha",
    "blurExplicitIgnoreAlpha",
    "blurIgnoreAlphaValue",
    "shadowOffset",
    "shadowColorInactive",
];

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LayoutItem {
    pub name: String,
    pub current: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LayoutListPayload {
    pub items: Vec<LayoutItem>,
    pub active: String,
    pub compositor: String,
}

pub fn build_layout_list_payload(active_layout: &str, is_niri: bool) -> LayoutListPayload {
    let available: &[&str] = if is_niri {
        NIRI_LAYOUTS
    } else {
        FALLBACK_LAYOUTS
    };
    let compositor = if is_niri { "niri" } else { "hyprland" }.to_owned();
    let trimmed = active_layout.trim();
    let active = if available.contains(&trimmed) {
        trimmed.to_owned()
    } else {
        available[0].to_owned()
    };
    let items = available
        .iter()
        .map(|name| LayoutItem {
            name: (*name).to_owned(),
            current: *name == active,
        })
        .collect();
    LayoutListPayload {
        items,
        active,
        compositor,
    }
}

pub const VISIBILITY_MODULE_NAMES: &[&str] = &[
    "launcher",
    "dashboard",
    "overview",
    "powermenu",
    "tools",
    "presets",
];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ScreenVisibility {
    pub launcher: bool,
    pub dashboard: bool,
    pub overview: bool,
    pub powermenu: bool,
    pub tools: bool,
    pub presets: bool,
}

impl ScreenVisibility {
    pub fn clear(&mut self) {
        self.launcher = false;
        self.dashboard = false;
        self.overview = false;
        self.powermenu = false;
        self.tools = false;
        self.presets = false;
    }

    pub fn set_module(&mut self, module_name: &str, visible: bool) -> bool {
        match module_name {
            "launcher" => self.launcher = visible,
            "dashboard" => self.dashboard = visible,
            "overview" => self.overview = visible,
            "powermenu" => self.powermenu = visible,
            "tools" => self.tools = visible,
            "presets" => self.presets = visible,
            _ => return false,
        }
        true
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct GlobalStates {
    pub avatar_cache_buster: String,

    pub compositor_layout: String,
    pub compositor_layout_ready: bool,
    pub compositor_name: String,
    pub available_layouts: Vec<String>,

    pub launcher_search_text: String,
    pub launcher_selected_index: i32,
    pub launcher_current_tab: i32,
    pub dashboard_current_tab: i32,
    pub widgets_tab_current_index: i32,
    pub wallpaper_selected_index: i32,
    pub video_sync_tick: u64,

    pub active_screen: String,
    pub visibilities_by_screen: HashMap<String, ScreenVisibility>,
    pub current_active_module: String,
    pub last_focused_screen: String,
    pub player_menu_open: bool,
    pub lockscreen_visible: bool,
    pub osd_visible: bool,
    pub osd_indicator: String,
    pub screenshot_tool_visible: bool,
    pub screenshot_capture_mode: String,
    pub screenshot_selection_x: i32,
    pub screenshot_selection_y: i32,
    pub screenshot_selection_w: i32,
    pub screenshot_selection_h: i32,
    pub screen_record_tool_visible: bool,
    pub mirror_window_visible: bool,
    pub settings_window_visible: bool,
    pub settings_target_workspace_id: i32,
    pub settings_target_screen_name: String,
    pub settings_current_tab: i32,

    pub pause_auto_save: bool,
    pub theme_has_changes: bool,
    pub theme_snapshot: Option<Map<String, Value>>,
    pub shell_has_changes: bool,
    pub shell_snapshot: Option<HashMap<String, Map<String, Value>>>,
    pub compositor_has_changes: bool,
    pub compositor_snapshot: Option<Map<String, Value>>,
}

impl Default for GlobalStates {
    fn default() -> Self {
        Self {
            avatar_cache_buster: String::new(),
            compositor_layout: String::new(),
            compositor_layout_ready: false,
            compositor_name: "hyprland".to_owned(),
            available_layouts: FALLBACK_LAYOUTS.iter().map(|s| (*s).to_owned()).collect(),
            launcher_search_text: String::new(),
            launcher_selected_index: -1,
            launcher_current_tab: 0,
            dashboard_current_tab: 0,
            widgets_tab_current_index: 0,
            wallpaper_selected_index: -1,
            video_sync_tick: 0,
            active_screen: String::new(),
            visibilities_by_screen: HashMap::new(),
            current_active_module: String::new(),
            last_focused_screen: String::new(),
            player_menu_open: false,
            lockscreen_visible: false,
            osd_visible: false,
            osd_indicator: "volume".to_owned(),
            screenshot_tool_visible: false,
            screenshot_capture_mode: "region".to_owned(),
            screenshot_selection_x: 0,
            screenshot_selection_y: 0,
            screenshot_selection_w: 0,
            screenshot_selection_h: 0,
            screen_record_tool_visible: false,
            mirror_window_visible: false,
            settings_window_visible: false,
            settings_target_workspace_id: 0,
            settings_target_screen_name: String::new(),
            settings_current_tab: 0,
            pause_auto_save: false,
            theme_has_changes: false,
            theme_snapshot: None,
            shell_has_changes: false,
            shell_snapshot: None,
            compositor_has_changes: false,
            compositor_snapshot: None,
        }
    }
}

impl GlobalStates {
    pub fn apply_layout_list(&mut self, payload: &LayoutListPayload) {
        let names: Vec<String> = payload
            .items
            .iter()
            .map(|it| it.name.trim())
            .filter(|name| !name.is_empty())
            .map(str::to_owned)
            .collect();
        if !names.is_empty() {
            self.available_layouts = names;
        }
        let item_current = payload
            .items
            .iter()
            .find(|it| it.current)
            .map(|it| it.name.as_str())
            .unwrap_or("");
        let active = if !payload.active.is_empty() {
            payload.active.as_str()
        } else {
            item_current
        };
        if !active.is_empty() {
            self.compositor_layout = active.to_owned();
        } else {
            let fallback = self
                .available_layouts
                .first()
                .map(String::as_str)
                .unwrap_or("dwindle");
            self.compositor_layout = state_compositor_layout(fallback);
        }
        if !payload.compositor.is_empty() {
            self.compositor_name = payload.compositor.clone();
        }
        self.compositor_layout_ready = true;
    }

    #[cfg_attr(not(test), allow(dead_code))]
    pub fn set_compositor_layout(&mut self, layout: &str, ipc: Option<&HyprIpc>) -> bool {
        if !self.available_layouts.iter().any(|l| l == layout) {
            return false;
        }
        self.compositor_layout = layout.to_owned();
        crate::shell::backend::state_set_persisted(
            "compositorLayout",
            Value::String(layout.to_owned()),
        );
        if let Some(h) = ipc {
            let _ = h.dispatch(&format!("keyword general:layout {layout}"));
        }
        true
    }

    #[cfg_attr(not(test), allow(dead_code))]
    pub fn cycle_compositor_layout(&mut self, ipc: Option<&HyprIpc>) -> Option<String> {
        if self.available_layouts.is_empty() {
            return None;
        }
        let idx = self
            .available_layouts
            .iter()
            .position(|l| l == &self.compositor_layout);
        let next_idx = idx
            .map(|i| (i + 1) % self.available_layouts.len())
            .unwrap_or(0);
        let next = self.available_layouts[next_idx].clone();
        if self.set_compositor_layout(&next, ipc) {
            Some(next)
        } else {
            None
        }
    }

    #[cfg_attr(not(test), allow(dead_code))]
    pub fn get_notch_open(&self, screen_name: &str) -> bool {
        self.visibilities_by_screen
            .get(screen_name)
            .is_some_and(|v| v.launcher || v.dashboard || v.overview || v.presets)
    }

    fn active_vis(&self) -> Option<ScreenVisibility> {
        self.visibilities_by_screen
            .get(&self.active_screen)
            .copied()
    }

    pub fn get_active_presets(&self) -> bool {
        self.active_vis().is_some_and(|v| v.presets)
    }

    #[cfg_attr(not(test), allow(dead_code))]
    pub fn get_active_notch_open(&self) -> bool {
        self.active_vis()
            .is_some_and(|v| v.launcher || v.dashboard || v.overview)
    }

    pub fn get_for_screen(&mut self, screen_name: &str) -> Option<&mut ScreenVisibility> {
        if screen_name.is_empty() {
            return None;
        }
        Some(
            self.visibilities_by_screen
                .entry(screen_name.to_owned())
                .or_default(),
        )
    }

    pub fn active_screen_name(
        &self,
        focused: Option<&str>,
        connected: &[String],
    ) -> Option<String> {
        if let Some(name) = focused.map(str::trim).filter(|s| !s.is_empty()) {
            return Some(name.to_owned());
        }
        if !self.active_screen.is_empty() {
            return Some(self.active_screen.clone());
        }
        connected.first().cloned()
    }

    pub fn prune_disconnected_screens(&mut self, connected: &[String]) -> bool {
        if connected.is_empty() {
            return false;
        }
        let before = self.visibilities_by_screen.len();
        self.visibilities_by_screen
            .retain(|screen, _| connected.iter().any(|c| c == screen));
        self.visibilities_by_screen.len() != before
    }

    pub fn clear_all_modules(&mut self) {
        for vis in self.visibilities_by_screen.values_mut() {
            vis.clear();
        }
    }

    pub fn set_active_module(
        &mut self,
        module_name: &str,
        target_screen: Option<&str>,
        focused_monitor: Option<&str>,
        connected: &[String],
        ipc: Option<&HyprIpc>,
    ) {
        let Some(screen_name) = target_screen
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
            .or_else(|| self.active_screen_name(focused_monitor, connected))
        else {
            return;
        };

        self.clear_all_modules();
        if !module_name.is_empty() {
            self.current_active_module = module_name.to_owned();
            self.last_focused_screen = screen_name.clone();
            self.active_screen = screen_name.clone();
            if VISIBILITY_MODULE_NAMES.contains(&module_name)
                && let Some(vis) = self.get_for_screen(&screen_name)
            {
                vis.set_module(module_name, true);
            }
            if let (Some(target), Some(focused)) = (target_screen, focused_monitor)
                && !target.is_empty()
                && !focused.is_empty()
                && focused != target
                && let Some(h) = ipc
            {
                let _ = h.dispatch(&format!("focusmonitor {target}"));
            }
        } else {
            self.current_active_module.clear();
            self.last_focused_screen = screen_name;
        }
    }

    pub fn on_focused_monitor_changed(&mut self, focused_monitor: &str) -> bool {
        if focused_monitor.is_empty() {
            return false;
        }
        self.active_screen = focused_monitor.to_owned();
        // (`setActiveModule("")`) rather than jumping screens; mirror that.
        let should_close =
            !self.current_active_module.is_empty() && focused_monitor != self.last_focused_screen;
        self.last_focused_screen = focused_monitor.to_owned();
        if should_close {
            self.clear_all_modules();
            self.current_active_module.clear();
            return true;
        }
        false
    }

    // Config snapshot transactions (Theme / Shell / Compositor)

    pub fn mark_theme_changed_at(&mut self, config_dir: &Path) {
        if !self.theme_has_changes {
            self.theme_snapshot = Some(create_theme_snapshot_at(config_dir));
            self.pause_auto_save = true;
        }
        self.theme_has_changes = true;
    }

    pub fn apply_theme_changes_at(&mut self, config_dir: &Path) -> std::io::Result<()> {
        if self.theme_has_changes {
            let current = WiredConfig::read_qml_module_object_at(config_dir, "theme");
            WiredConfig::write_qml_module_object_at(config_dir, "theme", &current)?;
            self.theme_has_changes = false;
            self.theme_snapshot = None;
            self.pause_auto_save = false;
        }
        Ok(())
    }

    pub fn discard_theme_changes_at(&mut self, config_dir: &Path) -> std::io::Result<()> {
        if self.theme_has_changes {
            if let Some(snapshot) = self.theme_snapshot.take() {
                restore_theme_snapshot_at(config_dir, &snapshot)?;
            }
            self.theme_has_changes = false;
            self.pause_auto_save = false;
        }
        Ok(())
    }

    pub fn mark_shell_changed_at(&mut self, config_dir: &Path) {
        if !self.shell_has_changes {
            self.shell_snapshot = Some(create_shell_snapshot_at(config_dir));
            self.pause_auto_save = true;
        }
        self.shell_has_changes = true;
    }

    pub fn apply_shell_changes_at(&mut self, config_dir: &Path) -> std::io::Result<()> {
        if self.shell_has_changes {
            for (section, _) in SHELL_SECTIONS {
                let obj = WiredConfig::read_qml_module_object_at(config_dir, section);
                if !obj.is_empty() {
                    WiredConfig::write_qml_module_object_at(config_dir, section, &obj)?;
                }
            }
            self.shell_has_changes = false;
            self.shell_snapshot = None;
            self.pause_auto_save = false;
        }
        Ok(())
    }

    pub fn discard_shell_changes_at(&mut self, config_dir: &Path) -> std::io::Result<()> {
        if self.shell_has_changes {
            if let Some(snapshot) = self.shell_snapshot.take() {
                restore_shell_snapshot_at(config_dir, &snapshot)?;
            }
            self.shell_has_changes = false;
            self.pause_auto_save = false;
        }
        Ok(())
    }

    pub fn mark_compositor_changed_at(&mut self, config_dir: &Path) {
        if !self.compositor_has_changes {
            self.compositor_snapshot = Some(create_compositor_snapshot_at(config_dir));
            self.pause_auto_save = true;
        }
        self.compositor_has_changes = true;
    }

    pub fn apply_compositor_changes_at(&mut self, config_dir: &Path) -> std::io::Result<()> {
        if self.compositor_has_changes {
            let obj = WiredConfig::read_qml_module_object_at(config_dir, "compositor");
            WiredConfig::write_qml_module_object_at(config_dir, "compositor", &obj)?;
            self.compositor_has_changes = false;
            self.compositor_snapshot = None;
            self.pause_auto_save = false;
        }
        Ok(())
    }

    pub fn discard_compositor_changes_at(&mut self, config_dir: &Path) -> std::io::Result<()> {
        if self.compositor_has_changes {
            if let Some(snapshot) = self.compositor_snapshot.take() {
                restore_compositor_snapshot_at(config_dir, &snapshot)?;
            }
            self.compositor_has_changes = false;
            self.pause_auto_save = false;
        }
        Ok(())
    }
}

fn state_compositor_layout(fallback: &str) -> String {
    crate::shell::backend::state_get("compositorLayout", Value::Null)
        .as_str()
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .unwrap_or_else(|| fallback.to_owned())
}

fn copy_sr_variant(src: &Map<String, Value>) -> Map<String, Value> {
    let mut copy = Map::new();
    for key in SR_VARIANT_SCALAR_PROPS {
        if let Some(val) = src.get(*key) {
            copy.insert((*key).to_owned(), val.clone());
        }
    }
    copy.insert(
        "gradient".to_owned(),
        src.get("gradient")
            .cloned()
            .filter(Value::is_array)
            .unwrap_or_else(|| Value::Array(Vec::new())),
    );
    copy.insert(
        "border".to_owned(),
        src.get("border")
            .cloned()
            .filter(Value::is_array)
            .unwrap_or_else(|| Value::Array(Vec::new())),
    );
    copy
}

fn restore_sr_variant(src: &Map<String, Value>, dest: &mut Map<String, Value>) {
    for key in SR_VARIANT_SCALAR_PROPS {
        if let Some(val) = src.get(*key) {
            dest.insert((*key).to_owned(), val.clone());
        }
    }
    if let Some(grad) = src.get("gradient") {
        dest.insert("gradient".to_owned(), grad.clone());
    }
    if let Some(border) = src.get("border") {
        dest.insert("border".to_owned(), border.clone());
    }
}

pub fn create_theme_snapshot_at(config_dir: &Path) -> Map<String, Value> {
    let theme = WiredConfig::read_qml_module_object_at(config_dir, "theme");
    let mut snapshot = Map::new();
    for prop in SIMPLE_THEME_PROPS {
        if let Some(val) = theme.get(*prop) {
            snapshot.insert((*prop).to_owned(), val.clone());
        }
    }
    for (key, val) in &theme {
        if key.starts_with("sr")
            && let Some(obj) = val.as_object()
        {
            snapshot.insert(key.clone(), Value::Object(copy_sr_variant(obj)));
        }
    }
    snapshot
}

pub fn restore_theme_snapshot_at(
    config_dir: &Path,
    snapshot: &Map<String, Value>,
) -> std::io::Result<()> {
    let mut theme = WiredConfig::read_qml_module_object_at(config_dir, "theme");
    for prop in SIMPLE_THEME_PROPS {
        if let Some(val) = snapshot.get(*prop) {
            theme.insert((*prop).to_owned(), val.clone());
        }
    }
    for (key, val) in snapshot {
        if key.starts_with("sr")
            && let Some(src_obj) = val.as_object()
        {
            let mut dest_obj = theme
                .get(key)
                .and_then(Value::as_object)
                .cloned()
                .unwrap_or_default();
            restore_sr_variant(src_obj, &mut dest_obj);
            theme.insert(key.clone(), Value::Object(dest_obj));
        }
    }
    WiredConfig::write_qml_module_object_at(config_dir, "theme", &theme)
}

pub fn create_shell_snapshot_at(config_dir: &Path) -> HashMap<String, Map<String, Value>> {
    let mut snapshot = HashMap::new();
    for (section, props) in SHELL_SECTIONS {
        let src = WiredConfig::read_qml_module_object_at(config_dir, section);
        let mut sec_copy = Map::new();
        for prop in *props {
            if let Some(val) = src.get(*prop) {
                sec_copy.insert((*prop).to_owned(), val.clone());
            }
        }
        snapshot.insert((*section).to_owned(), sec_copy);
    }
    snapshot
}

pub fn restore_shell_snapshot_at(
    config_dir: &Path,
    snapshot: &HashMap<String, Map<String, Value>>,
) -> std::io::Result<()> {
    for (section, props) in SHELL_SECTIONS {
        let Some(sec_snap) = snapshot.get(*section) else {
            continue;
        };
        let mut dest = WiredConfig::read_qml_module_object_at(config_dir, section);
        for prop in *props {
            let Some(val) = sec_snap.get(*prop) else {
                continue;
            };
            if *section == "system" && *prop == "idle" {
                if let Some(val_obj) = val.as_object() {
                    let mut idle_dest = dest
                        .get("idle")
                        .and_then(Value::as_object)
                        .cloned()
                        .unwrap_or_default();
                    if let Some(gen_src) = val_obj.get("general").and_then(Value::as_object) {
                        let mut gen_dest = idle_dest
                            .get("general")
                            .and_then(Value::as_object)
                            .cloned()
                            .unwrap_or_default();
                        for gp in SYSTEM_IDLE_GENERAL_PROPS {
                            if let Some(gv) = gen_src.get(*gp) {
                                gen_dest.insert((*gp).to_owned(), gv.clone());
                            }
                        }
                        idle_dest.insert("general".to_owned(), Value::Object(gen_dest));
                    }
                    if let Some(listeners) = val_obj.get("listeners") {
                        idle_dest.insert("listeners".to_owned(), listeners.clone());
                    }
                    dest.insert("idle".to_owned(), Value::Object(idle_dest));
                    continue;
                }
            } else if *section == "system"
                && *prop == "ocr"
                && let Some(ocr_src) = val.as_object()
            {
                let mut ocr_dest = dest
                    .get("ocr")
                    .and_then(Value::as_object)
                    .cloned()
                    .unwrap_or_default();
                for (k, v) in ocr_src {
                    ocr_dest.insert(k.clone(), v.clone());
                }
                dest.insert("ocr".to_owned(), Value::Object(ocr_dest));
                continue;
            }
            dest.insert((*prop).to_owned(), val.clone());
        }
        WiredConfig::write_qml_module_object_at(config_dir, section, &dest)?;
    }
    Ok(())
}

pub fn create_compositor_snapshot_at(config_dir: &Path) -> Map<String, Value> {
    let comp = WiredConfig::read_qml_module_object_at(config_dir, "compositor");
    let mut snapshot = Map::new();
    for prop in COMPOSITOR_PROPS {
        if let Some(val) = comp.get(*prop) {
            snapshot.insert((*prop).to_owned(), val.clone());
        }
    }
    snapshot
}

pub fn restore_compositor_snapshot_at(
    config_dir: &Path,
    snapshot: &Map<String, Value>,
) -> std::io::Result<()> {
    let mut comp = WiredConfig::read_qml_module_object_at(config_dir, "compositor");
    for prop in COMPOSITOR_PROPS {
        if let Some(val) = snapshot.get(*prop) {
            comp.insert((*prop).to_owned(), val.clone());
        }
    }
    WiredConfig::write_qml_module_object_at(config_dir, "compositor", &comp)
}

struct BarPopupEntry {
    #[cfg_attr(not(test), allow(dead_code))]
    id: u64,
    #[cfg_attr(not(test), allow(dead_code))]
    is_visible: Weak<dyn Fn() -> bool>,
    #[cfg_attr(not(test), allow(dead_code))]
    close: Weak<dyn Fn()>,
}

/// Shell-side runtime coordinator with weak GTK/observer hooks (`barPinToggled`, avatar dialog,
pub struct GlobalStatesCoordinator {
    state: Rc<RefCell<GlobalStates>>,
    bar_pin_listeners: RefCell<Vec<Weak<dyn Fn()>>>,
    avatar_listeners: RefCell<Vec<Weak<dyn Fn()>>>,
    wallpaper_windows: RefCell<HashMap<String, gtk4::glib::WeakRef<gtk4::ApplicationWindow>>>,
    #[cfg_attr(not(test), allow(dead_code))]
    bar_popup_groups: RefCell<HashMap<String, Vec<BarPopupEntry>>>,
    #[cfg_attr(not(test), allow(dead_code))]
    next_popup_id: Cell<u64>,
    retry_running: Cell<bool>,
}

thread_local! {
    static GLOBAL_COORDINATOR: Rc<GlobalStatesCoordinator> = Rc::new(GlobalStatesCoordinator {
        state: Rc::new(RefCell::new(GlobalStates::default())),
        bar_pin_listeners: RefCell::new(Vec::new()),
        avatar_listeners: RefCell::new(Vec::new()),
        wallpaper_windows: RefCell::new(HashMap::new()),
        bar_popup_groups: RefCell::new(HashMap::new()),
        next_popup_id: Cell::new(1),
        retry_running: Cell::new(false),
    });
}

impl GlobalStatesCoordinator {
    pub fn shared() -> Rc<Self> {
        GLOBAL_COORDINATOR.with(Rc::clone)
    }

    pub fn state(&self) -> &Rc<RefCell<GlobalStates>> {
        &self.state
    }

    pub fn subscribe_bar_pin_toggled(&self, cb: &Rc<dyn Fn()>) {
        self.bar_pin_listeners.borrow_mut().push(Rc::downgrade(cb));
    }

    pub fn emit_bar_pin_toggled(&self) {
        let mut live = Vec::new();
        let mut expired = false;
        for w in self.bar_pin_listeners.borrow().iter() {
            if let Some(cb) = w.upgrade() {
                live.push(cb);
            } else {
                expired = true;
            }
        }
        if expired {
            self.bar_pin_listeners
                .borrow_mut()
                .retain(|w| w.strong_count() > 0);
        }
        for cb in live {
            cb();
        }
    }

    pub fn subscribe_avatar_updated(&self, cb: &Rc<dyn Fn()>) {
        self.avatar_listeners.borrow_mut().push(Rc::downgrade(cb));
    }

    pub fn emit_avatar_updated(&self) {
        let mut live = Vec::new();
        let mut expired = false;
        for w in self.avatar_listeners.borrow().iter() {
            if let Some(cb) = w.upgrade() {
                live.push(cb);
            } else {
                expired = true;
            }
        }
        if expired {
            self.avatar_listeners
                .borrow_mut()
                .retain(|w| w.strong_count() > 0);
        }
        for cb in live {
            cb();
        }
    }

    pub fn register_screen_wallpaper(&self, screen_name: &str, window: &gtk4::ApplicationWindow) {
        use gtk4::glib::prelude::ObjectExt;
        self.wallpaper_windows
            .borrow_mut()
            .insert(screen_name.to_owned(), window.downgrade());
    }

    #[cfg_attr(not(test), allow(dead_code))]
    pub fn register_bar_popup(
        &self,
        group_id: &str,
        is_visible: &Rc<dyn Fn() -> bool>,
        close: &Rc<dyn Fn()>,
    ) -> u64 {
        if group_id.is_empty() {
            return 0;
        }
        let id = self.next_popup_id.get();
        self.next_popup_id.set(id.wrapping_add(1));

        let to_close: Vec<Rc<dyn Fn()>> = {
            let mut groups = self.bar_popup_groups.borrow_mut();
            let list = groups.entry(group_id.to_owned()).or_default();
            let mut close_cbs = Vec::new();
            list.retain(|entry| {
                let (Some(vis_fn), Some(close_fn)) =
                    (entry.is_visible.upgrade(), entry.close.upgrade())
                else {
                    return false;
                };
                if entry.id != id && vis_fn() {
                    close_cbs.push(close_fn);
                }
                true
            });
            list.push(BarPopupEntry {
                id,
                is_visible: Rc::downgrade(is_visible),
                close: Rc::downgrade(close),
            });
            close_cbs
        };
        for close_fn in to_close {
            close_fn();
        }
        id
    }

    #[cfg_attr(not(test), allow(dead_code))]
    pub fn unregister_bar_popup(&self, group_id: &str, id: u64) {
        if group_id.is_empty() {
            return;
        }
        let mut groups = self.bar_popup_groups.borrow_mut();
        if let Some(list) = groups.get_mut(group_id) {
            list.retain(|entry| {
                entry.id != id
                    && entry.is_visible.strong_count() > 0
                    && entry.close.strong_count() > 0
            });
            if list.is_empty() {
                groups.remove(group_id);
            }
        }
    }

    pub fn pick_user_avatar(
        &self,
        parent: Option<&gtk4::Window>,
        on_updated: Option<Rc<dyn Fn(PathBuf)>>,
    ) {
        use gtk4::gio::prelude::FileExt;
        use gtk4::prelude::Cast;

        let filter = gtk4::FileFilter::new();
        filter.set_name(Some("Images"));
        for pat in ["*.png", "*.jpg", "*.jpeg", "*.svg", "*.webp"] {
            filter.add_pattern(pat);
        }
        let filters = gtk4::gio::ListStore::new::<gtk4::FileFilter>();
        filters.append(&filter);

        let dialog = gtk4::FileDialog::builder()
            .title("Select User Icon")
            .filters(&filters)
            .default_filter(&filter)
            .build();

        let state_w = Rc::downgrade(&self.state);
        dialog.open(
            parent.map(|p| p.upcast_ref::<gtk4::Window>()),
            None::<&gtk4::gio::Cancellable>,
            move |res| {
                let Ok(file) = res else {
                    return;
                };
                let Some(src_path) = file.path() else {
                    return;
                };
                let dest_path = crate::shared::paths::home_dir().join(".face.icon");
                if std::fs::copy(&src_path, &dest_path).is_ok() {
                    if let Some(st) = state_w.upgrade() {
                        let ts = std::time::SystemTime::now()
                            .duration_since(std::time::UNIX_EPOCH)
                            .map(|d| d.as_millis())
                            .unwrap_or(0);
                        st.borrow_mut().avatar_cache_buster = ts.to_string();
                    }
                    GlobalStatesCoordinator::shared().emit_avatar_updated();
                    if let Some(cb) = on_updated {
                        cb(dest_path);
                    }
                }
            },
        );
    }

    pub fn start_layout_sync(&self, ipc: Rc<RefCell<Option<HyprIpc>>>) {
        if self.sync_layout_once(&ipc) || self.retry_running.get() {
            return;
        }
        self.retry_running.set(true);
        let st_w = Rc::downgrade(&self.state);
        let ipc_w = Rc::downgrade(&ipc);
        let attempts = Cell::new(0u32);
        gtk4::glib::timeout_add_local(std::time::Duration::from_millis(1000), move || {
            let cur = attempts.get() + 1;
            attempts.set(cur);
            let (Some(st), Some(ipc_rc)) = (st_w.upgrade(), ipc_w.upgrade()) else {
                return gtk4::glib::ControlFlow::Break;
            };
            let is_niri = std::env::var_os("NIRI_SOCKET").is_some();
            if let Some(active) = query_active_layout_from_ipc(ipc_rc.borrow().as_ref()) {
                let payload = build_layout_list_payload(&active, is_niri);
                st.borrow_mut().apply_layout_list(&payload);
                GlobalStatesCoordinator::shared().retry_running.set(false);
                return gtk4::glib::ControlFlow::Break;
            }
            if cur >= 30 {
                let fallback_payload = build_layout_list_payload("", is_niri);
                st.borrow_mut().apply_layout_list(&fallback_payload);
                GlobalStatesCoordinator::shared().retry_running.set(false);
                return gtk4::glib::ControlFlow::Break;
            }
            gtk4::glib::ControlFlow::Continue
        });
    }

    pub fn sync_layout_once(&self, ipc: &Rc<RefCell<Option<HyprIpc>>>) -> bool {
        let is_niri = std::env::var_os("NIRI_SOCKET").is_some();
        if let Some(active) = query_active_layout_from_ipc(ipc.borrow().as_ref()) {
            let payload = build_layout_list_payload(&active, is_niri);
            self.state.borrow_mut().apply_layout_list(&payload);
            true
        } else {
            false
        }
    }
}

pub fn query_active_layout_from_ipc(ipc: Option<&HyprIpc>) -> Option<String> {
    let conn = ipc?;
    let raw = conn.query_json("getoption general:layout").ok()?;
    let val: Value = serde_json::from_str(&raw).ok()?;
    val.get("str").and_then(Value::as_str).map(str::to_owned)
}

#[cfg(test)]
#[path = "../../test/global_states/tests.rs"]
mod tests;
