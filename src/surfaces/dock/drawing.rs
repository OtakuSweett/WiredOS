//! Botones del dock (pin, overview, separador), iconos tintados y
//! dibujo de fondo/borde redondeado.

use super::*;

impl DockSurface {
    pub(super) fn build_separator(is_vertical: bool, icon_size: i32) -> Box {
        let sep_len = ((icon_size as f64) * 0.6).round() as i32;
        let sep = Box::new(Orientation::Vertical, 0);
        sep.add_css_class("qml-sep");
        sep.set_valign(gtk4::Align::Center);
        sep.set_halign(gtk4::Align::Center);
        if is_vertical {
            sep.set_size_request(sep_len, 2);
        } else {
            sep.set_size_request(2, sep_len);
        }
        sep
    }

    pub(super) fn build_tinted_dock_icon(icon_name: &str, icon_size: i32) -> gtk4::Image {
        let pb = if icon_name.starts_with('/') {
            gtk4::gdk_pixbuf::Pixbuf::from_file_at_scale(icon_name, icon_size, icon_size, true).ok()
        } else if let Some(display) = gdk::Display::default() {
            let theme = gtk4::IconTheme::for_display(&display);
            if theme.has_icon(icon_name) {
                let paintable = theme.lookup_icon(
                    icon_name,
                    &[],
                    icon_size,
                    1,
                    gtk4::TextDirection::None,
                    gtk4::IconLookupFlags::empty(),
                );
                paintable.file().and_then(|f| f.path()).and_then(|p| {
                    gtk4::gdk_pixbuf::Pixbuf::from_file_at_scale(&p, icon_size, icon_size, true)
                        .ok()
                })
            } else {
                None
            }
        } else {
            None
        };
        if let Some(pb) = pb {
            let tinted = crate::components::TintedImage::new(crate::components::TintedConfig {
                active: true,
                full_tint: false,
            });
            tinted.set_pixbuf(Some(&pb));
            return tinted.image;
        }
        if icon_name.starts_with('/') {
            gtk4::Image::from_file(icon_name)
        } else {
            gtk4::Image::from_icon_name(icon_name)
        }
    }

    pub(super) fn build_pin_button(state: &Rc<DockState>) -> Button {
        let btn = Button::new();
        btn.add_css_class("dock-ctrl-btn");
        btn.set_size_request(32, 32);
        btn.set_valign(gtk4::Align::Center);
        btn.set_halign(gtk4::Align::Center);
        if state.pinned.get() {
            btn.add_css_class("pinned");
        }
        btn.set_tooltip_text(Some(&if state.pinned.get() {
            i18n::t("dock.tooltip.unpin_dock")
        } else {
            i18n::t("dock.tooltip.pin_dock")
        }));

        let area = DrawingArea::new();
        area.set_size_request(32, 32);
        area.set_can_target(false);
        let anim_weak = Rc::downgrade(&state.pin_anim);
        area.set_draw_func(move |_, cr, w, h| {
            let progress = anim_weak
                .upgrade()
                .map(|a| a.borrow().progress)
                .unwrap_or(0.0);
            let palette = ThemePalette::load();
            let (bg_r, bg_g, bg_b) = parse_hex_rgb(&palette.over_background);
            let (pr_r, pr_g, pr_b) = parse_hex_rgb(&palette.over_primary);
            let r = bg_r + (pr_r - bg_r) * progress;
            let g = bg_g + (pr_g - bg_g) * progress;
            let b = bg_b + (pr_b - bg_b) * progress;
            let angle_deg = 45.0 * (1.0 - progress);

            let _ = cr.save();
            cr.translate(f64::from(w) / 2.0, f64::from(h) / 2.0);
            cr.rotate(angle_deg.to_radians());
            cr.set_source_rgba(r, g, b, 1.0);
            cr.select_font_face(
                "Phosphor-Bold",
                gtk4::cairo::FontSlant::Normal,
                gtk4::cairo::FontWeight::Bold,
            );
            cr.set_font_size(16.0);
            if let Ok(ext) = cr.text_extents(icons::PIN) {
                cr.move_to(
                    -(ext.x_bearing() + ext.width() / 2.0),
                    -(ext.y_bearing() + ext.height() / 2.0),
                );
                let _ = cr.show_text(icons::PIN);
            }
            let _ = cr.restore();
        });
        btn.set_child(Some(&area));

        let st_weak = Rc::downgrade(state);
        btn.connect_clicked(move |_| {
            let Some(st) = st_weak.upgrade() else {
                return;
            };
            st.pinned.set(!st.pinned.get());
            Self::sync_pin_visual(&st);
            Self::update_reveal(&st);
        });

        btn
    }

