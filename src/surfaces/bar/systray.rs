//! (chevron, grid de overflow, drop target MIME, drawing del pill y del
//! comportamiento.

use super::*;

pub(super) const TRAY_ITEM_MIME: &str = "text/x-wiredos-tray-item";

pub(super) fn systray_chevron_icon(bar_position: &str) -> &'static str {
    match bar_position {
        "bottom" => icons::CARET_UP,
        "left" => icons::CARET_RIGHT,
        "right" => icons::CARET_LEFT,
        _ => icons::CARET_DOWN,
    }
}

pub(super) fn systray_overflow_grid_dims(count: usize) -> (i32, i32, i32, i32) {
    let columns = count.clamp(1, 5) as i32;
    let rows = count.max(1).div_ceil(columns as usize) as i32;
    let gap = if count <= 1 { 0 } else { 8 };
    let grid_w = columns * 20 + (columns - 1) * gap;
    let grid_h = rows * 20 + (rows - 1) * gap;
    (columns, rows, grid_w, grid_h)
}

/// Inner content dims, outer card dims (including symmetric padding), and
/// whether the overflow drawer should render as a perfect single-icon circle.
pub(super) fn systray_overflow_card_dims(count: usize, padding: i32) -> (i32, i32, i32, i32, bool) {
    let (_, _, grid_w, grid_h) = systray_overflow_grid_dims(count);
    let pad = padding.max(0);
    if count == 1 {
        let side = grid_w.max(grid_h).max(20);
        (side, side, side + pad * 2, side + pad * 2, true)
    } else {
        (grid_w, grid_h, grid_w + pad * 2, grid_h + pad * 2, false)
    }
}

/// Pure policy helper: keep the hidden systray overflow popup open whenever a
/// nested right-click context menu is active.
#[cfg_attr(not(test), allow(dead_code))]
pub(super) fn systray_should_keep_overflow_open(has_child_menu: bool) -> bool {
    has_child_menu
}

pub(super) fn systray_corner_radii(
    vertical: bool,
    start_r: f64,
    end_r: f64,
) -> (f64, f64, f64, f64) {
    if vertical {
        (start_r, start_r, end_r, end_r)
    } else {
        (start_r, end_r, start_r, end_r)
    }
}

pub(super) fn systray_chevron_overlay_alpha(hot: bool, hovered: bool) -> f64 {
    if hot {
        0.45
    } else if hovered {
        0.12
    } else {
        0.0
    }
}

pub(super) fn systray_chevron_icon_opacity(hot: bool) -> f64 {
    if hot { 1.0 } else { 0.8 }
}

pub(super) fn attach_tray_drop_target<W, H, D>(widget: &W, on_hot: H, on_drop_id: D)
where
    W: IsA<gtk4::Widget>,
    H: Fn(bool) + 'static,
    D: Fn(String) + 'static,
{
    let formats = gdk::ContentFormats::new(&[TRAY_ITEM_MIME]);
    let target = gtk4::DropTargetAsync::new(Some(formats), gdk::DragAction::MOVE);
    let hot_cb = Rc::new(on_hot);
    let enter_hot = Rc::clone(&hot_cb);
    target.connect_drag_enter(move |_, _, _, _| {
        enter_hot(true);
        gdk::DragAction::MOVE
    });
    let leave_hot = Rc::clone(&hot_cb);
    target.connect_drag_leave(move |_, _| {
        leave_hot(false);
    });
    let drop_cb = Rc::new(on_drop_id);
    target.connect_drop(move |_, drop, _, _| {
        let cb_inner = Rc::clone(&drop_cb);
        let hot_done = Rc::clone(&hot_cb);
        let drop_ref = drop.clone();
        drop.read_async(
            &[TRAY_ITEM_MIME],
            glib::Priority::DEFAULT,
            None::<&gtk4::gio::Cancellable>,
            move |res| {
                if let Ok((stream, _)) = res {
                    let cb2 = Rc::clone(&cb_inner);
                    let hot2 = Rc::clone(&hot_done);
                    let drop_fin = drop_ref.clone();
                    stream.read_bytes_async(
                        4096,
                        glib::Priority::DEFAULT,
                        None::<&gtk4::gio::Cancellable>,
                        move |bytes_res| {
                            hot2(false);
                            if let Ok(bytes) = bytes_res
                                && let Ok(id) = std::str::from_utf8(&bytes)
                            {
                                let trimmed = id.trim().to_owned();
                                if !trimmed.is_empty() {
                                    cb2(trimmed);
                                }
                            }
                            drop_fin.finish(gdk::DragAction::MOVE);
                        },
                    );
                } else {
                    hot_done(false);
                    drop_ref.finish(gdk::DragAction::empty());
                }
            },
        );
        true
    });
    widget.add_controller(target);
}

