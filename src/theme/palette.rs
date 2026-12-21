//! `ThemePalette` 1:1 — motor de paleta Material/Lain de WiredOS.
//! Carga `~/.cache/wiredos/colors.json` con fallbacks hex exactos, aplica las

use serde::Deserialize;
use std::fs;
use std::path::PathBuf;

use super::constants::{
    CRITICAL_RED, CRITICAL_TEXT, StyledRectFullConfig, StyledRectStyle, TINTED_OPTIMIZED_PALETTE,
};
use super::effective_oled_mode;

#[derive(Clone, Debug, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct ThemePalette {
    pub background: String,
    pub blue: String,
    pub blue_container: String,
    pub blue_source: String,
    pub blue_value: String,
    pub cyan: String,
    pub cyan_container: String,
    pub cyan_source: String,
    pub cyan_value: String,
    pub error: String,
    pub error_container: String,
    pub green: String,
    pub green_container: String,
    pub green_source: String,
    pub green_value: String,
    pub inverse_on_surface: String,
    pub inverse_primary: String,
    pub inverse_surface: String,
    pub light_blue: String,
    pub light_cyan: String,
    pub light_green: String,
    pub light_magenta: String,
    pub light_red: String,
    pub light_yellow: String,
    pub magenta: String,
    pub magenta_container: String,
    pub magenta_source: String,
    pub magenta_value: String,
    pub over_background: String,
    pub over_blue: String,
    pub over_blue_container: String,
    pub over_cyan: String,
    pub over_cyan_container: String,
    pub over_error: String,
    pub over_error_container: String,
    pub over_green: String,
    pub over_green_container: String,
    pub over_magenta: String,
    pub over_magenta_container: String,
    pub over_primary: String,
    pub over_primary_container: String,
    pub over_primary_fixed: String,
    pub over_primary_fixed_variant: String,
    pub over_red: String,
    pub over_red_container: String,
    pub over_secondary: String,
    pub over_secondary_container: String,
    pub over_secondary_fixed: String,
    pub over_secondary_fixed_variant: String,
    pub over_surface: String,
    pub over_surface_variant: String,
    pub over_tertiary: String,
    pub over_tertiary_container: String,
    pub over_tertiary_fixed: String,
    pub over_tertiary_fixed_variant: String,
    pub over_white: String,
    pub over_white_container: String,
    pub over_yellow: String,
    pub over_yellow_container: String,
    pub outline: String,
    pub outline_variant: String,
    pub primary: String,
    pub primary_container: String,
    pub primary_fixed: String,
    pub primary_fixed_dim: String,
    pub red: String,
    pub red_container: String,
    pub red_source: String,
    pub red_value: String,
    pub scrim: String,
    pub secondary: String,
    pub secondary_container: String,
    pub secondary_fixed: String,
    pub secondary_fixed_dim: String,
    pub shadow: String,
    pub surface: String,
    pub surface_bright: String,
    pub surface_container: String,
    pub surface_container_high: String,
    pub surface_container_highest: String,
    pub surface_container_low: String,
    pub surface_container_lowest: String,
    pub surface_dim: String,
    pub surface_tint: String,
    pub surface_variant: String,
    pub tertiary: String,
    pub tertiary_container: String,
    pub tertiary_fixed: String,
    pub tertiary_fixed_dim: String,
    pub white: String,
    pub white_container: String,
    pub white_source: String,
    pub white_value: String,
    pub yellow: String,
    pub yellow_container: String,
    pub yellow_source: String,
    pub yellow_value: String,
    pub source_color: String,
}

