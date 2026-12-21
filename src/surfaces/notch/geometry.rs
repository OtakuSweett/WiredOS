use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NotchTheme {
    Default,
    Island,
}

impl NotchTheme {
    pub fn from_str_cfg(s: &str) -> Self {
        if s == "island" {
            Self::Island
        } else {
            Self::Default
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NotchPosition {
    Top,
    Bottom,
}

impl NotchPosition {
    pub fn from_str_cfg(s: &str) -> Self {
        if s == "bottom" {
            Self::Bottom
        } else {
            Self::Top
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NotchRadii {
    pub top_left: f64,
    pub top_right: f64,
    pub bottom_left: f64,
    pub bottom_right: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NotchDrawSpec {
    pub theme: NotchTheme,
    pub position: NotchPosition,
    pub corner_size: f64,
    pub radii: NotchRadii,
    pub unified_effect_active: bool,
}

#[allow(dead_code)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NotchStackTransition {
    Push,
    Pop,
    Replace,
}

#[cfg_attr(not(test), allow(dead_code))]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NotchTransitionSample {
    pub enter_opacity: f64,
    pub enter_scale: f64,
    pub exit_opacity: f64,
    pub exit_scale: f64,
}

pub const NARROW_MONITOR_WIDTH_PX: i32 = 1200;
pub const COMPACT_MIN_GAP_PX: i32 = 16;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BarNotchWidthBudget {
    pub monitor_w: i32,
    pub compact: bool,
    pub max_notch_w: i32,
    pub ws_slot_w: i32,
    pub pill_spacing: i32,
    pub side_padding: i32,
    pub min_gap: i32,
}

/// Computes a responsive horizontal width budget per monitor (using real
/// post-transform `monitor.geometry().width()`). Narrow/vertical monitors
/// (`<= 1200px`) cap the central Notch width and compact bar spacing so
/// `left_end + min_gap <= notch_start` and `notch_end + min_gap <= right_start`.
/// Wide monitors (`> 1200px`) preserve the spacious default layout.
pub fn compute_bar_notch_width_budget(
    monitor_w: i32,
    left_fixed_w: i32,
    right_fixed_w: i32,
    ws_count: usize,
) -> BarNotchWidthBudget {
    let mw = monitor_w.max(320);
    let compact = mw <= NARROW_MONITOR_WIDTH_PX;
    if !compact {
        let ws_w = (ws_count.max(1) as i32) * 28;
        let max_side = (left_fixed_w + ws_w).max(right_fixed_w);
        let available = (mw - 2 * (max_side + COMPACT_MIN_GAP_PX)).max(220);
        return BarNotchWidthBudget {
            monitor_w: mw,
            compact: false,
            max_notch_w: available.min(560),
            ws_slot_w: 28,
            pill_spacing: 4,
            side_padding: 8,
            min_gap: COMPACT_MIN_GAP_PX,
        };
    }
    // Narrow/vertical horizontal monitor (e.g. HDMI-A-1 1080px rotated):
    // keep all 1–0 workspaces visible, hide secondary theme/tools buttons on
    // the right, tighten spacing, and cap Notch width so the pin button and
    // right pills never collide with the center.
    let ws_slot_w = 28;
    let pill_spacing = 2;
    let side_padding = 4;
    let ws_w = (ws_count.max(1) as i32) * ws_slot_w;
    let left_end = side_padding + left_fixed_w + ws_w;
    let right_total = side_padding + right_fixed_w;
    let max_side = left_end.max(right_total);
    let available = (mw - 2 * (max_side + COMPACT_MIN_GAP_PX)).max(160);
    BarNotchWidthBudget {
        monitor_w: mw,
        compact: true,
        max_notch_w: available.min(240),
        ws_slot_w,
        pill_spacing,
        side_padding,
        min_gap: COMPACT_MIN_GAP_PX,
    }
}

pub fn notch_corner_size(roundness: i32) -> i32 {
    if roundness > 0 { roundness + 4 } else { 0 }
}

pub fn notch_total_corner_width(theme: NotchTheme, roundness: i32) -> i32 {
    match theme {
        NotchTheme::Default => notch_corner_size(roundness) * 2,
        NotchTheme::Island => 0,
    }
}

#[cfg_attr(not(test), allow(dead_code))]
pub fn notch_container_dims(child_w: i32, child_h: i32, screen_notch_open: bool) -> (i32, i32) {
    let pad = if screen_notch_open { 32 } else { 0 };
    (child_w.max(0) + pad, child_h.max(0) + pad)
}

#[cfg_attr(not(test), allow(dead_code))]
pub fn notch_surface_dimensions(
    cfg: &NotchSurfaceConfig,
    stack_child_w: i32,
    stack_child_h: i32,
    screen_notch_open: bool,
    has_active_notifications: bool,
) -> (i32, i32) {
    let theme = NotchTheme::from_str_cfg(&cfg.theme);
    let total_corners = notch_total_corner_width(theme, cfg.roundness);
    let (stack_w, stack_h) = notch_container_dims(stack_child_w, stack_child_h, screen_notch_open);
    let implicit_w = if screen_notch_open {
        (stack_w + total_corners).max(290)
    } else {
        stack_w + total_corners
    };
    let expanded_or_notifs = screen_notch_open || has_active_notifications;
    let implicit_h = match theme {
        NotchTheme::Default => {
            let fallback = if cfg.show_background { 44 } else { 40 };
            if expanded_or_notifs {
                stack_h.max(cfg.expanded_height.max(fallback.min(cfg.expanded_height)))
            } else {
                cfg.closed_height
            }
        }
        NotchTheme::Island => {
            if expanded_or_notifs {
                stack_h.max(36)
            } else {
                36
            }
        }
    };
    (implicit_w, implicit_h)
}

pub fn notch_radii(
    roundness: i32,
    theme: NotchTheme,
    position: NotchPosition,
    screen_notch_open: bool,
    has_active_notifications: bool,
    showing_default: bool,
) -> NotchRadii {
    if roundness <= 0 {
        return NotchRadii {
            top_left: 0.0,
            top_right: 0.0,
            bottom_left: 0.0,
            bottom_right: 0.0,
        };
    }
    let small_r = f64::from(roundness + 4);
    let large_r = f64::from(roundness + 20);
    let active_r = if screen_notch_open || has_active_notifications {
        large_r
    } else {
        small_r
    };
    match theme {
        NotchTheme::Default => match position {
            NotchPosition::Top => NotchRadii {
                top_left: 0.0,
                top_right: 0.0,
                bottom_left: active_r,
                bottom_right: active_r,
            },
            NotchPosition::Bottom => NotchRadii {
                top_left: active_r,
                top_right: active_r,
                bottom_left: 0.0,
                bottom_right: 0.0,
            },
        },
        NotchTheme::Island => {
            let notif_small = has_active_notifications && showing_default;
            NotchRadii {
                top_left: if notif_small && position == NotchPosition::Top {
                    small_r
                } else {
                    active_r
                },
                top_right: if notif_small && position == NotchPosition::Top {
                    small_r
                } else {
                    active_r
                },
                bottom_left: if notif_small && position == NotchPosition::Bottom {
                    small_r
                } else {
                    active_r
                },
                bottom_right: if notif_small && position == NotchPosition::Bottom {
                    small_r
                } else {
                    active_r
                },
            }
        }
    }
}

pub fn notch_size_easing(t: f64, opening: bool) -> f64 {
    let t = t.clamp(0.0, 1.0);
    if opening {
        Motion::ease_out(t)
    } else if t < 0.5 {
        2.0 * t * t
    } else {
        1.0 - (-2.0 * t + 2.0).powi(2) / 2.0
    }
}

/// `Easing.OutQuart` (`1 - (1 - t)^4`).
pub fn notch_out_quart(t: f64) -> f64 {
    let t = t.clamp(0.0, 1.0);
    1.0 - (1.0 - t).powi(4)
}

pub fn notch_out_back(t: f64, overshoot: f64) -> f64 {
    crate::shell::animation::Motion::ease_out_back(t, overshoot)
}

pub fn notch_radius_easing(t: f64, opening: bool) -> f64 {
    if opening {
        notch_out_back(t, 1.2)
    } else {
        notch_out_quart(t)
    }
}

#[cfg_attr(not(test), allow(dead_code))]
pub fn notch_stack_transition_sample(kind: NotchStackTransition, t: f64) -> NotchTransitionSample {
    let quart = notch_out_quart(t);
    match kind {
        NotchStackTransition::Push | NotchStackTransition::Replace => {
            let back = notch_out_back(t, 1.2);
            NotchTransitionSample {
                enter_opacity: quart,
                enter_scale: 0.8 + 0.2 * back,
                exit_opacity: 1.0 - quart,
                exit_scale: 1.0 + 0.05 * quart,
            }
        }
        NotchStackTransition::Pop => NotchTransitionSample {
            enter_opacity: quart,
            enter_scale: 1.05 - 0.05 * quart,
            exit_opacity: 1.0 - quart,
            exit_scale: 1.0 - 0.05 * quart,
        },
    }
}

#[cfg_attr(not(test), allow(dead_code))]
pub fn notch_transition_blur(t: f64, blur_enabled: bool) -> f64 {
    if !blur_enabled {
        0.0
    } else {
        (1.0 - notch_out_quart(t)).clamp(0.0, 1.0)
    }
}

fn trace_notch_default_path(
    cr: &gtk4::cairo::Context,
    w: f64,
    h: f64,
    spec: &NotchDrawSpec,
    offset: f64,
    close: bool,
) {
    let r_c = spec.corner_size.min(w * 0.45).min(h).max(0.0);
    let inner_w = (w - r_c * 2.0).max(0.0);
    let max_body_r = (inner_w * 0.5).min((h - offset).max(0.0)).max(0.0);
    let radii = spec.radii;

    cr.new_path();
    match spec.position {
        NotchPosition::Top => {
            let bl = radii.bottom_left.min(max_body_r);
            let br = radii.bottom_right.min(max_body_r);
            let y_bottom = (h - offset).max(offset);
            let wing_r = (r_c - offset).max(0.0);
            let r_bl = (bl - offset).max(0.0);
            let r_br = (br - offset).max(0.0);

            cr.move_to(0.0, offset);
            if r_c > 0.0 {
                cr.arc(0.0, r_c, wing_r, 1.5 * PI, 2.0 * PI);
            } else {
                cr.line_to(r_c, r_c);
            }
            cr.line_to(r_c, (y_bottom - r_bl).max(r_c));
            if r_bl > 0.0 {
                cr.arc_negative(r_c + r_bl, y_bottom - r_bl, r_bl, PI, FRAC_PI_2);
            } else {
                cr.line_to(r_c, y_bottom);
            }
            cr.line_to(w - r_c - r_br, y_bottom);
            if r_br > 0.0 {
                cr.arc_negative(w - r_c - r_br, y_bottom - r_br, r_br, FRAC_PI_2, 0.0);
            } else {
                cr.line_to(w - r_c, y_bottom);
            }
            cr.line_to(w - r_c, r_c);
            if r_c > 0.0 {
                cr.arc(w, r_c, wing_r, PI, 1.5 * PI);
            }
        }
        NotchPosition::Bottom => {
            let tl = radii.top_left.min(max_body_r);
            let tr = radii.top_right.min(max_body_r);
            let y_top = offset;
            let y_bottom = (h - offset).max(offset);
            let wing_r = (r_c - offset).max(0.0);
            let wing_y = (h - r_c).max(0.0);
            let r_tl = (tl - offset).max(0.0);
            let r_tr = (tr - offset).max(0.0);

            cr.move_to(offset, y_bottom);
            if r_c > 0.0 {
                cr.arc_negative(offset, wing_y, wing_r, FRAC_PI_2, 0.0);
            } else {
                cr.line_to(r_c, wing_y);
            }
            cr.line_to(r_c, (y_top + r_tl).min(wing_y));
            if r_tl > 0.0 {
                cr.arc(r_c + r_tl, y_top + r_tl, r_tl, PI, 1.5 * PI);
            } else {
                cr.line_to(r_c, y_top);
            }
            cr.line_to(w - r_c - r_tr, y_top);
            if r_tr > 0.0 {
                cr.arc(w - r_c - r_tr, y_top + r_tr, r_tr, 1.5 * PI, 2.0 * PI);
            } else {
                cr.line_to(w - r_c, y_top);
            }
            cr.line_to(w - r_c, wing_y);
            if r_c > 0.0 {
                cr.arc_negative(w - offset, wing_y, wing_r, PI, FRAC_PI_2);
            }
        }
    }
    if close {
        cr.close_path();
    }
}

/// Draws a tapered concave shoulder arc whose stroke width narrows to `< 1 px`
/// (`0.35 px`) and fades gently as it meets the screen edge (`y = 0` or `y = h`),
/// eliminating the blunt stroke cap at the top/bottom corners.
#[allow(clippy::too_many_arguments)]
fn stroke_tapered_wing(
    cr: &gtk4::cairo::Context,
    cx: f64,
    cy: f64,
    r: f64,
    angle_start: f64,
    angle_end: f64,
    bw: f64,
    rgb: (f64, f64, f64),
) {
    if r <= 0.5 || bw <= 0.0 {
        return;
    }
    const STEPS: usize = 10;
    cr.set_line_cap(gtk4::cairo::LineCap::Round);
    cr.set_line_join(gtk4::cairo::LineJoin::Round);
    for i in 0..STEPS {
        let t0 = i as f64 / STEPS as f64;
        let t1 = (i + 1) as f64 / STEPS as f64;
        let tm = 0.5 * (t0 + t1);
        let a0 = angle_start + (angle_end - angle_start) * t0;
        let a1 = angle_start + (angle_end - angle_start) * t1;
        // `tm = 0` is at the screen edge (`y = 0` / `y = h`); `tm = 1` meets the vertical wall.
        let width = (0.35_f64).min(bw) + (bw - (0.35_f64).min(bw)) * tm * tm;
        let alpha = 0.25 + 0.75 * tm;
        cr.new_path();
        if a1 >= a0 {
            cr.arc(cx, cy, r, a0, a1);
        } else {
            cr.arc_negative(cx, cy, r, a0, a1);
        }
        cr.set_source_rgba(rgb.0, rgb.1, rgb.2, alpha);
        cr.set_line_width(width);
        let _ = cr.stroke();
    }
}

fn stroke_notch_default_border(
    cr: &gtk4::cairo::Context,
    w: f64,
    h: f64,
    spec: &NotchDrawSpec,
    bw: f64,
    rgb: (f64, f64, f64),
) {
    let offset = bw * 0.5;
    let r_c = spec.corner_size.min(w * 0.45).min(h).max(0.0);
    let inner_w = (w - r_c * 2.0).max(0.0);
    let max_body_r = (inner_w * 0.5).min((h - offset).max(0.0)).max(0.0);
    let wing_r = (r_c - offset).max(0.0);

    match spec.position {
        NotchPosition::Top => {
            let r_bl = (spec.radii.bottom_left.min(max_body_r) - offset).max(0.0);
            let r_br = (spec.radii.bottom_right.min(max_body_r) - offset).max(0.0);
            let y_bottom = (h - offset).max(offset);

            // Tapered left & right concave shoulders meeting y = 0 at < 1 px.
            if r_c > 0.0 {
                stroke_tapered_wing(cr, 0.0, r_c, wing_r, 1.5 * PI, 2.0 * PI, bw, rgb);
                stroke_tapered_wing(cr, w, r_c, wing_r, 1.5 * PI, PI, bw, rgb);
            }

            // Main U-shaped body outline from left shoulder tangent to right shoulder tangent.
            cr.new_path();
            cr.move_to(r_c - offset, r_c);
            cr.line_to(r_c - offset, (y_bottom - r_bl).max(r_c));
            if r_bl > 0.0 {
                cr.arc_negative(r_c + r_bl, y_bottom - r_bl, r_bl, PI, FRAC_PI_2);
            } else {
                cr.line_to(r_c - offset, y_bottom);
            }
            cr.line_to(w - r_c - r_br, y_bottom);
            if r_br > 0.0 {
                cr.arc_negative(w - r_c - r_br, y_bottom - r_br, r_br, FRAC_PI_2, 0.0);
            } else {
                cr.line_to(w - r_c + offset, y_bottom);
            }
            cr.line_to(w - r_c + offset, r_c);
            cr.set_source_rgba(rgb.0, rgb.1, rgb.2, 1.0);
            cr.set_line_width(bw);
            cr.set_line_join(gtk4::cairo::LineJoin::Round);
            cr.set_line_cap(gtk4::cairo::LineCap::Round);
            let _ = cr.stroke();
        }
        NotchPosition::Bottom => {
            let r_tl = (spec.radii.top_left.min(max_body_r) - offset).max(0.0);
            let r_tr = (spec.radii.top_right.min(max_body_r) - offset).max(0.0);
            let y_top = offset;
            let wing_y = (h - r_c).max(0.0);

            if r_c > 0.0 {
                stroke_tapered_wing(cr, offset, wing_y, wing_r, FRAC_PI_2, 0.0, bw, rgb);
                stroke_tapered_wing(cr, w - offset, wing_y, wing_r, FRAC_PI_2, PI, bw, rgb);
            }

            cr.new_path();
            cr.move_to(r_c - offset, wing_y);
            cr.line_to(r_c - offset, (y_top + r_tl).min(wing_y));
            if r_tl > 0.0 {
                cr.arc(r_c + r_tl, y_top + r_tl, r_tl, PI, 1.5 * PI);
            } else {
                cr.line_to(r_c - offset, y_top);
            }
            cr.line_to(w - r_c - r_tr, y_top);
            if r_tr > 0.0 {
                cr.arc(w - r_c - r_tr, y_top + r_tr, r_tr, 1.5 * PI, 2.0 * PI);
            } else {
                cr.line_to(w - r_c + offset, y_top);
            }
            cr.line_to(w - r_c + offset, wing_y);
            cr.set_source_rgba(rgb.0, rgb.1, rgb.2, 1.0);
            cr.set_line_width(bw);
            cr.set_line_join(gtk4::cairo::LineJoin::Round);
            cr.set_line_cap(gtk4::cairo::LineCap::Round);
            let _ = cr.stroke();
        }
    }
}

pub fn draw_notch_silhouette(
    cr: &gtk4::cairo::Context,
    w: f64,
    h: f64,
    spec: &NotchDrawSpec,
    palette: &ThemePalette,
) {
    if w <= 1.0 || h <= 1.0 {
        return;
    }
    let _ = cr.save();
    cr.set_antialias(gtk4::cairo::Antialias::Best);
    let bg_sr = palette.styled_rect_config("bg");
    let bg_style = palette.sr_style("srBg", "background", 1.0);
    let border_rgb = parse_hex_rgb(&bg_style.border_color);
    let bw = bg_style.border_width;

    match spec.theme {
        NotchTheme::Default => {
            let _ = cr.save();
            trace_notch_default_path(cr, w, h, spec, 0.0, true);
            cr.clip();
            crate::components::fill_styled_rect_pattern(cr, w, h, &bg_sr, bg_sr.opacity);
            let _ = cr.restore();

            if bw > 0.0 && !spec.unified_effect_active {
                stroke_notch_default_border(cr, w, h, spec, bw, border_rgb);
            }
        }
        NotchTheme::Island => {
            let _ = cr.save();
            rounded_rect_corners(
                cr,
                0.0,
                0.0,
                w,
                h,
                spec.radii.top_left,
                spec.radii.top_right,
                spec.radii.bottom_right,
                spec.radii.bottom_left,
            );
            cr.clip();
            crate::components::fill_styled_rect_pattern(cr, w, h, &bg_sr, bg_sr.opacity);
            let _ = cr.restore();

            if bw > 0.0 && !spec.unified_effect_active {
                let off = bw * 0.5;
                rounded_rect_corners(
                    cr,
                    off,
                    off,
                    (w - bw).max(0.0),
                    (h - bw).max(0.0),
                    (spec.radii.top_left - off).max(0.0),
                    (spec.radii.top_right - off).max(0.0),
                    (spec.radii.bottom_right - off).max(0.0),
                    (spec.radii.bottom_left - off).max(0.0),
                );
                cr.set_source_rgba(border_rgb.0, border_rgb.1, border_rgb.2, 1.0);
                cr.set_line_width(bw);
                let _ = cr.stroke();
            }
        }
    }
    let _ = cr.restore();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vertical_1080_monitor_budget_prevents_bar_notch_overlap() {
        let left_fixed = 122;
        let right_fixed = 242; // theme + tools hidden on narrow monitors
        let ws_count = 10; // keep ALL 1–0 workspaces visible
        let b = compute_bar_notch_width_budget(1080, left_fixed, right_fixed, ws_count);
        assert!(b.compact);
        assert_eq!(b.min_gap, COMPACT_MIN_GAP_PX);
        assert_eq!(b.ws_slot_w, 28);
        assert!(b.max_notch_w <= 240);

        let left_end = b.side_padding + left_fixed + (ws_count as i32) * b.ws_slot_w;
        let right_start = b.monitor_w - (b.side_padding + right_fixed);
        let notch_start = (b.monitor_w - b.max_notch_w) / 2;
        let notch_end = notch_start + b.max_notch_w;

        assert!(
            left_end + b.min_gap <= notch_start,
            "left_end={left_end} + gap={} > notch_start={notch_start}",
            b.min_gap
        );
        assert!(
            notch_end + b.min_gap <= right_start,
            "notch_end={notch_end} + gap={} > right_start={right_start}",
            b.min_gap
        );

        let wide = compute_bar_notch_width_budget(1920, left_fixed, 320, 10);
        assert!(!wide.compact);
        assert_eq!(wide.ws_slot_w, 28);
        assert!(wide.max_notch_w >= 480);
    }
}
