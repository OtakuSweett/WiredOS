use super::*;

// no cambiar los call sites.
pub(super) use crate::surfaces::text_common::{
    PHOSPHOR_FAMILY, font_size, markup, mono_font, text_label, ui_font,
};

/// Vertical: 2px wide, fills height; horizontal: 2px tall, fills width.
pub(super) fn separator(vert: bool) -> DrawingArea {
    let area = DrawingArea::new();
    let (r, g, b) = parse_hex_rgb(&theme_common::resolve_color("overBackground"));
    if vert {
        area.set_size_request(SEPARATOR_WIDTH, -1);
        area.set_vexpand(true);
    } else {
        area.set_size_request(-1, SEPARATOR_WIDTH);
    }
    area.set_draw_func(move |_, cr, w, h| {
        cr.set_source_rgba(r, g, b, 0.1);
        cr.rectangle(0.0, 0.0, f64::from(w), f64::from(h));
        let _ = cr.fill();
    });
    area
}
