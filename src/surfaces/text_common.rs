//! Helpers de texto compartidos por las superficies: fuentes y markup Pango
//! desde `Config.theme` (`Config.theme.font` / `Styling.fontSize`), labels y
//! cabeceras de sección.
//!
//! `text_label`/`section_header` estaban definidos de forma idéntica en
//! system_panel, shell_panel, compositor_panel, notes_tab, mods_panel,
//! paquete a paquete). Los call sites no cambian: cada paquete reexporta lo
//! que usa con `pub(super) use` / `use`.
//!
//! Variantes con sanitización de familia (theme_panel con fallback,
//! filter_bar/scheme_selector sin él) viven en cada paquete y llaman a
//! [`sanitize_family`] o a [`markup`]/[`text_label`] pasando la familia.

use crate::shell::config::WiredConfig;
use crate::surfaces::theme_common;
use gtk4::Label;
use gtk4::glib;
use gtk4::prelude::*;

pub(crate) const PHOSPHOR_FAMILY: &str = "Phosphor-Bold";

/// Sin sanitizar: para familias sanitizadas usa [`sanitize_family`] en el
/// paquete (theme_panel/filter_bar/scheme_selector).
pub(crate) fn ui_font() -> String {
    WiredConfig::qml_theme_string("font", "Roboto Condensed")
}

/// `Config.theme.monoFont` (default "Iosevka Nerd Font Mono").
pub(crate) fn mono_font() -> String {
    WiredConfig::qml_theme_string("monoFont", "Iosevka Nerd Font Mono")
}

/// `Styling.fontSize(offset)` — `max(Config.theme.fontSize + offset, 8)`.
pub(crate) fn font_size(offset: i32) -> i32 {
    (WiredConfig::qml_theme_integer("fontSize", 14) + offset).max(8)
}

/// `Styling.monoFontSize(offset)`.
pub(crate) fn mono_font_size(offset: i32) -> i32 {
    (WiredConfig::qml_theme_integer("monoFontSize", 14) + offset).max(8)
}

/// Filtra a caracteres seguros para CSS/markup (alfanuméricos, espacio y
/// guion). Sin trim ni fallback: theme_panel tiene su propia variante más
/// estricta.
pub(crate) fn sanitize_family(family: &str) -> String {
    family
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == ' ' || *c == '-')
        .collect()
}

/// `<span font_desc='Family Npx' [font_weight='W'] foreground="color">` con
/// el texto escapado.
pub(crate) fn markup(
    text: &str,
    family: &str,
    px: i32,
    weight: Option<i32>,
    color: &str,
) -> String {
    let mut attrs = format!("font_desc='{family} {px}px'");
    if let Some(weight) = weight {
        attrs.push_str(&format!(" font_weight='{weight}'"));
    }
    format!(
        "<span {attrs} foreground=\"{color}\">{}</span>",
        glib::markup_escape_text(text)
    )
}

/// Label con markup Pango (familia/tamaño/peso/color recalculados en cada
pub(crate) fn text_label(
    text: &str,
    family: &str,
    px: i32,
    weight: Option<i32>,
    color: &str,
) -> Label {
    let label = Label::new(None);
    label.set_markup(&markup(text, family, px, weight, color));
    label
}

/// [`span_markup`] con la familia de [`ui_font`].
pub(crate) fn span_markup(text: &str, px: i32, weight: Option<i32>, color: &str) -> String {
    markup(text, &ui_font(), px, weight, color)
}

/// [`text_label`] con la familia de [`ui_font`].
pub(crate) fn markup_label(text: &str, px: i32, weight: Option<i32>, color: &str) -> Label {
    text_label(text, &ui_font(), px, weight, color)
}

/// Label mono (`Config.theme.monoFont`; valores de archivo / texto mono).
pub(crate) fn mono_label(text: &str, px: i32, weight: Option<i32>, color: &str) -> Label {
    text_label(text, &mono_font(), px, weight, color)
}

/// Cabecera de sección con familia explícita (theme_panel pasa su familia
/// sanitizada).
pub(crate) fn section_header_with(text: &str, family: &str) -> Label {
    let label = text_label(
        text,
        family,
        font_size(-1),
        Some(500),
        &theme_common::resolve_color("overSurfaceVariant"),
    );
    label.set_halign(gtk4::Align::Start);
    label.set_margin_bottom(-4);
    label
}

/// Section header (`fontSize(-1)`, Medium, overSurfaceVariant, -4 bottom).
pub(crate) fn section_header(text: &str) -> Label {
    section_header_with(text, &ui_font())
}
