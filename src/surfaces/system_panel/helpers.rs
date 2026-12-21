//! Helpers de UI: fuentes, markup Pango, labels, separador y rect redondeado.

use super::*;

// no cambiar los call sites.
pub(super) use crate::surfaces::text_common::{
    PHOSPHOR_FAMILY, font_size, markup, section_header, text_label, ui_font,
};

// ── Text helpers (`Config.theme.font` / `Styling.fontSize`) ──

/// lines 387-393).
pub(super) fn section_header_plain(text: &str) -> Label {
    let label = text_label(
        text,
        &ui_font(),
        font_size(-1),
        Some(500),
        &theme_common::resolve_color("overSurfaceVariant"),
    );
    label.set_halign(gtk4::Align::Start);
    label
}

/// Description text (`fontSize(-2)` overSurfaceVariant at 0.7 opacity;
pub(super) fn description_label(text: &str, wrap: bool) -> Label {
    let label = text_label(
        text,
        &ui_font(),
        font_size(-2),
        None,
        &theme_common::resolve_color("overSurfaceVariant"),
    );
    label.set_halign(gtk4::Align::Start);
    label.set_xalign(0.0);
    if wrap {
        label.set_wrap(true);
    }
    label.set_opacity(0.7);
    label
}

/// `Colors.surfaceBright`, no radius.
pub(super) fn listener_separator() -> DrawingArea {
    let sep = DrawingArea::new();
    sep.set_size_request(-1, 1);
    sep.set_hexpand(true);
    sep.set_draw_func(|_, cr, w, h| {
        let pal = ThemePalette::load();
        let (r, g, b) = parse_hex_rgb(&pal.surface_bright);
        cr.set_source_rgb(r, g, b);
        cr.rectangle(0.0, 0.0, f64::from(w), f64::from(h));
        let _ = cr.fill();
    });
    sep
}

/// Cairo rounded-rect fill (checkbox states — `BindsPanel` convention).
pub(super) fn rounded_rect_fill(
    cr: &gtk4::cairo::Context,
    w: f64,
    h: f64,
    radius: f64,
    rgb: (f64, f64, f64),
    opacity: f64,
) {
    let r = radius.clamp(0.0, (w.min(h)) / 2.0);
    cr.set_source_rgba(rgb.0, rgb.1, rgb.2, opacity);
    let d = std::f64::consts::PI / 180.0;
    cr.new_sub_path();
    cr.arc(w - r, r, r, -90.0 * d, 0.0 * d);
    cr.arc(w - r, h - r, r, 0.0 * d, 90.0 * d);
    cr.arc(r, h - r, r, 90.0 * d, 180.0 * d);
    cr.arc(r, r, r, 180.0 * d, 270.0 * d);
    cr.close_path();
    let _ = cr.fill();
}
