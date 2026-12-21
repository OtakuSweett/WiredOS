//! Helpers de UI del shell panel: fuente Phosphor, tamaños, markup Pango,
//! etiquetas de texto, cabeceras de sección y separadores.

use super::*;

// no cambiar los call sites.
pub(super) use crate::surfaces::text_common::{
    PHOSPHOR_FAMILY, font_size, markup, section_header, text_label, ui_font,
};

// ── Separator ──

pub(super) fn separator() -> DrawingArea {
    let sep = DrawingArea::new();
    sep.set_size_request(-1, 2);
    sep.set_hexpand(true);
    sep.set_draw_func(|_, cr, w, h| {
        let pal = crate::theme::ThemePalette::load();
        let (r, g, b) = crate::theme::parse_hex_rgb(&pal.over_background);
        crate::surfaces::network::wifi::rounded_rect(
            cr,
            0.0,
            0.0,
            f64::from(w),
            f64::from(h),
            crate::theme::styling_radius(0),
        );
        cr.set_source_rgba(r, g, b, 0.1);
        let _ = cr.fill();
    });
    sep
}
