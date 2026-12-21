//! Widgets de la barra — drawing de los botones de controles, dock
//! integrado, batería y pin, más los lectores sysfs de power profile y
//! de comportamiento.

use super::*;

pub(super) fn draw_controls_button(
    cr: &gtk4::cairo::Context,
    w: f64,
    h: f64,
    state: &BarShellState,
) {
    let cfg = state.bg_config.borrow();
    // startRadius = outerRadius, endRadius = innerRadius, and
    // (start, start, end, end) = (outer, outer, inner, inner).
    let inner = cfg.inner_pill_radius();
    let radii = if cfg.is_vertical() {
        let outer = cfg.outer_pill_radius();
        (outer, outer, inner, inner)
    } else {
        (inner, inner, inner, inner)
    };
    draw_bar_icon_button(
        cr,
        w,
        h,
        radii,
        state.ctrl.popup_open.get(),
        state.ctrl.hover_t.borrow().current,
        icons::FADERS,
    );
}

pub(super) fn draw_integrated_dock_bg(
    cr: &gtk4::cairo::Context,
    w: f64,
    h: f64,
    cfg: &BarBgConfig,
) {
    if w <= 1.0 || h <= 1.0 || !cfg.show_background() {
        return;
    }
    let pal = ThemePalette::load();
    let bar_sr = pal.styled_rect_config("barbg");
    let sr = if bar_sr.opacity > 0.01 {
        bar_sr
    } else {
        pal.styled_rect_config("bg")
    };
    let (tl, tr, br, bl) = integrated_dock_corner_radii(cfg);
    let _ = cr.save();
    trace_asymmetric_rect(cr, w, h, tl, tr, br, bl);
    cr.clip();
    crate::components::fill_styled_rect_pattern(cr, w, h, &sr, sr.opacity);
    let _ = cr.restore();

    if sr.border_width > 0.0 {
        let bw = sr.border_width.min(1.5);
        let off = bw * 0.5;
        let (br_c, bg_c, bb_c) = parse_hex_rgb(&sr.border_color);
        trace_asymmetric_rect(
            cr,
            (w - bw).max(0.0),
            (h - bw).max(0.0),
            (tl - off).max(0.0),
            (tr - off).max(0.0),
            (br - off).max(0.0),
            (bl - off).max(0.0),
        );
        let _ = cr.save();
        cr.translate(off, off);
        cr.set_source_rgba(br_c, bg_c, bb_c, 0.45);
        cr.set_line_width(bw);
        let _ = cr.stroke();
        let _ = cr.restore();
    }
}

pub(super) fn draw_battery_button(
    cr: &gtk4::cairo::Context,
    w: f64,
    h: f64,
    state: &BarShellState,
) {
    if w <= 1.0 || h <= 1.0 {
        return;
    }
    let cfg = state.bg_config.borrow();
    let pal = ThemePalette::load();
    let popup_open = state.bat_popup_open.get();
    let hover_t = state.bat_hover_t.borrow().current;
    let icon_t = state.bat_icon_t.borrow().current;
    let snap = state.battery_snap.borrow();

    let r = cfg.inner_pill_radius();
    draw_bar_pill_surface(cr, w, h, r, popup_open, hover_t);

    if snap.available {
        let cx = w / 2.0;
        let cy = h / 2.0;
        let radius = 12.0;
        let line_w = 3.0;
        let gap_deg = 45.0_f64;
        let base_start = FRAC_PI_2 + gap_deg.to_radians();
        let total_rad = (360.0 - 2.0 * gap_deg).to_radians();
        let angle_rad = state
            .bat_anim
            .borrow()
            .angle_deg
            .to_radians()
            .clamp(0.0, total_rad);

        cr.set_line_cap(gtk4::cairo::LineCap::Round);
        cr.set_line_width(line_w);
        let (tr, tg, tb) = parse_hex_rgb(&pal.outline_variant);
        cr.set_source_rgba(tr, tg, tb, 1.0);
        cr.new_sub_path();
        cr.arc(
            cx,
            cy,
            radius,
            base_start + angle_rad,
            base_start + total_rad,
        );
        let _ = cr.stroke();

        if angle_rad > 0.001 {
            let (ar, ag, ab) = battery_color_rgb(&pal, snap.available, snap.percentage);
            cr.set_source_rgba(ar, ag, ab, 1.0);
            cr.new_sub_path();
            cr.arc(cx, cy, radius, base_start, base_start + angle_rad);
            let _ = cr.stroke();
        }
    }

    // Central glyph (`Icons.plug`/`Icons.lightning` 14px vs `profile_icon` 18px)
    let glyph = battery_icon_glyph(snap.available, snap.is_plugged_in, &snap.current_profile);
    // overBackground` animated by the :163-168 ColorAnimation (`animDuration / 2`,
    // Linear): interpolate overBackground → overPrimary by `icon_t`.
    let (ob_r, ob_g, ob_b) = parse_hex_rgb(&pal.over_background);
    let primary_sr = pal.styled_rect_config("primary");
    let (op_r, op_g, op_b) = parse_hex_rgb(&primary_sr.item_color);
    let rgb = (
        ob_r + (op_r - ob_r) * icon_t,
        ob_g + (op_g - ob_g) * icon_t,
        ob_b + (op_b - ob_b) * icon_t,
    );
    draw_phosphor_icon(
        cr,
        w / 2.0,
        h / 2.0,
        glyph,
        if snap.available { 14.0 } else { 18.0 },
        0.0,
        1.0,
        rgb,
    );
}