impl Default for ThemePalette {
    fn default() -> Self {
        Self {
            background: "#0e0c10".to_string(),
            blue: "#cebdfe".to_string(),
            blue_container: "#4c3e76".to_string(),
            blue_source: "#0000ff".to_string(),
            blue_value: "#0000ff".to_string(),
            cyan: "#82d3e2".to_string(),
            cyan_container: "#005045".to_string(),
            cyan_source: "#00ffff".to_string(),
            cyan_value: "#00ffff".to_string(),
            error: "#ffb4ab".to_string(),
            error_container: "#93000a".to_string(),
            green: "#b7d085".to_string(),
            green_container: "#3a4d10".to_string(),
            green_source: "#00ff00".to_string(),
            green_value: "#00ff00".to_string(),
            inverse_on_surface: "#332f35".to_string(),
            inverse_primary: "#6f528a".to_string(),
            inverse_surface: "#e8e0e8".to_string(),
            light_blue: "#cebdfe".to_string(),
            light_cyan: "#84d5c4".to_string(),
            light_green: "#b7d085".to_string(),
            light_magenta: "#fcb0d5".to_string(),
            light_red: "#ffb4ab".to_string(),
            light_yellow: "#dec56e".to_string(),
            magenta: "#fcb0d5".to_string(),
            magenta_container: "#6c3353".to_string(),
            magenta_source: "#ff00ff".to_string(),
            magenta_value: "#ff00ff".to_string(),
            over_background: "#e8e0e8".to_string(),
            over_blue: "#35275e".to_string(),
            over_blue_container: "#e8ddff".to_string(),
            over_cyan: "#00382f".to_string(),
            over_cyan_container: "#9ff2e0".to_string(),
            over_error: "#690005".to_string(),
            over_error_container: "#ffdad6".to_string(),
            over_green: "#253600".to_string(),
            over_green_container: "#d3ec9e".to_string(),
            over_magenta: "#521d3c".to_string(),
            over_magenta_container: "#ffd8e8".to_string(),
            over_primary: "#3f2458".to_string(),
            over_primary_container: "#f1dbff".to_string(),
            over_primary_fixed: "#3b0809".to_string(),
            over_primary_fixed_variant: "#733331".to_string(),
            over_red: "#561e19".to_string(),
            over_red_container: "#ffdad6".to_string(),
            over_secondary: "#372c3f".to_string(),
            over_secondary_container: "#edddf6".to_string(),
            over_secondary_fixed: "#2c1514".to_string(),
            over_secondary_fixed_variant: "#5d3f3d".to_string(),
            over_surface: "#e8e0e8".to_string(),
            over_surface_variant: "#cdc4ce".to_string(),
            over_tertiary: "#4c2529".to_string(),
            over_tertiary_container: "#ffd9dc".to_string(),
            over_tertiary_fixed: "#271900".to_string(),
            over_tertiary_fixed_variant: "#594319".to_string(),
            over_white: "#00363d".to_string(),
            over_white_container: "#9eeffd".to_string(),
            over_yellow: "#3b2f00".to_string(),
            over_yellow_container: "#fce186".to_string(),
            outline: "#968e98".to_string(),
            outline_variant: "#4a454d".to_string(),
            primary: "#dcb9f8".to_string(),
            primary_container: "#563a70".to_string(),
            primary_fixed: "#ffdad7".to_string(),
            primary_fixed_dim: "#c0a0da".to_string(),
            red: "#ffb4ab".to_string(),
            red_container: "#73332e".to_string(),
            red_source: "#ff0000".to_string(),
            red_value: "#ff0000".to_string(),
            scrim: "#000000".to_string(),
            secondary: "#d1c1d9".to_string(),
            secondary_container: "#5d3f3d".to_string(),
            secondary_fixed: "#edddf6".to_string(),
            secondary_fixed_dim: "#e7bdb9".to_string(),
            shadow: "#000000".to_string(),
            surface: "#151217".to_string(),
            surface_bright: "#3c383e".to_string(),
            surface_container: "#221e24".to_string(),
            surface_container_high: "#2c292e".to_string(),
            surface_container_highest: "#3c383e".to_string(),
            surface_container_low: "#1e1a20".to_string(),
            surface_container_lowest: "#140c0c".to_string(),
            surface_dim: "#151217".to_string(),
            surface_tint: "#ffb3ae".to_string(),
            surface_variant: "#534342".to_string(),
            tertiary: "#f3b7bd".to_string(),
            tertiary_container: "#594319".to_string(),
            tertiary_fixed: "#ffd9dc".to_string(),
            tertiary_fixed_dim: "#e2c28c".to_string(),
            white: "#82d3e0".to_string(),
            white_container: "#004f58".to_string(),
            white_source: "#ffffff".to_string(),
            white_value: "#ffffff".to_string(),
            yellow: "#dec56e".to_string(),
            yellow_container: "#554500".to_string(),
            yellow_source: "#ffff00".to_string(),
            yellow_value: "#ffff00".to_string(),
            source_color: "#7f2424".to_string(),
        }
    }
}

pub fn colors_cache_path() -> PathBuf {
    let home = crate::shared::paths::home_dir()
        .to_string_lossy()
        .into_owned();
    PathBuf::from(home).join(".cache/wiredos/colors.json")
}

/// Resolves a relative path inside `ui/` across dev (`CARGO_MANIFEST_DIR/ui`),
/// runtime override (`WIREDOS_SHELL`), and installed `/usr/share/wiredos/resources`.
pub fn resolve_ui_asset(rel: &str) -> PathBuf {
    let clean = rel.trim_start_matches('/');
    let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("resources")
        .join(clean);
    std::env::var_os("WIREDOS_SHELL")
        .map(|p| PathBuf::from(p).join(clean))
        .filter(|p| p.is_file())
        .or_else(|| manifest.is_file().then(|| manifest.clone()))
        .or_else(|| {
            let installed = PathBuf::from("/usr/share/wiredos/resources").join(clean);
            installed.is_file().then_some(installed)
        })
        .unwrap_or(manifest)
}

impl ThemePalette {
    pub fn load() -> Self {
        Self::load_from_path_with_flags(
            &colors_cache_path(),
            crate::shell::config::WiredConfig::qml_theme_bool("lightMode", false),
            effective_oled_mode(),
        )
    }

    pub fn load_from_path_with_flags(
        path: &std::path::Path,
        light_mode: bool,
        oled_mode: bool,
    ) -> Self {
        let mut palette = fs::read_to_string(path)
            .ok()
            .and_then(|raw| serde_json::from_str::<Self>(&raw).ok())
            .unwrap_or_default();
        if light_mode && palette.luminance(&palette.background) < 0.5 {
            palette.apply_light_fallback();
        }
        let effective_oled = oled_mode && !light_mode;
        palette.apply_qml_surface_rules(effective_oled);
        palette
    }

    /// `background = oledMode ? "#000000" : adapter.background`,
    /// `surface = Qt.tint(background, rgba(overBackground, 0.1))`,
    /// `surfaceBright = Qt.tint(background, rgba(overBackground, 0.2))`.
    pub fn apply_qml_surface_rules(&mut self, oled_mode: bool) {
        if oled_mode {
            self.background = "#000000".to_string();
        }
        self.surface = blend_hex(&self.background, &self.over_background, 0.1);
        self.surface_bright = blend_hex(&self.background, &self.over_background, 0.2);
    }

