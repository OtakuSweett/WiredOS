use super::*;

#[derive(Clone, Debug, PartialEq)]
pub struct BgShadowSpec {
    pub enabled: bool,
    pub horizontal_offset: f64,
    pub vertical_offset: f64,
    pub blur: f64,
    pub color: String,
    pub opacity: f64,
}

impl Default for BgShadowSpec {
    fn default() -> Self {
        Self {
            enabled: true,
            horizontal_offset: 0.0,
            vertical_offset: 2.0,
            blur: 0.5,
            color: ThemePalette::load().shadow_color(),
            opacity: 1.0,
        }
    }
}

#[cfg(test)]
pub fn bg_shadow_spec() -> BgShadowSpec {
    BgShadowSpec::default()
}

pub fn theme_shadow_spec() -> BgShadowSpec {
    let (x, y, blur, opacity, color) = ThemePalette::load().theme_shadow_params();
    BgShadowSpec {
        enabled: true,
        horizontal_offset: f64::from(x),
        vertical_offset: f64::from(y),
        blur,
        color,
        opacity,
    }
}

pub fn draw_bg_shadow(
    cr: &gtk4::cairo::Context,
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    radius: f64,
    spec: &BgShadowSpec,
) {
    if !spec.enabled || spec.opacity <= 0.0 || w <= 0.0 || h <= 0.0 {
        return;
    }
    let (r, g, b) = parse_hex_rgb(&spec.color);
    let spread = (spec.blur.clamp(0.0, 1.0) * 16.0).round().max(1.0);
    let steps = spread as i32;
    for i in (1..=steps).rev() {
        let t = f64::from(i) / f64::from(steps.max(1));
        let pad = f64::from(i);
        let alpha = 0.032 * (1.0 - t * 0.72) * spec.opacity.clamp(0.0, 1.0);
        rounded_rect(
            cr,
            x + spec.horizontal_offset - pad,
            y + spec.vertical_offset - pad,
            w + pad * 2.0,
            h + pad * 2.0,
            radius + pad,
        );
        cr.set_source_rgba(r, g, b, alpha);
        let _ = cr.fill();
    }
}
