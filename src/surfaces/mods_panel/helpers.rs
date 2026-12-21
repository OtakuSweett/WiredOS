//! Helpers de UI — mismos patrones que binds_panel/theme_panel: fuentes,
//! markup Pango, iconos phosphor, colores, separador y status rail.

use super::*;

// no cambiar los call sites.
pub(super) use crate::surfaces::text_common::{font_size, markup_label, mono_label, span_markup};

/// Phosphor glyph icon whose color is read from a cell at draw time.
pub(super) fn phosphor_icon(
    glyph: &str,
    px: f64,
    w: i32,
    h: i32,
    color: Rc<RefCell<String>>,
) -> DrawingArea {
    let area = DrawingArea::new();
    area.set_content_width(w);
    area.set_content_height(h);
    let glyph = glyph.to_string();
    area.set_draw_func(move |_, cr, wd, ht| {
        let rgb = parse_hex_rgb(&color.borrow());
        crate::components::draw_phosphor_icon(
            cr,
            f64::from(wd) / 2.0,
            f64::from(ht) / 2.0,
            &glyph,
            px,
            0.0,
            1.0,
            rgb,
        );
    });
    area
}

/// `ThemePalette::sr_item` ≡ `Styling.srItem(variant)`.
pub(super) fn item_color(variant: &str) -> String {
    ThemePalette::load().sr_item(variant)
}

/// (theme_panel.rs:134-153 precedent).
pub(super) fn separator() -> DrawingArea {
    let sep = DrawingArea::new();
    sep.set_size_request(-1, 2);
    sep.set_hexpand(true);
    sep.set_draw_func(|_, cr, w, h| {
        let pal = ThemePalette::load();
        let (r, g, b) = parse_hex_rgb(&pal.over_background);
        crate::surfaces::network::wifi::rounded_rect(
            cr,
            0.0,
            0.0,
            f64::from(w),
            f64::from(h),
            styling_radius(0),
        );
        cr.set_source_rgba(r, g, b, 0.1);
        let _ = cr.fill();
    });
    sep
}

/// Status rail dot (mod row :755-763): 6×6 circle, `stateColor`.
pub(super) fn status_rail(color_cell: Rc<RefCell<String>>) -> DrawingArea {
    let area = DrawingArea::new();
    area.set_content_width(6);
    area.set_content_height(6);
    area.set_valign(gtk4::Align::Center);
    area.set_draw_func(move |_, cr, _w, _h| {
        let (r, g, b) = parse_hex_rgb(&color_cell.borrow());
        cr.arc(3.0, 3.0, 3.0, 0.0, std::f64::consts::PI * 2.0);
        cr.set_source_rgb(r, g, b);
        let _ = cr.fill();
    });
    area
}