    pub fn resolve_color(&self, token_or_hex: &str) -> String {
        let trimmed = token_or_hex.trim();
        if trimmed.starts_with('#') {
            return trimmed.to_owned();
        }
        if let Some(variant) = trimmed.strip_prefix("sr:") {
            return self.sr_item(variant);
        }
        match trimmed {
            "background" => &self.background,
            "surface" => &self.surface,
            "surfaceDim" | "surface_dim" => &self.surface_dim,
            "surfaceTint" | "surface_tint" => &self.surface_tint,
            "surfaceVariant" | "surface_variant" => &self.surface_variant,
            "surfaceContainerLow" | "surface_container_low" => &self.surface_container_low,
            "surfaceContainerLowest" | "surface_container_lowest" => &self.surface_container_lowest,
            "surfaceContainer" | "surface_container" => &self.surface_container,
            "surfaceContainerHigh" | "surface_container_high" => &self.surface_container_high,
            "surfaceContainerHighest" | "surface_container_highest" => {
                &self.surface_container_highest
            }
            "surfaceBright" | "surface_bright" => &self.surface_bright,
            "primary" => &self.primary,
            "primaryContainer" | "primary_container" => &self.primary_container,
            "primaryFixed" | "primary_fixed" => &self.primary_fixed,
            "primaryFixedDim" | "primary_fixed_dim" => &self.primary_fixed_dim,
            "overPrimary" | "onPrimary" | "over_primary" => &self.over_primary,
            "overPrimaryContainer" | "over_primary_container" => &self.over_primary_container,
            "overPrimaryFixed" | "over_primary_fixed" => &self.over_primary_fixed,
            "overPrimaryFixedVariant" | "over_primary_fixed_variant" => {
                &self.over_primary_fixed_variant
            }
            "secondary" => &self.secondary,
            "secondaryContainer" | "secondary_container" => &self.secondary_container,
            "secondaryFixed" | "secondary_fixed" => &self.secondary_fixed,
            "secondaryFixedDim" | "secondary_fixed_dim" => &self.secondary_fixed_dim,
            "overSecondary" | "over_secondary" => &self.over_secondary,
            "overSecondaryContainer" | "over_secondary_container" => &self.over_secondary_container,
            "overSecondaryFixed" | "over_secondary_fixed" => &self.over_secondary_fixed,
            "overSecondaryFixedVariant" | "over_secondary_fixed_variant" => {
                &self.over_secondary_fixed_variant
            }
            "tertiary" => &self.tertiary,
            "tertiaryContainer" | "tertiary_container" => &self.tertiary_container,
            "tertiaryFixed" | "tertiary_fixed" => &self.tertiary_fixed,
            "tertiaryFixedDim" | "tertiary_fixed_dim" => &self.tertiary_fixed_dim,
            "overTertiary" | "over_tertiary" => &self.over_tertiary,
            "overTertiaryContainer" | "over_tertiary_container" => &self.over_tertiary_container,
            "overTertiaryFixed" | "over_tertiary_fixed" => &self.over_tertiary_fixed,
            "overTertiaryFixedVariant" | "over_tertiary_fixed_variant" => {
                &self.over_tertiary_fixed_variant
            }
            "outline" => &self.outline,
            "outlineVariant" | "outline_variant" => &self.outline_variant,
            "overBackground" | "over_background" => &self.over_background,
            "overSurface" | "onSurface" | "over_surface" => &self.over_surface,
            "overSurfaceVariant" | "over_surface_variant" => &self.over_surface_variant,
            "error" => &self.error,
            "errorContainer" | "error_container" => &self.error_container,
            "overError" | "over_error" => &self.over_error,
            "overErrorContainer" | "over_error_container" => &self.over_error_container,
            "cyan" => &self.cyan,
            "cyanContainer" | "cyan_container" => &self.cyan_container,
            "cyanSource" | "cyan_source" => &self.cyan_source,
            "cyanValue" | "cyan_value" => &self.cyan_value,
            "overCyan" | "over_cyan" => &self.over_cyan,
            "overCyanContainer" | "over_cyan_container" => &self.over_cyan_container,
            "lightCyan" | "light_cyan" => &self.light_cyan,
            "red" => &self.red,
            "redContainer" | "red_container" => &self.red_container,
            "redSource" | "red_source" => &self.red_source,
            "redValue" | "red_value" => &self.red_value,
            "overRed" | "over_red" => &self.over_red,
            "overRedContainer" | "over_red_container" => &self.over_red_container,
            "lightRed" | "light_red" => &self.light_red,
            "criticalRed" | "critical_red" => CRITICAL_RED,
            "criticalText" | "critical_text" => CRITICAL_TEXT,
            "green" | "success" => &self.green,
            "greenContainer" | "green_container" => &self.green_container,
            "greenSource" | "green_source" => &self.green_source,
            "greenValue" | "green_value" => &self.green_value,
            "overGreen" | "over_green" => &self.over_green,
            "overGreenContainer" | "over_green_container" => &self.over_green_container,
            "lightGreen" | "light_green" => &self.light_green,
            "blue" => &self.blue,
            "blueContainer" | "blue_container" => &self.blue_container,
            "blueSource" | "blue_source" => &self.blue_source,
            "blueValue" | "blue_value" => &self.blue_value,
            "overBlue" | "over_blue" => &self.over_blue,
            "overBlueContainer" | "over_blue_container" => &self.over_blue_container,
            "lightBlue" | "light_blue" => &self.light_blue,
            "yellow" | "warning" => &self.yellow,
            "yellowContainer" | "yellow_container" => &self.yellow_container,
            "yellowSource" | "yellow_source" => &self.yellow_source,
            "yellowValue" | "yellow_value" => &self.yellow_value,
            "overYellow" | "over_yellow" => &self.over_yellow,
            "overYellowContainer" | "over_yellow_container" => &self.over_yellow_container,
            "lightYellow" | "light_yellow" => &self.light_yellow,
            "magenta" => &self.magenta,
            "magentaContainer" | "magenta_container" => &self.magenta_container,
            "magentaSource" | "magenta_source" => &self.magenta_source,
            "magentaValue" | "magenta_value" => &self.magenta_value,
            "overMagenta" | "over_magenta" => &self.over_magenta,
            "overMagentaContainer" | "over_magenta_container" => &self.over_magenta_container,
            "lightMagenta" | "light_magenta" => &self.light_magenta,
            "white" => &self.white,
            "whiteContainer" | "white_container" => &self.white_container,
            "whiteSource" | "white_source" => &self.white_source,
            "whiteValue" | "white_value" => &self.white_value,
            "overWhite" | "over_white" => &self.over_white,
            "overWhiteContainer" | "over_white_container" => &self.over_white_container,
            "shadow" => &self.shadow,
            "scrim" => &self.scrim,
            "sourceColor" | "source_color" => &self.source_color,
            "inverseSurface" | "inverse_surface" => &self.inverse_surface,
            "inverseOnSurface" | "inverse_on_surface" => &self.inverse_on_surface,
            "inversePrimary" | "inverse_primary" => &self.inverse_primary,
            _ => &self.surface_bright,
        }
        .to_owned()
    }