    pub(super) fn build_overview_button(state: &Rc<DockState>) -> Button {
        let btn = Button::new();
        btn.add_css_class("dock-ctrl-btn");
        btn.set_size_request(32, 32);
        btn.set_valign(gtk4::Align::Center);
        btn.set_halign(gtk4::Align::Center);
        btn.set_tooltip_text(Some(&i18n::t("bar.tooltip.overview")));

        let label = Label::new(Some(icons::OVERVIEW));
        label.add_css_class("dock-overview-icon");
        label.set_halign(gtk4::Align::Center);
        label.set_valign(gtk4::Align::Center);
        btn.set_child(Some(&label));

        let st_weak = Rc::downgrade(state);
        btn.connect_clicked(move |_| {
            let Some(st) = st_weak.upgrade() else {
                return;
            };
            let cb = st.on_overview.borrow().clone();
            if let Some(cb) = cb {
                cb();
            }
        });

        btn
    }
}

fn fill_rounded_rect(cr: &gtk4::cairo::Context, x: f64, y: f64, w: f64, h: f64, r: f64) {
    let r = r.min(w / 2.0).min(h / 2.0).max(0.0);
    cr.new_sub_path();
    cr.arc(x + w - r, y + r, r, -FRAC_PI_2, 0.0);
    cr.arc(x + w - r, y + h - r, r, 0.0, FRAC_PI_2);
    cr.arc(x + r, y + h - r, r, FRAC_PI_2, PI);
    cr.arc(x + r, y + r, r, PI, 1.5 * PI);
    cr.close_path();
}

pub(super) fn draw_dock_background(
    cr: &gtk4::cairo::Context,
    w: f64,
    h: f64,
    cfg: &DockVisualConfig,
) {
    if w <= 1.0 || h <= 1.0 {
        return;
    }
    let palette = ThemePalette::load();
    let (r, g, b) = parse_hex_rgb(&palette.background);
    cr.set_source_rgba(r, g, b, cfg.sr_bg_opacity);

    let full_r = cfg.full_radius() as f64;
    let cs = cfg.corner_size() as f64;

    if !cfg.is_default() || cs <= 0.0 {
        fill_rounded_rect(cr, 0.0, 0.0, w, h, full_r);
        let _ = cr.fill();
        return;
    }

    cr.new_path();
    if cfg.is_left() {
        let rr = full_r.min(w).min((h / 2.0 - cs).max(0.0));
        cr.move_to(0.0, 0.0);
        cr.arc_negative(cs, 0.0, cs, PI, FRAC_PI_2);
        if rr > 0.0 {
            cr.line_to(w - rr, cs);
            cr.arc(w - rr, cs + rr, rr, -FRAC_PI_2, 0.0);
            cr.line_to(w, h - cs - rr);
            cr.arc(w - rr, h - cs - rr, rr, 0.0, FRAC_PI_2);
        } else {
            cr.line_to(w, cs);
            cr.line_to(w, h - cs);
        }
        cr.line_to(cs, h - cs);
        cr.arc_negative(cs, h, cs, 1.5 * PI, PI);
        cr.close_path();
    } else if cfg.is_right() {
        let rr = full_r.min(w).min((h / 2.0 - cs).max(0.0));
        cr.move_to(w, 0.0);
        cr.arc(w - cs, 0.0, cs, 0.0, FRAC_PI_2);
        if rr > 0.0 {
            cr.line_to(rr, cs);
            cr.arc_negative(rr, cs + rr, rr, 1.5 * PI, PI);
            cr.line_to(0.0, h - cs - rr);
            cr.arc_negative(rr, h - cs - rr, rr, PI, FRAC_PI_2);
        } else {
            cr.line_to(0.0, cs);
            cr.line_to(0.0, h - cs);
        }
        cr.line_to(w - cs, h - cs);
        cr.arc(w - cs, h, cs, 1.5 * PI, 2.0 * PI);
        cr.close_path();
    } else {
        let rr = full_r.min((w / 2.0 - cs).max(0.0)).min(h);
        cr.move_to(0.0, h);
        cr.arc_negative(0.0, h - cs, cs, FRAC_PI_2, 0.0);
        if rr > 0.0 {
            cr.line_to(cs, rr);
            cr.arc(cs + rr, rr, rr, PI, 1.5 * PI);
            cr.line_to(w - cs - rr, 0.0);
            cr.arc(w - cs - rr, rr, rr, -FRAC_PI_2, 0.0);
        } else {
            cr.line_to(cs, 0.0);
            cr.line_to(w - cs, 0.0);
        }
        cr.line_to(w - cs, h - cs);
        cr.arc_negative(w, h - cs, cs, PI, FRAC_PI_2);
        cr.close_path();
    }
    let _ = cr.fill();
}

