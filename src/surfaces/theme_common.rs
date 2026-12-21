//! (settings section 4) and its `VariantEditor` / `GradientStopsEditor` /
//! `ColorPickerView` / `ColorButton` dependencies.
//!
//! Config writes go through `WiredConfig::set_qml_theme_value` (theme.json)
//! after `GlobalStates::mark_theme_changed_at` snapshots the pre-edit state —
//! the Rust counterpart of `Config.theme.* = value` plus
//! `GlobalStates.markThemeChanged()`, including the discard/apply rollback
//! `src/global_states.rs`).

use crate::shell::config::WiredConfig;
use crate::shell::global_states::GlobalStatesCoordinator;
use crate::theme::{ThemePalette, parse_hex_rgb};
use gtk4::DrawingArea;
use gtk4::prelude::*;
use serde_json::{Map, Value};
use std::rc::Rc;

pub type StopList = Vec<(String, f64)>;
/// Colour selection callback (`ColorPickerView.colorSelected`).
pub type ColorSelected = Rc<dyn Fn(String)>;
/// Colour picker opener — `(currentColor, dialogTitle, onSelected)`; the
/// parent owns the picker and routes the selection back via `onSelected`.
pub type PickerOpener = Rc<dyn Fn(String, String, ColorSelected)>;

/// `Math.round` parity (round half away from zero) → `i64`, for bounded UI
/// values (percentages, angles, offsets): the rounded result always fits.
#[allow(clippy::cast_possible_truncation)]
pub(crate) fn round_i64(value: f64) -> i64 {
    value.round() as i64
}

/// Non-negative `i32` state index → `usize` list position (validated
pub(crate) fn list_index(index: i32) -> usize {
    usize::try_from(index).unwrap_or(0)
}

/// Bounded `usize` length/position → `i32` state value (stop lists and
/// variant tags never approach `i32::MAX`).
pub(crate) fn state_index(len: usize) -> i32 {
    i32::try_from(len).unwrap_or(i32::MAX)
}

/// Bounded `i64` UI value → `f64` (slider positions, angles): UI magnitudes
/// stay far below 2^53, so the conversion is exact in practice.
#[allow(clippy::cast_precision_loss)]
pub(crate) fn f64_from_i64(value: i64) -> f64 {
    value as f64
}

/// Normalised 0.0–1.0 `f64` colour component → `f32` (`gdk::RGBA`). The
/// bounded range means the conversion cannot overflow or lose sign.
#[allow(clippy::cast_possible_truncation)]
pub(crate) fn f32_from_unit(value: f64) -> f32 {
    value as f32
}

pub fn available_color_names() -> &'static [&'static str] {
    &[
        "background",
        "surface",
        "surfaceBright",
        "surfaceContainer",
        "surfaceContainerHigh",
        "surfaceContainerHighest",
        "surfaceContainerLow",
        "surfaceContainerLowest",
        "surfaceDim",
        "surfaceTint",
        "surfaceVariant",
        "primary",
        "primaryContainer",
        "primaryFixed",
        "primaryFixedDim",
        "secondary",
        "secondaryContainer",
        "secondaryFixed",
        "secondaryFixedDim",
        "tertiary",
        "tertiaryContainer",
        "tertiaryFixed",
        "tertiaryFixedDim",
        "error",
        "errorContainer",
        "overBackground",
        "overSurface",
        "overSurfaceVariant",
        "overPrimary",
        "overPrimaryContainer",
        "overPrimaryFixed",
        "overPrimaryFixedVariant",
        "overSecondary",
        "overSecondaryContainer",
        "overSecondaryFixed",
        "overSecondaryFixedVariant",
        "overTertiary",
        "overTertiaryContainer",
        "overTertiaryFixed",
        "overTertiaryFixedVariant",
        "overError",
        "overErrorContainer",
        "outline",
        "outlineVariant",
        "inversePrimary",
        "inverseSurface",
        "inverseOnSurface",
        "shadow",
        "scrim",
        "blue",
        "blueContainer",
        "overBlue",
        "overBlueContainer",
        "lightBlue",
        "cyan",
        "cyanContainer",
        "overCyan",
        "overCyanContainer",
        "lightCyan",
        "green",
        "greenContainer",
        "overGreen",
        "overGreenContainer",
        "lightGreen",
        "magenta",
        "magentaContainer",
        "overMagenta",
        "overMagentaContainer",
        "lightMagenta",
        "red",
        "redContainer",
        "overRed",
        "overRedContainer",
        "lightRed",
        "yellow",
        "yellowContainer",
        "overYellow",
        "overYellowContainer",
        "lightYellow",
        "white",
        "whiteContainer",
        "overWhite",
        "overWhiteContainer",
    ]
}

/// `Config.resolveColor(tokenOrHex)` — token → hex, `#RRGGBB` passthrough.
pub fn resolve_color(token_or_hex: &str) -> String {
    ThemePalette::load().resolve_color(token_or_hex)
}

/// `Styling.srItem(name)` — resolved `sr*` variant colour.
pub fn sr_item(name: &str) -> String {
    ThemePalette::load().sr_item(name)
}