    pub fn sr_style_with_defaults(
        &self,
        key: &str,
        default_bg_token: &str,
        default_border_token: &str,
        default_border_width: f64,
        default_opacity: f64,
    ) -> StyledRectStyle {
        let val = crate::shell::config::WiredConfig::qml_theme_value(key);
        let bg_color = val
            .as_ref()
            .and_then(|v| v.get("gradient").and_then(serde_json::Value::as_array))
            .and_then(|arr| arr.first())
            .and_then(|pair| pair.as_array())
            .and_then(|pair| pair.first())
            .and_then(serde_json::Value::as_str)
            .map(|tok| self.resolve_color(tok))
            .unwrap_or_else(|| self.resolve_color(default_bg_token));
        let (border_color, border_width) = val
            .as_ref()
            .and_then(|v| v.get("border").and_then(serde_json::Value::as_array))
            .map(|arr| {
                let c = arr
                    .first()
                    .and_then(serde_json::Value::as_str)
                    .map(|tok| self.resolve_color(tok))
                    .unwrap_or_else(|| self.resolve_color(default_border_token));
                let w = arr
                    .get(1)
                    .and_then(serde_json::Value::as_f64)
                    .unwrap_or(default_border_width)
                    .max(0.0);
                (c, w)
            })
            .unwrap_or_else(|| {
                (
                    self.resolve_color(default_border_token),
                    default_border_width,
                )
            });
        let opacity = val
            .as_ref()
            .and_then(|v| v.get("opacity").and_then(serde_json::Value::as_f64))
            .unwrap_or(default_opacity)
            .clamp(0.0, 1.0);
        StyledRectStyle {
            bg_color,
            border_color,
            border_width,
            opacity,
        }
    }

    pub fn sr_style(
        &self,
        key: &str,
        default_bg_token: &str,
        default_opacity: f64,
    ) -> StyledRectStyle {
        self.sr_style_with_defaults(key, default_bg_token, "surfaceBright", 0.0, default_opacity)
    }

    pub fn sr_bg_border(&self) -> (String, f64) {
        let s = self.sr_style("srBg", "background", 1.0);
        (s.border_color, s.border_width)
    }

    pub fn sr_bg_opacity(&self) -> f64 {
        self.sr_style("srBg", "background", 1.0).opacity
    }

    pub fn sr_bar_bg(&self) -> StyledRectStyle {
        self.sr_style("srBarBg", "surfaceDim", 0.0)
    }

    pub fn sr_popup(&self) -> StyledRectStyle {
        self.sr_style_with_defaults("srPopup", "background", "surfaceBright", 2.0, 1.0)
    }

    pub fn sr_pane(&self) -> StyledRectStyle {
        self.sr_style("srPane", "surface", 1.0)
    }

    pub fn shadow_color(&self) -> String {
        self.resolve_color(&crate::shell::config::WiredConfig::qml_theme_string(
            "shadowColor",
            "shadow",
        ))
    }

    pub fn theme_shadow_params(&self) -> (i32, i32, f64, f64, String) {
        let theme = crate::shell::config::WiredConfig::qml_theme_root();
        self.theme_shadow_params_with_theme(theme.as_ref())
    }

    /// Núcleo puro de [`theme_shadow_params`]: lee los parámetros de sombra
    /// Hermético para tests: no consulta la config viva.
    pub(crate) fn theme_shadow_params_with_theme(
        &self,
        theme: Option<&serde_json::Value>,
    ) -> (i32, i32, f64, f64, String) {
        let get = |key: &str| theme.and_then(|t| t.get(key));
        let x = get("shadowXOffset")
            .and_then(|v| v.as_i64())
            .map(|v| v.clamp(0, 1000) as i32)
            .unwrap_or(0);
        let y = get("shadowYOffset")
            .and_then(|v| v.as_i64())
            .map(|v| v.clamp(0, 1000) as i32)
            .unwrap_or(0);
        let blur = get("shadowBlur")
            .and_then(|v| v.as_f64())
            .unwrap_or(1.0)
            .clamp(0.0, 2.0);
        let opacity = get("shadowOpacity")
            .and_then(|v| v.as_f64())
            .unwrap_or(0.5)
            .clamp(0.0, 1.0);
        (x, y, blur, opacity, self.shadow_color())
    }

    pub fn pane_gradient(&self) -> (bool, Vec<(String, f64)>) {
        let horizontal =
            crate::shell::config::WiredConfig::qml_theme_string("paneOrientation", "vertical")
                == "horizontal";
        let raw_list = crate::shell::config::WiredConfig::qml_theme_value("paneColor")
            .and_then(|v| v.as_array().cloned())
            .unwrap_or_default();
        let mut parsed: Vec<(String, f64)> = raw_list
            .iter()
            .filter_map(|entry| {
                let arr = entry.as_array()?;
                let tok = arr.first()?.as_str()?;
                let pos = arr
                    .get(1)
                    .and_then(serde_json::Value::as_f64)
                    .unwrap_or(0.0);
                Some((self.resolve_color(tok), pos.clamp(0.0, 1.0)))
            })
            .collect();
        if parsed.is_empty() {
            parsed.push((self.surface.clone(), 0.0));
        }
        let last = parsed
            .last()
            .cloned()
            .unwrap_or_else(|| (self.surface.clone(), 1.0));
        while parsed.len() < 5 {
            let pos = if parsed.len() == 1 && (last.1 - 0.0).abs() < 1e-6 {
                1.0
            } else {
                last.1
            };
            parsed.push((last.0.clone(), pos));
        }
        parsed.truncate(5);
        (horizontal, parsed)
    }

