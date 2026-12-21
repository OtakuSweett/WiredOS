//! Botones de la barra — helpers de configuración de botones
//! (tools/theme/battery-toggle) y drawing compartido de pills y
//! comportamiento.

use super::*;

pub fn tools_button_config() -> (&'static str, String) {
    (icons::TOOLBOX, i18n::t("bar.tooltip.tools"))
}

pub fn should_show_bar_battery(snap: &BatterySnapshot, show_battery_cfg: bool) -> bool {
    show_battery_cfg && (snap.available || !snap.available_profiles.is_empty())
}

pub fn theme_button_config(cfg: &BarBgConfig) -> crate::components::ToggleButtonConfig {
    crate::components::ToggleButtonConfig {
        button_icon: icons::MAGIC_WAND.to_owned(),
        tooltip_text: i18n::t("dashboard.tab.wallpapers"),
        radius: cfg.outer_pill_radius(),
        enable_shadow: cfg.shadow_pad() > 0,
        ..Default::default()
    }
}

#[cfg_attr(not(test), allow(dead_code))]
pub fn tools_toggle_next_module(current: Option<&str>) -> &'static str {
    if current == Some("tools") {
        ""
    } else {
        "tools"
    }
}

/// Decides whether pressing a bar surface while a morph focus-grab is active
/// should immediately close the morph on `connect_pressed`.
/// Pressing the toggle button of the *already active* morph module must NOT
/// close on press, so `connect_released` sees `active == Some(module)` and
/// toggles it closed deterministically instead of closing + reopening.
pub(crate) fn bar_press_should_close_morph(
    active_module: Option<&str>,
    hit_toggle_module: Option<&str>,
) -> bool {
    match (active_module, hit_toggle_module) {
        (Some(active), Some(target)) if active == target => false,
        (Some(_), _) => true,
        (None, _) => false,
    }
}

pub(super) fn draw_styled_pill_corners(
    cr: &gtk4::cairo::Context,
    w: f64,
    h: f64,
    radii: (f64, f64, f64, f64),
    active: bool,
    enable_border: bool,
    hover_t: f64,
) {
    if w <= 1.0 || h <= 1.0 {
        return;
    }
    let pal = ThemePalette::load();
    let cfg = pal.styled_rect_config(if active { "primary" } else { "bg" });
    let half_min = w.min(h) / 2.0;
    let (tl, tr, bl, br) = (
        radii.0.min(half_min),
        radii.1.min(half_min),
        radii.2.min(half_min),
        radii.3.min(half_min),
    );

    let _ = cr.save();
    trace_asymmetric_rect(cr, w, h, tl, tr, bl, br);
    cr.clip();

    crate::components::fill_styled_rect_pattern(cr, w, h, &cfg, cfg.opacity);

    if !active && hover_t > 0.001 {
        let accent_hex = pal.sr_item("overprimary");
        let (ar, ag, ab) = parse_hex_rgb(&accent_hex);
        cr.set_source_rgba(ar, ag, ab, hover_t.clamp(0.0, 1.0) * 0.12);
        let _ = cr.paint();
    }
    let _ = cr.restore();

    if enable_border && cfg.border_width > 0.0 {
        let bw = cfg.border_width.min(1.0);
        let inset = bw * 0.5;
        let iw = (w - bw).max(0.0);
        let ih = (h - bw).max(0.0);
        if iw > 0.0 && ih > 0.0 {
            let _ = cr.save();
            cr.translate(inset, inset);
            trace_asymmetric_rect(
                cr,
                iw,
                ih,
                (tl - inset).max(0.0),
                (tr - inset).max(0.0),
                (bl - inset).max(0.0),
                (br - inset).max(0.0),
            );
            let (br_c, bg_c, bb_c) = parse_hex_rgb(&cfg.border_color);
            cr.set_source_rgba(br_c, bg_c, bb_c, 0.35);
            cr.set_line_width(bw);
            let _ = cr.stroke();
            let _ = cr.restore();
        }
    }
}

pub(super) fn draw_bar_pill_surface(
    cr: &gtk4::cairo::Context,
    w: f64,
    h: f64,
    radius: f64,
    active: bool,
    hover_t: f64,
) {
    draw_styled_pill_corners(
        cr,
        w,
        h,
        (radius, radius, radius, radius),
        active,
        true,
        hover_t,
    );
}

pub(super) fn draw_bar_icon_button(
    cr: &gtk4::cairo::Context,
    w: f64,
    h: f64,
    radii: (f64, f64, f64, f64),
    popup_open: bool,
    hover_t: f64,
    glyph: &str,
) {
    if w <= 1.0 || h <= 1.0 {
        return;
    }
    let pal = ThemePalette::load();
    draw_styled_pill_corners(cr, w, h, radii, popup_open, true, hover_t);
    let icon_hex = if popup_open {
        pal.over_primary.clone()
    } else {
        pal.sr_item("overprimary")
    };
    draw_phosphor_icon(
        cr,
        w / 2.0,
        h / 2.0,
        glyph,
        18.0,
        0.0,
        1.0,
        parse_hex_rgb(&icon_hex),
    );
}
