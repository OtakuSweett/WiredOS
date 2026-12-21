//! Dibujo del lockscreen: escena (fondo con zoom/easing), avatar con blur,
//! reproductor (fondo y portada) y `box_blur_pixbuf`.

use super::*;

pub(super) fn draw_lock_player_bg(cr: &gtk4::cairo::Context, w: f64, h: f64, state: &LockState) {
    if w <= 1.0 || h <= 1.0 {
        return;
    }
    let rad = lockscreen_capsule_radius(h, state.roundness.get());
    let pal = state.palette.borrow();
    let sr_bg = pal.styled_rect_config("bg");
    let (bg_r, bg_g, bg_b) = parse_hex_rgb(&pal.background);

    let _ = cr.save();
    rounded_rect(cr, 0.0, 0.0, w, h, rad);
    cr.clip();

    cr.set_source_rgba(bg_r, bg_g, bg_b, 1.0);
    cr.rectangle(0.0, 0.0, w, h);
    let _ = cr.fill();

    let art_blur = state.player.art_blurred.borrow();
    let bd = state.backdrop.borrow();
    let blur_pb = art_blur.as_ref().or(bd.blurred.as_ref());
    if let Some(pb) = blur_pb {
        paint_cover_pixbuf(cr, pb, w, h, 1.0, 0.55);
    }
    let _ = cr.restore();

    // Paint active preset's `bg` StyledRect (gradient, halftone/dot-grid,
    // border/outline, shadow, opacity) so LockPlayer matches every preset.
    crate::components::draw_styled_rect(cr, w, h, rad, &sr_bg, 0.85, true, true);
}

pub(super) fn draw_lock_player_cover(cr: &gtk4::cairo::Context, w: f64, h: f64, state: &LockState) {
    if w <= 1.0 || h <= 1.0 {
        return;
    }
    let rad = lockscreen_capsule_radius(h, state.roundness.get());
    let pal = state.palette.borrow();
    let (sr, sg, sb) = parse_hex_rgb(&pal.surface);
    let (br, bg, bb) = parse_hex_rgb(&pal.background);
    let (pr, pg, pb_col) = parse_hex_rgb(&pal.primary);

    let _ = cr.save();
    rounded_rect(cr, 0.0, 0.0, w, h, rad);
    cr.clip();

    cr.set_source_rgba(sr, sg, sb, 1.0);
    cr.rectangle(0.0, 0.0, w, h);
    let _ = cr.fill();

    let hovered = state.player.cover_hovered.get();
    let art_s = state.player.art_sharp.borrow();
    let art_b = state.player.art_blurred.borrow();
    let bd = state.backdrop.borrow();
    let chosen = if hovered {
        art_b
            .as_ref()
            .or(art_s.as_ref())
            .or(bd.blurred.as_ref())
            .or(bd.sharp.as_ref())
    } else {
        art_s.as_ref().or(bd.sharp.as_ref())
    };
    if let Some(pb) = chosen {
        paint_cover_pixbuf(cr, pb, w, h, 1.0, 1.0);
    }

    if hovered {
        cr.set_source_rgba(br, bg, bb, 0.5);
        cr.rectangle(0.0, 0.0, w, h);
        let _ = cr.fill();

        let tr = state.player.track.borrow();
        if tr.can_toggle_playing {
            let glyph = if tr.is_playing {
                icons::PAUSE
            } else {
                icons::PLAY
            };
            cr.set_source_rgba(pr, pg, pb_col, 1.0);
            cr.select_font_face(
                "Phosphor-Bold",
                gtk4::cairo::FontSlant::Normal,
                gtk4::cairo::FontWeight::Bold,
            );
            cr.set_font_size(24.0);
            if let Ok(ext) = cr.text_extents(glyph) {
                cr.move_to(
                    w / 2.0 - (ext.x_bearing() + ext.width() / 2.0),
                    h / 2.0 - (ext.y_bearing() + ext.height() / 2.0),
                );
                let _ = cr.show_text(glyph);
            }
        }
    }
    let _ = cr.restore();

    let sr_pane = pal.styled_rect_config("pane");
    if sr_pane.border_width > 0.0 {
        let (br_c, bg_c, bb_c, ba_c) = crate::theme::parse_hex_rgba(&sr_pane.border_color);
        let inset = sr_pane.border_width * 0.5;
        rounded_rect(
            cr,
            inset,
            inset,
            (w - sr_pane.border_width).max(0.0),
            (h - sr_pane.border_width).max(0.0),
            (rad - inset).max(0.0),
        );
        cr.set_source_rgba(br_c, bg_c, bb_c, ba_c);
        cr.set_line_width(sr_pane.border_width);
        let _ = cr.stroke();
    }
}