    pub fn optimized_tint_palette(&self) -> Vec<(f64, f64, f64)> {
        TINTED_OPTIMIZED_PALETTE
            .iter()
            .map(|tok| parse_hex_rgb(&self.resolve_color(tok)))
            .collect()
    }

    pub fn styled_rect_config(&self, variant: &str) -> StyledRectFullConfig {
        let theme = crate::shell::config::WiredConfig::qml_theme_root();
        self.styled_rect_config_with_theme(variant, theme.as_ref())
    }

    /// Núcleo puro de [`styled_rect_config`]: aplica la variante sobre el
    /// overrides del usuario). Hermético para tests.
    pub(crate) fn styled_rect_config_with_theme(
        &self,
        variant: &str,
        theme: Option<&serde_json::Value>,
    ) -> StyledRectFullConfig {
        let is_transparent = variant == "transparent";
        let (key, def_bg, def_border, def_border_w, def_item, def_opacity, ht_dot, ht_bg) =
            match variant {
                "transparent" | "bg" => (
                    "srBg",
                    "background",
                    "surfaceBright",
                    0.0,
                    "overBackground",
                    1.0,
                    "surface",
                    "background",
                ),
                "popup" => (
                    "srPopup",
                    "background",
                    "surfaceBright",
                    2.0,
                    "overBackground",
                    1.0,
                    "surface",
                    "background",
                ),
                "internalbg" => (
                    "srInternalBg",
                    "background",
                    "surfaceBright",
                    0.0,
                    "overBackground",
                    1.0,
                    "surface",
                    "background",
                ),
                "pane" => (
                    "srPane",
                    "surface",
                    "surfaceBright",
                    0.0,
                    "overBackground",
                    1.0,
                    "surfaceBright",
                    "surface",
                ),
                "focus" => (
                    "srFocus",
                    "surfaceBright",
                    "surfaceBright",
                    0.0,
                    "overBackground",
                    1.0,
                    "surfaceVariant",
                    "surfaceBright",
                ),
                "primary" => (
                    "srPrimary",
                    "primary",
                    "primary",
                    0.0,
                    "overPrimary",
                    1.0,
                    "overPrimaryContainer",
                    "primary",
                ),
                "primaryfocus" => (
                    "srPrimaryFocus",
                    "overPrimaryContainer",
                    "overBackground",
                    0.0,
                    "overPrimary",
                    1.0,
                    "primary",
                    "overPrimaryContainer",
                ),
                "overprimary" => (
                    "srOverPrimary",
                    "overPrimary",
                    "overPrimary",
                    0.0,
                    "primary",
                    1.0,
                    "primaryContainer",
                    "overPrimary",
                ),
                "secondary" => (
                    "srSecondary",
                    "secondary",
                    "secondary",
                    0.0,
                    "overSecondary",
                    1.0,
                    "overSecondaryContainer",
                    "secondary",
                ),
                "secondaryfocus" => (
                    "srSecondaryFocus",
                    "overSecondaryContainer",
                    "overBackground",
                    0.0,
                    "overSecondary",
                    1.0,
                    "secondary",
                    "overSecondaryContainer",
                ),
                "oversecondary" => (
                    "srOverSecondary",
                    "overSecondary",
                    "overSecondary",
                    0.0,
                    "secondary",
                    1.0,
                    "secondaryContainer",
                    "overSecondary",
                ),
                "tertiary" => (
                    "srTertiary",
                    "tertiary",
                    "tertiary",
                    0.0,
                    "overTertiary",
                    1.0,
                    "overTertiaryContainer",
                    "tertiary",
                ),
                "tertiaryfocus" => (
                    "srTertiaryFocus",
                    "overTertiaryContainer",
                    "overBackground",
                    0.0,
                    "overTertiary",
                    1.0,
                    "tertiary",
                    "overTertiaryContainer",
                ),
                "overtertiary" => (
                    "srOverTertiary",
                    "overTertiary",
                    "overTertiary",
                    0.0,
                    "tertiary",
                    1.0,
                    "tertiaryContainer",
                    "overTertiary",
                ),
                "error" => (
                    "srError",
                    "error",
                    "error",
                    0.0,
                    "overError",
                    1.0,
                    "overErrorContainer",
                    "error",
                ),
                "errorfocus" => (
                    "srErrorFocus",
                    "overBackground",
                    "overBackground",
                    0.0,
                    "overError",
                    1.0,
                    "error",
                    "overErrorContainer",
                ),
                "overerror" => (
                    "srOverError",
                    "overError",
                    "overError",
                    0.0,
                    "error",
                    1.0,
                    "overErrorContainer",
                    "overError",
                ),
                "barbg" => (
                    "srBarBg",
                    "surfaceDim",
                    "surfaceBright",
                    0.0,
                    "overBackground",
                    0.0,
                    "surface",
                    "surfaceDim",
                ),
                _ => (
                    "srCommon",
                    "surface",
                    "surfaceBright",
                    0.0,
                    "overBackground",
                    1.0,
                    "background",
                    "surface",
                ),
            };

        let val = theme.and_then(|t| t.get(key));
        let str_prop = |prop: &str, def: &str| -> String {
            val.as_ref()
                .and_then(|v| v.get(prop).and_then(serde_json::Value::as_str))
                .unwrap_or(def)
                .to_owned()
        };
        let f64_prop = |prop: &str, def: f64| -> f64 {
            val.as_ref()
                .and_then(|v| v.get(prop).and_then(serde_json::Value::as_f64))
                .unwrap_or(def)
        };

        let mut gradient_stops: Vec<(String, f64)> = val
            .as_ref()
            .and_then(|v| v.get("gradient").and_then(serde_json::Value::as_array))
            .map(|arr| {
                arr.iter()
                    .take(8)
                    .filter_map(|pair| {
                        let pair = pair.as_array()?;
                        let col = self.resolve_color(pair.first()?.as_str()?);
                        let pos = pair
                            .get(1)
                            .and_then(serde_json::Value::as_f64)
                            .unwrap_or(0.0);
                        Some((col, pos.clamp(0.0, 1.0)))
                    })
                    .collect()
            })
            .unwrap_or_default();
        if gradient_stops.is_empty() {
            gradient_stops.push((self.resolve_color(def_bg), 0.0));
        }

        let (border_color, mut border_width) = val
            .as_ref()
            .and_then(|v| v.get("border").and_then(serde_json::Value::as_array))
            .map(|arr| {
                let c = arr
                    .first()
                    .and_then(serde_json::Value::as_str)
                    .map(|t| self.resolve_color(t))
                    .unwrap_or_else(|| self.resolve_color(def_border));
                let w = arr
                    .get(1)
                    .and_then(serde_json::Value::as_f64)
                    .unwrap_or(def_border_w)
                    .max(0.0);
                (c, w)
            })
            .unwrap_or_else(|| (self.resolve_color(def_border), def_border_w));

        let mut opacity = f64_prop("opacity", def_opacity).clamp(0.0, 1.0);
        let mut radius = val
            .as_ref()
            .and_then(|v| v.get("radius").and_then(serde_json::Value::as_f64));
        if is_transparent {
            opacity = 0.0;
            border_width = 0.0;
            radius = Some(0.0);
        }

        let solid_color = val
            .as_ref()
            .and_then(|v| v.get("color").and_then(serde_json::Value::as_str))
            .filter(|s| !s.is_empty())
            .map(|t| self.resolve_color(t));

        StyledRectFullConfig {
            gradient_stops,
            gradient_type: str_prop("gradientType", "linear"),
            gradient_angle: f64_prop("gradientAngle", 0.0),
            gradient_center_x: f64_prop("gradientCenterX", 0.5),
            gradient_center_y: f64_prop("gradientCenterY", 0.5),
            halftone_dot_min: f64_prop("halftoneDotMin", 0.0),
            halftone_dot_max: f64_prop("halftoneDotMax", 2.0),
            halftone_start: f64_prop("halftoneStart", 0.0),
            halftone_end: f64_prop("halftoneEnd", 1.0),
            halftone_dot_color: self.resolve_color(&str_prop("halftoneDotColor", ht_dot)),
            halftone_background_color: self
                .resolve_color(&str_prop("halftoneBackgroundColor", ht_bg)),
            border_color,
            border_width,
            solid_color,
            item_color: self.resolve_color(&str_prop("itemColor", def_item)),
            opacity,
            radius,
        }
    }