pub(super) fn draw_bar_pin_button(
    cr: &gtk4::cairo::Context,
    w: f64,
    h: f64,
    state: &BarShellState,
) {
    if w <= 1.0 || h <= 1.0 {
        return;
    }
    let cfg = state.bg_config.borrow();
    let pal = ThemePalette::load();
    let pinned = state.pinned.get();
    let hovered = state.pin_hovered.get();
    let pressed = state.pin_pressed.get();
    let progress = state.pin_anim.borrow().progress;

    let start_r = cfg.inner_pill_radius();
    let end_r = if cfg.dock_at_start() || cfg.integrated_dock && cfg.is_vertical() {
        cfg.inner_pill_radius()
    } else {
        cfg.outer_pill_radius()
    };
    let (tl, tr, br, bl) = if cfg.is_vertical() {
        (start_r, start_r, end_r, end_r)
    } else {
        (start_r, end_r, end_r, start_r)
    };
    let primary_sr = pal.styled_rect_config("primary");
    let bg_sr = pal.styled_rect_config("bg");
    let _ = cr.save();
    trace_asymmetric_rect(cr, w, h, tl, tr, br, bl);
    cr.clip();

    if pinned {
        crate::components::fill_styled_rect_pattern(cr, w, h, &primary_sr, primary_sr.opacity);
    } else {
        crate::components::fill_styled_rect_pattern(cr, w, h, &bg_sr, bg_sr.opacity);
    }

    if !pinned && (pressed || hovered) {
        let (pr, pg, pb) = parse_hex_rgb(&primary_sr.item_color);
        let op = if pressed {
            0.5
        } else if cfg.is_vertical() {
            0.25
        } else {
            0.12
        };
        cr.set_source_rgba(pr, pg, pb, op);
        let _ = cr.paint();
    }
    let _ = cr.restore();

    let (pr_r, pr_g, pr_b) = parse_hex_rgb(&primary_sr.item_color);
    let accent_hex = primary_sr
        .gradient_stops
        .first()
        .map(|(c, _)| c.as_str())
        .unwrap_or(&pal.primary);
    let (ac_r, ac_g, ac_b) = if pressed {
        parse_hex_rgb(&pal.background)
    } else {
        parse_hex_rgb(accent_hex)
    };
    let ir = ac_r + (pr_r - ac_r) * progress;
    let ig = ac_g + (pr_g - ac_g) * progress;
    let ib = ac_b + (pr_b - ac_b) * progress;
    let angle_deg = 45.0 * (1.0 - progress);
    draw_phosphor_icon(
        cr,
        w / 2.0,
        h / 2.0,
        icons::PIN,
        18.0,
        angle_deg,
        1.0,
        (ir, ig, ib),
    );
}

fn read_sysfs_u64(path: &std::path::Path) -> Option<u64> {
    std::fs::read_to_string(path)
        .ok()?
        .trim()
        .parse::<u64>()
        .ok()
}

pub(super) fn read_power_profiles_state() -> (bool, String, Vec<String>) {
    let st = crate::shared::power::PowerManager::read_power_profiles_state();
    (st.available, st.profile, st.profiles)
}

pub(super) fn read_battery_snapshot() -> BatterySnapshot {
    let (_, current_profile, hw_profiles) = read_power_profiles_state();
    let mut snap = BatterySnapshot {
        current_profile,
        ..BatterySnapshot::default()
    };
    if !hw_profiles.is_empty() {
        snap.available_profiles = hw_profiles;
    }
    let Ok(entries) = std::fs::read_dir("/sys/class/power_supply") else {
        return snap;
    };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        if !name.starts_with("BAT") {
            continue;
        }
        let base = entry.path();
        let cap_pct = read_sysfs_u64(&base.join("capacity")).map(|v| v as f64);
        let energy_now = read_sysfs_u64(&base.join("energy_now"))
            .or_else(|| read_sysfs_u64(&base.join("charge_now")));
        let energy_full = read_sysfs_u64(&base.join("energy_full"))
            .or_else(|| read_sysfs_u64(&base.join("charge_full")));
        let power_now = read_sysfs_u64(&base.join("power_now"))
            .or_else(|| read_sysfs_u64(&base.join("current_now")));

        let Some(pct) = cap_pct.or_else(|| match (energy_now, energy_full) {
            (Some(now), Some(full)) if full > 0 => Some((now as f64 / full as f64) * 100.0),
            _ => None,
        }) else {
            continue;
        };

        let status = std::fs::read_to_string(base.join("status"))
            .unwrap_or_default()
            .trim()
            .to_string();
        snap.available = true;
        snap.percentage = pct.clamp(0.0, 100.0);
        snap.is_charging = status == "Charging";
        snap.is_plugged_in = matches!(status.as_str(), "Charging" | "Full" | "Not charging");

        if let (Some(now), Some(full), Some(rate)) = (energy_now, energy_full, power_now) {
            if snap.is_charging && full > now {
                if let Some(secs) = ((full - now) * 3600).checked_div(rate) {
                    snap.time_to_full = format_battery_duration(secs);
                }
            } else if !snap.is_plugged_in
                && now > 0
                && let Some(secs) = (now * 3600).checked_div(rate)
            {
                snap.time_to_empty = format_battery_duration(secs);
            }
        }
        break;
    }
    snap
}
