//! Modelos del dock: `DockItem`, `RunningClient`, `DockVisualConfig`
//! (con su lógica de posición/radio) y `DockLayoutKey`.

use super::*;

const DEFAULT_IGNORED_REGEXES: [&str; 2] = ["quickshell.*", "xdg-desktop-portal.*"];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DockItem {
    pub id: String,
    pub name: String,
    pub icon_name: String,
    pub exec_cmd: String,
    pub class_match: String,
    pub is_pinned: bool,
    pub is_running: bool,
    pub is_focused: bool,
    pub window_addresses: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct RunningClient {
    pub(super) class: String,
    pub(super) initial_class: String,
    pub(super) title: String,
    pub(super) address: String,
    pub(super) workspace_id: i64,
    pub(super) monitor_id: i64,
    pub(super) fullscreen: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct DockVisualConfig {
    pub enabled: bool,
    pub theme: String,
    pub user_position: String,
    pub bar_position: String,
    pub notch_position: String,
    pub position: String,
    pub height: i32,
    pub icon_size: i32,
    pub spacing: i32,
    pub margin: i32,
    pub gaps_out: i32,
    pub hover_region_height: i32,
    pub pinned_on_startup: bool,
    pub hover_to_reveal: bool,
    pub available_on_fullscreen: bool,
    pub show_running_indicators: bool,
    pub show_pin_button: bool,
    pub show_overview_button: bool,
    pub keep_hidden: bool,
    pub ignored_app_regexes: Vec<String>,
    pub screen_list: Vec<String>,
    pub roundness: i32,
    pub frame_enabled: bool,
    pub frame_thickness: i32,
    pub sr_bg_border_color: String,
    pub sr_bg_border_width: f64,
    pub sr_bg_opacity: f64,
}

impl DockVisualConfig {
    pub fn load() -> Self {
        let user_position = WiredConfig::qml_module_string("dock", "position", "bottom");
        let bar_position = WiredConfig::qml_module_string("bar", "position", "top");
        let notch_position = WiredConfig::qml_module_string("notch", "position", "top");
        let position = Self::effective_position(&user_position, &bar_position, &notch_position);
        let palette = ThemePalette::load();
        let (sr_bg_border_color, sr_bg_border_width) = palette.sr_bg_border();
        let sr_bg_opacity = palette.sr_bg_opacity();

        Self {
            enabled: WiredConfig::qml_module_bool("dock", "enabled", true),
            theme: WiredConfig::qml_module_string("dock", "theme", "default"),
            user_position,
            bar_position,
            notch_position,
            position,
            height: WiredConfig::qml_module_integer("dock", "height", 48).clamp(24, 160),
            icon_size: WiredConfig::qml_module_integer("dock", "iconSize", 24).clamp(16, 128),
            spacing: WiredConfig::qml_module_integer("dock", "spacing", 4).clamp(0, 64),
            margin: WiredConfig::qml_module_integer("dock", "margin", 4),
            gaps_out: WiredConfig::qml_module_integer("compositor", "gapsOut", 4),
            hover_region_height: WiredConfig::qml_module_integer("dock", "hoverRegionHeight", 16)
                .clamp(1, 64),
            pinned_on_startup: WiredConfig::qml_module_bool("dock", "pinnedOnStartup", false),
            hover_to_reveal: WiredConfig::qml_module_bool("dock", "hoverToReveal", true),
            available_on_fullscreen: WiredConfig::qml_module_bool(
                "dock",
                "availableOnFullscreen",
                false,
            ),
            show_running_indicators: WiredConfig::qml_module_bool(
                "dock",
                "showRunningIndicators",
                true,
            ),
            show_pin_button: WiredConfig::qml_module_bool("dock", "showPinButton", true),
            show_overview_button: WiredConfig::qml_module_bool("dock", "showOverviewButton", true),
            keep_hidden: WiredConfig::qml_module_bool("dock", "keepHidden", false),
            ignored_app_regexes: WiredConfig::qml_module_string_list(
                "dock",
                "ignoredAppRegexes",
                &DEFAULT_IGNORED_REGEXES,
            ),
            screen_list: WiredConfig::qml_module_string_list("dock", "screenList", &[]),
            roundness: WiredConfig::qml_theme_integer("roundness", 16),
            frame_enabled: WiredConfig::qml_module_bool("bar", "frameEnabled", false),
            frame_thickness: WiredConfig::qml_module_integer("bar", "frameThickness", 6),
            sr_bg_border_color,
            sr_bg_border_width,
            sr_bg_opacity,
        }
    }

    pub fn effective_position(user_pos: &str, bar_pos: &str, notch_pos: &str) -> String {
        if notch_pos == "bottom" && user_pos == "bottom" {
            return if bar_pos == "left" { "right" } else { "left" }.to_string();
        }
        if user_pos != bar_pos {
            return user_pos.to_string();
        }
        match user_pos {
            "bottom" => {
                if notch_pos == "bottom" || bar_pos == "bottom" {
                    if bar_pos == "left" { "right" } else { "left" }
                } else {
                    "left"
                }
            }
            "left" => "right",
            "right" => "left",
            "top" => "bottom",
            _ => "bottom",
        }
        .to_string()
    }

    pub fn is_default(&self) -> bool {
        self.theme == "default"
    }

    pub fn is_left(&self) -> bool {
        self.position == "left"
    }

    pub fn is_right(&self) -> bool {
        self.position == "right"
    }

    pub fn is_vertical(&self) -> bool {
        self.is_left() || self.is_right()
    }

    pub fn edge_side_margin(&self) -> i32 {
        if self.is_default() { 0 } else { self.margin }
    }

    pub fn frame_offset(&self) -> i32 {
        if self.frame_enabled {
            self.frame_thickness
        } else {
            0
        }
    }

    pub fn total_edge_offset(&self) -> i32 {
        self.edge_side_margin() + self.frame_offset()
    }

    pub fn corner_size(&self) -> i32 {
        if self.is_default() && self.roundness > 0 {
            self.roundness + 4
        } else {
            0
        }
    }

    pub fn full_radius(&self) -> i32 {
        if self.roundness > 0 {
            self.roundness + 4
        } else {
            0
        }
    }

    /// Key tracking everything that requires rebuilding the layout or geometry.
    pub(super) fn layout_key(&self) -> DockLayoutKey {
        DockLayoutKey {
            theme: self.theme.clone(),
            position: self.position.clone(),
            height: self.height,
            icon_size: self.icon_size,
            spacing: self.spacing,
            total_edge_offset: self.total_edge_offset(),
            corner_size: self.corner_size(),
            show_pin_button: self.show_pin_button,
            show_overview_button: self.show_overview_button,
            hitbox_size: self.hover_region_height + self.frame_offset(),
        }
    }
}

#[derive(Clone, PartialEq, Eq)]
pub(super) struct DockLayoutKey {
    theme: String,
    position: String,
    height: i32,
    icon_size: i32,
    spacing: i32,
    total_edge_offset: i32,
    corner_size: i32,
    show_pin_button: bool,
    show_overview_button: bool,
    hitbox_size: i32,
}
