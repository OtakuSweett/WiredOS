//! relleno y el dibujo completo del background con bordes y sombras.

use super::*;

pub(super) fn fill_rounded_rect(cr: &gtk4::cairo::Context, x: f64, y: f64, w: f64, h: f64, r: f64) {
    rounded_rect(cr, x, y, w, h, r);
}

pub(super) fn draw_bar_bg(cr: &gtk4::cairo::Context, wf: f64, hf: f64, cfg: &BarBgConfig) {
    if !cfg.show_background() || wf <= 1.0 || hf <= 1.0 {
        cr.set_operator(gtk4::cairo::Operator::Clear);
        let _ = cr.paint();
        return;
    }
    let spad = f64::from(cfg.shadow_pad());
    let (bx, by, bw_rect, bh_rect) = match cfg.position.as_str() {
        "bottom" => (0.0, spad, wf, (hf - spad).max(1.0)),
        "left" => (0.0, 0.0, (wf - spad).max(1.0), hf),
        "right" => (spad, 0.0, (wf - spad).max(1.0), hf),
        _ => (0.0, 0.0, wf, (hf - spad).max(1.0)),
    };

    if spad > 0.0 {
        let (sr, sg, sb) = parse_hex_rgb(&cfg.shadow_color);
        let sh_rad = f64::from(cfg.shadow_radius());
        let sh_cs = if cfg.shadow_corners_visible() {
            f64::from(cfg.shadow_corner_size())
        } else {
            0.0
        };
        let _ = cr.save();
        cr.set_fill_rule(gtk4::cairo::FillRule::EvenOdd);
        cr.rectangle(0.0, 0.0, wf, hf);
        rounded_rect(cr, bx, by, bw_rect, bh_rect, sh_rad);
        cr.clip();
        cr.set_fill_rule(gtk4::cairo::FillRule::Winding);

        for step in (1..=6).rev() {
            let spread = f64::from(step);
            let falloff = (7.0 - spread) / 6.0;
            let a = cfg.shadow_opacity * 0.20 * falloff * falloff;
            cr.set_source_rgba(sr, sg, sb, a);
            cr.set_line_width(spread * 2.0);
            rounded_rect(cr, bx, by, bw_rect, bh_rect, sh_rad);
            let _ = cr.stroke();
        }

        if sh_cs > 0.0 {
            cr.set_source_rgba(sr, sg, sb, cfg.shadow_opacity * 0.28);
            match cfg.position.as_str() {
                "bottom" => {
                    cr.move_to(bx, by);
                    cr.line_to(bx, (by - sh_cs).max(0.0));
                    cr.line_to(bx + sh_cs, by);
                    cr.close_path();
                    cr.move_to(bx + bw_rect, by);
                    cr.line_to(bx + bw_rect - sh_cs, by);
                    cr.line_to(bx + bw_rect, (by - sh_cs).max(0.0));
                    cr.close_path();
                }
                // both RoundCorner pieces sit on the INNER (right) edge of the
                // bar, top and bottom corners, pointing right.
                "left" => {
                    let tip = (bx + bw_rect + sh_cs).min(wf);
                    cr.move_to(bx + bw_rect, by);
                    cr.line_to(bx + bw_rect, by + sh_cs);
                    cr.line_to(tip, by);
                    cr.close_path();
                    cr.move_to(bx + bw_rect, by + bh_rect);
                    cr.line_to(bx + bw_rect, by + bh_rect - sh_cs);
                    cr.line_to(tip, by + bh_rect);
                    cr.close_path();
                }
                // both pieces on the INNER (left) edge, pointing left.
                "right" => {
                    let tip = (bx - sh_cs).max(0.0);
                    cr.move_to(bx, by);
                    cr.line_to(bx, by + sh_cs);
                    cr.line_to(tip, by);
                    cr.close_path();
                    cr.move_to(bx, by + bh_rect);
                    cr.line_to(bx, by + bh_rect - sh_cs);
                    cr.line_to(tip, by + bh_rect);
                    cr.close_path();
                }
                _ => {
                    // "top": pieces on the bottom edge pointing down.
                    cr.move_to(bx, by + bh_rect);
                    cr.line_to(bx + sh_cs, by + bh_rect);
                    cr.line_to(bx, (by + bh_rect + sh_cs).min(hf));
                    cr.close_path();
                    cr.move_to(bx + bw_rect, by + bh_rect);
                    cr.line_to(bx + bw_rect - sh_cs, by + bh_rect);
                    cr.line_to(bx + bw_rect, (by + bh_rect + sh_cs).min(hf));
                    cr.close_path();
                }
            }
            let _ = cr.fill();
        }
        let _ = cr.restore();
    }

    let rad = f64::from(cfg.radius());
    let cs = f64::from(cfg.corner_size());
    let pal = ThemePalette::load();
    let bar_sr = pal.styled_rect_config("barbg");
    let fill_opacity = if bar_sr.opacity > 0.01 {
        bar_sr.opacity
    } else {
        cfg.bar_bg.opacity
    };

    let _ = cr.save();
    if cs <= 0.0 {
        rounded_rect(cr, bx, by, bw_rect, bh_rect, rad);
    } else {
        cr.new_path();
        match cfg.position.as_str() {
            "bottom" => {
                cr.move_to(bx, by + bh_rect);
                cr.arc_negative(bx, by + bh_rect - cs, cs, FRAC_PI_2, 0.0);
                cr.line_to(bx + cs, by + rad);
                cr.arc(bx + cs + rad, by + rad, rad, PI, 1.5 * PI);
                cr.line_to(bx + bw_rect - cs - rad, by);
                cr.arc(bx + bw_rect - cs - rad, by + rad, rad, -FRAC_PI_2, 0.0);
                cr.line_to(bx + bw_rect - cs, by + bh_rect - cs);
                cr.arc_negative(bx + bw_rect, by + bh_rect - cs, cs, PI, FRAC_PI_2);
                cr.close_path();
            }
            "left" => {
                cr.move_to(bx, by);
                cr.arc_negative(bx + cs, by, cs, PI, FRAC_PI_2);
                cr.line_to(bx + bw_rect - rad, by + cs);
                cr.arc(bx + bw_rect - rad, by + cs + rad, rad, -FRAC_PI_2, 0.0);
                cr.line_to(bx + bw_rect, by + bh_rect - cs - rad);
                cr.arc(
                    bx + bw_rect - rad,
                    by + bh_rect - cs - rad,
                    rad,
                    0.0,
                    FRAC_PI_2,
                );
                cr.line_to(bx + cs, by + bh_rect - cs);
                cr.arc_negative(bx + cs, by + bh_rect, cs, 1.5 * PI, PI);
                cr.close_path();
            }
            "right" => {
                cr.move_to(bx + bw_rect, by);
                cr.arc(bx + bw_rect - cs, by, cs, 0.0, FRAC_PI_2);
                cr.line_to(bx + rad, by + cs);
                cr.arc_negative(bx + rad, by + cs + rad, rad, 1.5 * PI, PI);
                cr.line_to(bx, by + bh_rect - cs - rad);
                cr.arc_negative(bx + rad, by + bh_rect - cs - rad, rad, PI, FRAC_PI_2);
                cr.line_to(bx + bw_rect - cs, by + bh_rect - cs);
                cr.arc(bx + bw_rect - cs, by + bh_rect, cs, 1.5 * PI, 2.0 * PI);
                cr.close_path();
            }
            _ => {
                // "top"
                cr.move_to(bx, by);
                cr.line_to(bx + bw_rect, by);
                cr.line_to(bx + bw_rect, by + cs);
                cr.arc_negative(bx + bw_rect, by + cs, cs, 0.0, -FRAC_PI_2);
                cr.line_to(bx + bw_rect - cs, by + bh_rect - rad);
                cr.arc(
                    bx + bw_rect - cs - rad,
                    by + bh_rect - rad,
                    rad,
                    0.0,
                    FRAC_PI_2,
                );
                cr.line_to(bx + cs + rad, by + bh_rect);
                cr.arc(bx + cs + rad, by + bh_rect - rad, rad, FRAC_PI_2, PI);
                cr.line_to(bx, by + cs);
                cr.arc_negative(bx, by + cs, cs, 1.5 * PI, PI);
                cr.close_path();
            }
        }
    }
    cr.clip();
    cr.translate(bx, by);
    crate::components::fill_styled_rect_pattern(cr, bw_rect, bh_rect, &bar_sr, fill_opacity);
    let _ = cr.restore();

    if cfg.enable_border() && cfg.bar_bg.border_width > 0.0 {
        let bw = cfg.bar_bg.border_width.min(1.0);
        let off = bw / 2.0;
        let (br, bg, bb) = parse_hex_rgb(&cfg.bar_bg.border_color);
        cr.set_source_rgba(br, bg, bb, 0.35);
        cr.set_line_width(bw);
        rounded_rect(
            cr,
            bx + off,
            by + off,
            (bw_rect - bw).max(0.0),
            (bh_rect - bw).max(0.0),
            (rad - off).max(0.0),
        );
        let _ = cr.stroke();
    }
}