pub fn paint_cover_pixbuf(
    cr: &gtk4::cairo::Context,
    pb: &Pixbuf,
    wf: f64,
    hf: f64,
    zoom: f64,
    alpha: f64,
) {
    let pw = f64::from(pb.width().max(1));
    let ph = f64::from(pb.height().max(1));
    let base_scale = (wf / pw).max(hf / ph);
    let total_scale = base_scale * zoom;
    let draw_w = pw * total_scale;
    let draw_h = ph * total_scale;
    let ox = (wf - draw_w) / 2.0;
    let oy = (hf - draw_h) / 2.0;

    let _ = cr.save();
    cr.translate(ox, oy);
    cr.scale(total_scale, total_scale);
    cr.set_source_pixbuf(pb, 0.0, 0.0);
    let _ = cr.paint_with_alpha(alpha.clamp(0.0, 1.0));
    let _ = cr.restore();
}

pub(super) fn draw_lock_scene(cr: &gtk4::cairo::Context, wf: f64, hf: f64, state: &LockState) {
    if wf <= 1.0 || hf <= 1.0 {
        return;
    }
    let prog = state.anim.borrow().progress;
    let expo = out_expo(prog);
    let quint = out_quint(prog);
    let pal = state.palette.borrow();

    // Dark fallback backdrop while entering/without wallpaper
    let (bg_r, bg_g, bg_b) = parse_hex_rgb(&pal.background);
    cr.set_source_rgba(bg_r, bg_g, bg_b, quint);
    cr.rectangle(0.0, 0.0, wf, hf);
    let _ = cr.fill();

    // Wallpaper with synchronized zoom (`1.0 -> 1.25`) + Gaussian blur fade (`0 -> 1`)
    let wp_zoom = 1.0 + 0.25 * expo;
    {
        let bd = state.backdrop.borrow();
        if let Some(ref blurred) = bd.blurred {
            if quint < 0.99
                && let Some(ref sharp) = bd.sharp
            {
                paint_cover_pixbuf(cr, sharp, wf, hf, wp_zoom, quint);
            }
            paint_cover_pixbuf(cr, blurred, wf, hf, wp_zoom, quint);
        } else if let Some(ref sharp) = bd.sharp {
            paint_cover_pixbuf(cr, sharp, wf, hf, wp_zoom, quint);
        }
    }

    // Dim overlay (`opacity: startAnim ? 0.25 : 0`)
    cr.set_source_rgba(0.0, 0.0, 0.0, 0.25 * quint);
    cr.rectangle(0.0, 0.0, wf, hf);
    let _ = cr.fill();

    // Center Android 16 Material 3 Expressive stacked 2-line clock (`HH` / `MM`)
    let now = chrono::Local::now();
    let (h_str, m_str, ap_str) =
        lockscreen_clock_parts(now.hour(), now.minute(), state.use_12h.get());
    let sr_primary = pal.styled_rect_config("primary");
    let primary_hex = sr_primary
        .gradient_stops
        .first()
        .map(|(c, _)| c.as_str())
        .unwrap_or(&pal.primary);
    let (p_r, p_g, p_b) = parse_hex_rgb(primary_hex);
    let (fg_r, fg_g, fg_b) = parse_hex_rgb(&pal.over_background);
    let (pf_r, pf_g, pf_b) = (
        fg_r * 0.72 + p_r * 0.28,
        fg_g * 0.72 + p_g * 0.28,
        fg_b * 0.72 + p_b * 0.28,
    );
    let eased = crate::components::emphasized_decelerate(prog);
    let clock_alpha = eased;
    if clock_alpha > 0.005 {
        let _ = cr.save();
        let clock_cx = wf * 0.5;
        let clock_cy = hf * 0.44;
        let scale = 0.94 + 0.06 * eased;
        let slide_y = 12.0 * (1.0 - eased);
        cr.translate(clock_cx, clock_cy + slide_y);
        cr.scale(scale, scale);

        // Subtle M3 Expressive morphing backdrop behind the stacked clock
        let font_sz = (hf * 0.165).clamp(112.0, 178.0);
        let badge_r = font_sz * 1.12;
        let rot_rad =
            (glib::monotonic_time() as f64 / 1_000_000.0) * (std::f64::consts::TAU / 60.0);
        crate::components::morph_circle_to_shape_path(
            cr, 0.0, 0.0, badge_r, eased, 8, 0.055, rot_rad,
        );
        cr.set_source_rgba(p_r, p_g, p_b, 0.10 * clock_alpha);
        let _ = cr.fill_preserve();
        cr.set_source_rgba(fg_r, fg_g, fg_b, 0.14 * clock_alpha);
        cr.set_line_width(1.5);
        let _ = cr.stroke();

        cr.select_font_face(
            "sans-serif",
            gtk4::cairo::FontSlant::Normal,
            gtk4::cairo::FontWeight::Bold,
        );
        cr.set_font_size(font_sz);
        let line_gap = font_sz * 0.84;

        let h_ext = cr.text_extents(&h_str).ok();
        let m_ext = cr.text_extents(&m_str).ok();
        let h_x = -h_ext
            .as_ref()
            .map_or(font_sz * 0.5, |e| e.x_bearing() + e.width() * 0.5);
        let h_h = h_ext.as_ref().map_or(font_sz * 0.72, |e| e.height());
        let h_yb = h_ext.as_ref().map_or(-h_h, |e| e.y_bearing());
        let m_x = -m_ext
            .as_ref()
            .map_or(font_sz * 0.5, |e| e.x_bearing() + e.width() * 0.5);
        let m_h = m_ext.as_ref().map_or(font_sz * 0.72, |e| e.height());
        let m_yb = m_ext.as_ref().map_or(-m_h, |e| e.y_bearing());

        let h_base = -line_gap * 0.5 - (h_yb + h_h * 0.5);
        let m_base = line_gap * 0.5 - (m_yb + m_h * 0.5);

        // Soft ambient shadow
        cr.set_source_rgba(0.0, 0.0, 0.0, 0.28 * clock_alpha);
        cr.move_to(h_x, h_base + 3.0);
        let _ = cr.show_text(&h_str);
        cr.move_to(m_x, m_base + 3.0);
        let _ = cr.show_text(&m_str);

        // Soft vertical tonal gradient (`primary_fixed` -> `primary`)
        let grad = gtk4::cairo::LinearGradient::new(0.0, -line_gap, 0.0, line_gap);
        grad.add_color_stop_rgba(0.0, pf_r, pf_g, pf_b, clock_alpha);
        grad.add_color_stop_rgba(1.0, p_r, p_g, p_b, clock_alpha);
        let _ = cr.set_source(&grad);
        cr.move_to(h_x, h_base);
        let _ = cr.show_text(&h_str);
        cr.move_to(m_x, m_base);
        let _ = cr.show_text(&m_str);

        if !ap_str.is_empty() {
            cr.set_font_size((font_sz * 0.22).clamp(22.0, 36.0));
            let ap_x = m_ext
                .as_ref()
                .map_or(font_sz * 0.5, |e| e.width() * 0.5 + 14.0);
            cr.set_source_rgba(pf_r, pf_g, pf_b, 0.85 * clock_alpha);
            cr.move_to(ap_x, m_base);
            let _ = cr.show_text(&ap_str);
        }
        let _ = cr.restore();

        // Expressive tonal date & weekday pill directly under the stacked hero clock
        let pill_alpha =
            crate::components::emphasized_decelerate(lockscreen_stagger_progress(prog, 0.18, 0.82));
        if pill_alpha > 0.01 {
            let date_text = now.format("%a, %b %d").to_string();
            let bg_rgb = parse_hex_rgb(&pal.background);
            let is_oled = bg_rgb.0 <= 0.01 && bg_rgb.1 <= 0.01 && bg_rgb.2 <= 0.01;
            let (sc_r, sc_g, sc_b) = if is_oled {
                (0.0, 0.0, 0.0)
            } else {
                parse_hex_rgb(&pal.surface_container_high)
            };
            let (os_r, os_g, os_b) = parse_hex_rgb(&pal.over_surface);
            let (ov_r, ov_g, ov_b) = if is_oled {
                (p_r, p_g, p_b)
            } else {
                parse_hex_rgb(&pal.outline_variant)
            };
            let _ = cr.save();
            cr.select_font_face(
                "sans-serif",
                gtk4::cairo::FontSlant::Normal,
                gtk4::cairo::FontWeight::Bold,
            );
            cr.set_font_size(14.0);
            let (x_bearing, tw, x_adv, th, y_bearing) = cr
                .text_extents(&date_text)
                .map(|e| {
                    (
                        e.x_bearing(),
                        e.width(),
                        e.x_advance(),
                        e.height(),
                        e.y_bearing(),
                    )
                })
                .unwrap_or((0.0, 120.0, 120.0, 14.0, -11.0));
            let pad_x = 20.0;
            let pill_w = tw.max(x_adv) + pad_x * 2.0;
            let pill_h = 34.0;
            let pill_x = (wf - pill_w) * 0.5;
            let pill_slide_y = 10.0 * (1.0 - pill_alpha);
            let badge_r = (hf * 0.165).clamp(112.0, 178.0) * 1.12;
            let pill_y = clock_cy + badge_r + 18.0 + pill_slide_y;

            rounded_rect(cr, pill_x, pill_y, pill_w, pill_h, pill_h * 0.5);
            cr.set_source_rgba(
                sc_r,
                sc_g,
                sc_b,
                if is_oled { 0.88 } else { 0.78 } * pill_alpha,
            );
            let _ = cr.fill_preserve();
            cr.set_source_rgba(
                ov_r,
                ov_g,
                ov_b,
                if is_oled { 0.35 } else { 0.55 } * pill_alpha,
            );
            cr.set_line_width(1.0);
            let _ = cr.stroke();

            cr.set_source_rgba(os_r, os_g, os_b, pill_alpha);
            cr.move_to(
                pill_x + (pill_w - tw) * 0.5 - x_bearing,
                pill_y + (pill_h - th) * 0.5 - y_bearing,
            );
            let _ = cr.show_text(&date_text);
            let _ = cr.restore();
        }
    }

    // Four black screen corners (`Styling.radius(4)`, `z: 100`)
    let roundness = state.roundness.get();
    let r_p4 = if roundness > 0 {
        f64::from(roundness + 4)
    } else {
        0.0
    };
    if r_p4 > 0.0 {
        cr.set_source_rgba(0.0, 0.0, 0.0, 1.0);
        draw_corner_cutouts(cr, wf, hf, r_p4.min(wf / 2.0).min(hf / 2.0));
    }
}

