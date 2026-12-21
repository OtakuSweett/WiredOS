//! cambios de comportamiento.

use super::*;

#[derive(Clone, Debug, PartialEq)]
pub struct BarBgConfig {
    pub position: String,
    pub notch_position: String,
    pub contain_bar: bool,
    pub frame_enabled: bool,
    pub frame_thickness: i32,
    pub keep_bar_border: bool,
    pub keep_bar_shadow: bool,
    pub pinned_on_startup: bool,
    pub hover_to_reveal: bool,
    pub hover_region_height: i32,
    pub show_pin_button: bool,
    pub show_battery: bool,
    pub show_tools_button: bool,
    pub show_theme_button: bool,
    pub available_on_fullscreen: bool,
    pub pill_style: String,
    pub use_12h_format: bool,
    pub screen_list: Vec<String>,
    pub integrated_dock: bool,
    pub dock_position: String,
    pub enable_corners: bool,
    pub roundness: i32,
    pub shadow_color: String,
    pub shadow_opacity: f64,
    pub bar_bg: StyledRectStyle,
}

impl BarBgConfig {
    pub fn load() -> Self {
        let palette = ThemePalette::load();
        let shadow_color =
            palette.resolve_color(&WiredConfig::qml_theme_string("shadowColor", "shadow"));
        let shadow_opacity = WiredConfig::qml_theme_value("shadowOpacity")
            .and_then(|v| v.as_f64())
            .unwrap_or(0.5)
            .clamp(0.0, 1.0);
        let raw_pos = WiredConfig::qml_module_string("bar", "position", "top");
        let position = if matches!(raw_pos.as_str(), "top" | "bottom" | "left" | "right") {
            raw_pos
        } else {
            "top".to_string()
        };
        let dock_enabled = WiredConfig::qml_module_bool("dock", "enabled", true);
        let dock_theme = WiredConfig::qml_module_string("dock", "theme", "default");
        Self {
            position,
            notch_position: WiredConfig::qml_module_string("notch", "position", "top"),
            contain_bar: WiredConfig::qml_module_bool("bar", "containBar", false),
            frame_enabled: WiredConfig::qml_module_bool("bar", "frameEnabled", false),
            frame_thickness: WiredConfig::qml_module_integer("bar", "frameThickness", 6)
                .clamp(0, 40),
            keep_bar_border: WiredConfig::qml_module_bool("bar", "keepBarBorder", false),
            keep_bar_shadow: WiredConfig::qml_module_bool("bar", "keepBarShadow", false),
            pinned_on_startup: WiredConfig::qml_module_bool("bar", "pinnedOnStartup", true),
            hover_to_reveal: WiredConfig::qml_module_bool("bar", "hoverToReveal", true),
            hover_region_height: WiredConfig::qml_module_integer("bar", "hoverRegionHeight", 8)
                .max(4),
            show_pin_button: WiredConfig::qml_module_bool("bar", "showPinButton", true),
            show_battery: WiredConfig::qml_module_bool("bar", "showBattery", true),
            show_tools_button: WiredConfig::qml_module_bool("bar", "showToolsButton", true),
            show_theme_button: WiredConfig::qml_module_bool("bar", "showThemeButton", true),
            available_on_fullscreen: WiredConfig::qml_module_bool(
                "bar",
                "availableOnFullscreen",
                false,
            ),
            pill_style: WiredConfig::qml_module_string("bar", "pillStyle", "default"),
            use_12h_format: WiredConfig::qml_module_bool("bar", "use12hFormat", false),
            screen_list: WiredConfig::qml_module_string_list("bar", "screenList", &[]),
            integrated_dock: dock_enabled && dock_theme == "integrated",
            dock_position: WiredConfig::qml_module_string("dock", "position", "bottom"),
            enable_corners: WiredConfig::qml_theme_bool("enableCorners", true),
            roundness: WiredConfig::qml_theme_integer("roundness", 16),
            shadow_color,
            shadow_opacity,
            bar_bg: palette.sr_bar_bg(),
        }
    }

    pub fn effective_contain_bar(&self) -> bool {
        self.contain_bar && self.frame_enabled
    }

    pub fn outer_margin(&self) -> i32 {
        if !self.effective_contain_bar() { 4 } else { 0 }
    }

    pub fn frame_offset(&self) -> i32 {
        if self.frame_enabled {
            self.frame_thickness
        } else {
            0
        }
    }

    pub fn padding(&self) -> i32 {
        if self.bar_bg.opacity < 0.01 { 0 } else { 4 }
    }

    pub fn show_background(&self) -> bool {
        self.bar_bg.opacity > 0.0
    }

    pub fn radius(&self) -> i32 {
        let off = if self.effective_contain_bar() { 4 } else { 0 };
        if self.roundness > 0 {
            (self.roundness + off).max(0)
        } else {
            0
        }
    }

    pub fn corner_size(&self) -> i32 {
        if self.enable_corners && !self.effective_contain_bar() && self.outer_margin() == 0 {
            if self.roundness > 0 {
                self.roundness + 4
            } else {
                0
            }
        } else {
            0
        }
    }

    pub fn enable_border(&self) -> bool {
        !self.effective_contain_bar() || self.keep_bar_border
    }

    pub fn shadow_visible(&self) -> bool {
        self.show_background() && (!self.effective_contain_bar() || self.keep_bar_shadow)
    }

