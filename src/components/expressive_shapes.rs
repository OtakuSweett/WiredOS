//! Material 3 Expressive geometric primitives & easing curves for Cairo.
//!
//! Used exclusively on M3 Expressive presets (`WiredOS Default`, `Caelestiax`)
//! so classic presets (`Frutiger`, `Manga`, `Dotsquared`, `Liquid Glass`,
//! `Retro`) preserve 100% of their own `StyledRect` geometry.

use gtk4::cairo::Context;
use std::f64::consts::PI;
#[cfg(test)]
pub use wiredos_style_ir::damped_spring_step;
pub use wiredos_style_ir::{
    PathCmd, clover_cmds, emphasized_decelerate, morph_circle_to_shape_cmds, squircle_cmds,
};

/// Cairo adapter that emits toolkit-agnostic `PathCmd` slices from `wiredos-style-ir`.
pub fn render_cairo_cmds(cr: &Context, cmds: &[PathCmd]) {
    cr.new_path();
    for cmd in cmds {
        match *cmd {
            PathCmd::MoveTo(x, y) => cr.move_to(x, y),
            PathCmd::LineTo(x, y) => cr.line_to(x, y),
            PathCmd::Close => cr.close_path(),
        }
    }
}

/// Returns `true` when the active preset belongs to the Material 3 Expressive family.
pub fn is_expressive_m3_preset(preset_name: &str) -> bool {
    matches!(preset_name.trim(), "WiredOS Default" | "Caelestiax" | "")
}

/// Returns `true` when the user's currently persisted active preset uses M3 Expressive shapes.
pub fn active_preset_is_expressive_m3() -> bool {
    let active = crate::shared::presets::PresetService::new().active();
    is_expressive_m3_preset(&active)
}

/// Traces a smooth superellipse (squircle) centered at `(cx, cy)`.
/// `exponent = 2.0` produces a circle/ellipse; `4.0..=5.0` produces a classic squircle.
#[allow(dead_code)]
pub fn squircle_path(cr: &Context, cx: f64, cy: f64, rx: f64, ry: f64, exponent: f64) {
    render_cairo_cmds(cr, &squircle_cmds(cx, cy, rx, ry, exponent));
}

/// Traces a clover (4 lobes) or scallop/cookie (8–12 lobes) polar curve centered at `(cx, cy)`.
/// `amplitude` controls lobe depth (e.g. `0.14` for subtle cookie, `0.22` for clover).
#[allow(clippy::too_many_arguments)]
pub fn clover_path(
    cr: &Context,
    cx: f64,
    cy: f64,
    radius: f64,
    lobes: usize,
    amplitude: f64,
    rotation_rad: f64,
) {
    render_cairo_cmds(
        cr,
        &clover_cmds(cx, cy, radius, lobes, amplitude, rotation_rad),
    );
}

/// Smoothly morphs a circle (`t = 0.0`) into a clover/scallop shape (`t = 1.0`).
#[allow(clippy::too_many_arguments)]
pub fn morph_circle_to_shape_path(
    cr: &Context,
    cx: f64,
    cy: f64,
    radius: f64,
    t: f64,
    lobes: usize,
    amplitude: f64,
    rotation_rad: f64,
) {
    render_cairo_cmds(
        cr,
        &morph_circle_to_shape_cmds(cx, cy, radius, t, lobes, amplitude, rotation_rad),
    );
}

/// Traces one item of an expressive segmented pill group with larger outer radii
/// and tighter inner radii between adjacent segments.
#[allow(clippy::too_many_arguments, dead_code)]
pub fn segmented_pill_path(
    cr: &Context,
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    outer_r: f64,
    inner_r: f64,
    index: usize,
    count: usize,
) {
    let is_first = index == 0;
    let is_last = count == 0 || index + 1 >= count;
    let max_r = (w.min(h) * 0.5).max(0.0);
    let r_out = outer_r.clamp(0.0, max_r);
    let r_in = inner_r.clamp(0.0, max_r);
    let tl = if is_first { r_out } else { r_in };
    let bl = if is_first { r_out } else { r_in };
    let tr = if is_last { r_out } else { r_in };
    let br = if is_last { r_out } else { r_in };

    cr.new_path();
    cr.arc(x + w - tr, y + tr, tr, -PI * 0.5, 0.0);
    cr.arc(x + w - br, y + h - br, br, 0.0, PI * 0.5);
    cr.arc(x + bl, y + h - bl, bl, PI * 0.5, PI);
    cr.arc(x + tl, y + tl, tl, PI, PI * 1.5);
    cr.close_path();
}