pub(super) fn draw_dock_outline(cr: &gtk4::cairo::Context, w: f64, h: f64, cfg: &DockVisualConfig) {
    let bw = cfg.sr_bg_border_width;
    if bw <= 0.0 || w <= 1.0 || h <= 1.0 {
        return;
    }
    let (r, g, b) = parse_hex_rgb(&cfg.sr_bg_border_color);
    cr.set_source_rgba(r, g, b, 1.0);
    cr.set_line_width(bw);
    cr.set_line_join(gtk4::cairo::LineJoin::Round);
    cr.set_line_cap(gtk4::cairo::LineCap::Butt);

    let offset = bw / 2.0;
    let full_r = cfg.full_radius() as f64;
    if !cfg.is_default() {
        fill_rounded_rect(
            cr,
            offset,
            offset,
            (w - bw).max(0.0),
            (h - bw).max(0.0),
            (full_r - offset).max(0.0),
        );
        let _ = cr.stroke();
        return;
    }

    let cs = cfg.corner_size() as f64;
    let has_fillets = cs > offset;
    let fillet_r = if has_fillets { cs - offset } else { 0.0 };
    let wall_off = if has_fillets { cs } else { offset };
    let max_r = if cfg.is_vertical() {
        (w - bw).min((h / 2.0 - wall_off).max(0.0))
    } else {
        (w / 2.0 - wall_off).max(0.0).min(h - bw)
    };
    let cr_r = (full_r - offset).clamp(0.0, max_r.max(0.0));

    cr.new_path();
    if cfg.is_left() {
        if has_fillets {
            cr.move_to(offset, offset);
            cr.arc_negative(cs, offset, fillet_r, PI, FRAC_PI_2);
        } else {
            cr.move_to(offset, offset);
        }
        let y_top = if has_fillets { cs } else { offset };
        let y_bot = if has_fillets { h - cs } else { h - offset };
        if cr_r > 0.0 {
            cr.line_to(w - cr_r - offset, y_top);
            cr.arc(w - offset - cr_r, y_top + cr_r, cr_r, -FRAC_PI_2, 0.0);
            cr.line_to(w - offset, y_bot - cr_r);
            cr.arc(w - offset - cr_r, y_bot - cr_r, cr_r, 0.0, FRAC_PI_2);
        } else {
            cr.line_to(w - offset, y_top);
            cr.line_to(w - offset, y_bot);
        }
        if has_fillets {
            cr.line_to(cs, h - cs);
            cr.arc_negative(cs, h - offset, fillet_r, 1.5 * PI, PI);
        } else {
            cr.line_to(offset, h - offset);
        }
    } else if cfg.is_right() {
        if has_fillets {
            cr.move_to(w - offset, offset);
            cr.arc(w - cs, offset, fillet_r, 0.0, FRAC_PI_2);
        } else {
            cr.move_to(w - offset, offset);
        }
        let y_top = if has_fillets { cs } else { offset };
        let y_bot = if has_fillets { h - cs } else { h - offset };
        if cr_r > 0.0 {
            cr.line_to(cr_r + offset, y_top);
            cr.arc_negative(offset + cr_r, y_top + cr_r, cr_r, 1.5 * PI, PI);
            cr.line_to(offset, y_bot - cr_r);
            cr.arc_negative(offset + cr_r, y_bot - cr_r, cr_r, PI, FRAC_PI_2);
        } else {
            cr.line_to(offset, y_top);
            cr.line_to(offset, y_bot);
        }
        if has_fillets {
            cr.line_to(w - cs, h - cs);
            cr.arc(w - cs, h - offset, fillet_r, 1.5 * PI, 2.0 * PI);
        } else {
            cr.line_to(w - offset, h - offset);
        }
    } else {
        // Default bottom dock open outline
        if has_fillets {
            cr.move_to(offset, h - offset);
            cr.arc_negative(offset, h - cs, fillet_r, FRAC_PI_2, 0.0);
        } else {
            cr.move_to(offset, h - offset);
        }
        if cr_r > 0.0 {
            cr.line_to(wall_off, offset + cr_r);
            cr.arc(wall_off + cr_r, offset + cr_r, cr_r, PI, 1.5 * PI);
            cr.line_to(w - wall_off - cr_r, offset);
            cr.arc(w - wall_off - cr_r, offset + cr_r, cr_r, -FRAC_PI_2, 0.0);
        } else {
            cr.line_to(wall_off, offset);
            cr.line_to(w - wall_off, offset);
        }
        if has_fillets {
            cr.line_to(w - cs, h - cs);
            cr.arc_negative(w - offset, h - cs, fillet_r, PI, FRAC_PI_2);
        } else {
            cr.line_to(w - offset, h - offset);
        }
    }
    let _ = cr.stroke();
}