pub(super) fn draw_systray_pill_bg(
    cr: &gtk4::cairo::Context,
    w: f64,
    h: f64,
    cfg: &BarBgConfig,
    tray: bool,
) {
    if w <= 1.0 || h <= 1.0 {
        return;
    }
    let half = w.min(h) / 2.0;
    let corners = if tray {
        // :562-563 (V): start=inner, end=outer.
        let outer = cfg.outer_pill_radius().min(half);
        let inner = cfg.inner_pill_radius().min(half);
        if cfg.is_vertical() {
            systray_corner_radii(true, inner, outer)
        } else {
            let end = if cfg.pill_style == "squished" {
                inner
            } else {
                outer
            };
            systray_corner_radii(false, outer, end)
        }
    } else {
        // :610-611 V inner) → uniform radius (inner when squished).
        let r = cfg.inner_pill_radius().min(half);
        systray_corner_radii(cfg.is_vertical(), r, r)
    };
    draw_styled_pill_corners(cr, w, h, corners, false, cfg.enable_border(), 0.0);
}

pub(super) fn draw_systray_chevron(
    cr: &gtk4::cairo::Context,
    w: f64,
    h: f64,
    state: &BarShellState,
) {
    if w <= 1.0 || h <= 1.0 {
        return;
    }
    let pal = ThemePalette::load();
    let rad = styling_radius(-6).min(w.min(h) / 2.0);
    // "pane" → `Config.theme.srPane` (full gradient/border/itemColor).
    let pane_sr = pal.styled_rect_config("pane");
    let _ = cr.save();
    trace_asymmetric_rect(cr, w, h, rad, rad, rad, rad);
    cr.clip();
    crate::components::fill_styled_rect_pattern(cr, w, h, &pane_sr, pane_sr.opacity);

    let ov_alpha = state.systray.chev_overlay_t.borrow().current;
    if ov_alpha > 0.001 {
        let (ir, ig, ib) = parse_hex_rgb(&pane_sr.item_color);
        cr.set_source_rgba(ir, ig, ib, ov_alpha);
        let _ = cr.paint();
    }
    let _ = cr.restore();

    if pane_sr.border_width > 0.0 {
        let bw = pane_sr.border_width.min(1.5);
        let off = bw * 0.5;
        let (br_c, bg_c, bb_c) = parse_hex_rgb(&pane_sr.border_color);
        let _ = cr.save();
        cr.translate(off, off);
        trace_asymmetric_rect(
            cr,
            (w - bw).max(0.0),
            (h - bw).max(0.0),
            (rad - off).max(0.0),
            (rad - off).max(0.0),
            (rad - off).max(0.0),
            (rad - off).max(0.0),
        );
        cr.set_source_rgba(br_c, bg_c, bb_c, 0.55);
        cr.set_line_width(bw);
        let _ = cr.stroke();
        let _ = cr.restore();
    }

    let glyph = systray_chevron_icon(&state.bg_config.borrow().position);
    let icon_opacity = state
        .systray
        .chev_opacity_t
        .borrow()
        .current
        .clamp(0.0, 1.0);
    let rot_deg = state.systray.chev_rot_t.borrow().current;
    let (ir, ig, ib) = parse_hex_rgb(&pane_sr.item_color);

    cr.push_group();
    draw_phosphor_icon(
        cr,
        w / 2.0,
        h / 2.0,
        glyph,
        14.0,
        rot_deg,
        1.0,
        (ir, ig, ib),
    );
    let _ = cr.pop_group_to_source();
    let _ = cr.paint_with_alpha(icon_opacity);
}