    pub fn sr_item(&self, variant: &str) -> String {
        // `Config.resolveColor(getStyledRectConfig(variant).itemColor)`.
        // The variant→key map mirrors `Styling.getStyledRectConfig` cases;
        // `default_tok` is each `sr*` object's `itemColor` default from
        let (key, default_tok) = match variant {
            "transparent" | "bg" => ("srBg", "overBackground"),
            "popup" => ("srPopup", "overBackground"),
            "internalbg" => ("srInternalBg", "overBackground"),
            "pane" => ("srPane", "overBackground"),
            "common" => ("srCommon", "overBackground"),
            "focus" => ("srFocus", "overBackground"),
            "primary" => ("srPrimary", "overPrimary"),
            "primaryfocus" => ("srPrimaryFocus", "overPrimary"),
            "overprimary" => ("srOverPrimary", "primary"),
            "secondary" => ("srSecondary", "overSecondary"),
            "secondaryfocus" => ("srSecondaryFocus", "overSecondary"),
            "oversecondary" => ("srOverSecondary", "secondary"),
            "tertiary" => ("srTertiary", "overTertiary"),
            "tertiaryfocus" => ("srTertiaryFocus", "overTertiary"),
            "overtertiary" => ("srOverTertiary", "tertiary"),
            "error" => ("srError", "overError"),
            "errorfocus" => ("srErrorFocus", "overError"),
            "overerror" => ("srOverError", "error"),
            // alias accepted by `WavyLine::resolve_rgb`'s token list.
            "barbg" | "barBg" => ("srBarBg", "overBackground"),
            _ => (variant, "overBackground"),
        };
        crate::shell::config::WiredConfig::qml_theme_value(key)
            .and_then(|v| {
                v.get("itemColor")
                    .and_then(serde_json::Value::as_str)
                    .map(str::to_owned)
            })
            .map(|tok| self.resolve_color(&tok))
            .unwrap_or_else(|| self.resolve_color(default_tok))
    }

    pub(super) fn luminance(&self, color: &str) -> f64 {
        let (r, g, b) = parse_hex_rgb(color);
        0.2126 * r + 0.7152 * g + 0.0722 * b
    }