    pub fn shadow_radius(&self) -> i32 {
        if self.effective_contain_bar() {
            if self.roundness > 0 {
                self.roundness + 4
            } else {
                0
            }
        } else {
            0
        }
    }

    pub fn shadow_corners_visible(&self) -> bool {
        self.enable_corners && !self.effective_contain_bar()
    }

    pub fn shadow_corner_size(&self) -> i32 {
        if self.roundness > 0 {
            self.roundness + 4
        } else {
            0
        }
    }

    pub(super) fn shadow_pad(&self) -> i32 {
        if self.shadow_visible() && self.shadow_opacity > 0.01 {
            6
        } else {
            0
        }
    }

    pub fn is_vertical(&self) -> bool {
        self.position == "left" || self.position == "right"
    }

    pub fn hitbox_size(&self) -> i32 {
        self.hover_region_height.max(4) + self.frame_offset()
    }

    pub fn outer_pill_radius(&self) -> f64 {
        if self.roundness > 0 {
            f64::from(self.roundness)
        } else {
            0.0
        }
    }

    pub fn inner_pill_radius(&self) -> f64 {
        if self.pill_style == "squished" {
            self.outer_pill_radius() / 2.0
        } else {
            self.outer_pill_radius()
        }
    }
}

pub(crate) fn resolve_launcher_icon(configured: &str) -> String {
    let trimmed = configured.trim();
    if !trimmed.is_empty() {
        let looks_like_path = trimmed.contains('/')
            || trimmed.ends_with(".svg")
            || trimmed.ends_with(".png")
            || trimmed.ends_with(".webp")
            || trimmed.starts_with("file://");
        if !looks_like_path {
            return trimmed.to_owned();
        }
        let raw = trimmed.strip_prefix("file://").unwrap_or(trimmed);
        if std::path::Path::new(raw).is_file() {
            return raw.to_owned();
        }
        let stripped = raw.trim_start_matches('/').trim_start_matches("ui/");
        let resolved = crate::theme::resolve_ui_asset(stripped);
        if resolved.is_file() {
            return resolved.to_string_lossy().into_owned();
        }
    }
    crate::theme::resolve_ui_asset("assets/wiredos/wiredos-icon.svg")
        .to_string_lossy()
        .into_owned()
}

pub(crate) fn launcher_button_config(cfg: &BarBgConfig) -> ToggleButtonConfig {
    ToggleButtonConfig {
        button_icon: resolve_launcher_icon(&WiredConfig::qml_module_string(
            "bar",
            "launcherIcon",
            "",
        )),
        tooltip_text: i18n::t("bar.tooltip.launcher"),
        icon_tint: WiredConfig::qml_module_bool("bar", "launcherIconTint", true),
        icon_full_tint: WiredConfig::qml_module_bool("bar", "launcherIconFullTint", true),
        // property default 18 is overridden by the `iconSize:` binding).
        icon_size: WiredConfig::qml_module_integer("bar", "launcherIconSize", 24).clamp(8, 36),
        // `Config.showBackground && (!actualContainBar || keepBarShadow)`; the
        // `Config.showBackground` conjunct is already applied by the
        // ToggleButton renderer (`show_bg`), so only the contain/keep clause
        // goes here. `actualContainBar` (:190) ≡ `effective_contain_bar()`.
        enable_shadow: !cfg.effective_contain_bar() || cfg.keep_bar_shadow,
        radius: cfg.outer_pill_radius(),
        vertical: cfg.is_vertical(),
        start_radius: Some(cfg.outer_pill_radius()),
        end_radius: Some(cfg.inner_pill_radius()),
    }
}

pub(crate) fn power_button_config(cfg: &BarBgConfig) -> ToggleButtonConfig {
    ToggleButtonConfig {
        button_icon: icons::SHUTDOWN.to_owned(),
        tooltip_text: i18n::t("bar.tooltip.powermenu"),
        icon_tint: false,
        icon_full_tint: false,
        icon_size: 18,
        enable_shadow: true,
        radius: cfg.outer_pill_radius(),
        vertical: cfg.is_vertical(),
        start_radius: Some(cfg.inner_pill_radius()),
        end_radius: Some(cfg.outer_pill_radius()),
    }
}

impl BarBgConfig {
    pub fn dock_at_start(&self) -> bool {
        self.integrated_dock
            && !self.is_vertical()
            && matches!(self.dock_position.as_str(), "left" | "start")
    }

    pub fn integrated_dock_slot(&self) -> IntegratedDockSlot {
        integrated_dock_slot(&self.dock_position)
    }

    pub fn should_show_on_screen(&self, connector: &str) -> bool {
        self.screen_list.is_empty() || self.screen_list.iter().any(|s| s == connector)
    }

    pub fn compute_reveal(
        &self,
        pinned: bool,
        mouse_over: bool,
        hover_active: bool,
        fullscreen: bool,
        notch_hovered: bool,
        notch_open: bool,
    ) -> bool {
        let should_auto_hide = !pinned || fullscreen;
        if !should_auto_hide {
            return true;
        }
        if fullscreen && !self.available_on_fullscreen {
            return false;
        }
        let notch_sync = self.position == self.notch_position && notch_hovered;
        // `Config.dock.hoverToReveal`), so no gate here for strict parity.
        (mouse_over || hover_active) || notch_sync || notch_open
    }
}