pub fn sr_name_to_id(sr_name: &str) -> String {
    sr_name.get(2..).unwrap_or(sr_name).to_lowercase()
}

pub fn variant_to_sr_name(variant_id: &str) -> String {
    let mut chars = variant_id.chars();
    match chars.next() {
        Some(first) => {
            let mut name = String::from("sr");
            name.extend(first.to_uppercase());
            name.push_str(chars.as_str());
            name
        }
        None => "sr".to_string(),
    }
}

pub fn read_theme_object() -> Map<String, Value> {
    let Some(dir) = WiredConfig::qml_config_dir() else {
        return Map::new();
    };
    WiredConfig::read_qml_module_object_at(&dir, "theme")
}

/// case-insensitive fallback over the whole theme object.
pub fn read_variant_config(variant_id: &str) -> Option<Map<String, Value>> {
    let theme = read_theme_object();
    let sr_name = variant_to_sr_name(variant_id);
    if let Some(obj) = theme.get(&sr_name).and_then(Value::as_object) {
        return Some(obj.clone());
    }
    theme
        .into_iter()
        .find(|(key, val)| key.to_lowercase() == sr_name.to_lowercase() && val.is_object())
        .and_then(|(_, val)| val.as_object().cloned())
}

/// of the variant object back to theme.json.
pub fn write_variant_prop(variant_id: &str, prop: &str, value: Value) -> bool {
    let Some(mut cfg) = read_variant_config(variant_id) else {
        return false;
    };
    mark_theme_changed();
    cfg.insert((*prop).to_string(), value);
    WiredConfig::set_qml_theme_value(&variant_to_sr_name(variant_id), Value::Object(cfg)).is_ok()
}

/// `GlobalStates.markThemeChanged()` — snapshot + pause auto-save.
pub fn mark_theme_changed() {
    let Some(dir) = WiredConfig::qml_config_dir() else {
        return;
    };
    GlobalStatesCoordinator::shared()
        .state()
        .borrow_mut()
        .mark_theme_changed_at(&dir);
}

/// `GlobalStates.themeHasChanges`.
pub fn theme_has_changes() -> bool {
    GlobalStatesCoordinator::shared()
        .state()
        .borrow()
        .theme_has_changes
}

/// `GlobalStates.applyThemeChanges()` — flush the paused auto-save.
pub fn apply_theme_changes() {
    let Some(dir) = WiredConfig::qml_config_dir() else {
        return;
    };
    let _ = GlobalStatesCoordinator::shared()
        .state()
        .borrow_mut()
        .apply_theme_changes_at(&dir);
}

/// `GlobalStates.discardThemeChanges()` — restore the pre-edit snapshot.
pub fn discard_theme_changes() {
    let Some(dir) = WiredConfig::qml_config_dir() else {
        return;
    };
    let _ = GlobalStatesCoordinator::shared()
        .state()
        .borrow_mut()
        .discard_theme_changes_at(&dir);
}

/// Write one simple theme property after snapshotting (`Config.theme.X = v`
/// + `GlobalStates.markThemeChanged()`).
pub fn write_simple_prop(key: &str, value: Value) {
    mark_theme_changed();
    let _ = WiredConfig::set_qml_theme_value(key, value);
}

const VARIANT_KEY_MAP: &[(&str, &str)] = &[
    ("bg", "srBg"),
    ("internalbg", "srInternalBg"),
    ("barbg", "srBarBg"),
    ("pane", "srPane"),
    ("common", "srCommon"),
    ("focus", "srFocus"),
    ("primary", "srPrimary"),
    ("primaryfocus", "srPrimaryFocus"),
    ("overprimary", "srOverPrimary"),
    ("secondary", "srSecondary"),
    ("secondaryfocus", "srSecondaryFocus"),
    ("oversecondary", "srOverSecondary"),
    ("tertiary", "srTertiary"),
    ("tertiaryfocus", "srTertiaryFocus"),
    ("overtertiary", "srOverTertiary"),
    ("error", "srError"),
    ("errorfocus", "srErrorFocus"),
    ("overerror", "srOverError"),
];

/// `config/defaults/theme.js` — per-variant default gradient (the reset
/// target of `GradientStopsEditor`; fallback `srCommon`, then
/// `[["surface", 0.0]]`).
pub fn default_gradient(variant_id: &str) -> Vec<(String, f64)> {
    let key = VARIANT_KEY_MAP
        .iter()
        .find(|(id, _)| *id == variant_id)
        .map_or("srCommon", |(_, name)| *name);
    let gradient: &[(&str, f64)] = match key {
        "srBg" | "srPopup" | "srInternalBg" => &[("background", 0.0)],
        "srBarBg" => &[("surfaceDim", 0.0)],
        "srFocus" => &[("surfaceBright", 0.0)],
        "srPrimary" => &[("primary", 0.0)],
        "srPrimaryFocus" => &[("overPrimaryContainer", 0.0)],
        "srOverPrimary" => &[("overPrimary", 0.0)],
        "srSecondary" => &[("secondary", 0.0)],
        "srSecondaryFocus" => &[("overSecondaryContainer", 0.0)],
        "srOverSecondary" => &[("overSecondary", 0.0)],
        "srTertiary" => &[("tertiary", 0.0)],
        "srTertiaryFocus" => &[("overTertiaryContainer", 0.0)],
        "srOverTertiary" => &[("overTertiary", 0.0)],
        "srError" => &[("error", 0.0)],
        "srErrorFocus" => &[("overBackground", 0.0)],
        "srOverError" => &[("overError", 0.0)],
        // `"srPane"` / `"srCommon"` and any unknown key: `surface`.
        _ => &[("surface", 0.0)],
    };
    gradient
        .iter()
        .map(|(color, pos)| ((*color).to_string(), *pos))
        .collect()
}

