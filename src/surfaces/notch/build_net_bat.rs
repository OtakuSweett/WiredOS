use super::*;

pub(super) struct NetBatParts {
    pub net_glyph: Rc<Cell<&'static str>>,
    pub net_area: DrawingArea,
    pub bat_area: DrawingArea,
}

pub(super) fn build_net_bat(
    default_view_net_connected: &Rc<Cell<bool>>,
    default_view_bat_state: &Rc<RefCell<Option<(i32, bool)>>>,
    top_row: &Box,
) -> NetBatParts {
    let net_glyph = Rc::new(Cell::new(icons::WIFI_NONE));
    let net_area = DrawingArea::new();
    net_area.set_size_request(0, 24);
    net_area.set_valign(gtk4::Align::Center);
    net_area.set_visible(false);
    {
        let glyph_w = Rc::downgrade(&net_glyph);
        let conn_w = Rc::downgrade(default_view_net_connected);
        net_area.set_draw_func(move |_, cr, w, h| {
            let (Some(g_c), Some(c_c)) = (glyph_w.upgrade(), conn_w.upgrade()) else {
                return;
            };
            if w <= 0 || !c_c.get() {
                return;
            }
            let pal = ThemePalette::load();
            let rgb = parse_hex_rgb(&pal.primary);
            draw_phosphor_icon(
                cr,
                f64::from(w) * 0.5,
                f64::from(h) * 0.5,
                g_c.get(),
                13.0,
                0.0,
                1.0,
                rgb,
            );
        });
    }
    top_row.append(&net_area);

    let bat_area = DrawingArea::new();
    bat_area.set_size_request(
        if default_view_bat_state.borrow().is_some() {
            24
        } else {
            0
        },
        24,
    );
    bat_area.set_valign(gtk4::Align::Center);
    bat_area.set_visible(default_view_bat_state.borrow().is_some());
    {
        let bat_w = Rc::downgrade(default_view_bat_state);
        bat_area.set_draw_func(move |_, cr, w, h| {
            let Some(bat_rc) = bat_w.upgrade() else {
                return;
            };
            let Some((pct, charging)) = *bat_rc.borrow() else {
                return;
            };
            if w <= 0 {
                return;
            }
            let pal = ThemePalette::load();
            let (fill_w, border_hex, fill_hex) = default_view_battery_style(pct, charging, &pal);
            let border_rgb = parse_hex_rgb(&border_hex);
            let fill_rgb = parse_hex_rgb(&fill_hex);
            let ox = (f64::from(w) - 22.0) * 0.5;
            let oy = (f64::from(h) - 11.0) * 0.5;

            rounded_rect_corners(cr, ox, oy, 20.0, 11.0, 3.5, 3.5, 3.5, 3.5);
            cr.set_source_rgb(border_rgb.0, border_rgb.1, border_rgb.2);
            cr.set_line_width(1.2);
            let _ = cr.stroke();

            rounded_rect_corners(
                cr,
                ox + 1.5,
                oy + 1.5,
                f64::from(fill_w),
                8.0,
                2.0,
                2.0,
                2.0,
                2.0,
            );
            cr.set_source_rgb(fill_rgb.0, fill_rgb.1, fill_rgb.2);
            let _ = cr.fill();

            rounded_rect_corners(
                cr,
                ox + 20.5,
                oy + (11.0 - 4.5) * 0.5,
                1.5,
                4.5,
                0.75,
                0.75,
                0.75,
                0.75,
            );
            cr.set_source_rgb(border_rgb.0, border_rgb.1, border_rgb.2);
            let _ = cr.fill();

            if charging {
                let bolt_rgb = parse_hex_rgb(&pal.over_background);
                cr.set_source_rgb(bolt_rgb.0, bolt_rgb.1, bolt_rgb.2);
                cr.set_font_size(7.0);
                if let Ok(ext) = cr.text_extents("⚡") {
                    let tx = ox + (20.0 - ext.width()) * 0.5 - ext.x_bearing();
                    let ty = oy + (11.0 - ext.height()) * 0.5 - ext.y_bearing();
                    cr.move_to(tx, ty);
                    let _ = cr.show_text("⚡");
                }
            }
        });
    }
    top_row.append(&bat_area);

    let sep2 = Box::new(Orientation::Vertical, 0);
    sep2.add_css_class("notch-sep");
    sep2.set_valign(gtk4::Align::Center);
    top_row.append(&sep2);

    NetBatParts {
        net_glyph,
        net_area,
        bat_area,
    }
}