pub fn draw_lock_avatar_with_ring(
    cr: &gtk4::cairo::Context,
    w: f64,
    h: f64,
    avatar: Option<&Pixbuf>,
    ring_state: LockRingState,
) {
    let cx = w / 2.0;
    let cy = h / 2.0;
    let r = ((w.min(h) / 2.0) - 3.0).max(1.0);
    let pal = ThemePalette::load();
    if let Some(pb) = avatar {
        let _ = cr.save();
        cr.new_sub_path();
        cr.arc(cx, cy, r, 0.0, std::f64::consts::TAU);
        cr.close_path();
        cr.clip();
        let pw = f64::from(pb.width().max(1));
        let ph = f64::from(pb.height().max(1));
        let scale = (w / pw).max(h / ph);
        let ox = (w - pw * scale) / 2.0;
        let oy = (h - ph * scale) / 2.0;
        cr.translate(ox, oy);
        cr.scale(scale, scale);
        cr.set_source_pixbuf(pb, 0.0, 0.0);
        let _ = cr.paint();
        let _ = cr.restore();
    } else {
        let pal = ThemePalette::load();
        let (sr, sg, sb) = parse_hex_rgb(&pal.surface_bright);
        let (fr, fg, fb) = parse_hex_rgb(&pal.over_background);
        let _ = cr.save();
        cr.new_sub_path();
        cr.arc(cx, cy, r, 0.0, std::f64::consts::TAU);
        cr.close_path();
        cr.set_source_rgba(sr, sg, sb, 0.85);
        let _ = cr.fill();
        cr.set_source_rgba(fr, fg, fb, 0.95);
        cr.select_font_face(
            crate::shell::icons::FONT,
            gtk4::cairo::FontSlant::Normal,
            gtk4::cairo::FontWeight::Normal,
        );
        cr.set_font_size(r * 0.95);
        let glyph = crate::shell::icons::USER;
        if let Ok(ext) = cr.text_extents(glyph) {
            cr.move_to(
                cx - (ext.x_bearing() + ext.width() / 2.0),
                cy - (ext.y_bearing() + ext.height() / 2.0),
            );
            let _ = cr.show_text(glyph);
        }
        let _ = cr.restore();
    }

    // Reactive M3 Expressive accent ring around the circular PFP
    let (rr, rg, rb, ra, lw) = match ring_state {
        LockRingState::Error => {
            let (r_, g_, b_) = parse_hex_rgb(&pal.error);
            (r_, g_, b_, 0.95, 2.5)
        }
        LockRingState::Authenticating => {
            let (r_, g_, b_) = parse_hex_rgb(&pal.primary);
            (r_, g_, b_, 0.95, 2.5)
        }
        LockRingState::Idle => {
            let (r_, g_, b_) = parse_hex_rgb(&pal.primary);
            (r_, g_, b_, 0.50, 1.8)
        }
    };
    cr.new_sub_path();
    cr.arc(cx, cy, r + 1.0, 0.0, std::f64::consts::TAU);
    cr.set_source_rgba(rr, rg, rb, ra);
    cr.set_line_width(lw);
    let _ = cr.stroke();
}