    pub(super) fn apply_light_fallback(&mut self) {
        // A light Matugen cache already has a light background. This path is
        // only for systems without Matugen: use the inverse roles shipped in
        // the current palette and derive the surface ladder locally.
        let dark_primary = self.primary.clone();
        let light_surface = self.inverse_surface.clone();
        let surface = blend_hex(&light_surface, "#ffffff", 0.04);
        self.background = light_surface.clone();
        self.surface = surface.clone();
        self.surface_dim = blend_hex(&light_surface, "#000000", 0.04);
        self.surface_container_lowest = blend_hex(&light_surface, "#ffffff", 0.08);
        self.surface_container_low = blend_hex(&light_surface, "#ffffff", 0.02);
        self.surface_container = blend_hex(&light_surface, "#000000", 0.025);
        self.surface_container_high = blend_hex(&light_surface, "#000000", 0.06);
        self.surface_container_highest = blend_hex(&light_surface, "#000000", 0.09);
        self.surface_bright = blend_hex(&light_surface, "#ffffff", 0.12);
        self.over_background = ensure_wcag_contrast(&self.background, &self.inverse_on_surface);
        self.over_surface = ensure_wcag_contrast(&self.surface, &self.inverse_on_surface);
        self.over_surface_variant = self.outline.clone();
        self.outline_variant = self.outline.clone();
        self.primary = self.inverse_primary.clone();
        self.over_primary = ensure_wcag_contrast(&self.primary, &dark_primary);
        self.primary_container = blend_hex(&self.primary, "#ffffff", 0.78);
        self.over_primary_container = ensure_wcag_contrast(&self.primary_container, "#111114");
        self.secondary = self.secondary_fixed.clone();
        self.secondary_container = blend_hex(&self.secondary_fixed, "#ffffff", 0.72);
        self.over_secondary_container = ensure_wcag_contrast(&self.secondary_container, "#111114");
        self.tertiary = self.tertiary_fixed.clone();
        self.tertiary_container = blend_hex(&self.tertiary_fixed, "#ffffff", 0.72);
        self.over_tertiary_container = ensure_wcag_contrast(&self.tertiary_container, "#111114");
        self.over_secondary = ensure_wcag_contrast(
            &self.secondary,
            if self.luminance(&self.secondary) > 0.5 {
                &self.inverse_on_surface
            } else {
                "#ffffff"
            },
        );
        self.over_tertiary = ensure_wcag_contrast(
            &self.tertiary,
            if self.luminance(&self.tertiary) > 0.5 {
                &self.inverse_on_surface
            } else {
                "#ffffff"
            },
        );
        // Flip harmonized Material custom containers to light-mode pastel equivalents
        // so light presets (e.g. Frutiger Aero/Aqua) never inherit dark-mode #5100ce/#00522c.
        let light_container = |src: &str, fallback: &str| {
            let base = if src.trim().is_empty() { fallback } else { src };
            blend_hex(base, "#ffffff", 0.74)
        };
        if self.luminance(&self.blue_container) < 0.4 {
            self.blue_container = light_container(&self.blue_source, "#3b82f6");
            self.over_blue_container = ensure_wcag_contrast(&self.blue_container, "#0b2545");
        }
        if self.luminance(&self.green_container) < 0.4 {
            self.green_container = light_container(&self.green_source, "#22c55e");
            self.over_green_container = ensure_wcag_contrast(&self.green_container, "#052e16");
        }
        if self.luminance(&self.cyan_container) < 0.4 {
            self.cyan_container = light_container(&self.cyan_source, "#06b6d4");
            self.over_cyan_container = ensure_wcag_contrast(&self.cyan_container, "#083344");
        }
        if self.luminance(&self.red_container) < 0.4 {
            self.red_container = light_container(&self.red_source, "#ef4444");
            self.over_red_container = ensure_wcag_contrast(&self.red_container, "#450a0a");
        }
        if self.luminance(&self.yellow_container) < 0.4 {
            self.yellow_container = light_container(&self.yellow_source, "#eab308");
            self.over_yellow_container = ensure_wcag_contrast(&self.yellow_container, "#422006");
        }
        self.error = "#ba1a1a".into();
        self.over_error = "#ffffff".into();
        self.error_container = "#ffdad6".into();
        self.over_error_container = "#410002".into();
        self.primary_fixed_dim = blend_hex(&self.primary_fixed, "#000000", 0.14);
        self.secondary_fixed_dim = blend_hex(&self.secondary_fixed, "#000000", 0.14);
        self.tertiary_fixed_dim = blend_hex(&self.tertiary_fixed, "#000000", 0.14);
    }
}