pub(super) fn draw_systray_menu_indicator(
    cr: &gtk4::cairo::Context,
    w: f64,
    h: f64,
    button_type: i32,
    check_state: i32,
) {
    let pal = ThemePalette::load();
    let cx = w / 2.0;
    let cy = h / 2.0;
    let primary_sr = pal.styled_rect_config("primary");
    let primary_hex = primary_sr
        .gradient_stops
        .first()
        .map(|(c, _)| c.as_str())
        .unwrap_or(&pal.primary);
    let (pr, pg, pb) = parse_hex_rgb(primary_hex);
    let (or, og, ob) = parse_hex_rgb(&pal.outline);

    if button_type == 1 {
        let x = cx - 7.0;
        let y = cy - 7.0;
        rounded_rect(cr, x, y, 14.0, 14.0, 3.0);
        if check_state != 0 {
            cr.set_source_rgba(pr, pg, pb, 1.0);
            let _ = cr.fill_preserve();
            cr.set_source_rgba(pr, pg, pb, 1.0);
        } else {
            cr.set_source_rgba(or, og, ob, 1.0);
        }
        cr.set_line_width(1.5);
        let _ = cr.stroke();

        if check_state != 0 {
            let mark = if check_state == 1 {
                "\u{2212}"
            } else {
                "\u{2713}"
            };
            let (fr, fg, fb) = parse_hex_rgb(&primary_sr.item_color);
            cr.set_source_rgba(fr, fg, fb, 1.0);
            cr.select_font_face(
                "sans-serif",
                gtk4::cairo::FontSlant::Normal,
                gtk4::cairo::FontWeight::Bold,
            );
            cr.set_font_size(10.0);
            if let Ok(ext) = cr.text_extents(mark) {
                cr.move_to(
                    cx - (ext.x_bearing() + ext.width() / 2.0),
                    cy - (ext.y_bearing() + ext.height() / 2.0),
                );
                let _ = cr.show_text(mark);
            }
        }
    } else if button_type == 2 {
        cr.arc(cx, cy, 7.0, 0.0, 2.0 * PI);
        if check_state == 2 {
            cr.set_source_rgba(pr, pg, pb, 1.0);
        } else {
            cr.set_source_rgba(or, og, ob, 1.0);
        }
        cr.set_line_width(1.5);
        let _ = cr.stroke();

        if check_state == 2 {
            cr.arc(cx, cy, 3.5, 0.0, 2.0 * PI);
            cr.set_source_rgba(pr, pg, pb, 1.0);
            let _ = cr.fill();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn systray_single_icon_overflow_is_perfect_square_circle() {
        let (iw, ih, cw, ch, is_circle) = systray_overflow_card_dims(1, 10);
        assert_eq!(iw, 20);
        assert_eq!(ih, 20);
        assert_eq!(cw, ch);
        assert_eq!(cw, 40);
        assert!(is_circle);

        let (iw2, ih2, cw2, ch2, is_circle2) = systray_overflow_card_dims(2, 10);
        assert_eq!(iw2, 48);
        assert_eq!(ih2, 20);
        assert_eq!(cw2, 68);
        assert_eq!(ch2, 40);
        assert!(!is_circle2);
    }

    #[test]
    fn systray_overflow_stays_open_while_child_menu_active() {
        assert!(systray_should_keep_overflow_open(true));
        assert!(!systray_should_keep_overflow_open(false));
    }
}