/// Fast multi-pass separable box blur on a downscaled pixbuf (approximates Qt `MultiEffect` `blurMax: 64`).
pub fn box_blur_pixbuf(src: &Pixbuf, max_w: i32, radius: usize, passes: usize) -> Option<Pixbuf> {
    let sw = src.width();
    let sh = src.height();
    if sw <= 0 || sh <= 0 {
        return None;
    }
    let tw = sw.min(max_w).max(16);
    let th = ((f64::from(sh) / f64::from(sw)) * f64::from(tw))
        .round()
        .max(16.0) as i32;
    let small = src.scale_simple(tw, th, InterpType::Bilinear)?;
    let ch = small.n_channels() as usize;
    let rs = small.rowstride() as usize;
    let raw = small.read_pixel_bytes();
    let bytes = raw.as_ref();
    let w = tw as usize;
    let h = th as usize;
    let mut cur = vec![0u8; w * h * ch];
    for y in 0..h {
        let src_row = &bytes[y * rs..y * rs + w * ch];
        cur[y * w * ch..(y + 1) * w * ch].copy_from_slice(src_row);
    }
    let mut tmp = vec![0u8; cur.len()];
    let r = radius.min(w.max(1) / 2).max(1);
    let win = (2 * r + 1) as u32;

    for _ in 0..passes {
        // Horizontal pass
        for y in 0..h {
            let row = y * w * ch;
            for c in 0..ch {
                let mut sum: u32 = 0;
                for dx in -(r as isize)..=(r as isize) {
                    let sx = dx.clamp(0, (w - 1) as isize) as usize;
                    sum += u32::from(cur[row + sx * ch + c]);
                }
                for x in 0..w {
                    tmp[row + x * ch + c] = (sum / win) as u8;
                    let remove_x = (x as isize - r as isize).clamp(0, (w - 1) as isize) as usize;
                    let add_x = (x as isize + r as isize + 1).clamp(0, (w - 1) as isize) as usize;
                    sum = sum + u32::from(cur[row + add_x * ch + c])
                        - u32::from(cur[row + remove_x * ch + c]);
                }
            }
        }
        // Vertical pass
        for x in 0..w {
            for c in 0..ch {
                let mut sum: u32 = 0;
                for dy in -(r as isize)..=(r as isize) {
                    let sy = dy.clamp(0, (h - 1) as isize) as usize;
                    sum += u32::from(tmp[(sy * w + x) * ch + c]);
                }
                for y in 0..h {
                    cur[(y * w + x) * ch + c] = (sum / win) as u8;
                    let remove_y = (y as isize - r as isize).clamp(0, (h - 1) as isize) as usize;
                    let add_y = (y as isize + r as isize + 1).clamp(0, (h - 1) as isize) as usize;
                    sum = sum + u32::from(tmp[(add_y * w + x) * ch + c])
                        - u32::from(tmp[(remove_y * w + x) * ch + c]);
                }
            }
        }
    }

    Some(Pixbuf::from_bytes(
        &glib::Bytes::from_owned(cur),
        Colorspace::Rgb,
        ch == 4,
        8,
        tw,
        th,
        (w * ch) as i32,
    ))
}