/// theme.json as `(id, label)`; the label falls back to the property name
/// without the `sr` prefix (`srBg` → `Bg`). `serde_json`'s `Map` is a
/// `BTreeMap`, and theme.json on disk is already alphabetically ordered, so
pub fn all_variants() -> Vec<(String, String)> {
    read_theme_object()
        .into_iter()
        .filter(|(key, value)| key.starts_with("sr") && value.is_object())
        .map(|(key, value)| {
            let label = value
                .get("label")
                .and_then(Value::as_str)
                .filter(|label| !label.is_empty())
                .map_or_else(
                    || key.get(2..).unwrap_or(key.as_str()).to_string(),
                    str::to_owned,
                );
            (sr_name_to_id(&key), label)
        })
        .collect()
}

/// itself as fallback.
pub fn get_variant_label(variants: &[(String, String)], variant_id: &str) -> String {
    variants
        .iter()
        .find(|(id, _)| id == variant_id)
        .map_or(variant_id.to_string(), |(_, label)| label.clone())
}

pub fn expand_tilde(path: &str) -> String {
    if path.is_empty() || !path.starts_with('~') {
        return path.to_string();
    }
    let home = crate::shared::paths::home_dir()
        .to_string_lossy()
        .into_owned();
    if path == "~" {
        return home;
    }
    if let Some(rest) = path.strip_prefix("~/") {
        return format!("{home}/{rest}");
    }
    path.to_string()
}

/// and `border.width` — colour preview (shared by `ColorButton`,
/// `ColorPickerView`, `VariantEditor`, `GradientStopsEditor` and the shadow
/// colour row).
// Bounded UI dimensions (20–40 px): `size.round()` never exceeds `i32`.
#[allow(clippy::cast_possible_truncation)]
pub fn color_swatch(
    size: f64,
    radius: f64,
    color: &str,
    border_width: f64,
    border_color: &str,
) -> DrawingArea {
    let color = color.to_string();
    color_swatch_dyn(
        size,
        radius,
        Rc::new(move || color.clone()),
        border_width,
        border_color,
    )
}

/// Dynamic variant — the fill colour is re-read on every paint (used by the
/// persistent `ColorPickerView` swatch, which updates in place).
// Bounded UI dimensions (20–40 px): `size.round()` never exceeds `i32`.
#[allow(clippy::cast_possible_truncation)]
pub fn color_swatch_dyn(
    size: f64,
    radius: f64,
    get_color: Rc<dyn Fn() -> String>,
    border_width: f64,
    border_color: &str,
) -> DrawingArea {
    let area = DrawingArea::new();
    area.set_content_width(size.round() as i32);
    area.set_content_height(size.round() as i32);
    let border = resolve_color(border_color);
    area.set_draw_func(move |_, cr, w, h| {
        let wf = f64::from(w);
        let hf = f64::from(h);
        let (r, g, b) = parse_hex_rgb(&resolve_color(&get_color()));
        crate::surfaces::network::wifi::rounded_rect(cr, 0.0, 0.0, wf, hf, radius);
        cr.set_source_rgb(r, g, b);
        let _ = cr.fill_preserve();
        if border_width > 0.0 {
            let (br, bg, bb) = parse_hex_rgb(&border);
            let inset = border_width * 0.5;
            crate::surfaces::network::wifi::rounded_rect(
                cr,
                inset,
                inset,
                (wf - border_width).max(0.0),
                (hf - border_width).max(0.0),
                (radius - inset).max(0.0),
            );
            cr.set_source_rgb(br, bg, bb);
            cr.set_line_width(border_width);
            let _ = cr.stroke();
        }
    });
    area
}

/// hex without `#`; token → resolved hex (first 6 chars); fallback `000000`.
pub fn current_hex(current_color: &str) -> String {
    if current_color.is_empty() {
        return "000000".to_string();
    }
    if let Some(hex) = current_color.strip_prefix('#') {
        return hex.to_uppercase();
    }
    let resolved = resolve_color(current_color);
    let hex = resolved.trim_start_matches('#');
    let hex: String = hex.chars().take(6).collect();
    if hex.is_empty() {
        "000000".to_string()
    } else {
        hex.to_uppercase()
    }
}

#[cfg(test)]
#[path = "../../test/surfaces/theme_common/tests.rs"]
mod tests;
