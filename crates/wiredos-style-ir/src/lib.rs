//! Toolkit-agnostic style intermediate representation for WiredOS.
//!
//! Zero GTK / Cairo / Wayland dependencies in default features.
//! Adapters:
//! - Cairo (`wiredos-shell` / `wiredos-islands`) consumes `PathCmd` and `StyledRectSpec`.
//! - Skia (`feature = "skia"`) renders directly via `tiny-skia` for `wiredos-shell-core`.

use std::f64::consts::TAU;

#[cfg(feature = "skia")]
pub mod render_skia;

/// Normalized RGBA color (`0.0..=1.0`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rgba {
    pub r: f32,
    pub g: f32,
    pub b: f32,
    pub a: f32,
}

impl Rgba {
    pub const TRANSPARENT: Self = Self {
        r: 0.0,
        g: 0.0,
        b: 0.0,
        a: 0.0,
    };

    pub const fn new(r: f32, g: f32, b: f32, a: f32) -> Self {
        Self { r, g, b, a }
    }
}

/// Parses `#RRGGBB`, `#RRGGBBAA`, or `#RGB` into normalized `Rgba`.
pub fn parse_hex_rgba(hex: &str) -> Rgba {
    let s = hex.trim().trim_start_matches('#');
    let parse_pair = |i: usize| -> Option<u8> { u8::from_str_radix(s.get(i..i + 2)?, 16).ok() };
    match s.len() {
        3 => {
            let r = u8::from_str_radix(&s[0..1], 16).unwrap_or(0) * 17;
            let g = u8::from_str_radix(&s[1..2], 16).unwrap_or(0) * 17;
            let b = u8::from_str_radix(&s[2..3], 16).unwrap_or(0) * 17;
            Rgba::new(r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0, 1.0)
        }
        6 => {
            let r = parse_pair(0).unwrap_or(0);
            let g = parse_pair(2).unwrap_or(0);
            let b = parse_pair(4).unwrap_or(0);
            Rgba::new(r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0, 1.0)
        }
        8 => {
            let r = parse_pair(0).unwrap_or(0);
            let g = parse_pair(2).unwrap_or(0);
            let b = parse_pair(4).unwrap_or(0);
            let a = parse_pair(6).unwrap_or(255);
            Rgba::new(
                r as f32 / 255.0,
                g as f32 / 255.0,
                b as f32 / 255.0,
                a as f32 / 255.0,
            )
        }
        _ => Rgba::TRANSPARENT,
    }
}