fn relative_luminance(hex: &str) -> f64 {
    let (r, g, b) = parse_hex_rgb(hex);
    let lin = |c: f64| {
        if c <= 0.03928 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * lin(r) + 0.7152 * lin(g) + 0.0722 * lin(b)
}

pub fn wcag_contrast_ratio(fg: &str, bg: &str) -> f64 {
    let l1 = relative_luminance(fg);
    let l2 = relative_luminance(bg);
    let (hi, lo) = if l1 >= l2 { (l1, l2) } else { (l2, l1) };
    (hi + 0.05) / (lo + 0.05)
}

fn ensure_wcag_contrast(bg: &str, preferred_fg: &str) -> String {
    if wcag_contrast_ratio(preferred_fg, bg) >= 4.5 {
        return preferred_fg.to_string();
    }
    let dark = "#111114";
    let light = "#ffffff";
    if wcag_contrast_ratio(dark, bg) >= wcag_contrast_ratio(light, bg) {
        dark.to_string()
    } else {
        light.to_string()
    }
}

pub(super) fn blend_hex(from: &str, to: &str, amount: f64) -> String {
    let (fr, fg, fb) = parse_hex_rgb(from);
    let (tr, tg, tb) = parse_hex_rgb(to);
    let t = amount.clamp(0.0, 1.0);
    format!(
        "#{:02x}{:02x}{:02x}",
        ((fr + (tr - fr) * t) * 255.0).round() as u8,
        ((fg + (tg - fg) * t) * 255.0).round() as u8,
        ((fb + (tb - fb) * t) * 255.0).round() as u8
    )
}

pub fn styling_radius(delta: i32) -> f64 {
    let roundness = crate::shell::config::WiredConfig::qml_theme_integer("roundness", 16);
    if roundness > 0 {
        f64::from((roundness + delta).max(0))
    } else {
        0.0
    }
}

pub fn parse_hex_rgb(hex: &str) -> (f64, f64, f64) {
    let (r, g, b, _) = parse_hex_rgba(hex);
    (r, g, b)
}

pub fn parse_hex_rgba(hex: &str) -> (f64, f64, f64, f64) {
    let s = hex.trim();
    if let Some(inner) = s
        .strip_prefix("rgba(")
        .or_else(|| s.strip_prefix("rgb("))
        .and_then(|v| v.strip_suffix(')'))
    {
        let parts: Vec<f64> = inner
            .split(',')
            .filter_map(|p| p.trim().parse::<f64>().ok())
            .collect();
        if parts.len() >= 3 {
            let r = (parts[0] / 255.0).clamp(0.0, 1.0);
            let g = (parts[1] / 255.0).clamp(0.0, 1.0);
            let b = (parts[2] / 255.0).clamp(0.0, 1.0);
            let a = parts.get(3).copied().unwrap_or(1.0).clamp(0.0, 1.0);
            return (r, g, b, a);
        }
    }
    let clean = s.trim_start_matches('#');
    if clean.len() == 8
        && let (Ok(a), Ok(r), Ok(g), Ok(b)) = (
            u8::from_str_radix(&clean[0..2], 16),
            u8::from_str_radix(&clean[2..4], 16),
            u8::from_str_radix(&clean[4..6], 16),
            u8::from_str_radix(&clean[6..8], 16),
        )
    {
        return (
            r as f64 / 255.0,
            g as f64 / 255.0,
            b as f64 / 255.0,
            a as f64 / 255.0,
        );
    }
    if clean.len() >= 6
        && let (Ok(r), Ok(g), Ok(b)) = (
            u8::from_str_radix(&clean[0..2], 16),
            u8::from_str_radix(&clean[2..4], 16),
            u8::from_str_radix(&clean[4..6], 16),
        )
    {
        return (r as f64 / 255.0, g as f64 / 255.0, b as f64 / 255.0, 1.0);
    }
    (0.082, 0.071, 0.090, 1.0)
}

static THEME_EPOCH: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

pub fn current_theme_epoch() -> u64 {
    THEME_EPOCH.load(std::sync::atomic::Ordering::Relaxed)
}

pub fn bump_theme_epoch() -> u64 {
    THEME_EPOCH.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1
}

/// Converts a `StyledRectFullConfig` to a GTK4 CSS `background` value preserving
/// multi-stop linear/radial gradients, halftone dot textures, and opacity.
pub fn styled_rect_to_css_background(cfg: &StyledRectFullConfig) -> String {
    let op = cfg.opacity.clamp(0.0, 1.0);
    let fmt_rgba = |color: &str, alpha_mul: f64| -> String {
        let (r, g, b, a) = parse_hex_rgba(color);
        let eff_a = (a * alpha_mul).clamp(0.0, 1.0);
        if eff_a >= 0.999 {
            format!(
                "#{:02x}{:02x}{:02x}",
                (r * 255.0).round() as u8,
                (g * 255.0).round() as u8,
                (b * 255.0).round() as u8
            )
        } else {
            format!(
                "rgba({}, {}, {}, {:.3})",
                (r * 255.0).round() as u8,
                (g * 255.0).round() as u8,
                (b * 255.0).round() as u8,
                eff_a
            )
        }
    };
    let single = cfg.gradient_stops.len() == 1;
    let is_lin_or_rad = matches!(cfg.gradient_type.as_str(), "linear" | "radial");
    if is_lin_or_rad && !single && cfg.gradient_stops.len() >= 2 {
        let mut stops: Vec<(String, f64)> = cfg.gradient_stops.iter().take(8).cloned().collect();
        stops.sort_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal));
        let stop_str = stops
            .iter()
            .map(|(c, p)| format!("{} {:.1}%", fmt_rgba(c, op), p.clamp(0.0, 1.0) * 100.0))
            .collect::<Vec<_>>()
            .join(", ");
        if cfg.gradient_type == "linear" {
            let css_deg = (180.0 - cfg.gradient_angle).rem_euclid(360.0);
            return format!("linear-gradient({css_deg:.1}deg, {stop_str})");
        }
        let cx = (cfg.gradient_center_x * 100.0).clamp(0.0, 100.0);
        let cy = (cfg.gradient_center_y * 100.0).clamp(0.0, 100.0);
        return format!("radial-gradient(circle at {cx:.1}% {cy:.1}%, {stop_str})");
    }
    if cfg.gradient_type == "halftone" {
        let bg = fmt_rgba(&cfg.halftone_background_color, op);
        let dot = fmt_rgba(&cfg.halftone_dot_color, op);
        let cell = (cfg.halftone_dot_max.max(1.5) * 2.5).clamp(4.0, 24.0);
        let r = (cfg.halftone_dot_max.max(0.75) * 0.65).clamp(0.8, cell * 0.45);
        return format!(
            "radial-gradient(circle, {dot} {r:.1}px, transparent {:.1}px) 0 0 / {cell:.1}px {cell:.1}px repeat, {bg}",
            r + 0.6
        );
    }
    if single
        && is_lin_or_rad
        && let Some((c, _)) = cfg.gradient_stops.first()
    {
        return fmt_rgba(c, op);
    }
    if let Some(col) = cfg.solid_color.as_deref()
        && !matches!(cfg.gradient_type.as_str(), "linear" | "radial" | "halftone")
    {
        return fmt_rgba(col, op);
    }
    "transparent".to_owned()
}