/// Core semantic palette tokens shared across Cairo and Skia renderers.
#[derive(Clone, Debug, PartialEq)]
pub struct ThemePaletteIr {
    pub primary: Rgba,
    pub on_primary: Rgba,
    pub surface: Rgba,
    pub surface_container: Rgba,
    pub surface_container_high: Rgba,
    pub on_surface: Rgba,
    pub on_surface_variant: Rgba,
    pub outline: Rgba,
    pub error: Rgba,
    pub is_dark: bool,
    pub roundness: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StyledRectFillMode {
    SolidSingleStop,
    SolidColor,
    LinearGradient,
    RadialGradient,
    Halftone,
    Transparent,
}

pub fn styled_rect_fill_mode_from_parts(
    gradient_type: &str,
    stops_len: usize,
    has_solid: bool,
) -> StyledRectFillMode {
    let single = stops_len == 1;
    let is_lin_or_rad = matches!(gradient_type, "linear" | "radial");
    if is_lin_or_rad && !single && stops_len >= 2 {
        if gradient_type == "linear" {
            StyledRectFillMode::LinearGradient
        } else {
            StyledRectFillMode::RadialGradient
        }
    } else if gradient_type == "halftone" {
        StyledRectFillMode::Halftone
    } else if single && is_lin_or_rad {
        StyledRectFillMode::SolidSingleStop
    } else if has_solid && !matches!(gradient_type, "linear" | "radial" | "halftone") {
        StyledRectFillMode::SolidColor
    } else {
        StyledRectFillMode::Transparent
    }
}

pub fn halftone_dot_radius(
    projection: f64,
    active_start: f64,
    active_end: f64,
    dot_min: f64,
    dot_max: f64,
) -> f64 {
    let active_range = (active_end - active_start).max(0.001);
    if projection < active_start {
        let growth = (active_start - projection) / active_range;
        dot_max * (1.0 + growth)
    } else if projection > active_end {
        0.0
    } else {
        let t = (projection - active_start) / active_range;
        dot_max + (dot_min - dot_max) * t
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GradientStop {
    pub color: Rgba,
    pub pos: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct StyledRectSpec {
    pub fill_mode: StyledRectFillMode,
    pub solid_color: Option<Rgba>,
    pub stops: Vec<GradientStop>,
    pub start: (f64, f64),
    pub end: (f64, f64),
    pub radius: f64,
    pub border_width: f64,
    pub border_color: Option<Rgba>,
    pub opacity: f64,
}

/// Toolkit-agnostic vector path command.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PathCmd {
    MoveTo(f64, f64),
    LineTo(f64, f64),
    Close,
}

/// Superellipse (squircle) path commands centered at `(cx, cy)`.
pub fn squircle_cmds(cx: f64, cy: f64, rx: f64, ry: f64, exponent: f64) -> Vec<PathCmd> {
    let rx = rx.max(0.5);
    let ry = ry.max(0.5);
    let n = exponent.clamp(2.0, 8.0);
    let inv_n = 2.0 / n;
    let steps = 64usize;
    let mut cmds = Vec::with_capacity(steps + 2);
    for i in 0..=steps {
        let theta = (i as f64 / steps as f64) * TAU;
        let ct = theta.cos();
        let st = theta.sin();
        let x = cx + rx * ct.signum() * ct.abs().powf(inv_n);
        let y = cy + ry * st.signum() * st.abs().powf(inv_n);
        if i == 0 {
            cmds.push(PathCmd::MoveTo(x, y));
        } else {
            cmds.push(PathCmd::LineTo(x, y));
        }
    }
    cmds.push(PathCmd::Close);
    cmds
}

/// Clover (4 lobes) or scallop/cookie (8–12 lobes) polar curve commands.
pub fn clover_cmds(
    cx: f64,
    cy: f64,
    radius: f64,
    lobes: usize,
    amplitude: f64,
    rotation_rad: f64,
) -> Vec<PathCmd> {
    let r_base = radius.max(0.5);
    let k = lobes.max(3) as f64;
    let amp = amplitude.clamp(0.0, 0.35);
    let steps = (lobes.max(4) * 16).min(192);
    let mut cmds = Vec::with_capacity(steps + 2);
    for i in 0..=steps {
        let theta = (i as f64 / steps as f64) * TAU;
        let r = r_base * (1.0 + amp * (k * theta).cos());
        let a = theta + rotation_rad;
        let x = cx + r * a.cos();
        let y = cy + r * a.sin();
        if i == 0 {
            cmds.push(PathCmd::MoveTo(x, y));
        } else {
            cmds.push(PathCmd::LineTo(x, y));
        }
    }
    cmds.push(PathCmd::Close);
    cmds
}

/// Smoothly morphs a circle (`t = 0.0`) into a clover/scallop shape (`t = 1.0`).
#[allow(clippy::too_many_arguments)]
pub fn morph_circle_to_shape_cmds(
    cx: f64,
    cy: f64,
    radius: f64,
    t: f64,
    lobes: usize,
    amplitude: f64,
    rotation_rad: f64,
) -> Vec<PathCmd> {
    let eased = emphasized_decelerate(t);
    clover_cmds(cx, cy, radius, lobes, amplitude * eased, rotation_rad)
}

/// M3 Expressive Emphasized Decelerate curve (`0.0 -> 1.0`).
pub fn emphasized_decelerate(t: f64) -> f64 {
    if !t.is_finite() {
        return 0.0;
    }
    let u = t.clamp(0.0, 1.0);
    let inv = 1.0 - u;
    1.0 - inv * inv * inv * inv
}

/// Advances a critically damped spring by `dt` seconds.
/// Returns `true` while still animating and snaps cleanly to `target` (0 Hz at rest).
pub fn damped_spring_step(
    value: &mut f64,
    velocity: &mut f64,
    target: f64,
    dt: f64,
    stiffness: f64,
    damping: f64,
) -> bool {
    if !value.is_finite() || !velocity.is_finite() || !target.is_finite() || dt <= 0.0 {
        *value = if target.is_finite() { target } else { 0.0 };
        *velocity = 0.0;
        return false;
    }
    let clamped_dt = dt.min(0.05);
    let disp = *value - target;
    let accel = -stiffness * disp - damping * *velocity;
    *velocity += accel * clamped_dt;
    *value += *velocity * clamped_dt;

    if (*value - target).abs() < 0.001 && velocity.abs() < 0.005 {
        *value = target;
        *velocity = 0.0;
        false
    } else {
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hex_parser_handles_rgb_rrggbb_rrggbbaa() {
        let c = parse_hex_rgba("#ff800080");
        assert!((c.r - 1.0).abs() < 0.01);
        assert!((c.g - 0.502).abs() < 0.01);
        assert!((c.b - 0.0).abs() < 0.01);
        assert!((c.a - 0.502).abs() < 0.01);
    }

    #[test]
    fn fill_mode_matches_priority_table() {
        assert_eq!(
            styled_rect_fill_mode_from_parts("linear", 2, true),
            StyledRectFillMode::LinearGradient
        );
        assert_eq!(
            styled_rect_fill_mode_from_parts("radial", 1, true),
            StyledRectFillMode::SolidSingleStop
        );
        assert_eq!(
            styled_rect_fill_mode_from_parts("halftone", 0, false),
            StyledRectFillMode::Halftone
        );
        assert_eq!(
            styled_rect_fill_mode_from_parts("solid", 0, true),
            StyledRectFillMode::SolidColor
        );
    }

    #[test]
    fn expressive_cmds_produce_closed_paths() {
        let sq = squircle_cmds(16.0, 16.0, 12.0, 12.0, 4.0);
        assert!(matches!(sq.first(), Some(PathCmd::MoveTo(_, _))));
        assert!(matches!(sq.last(), Some(PathCmd::Close)));
        let cl = clover_cmds(16.0, 16.0, 12.0, 4, 0.2, 0.0);
        assert!(matches!(cl.first(), Some(PathCmd::MoveTo(_, _))));
        assert!(matches!(cl.last(), Some(PathCmd::Close)));
    }
}
