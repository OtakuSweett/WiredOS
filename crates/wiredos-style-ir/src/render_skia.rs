//! `tiny-skia` rendering adapter for `wiredos-style-ir` (used by `wiredos-shell-core` in Phases 4–5).

use crate::{PathCmd, Rgba, StyledRectFillMode, StyledRectSpec};
use tiny_skia::{
    Color, FillRule, GradientStop as SkStop, LinearGradient, Paint, Path, PathBuilder, PixmapMut,
    Point, RadialGradient, SpreadMode, Stroke, Transform,
};

fn to_sk_color(c: Rgba, opacity: f64) -> Color {
    let a = (f64::from(c.a) * opacity.clamp(0.0, 1.0)).clamp(0.0, 1.0) as f32;
    Color::from_rgba(
        c.r.clamp(0.0, 1.0),
        c.g.clamp(0.0, 1.0),
        c.b.clamp(0.0, 1.0),
        a,
    )
    .unwrap_or(Color::TRANSPARENT)
}

/// Converts toolkit-agnostic `PathCmd` slices into a `tiny-skia` `Path`.
pub fn build_path(cmds: &[PathCmd]) -> Option<Path> {
    let mut pb = PathBuilder::new();
    for cmd in cmds {
        match *cmd {
            PathCmd::MoveTo(x, y) => pb.move_to(x as f32, y as f32),
            PathCmd::LineTo(x, y) => pb.line_to(x as f32, y as f32),
            PathCmd::Close => pb.close(),
        }
    }
    pb.finish()
}

/// Builds a rounded rectangle path (falls back to sharp rect when `radius <= 0.5`).
pub fn rounded_rect_path(x: f32, y: f32, w: f32, h: f32, radius: f32) -> Option<Path> {
    let r = radius.clamp(0.0, (w.min(h) * 0.5).max(0.0));
    if r <= 0.5 {
        return tiny_skia::Rect::from_xywh(x, y, w, h).map(PathBuilder::from_rect);
    }
    let k = 0.552_284_8 * r;
    let mut pb = PathBuilder::new();
    pb.move_to(x + r, y);
    pb.line_to(x + w - r, y);
    pb.cubic_to(x + w - r + k, y, x + w, y + r - k, x + w, y + r);
    pb.line_to(x + w, y + h - r);
    pb.cubic_to(x + w, y + h - r + k, x + w - r + k, y + h, x + w - r, y + h);
    pb.line_to(x + r, y + h);
    pb.cubic_to(x + r - k, y + h, x, y + h - r + k, x, y + h - r);
    pb.line_to(x, y + r);
    pb.cubic_to(x, y + r - k, x + r - k, y, x + r, y);
    pb.close();
    pb.finish()
}

/// Renders a `StyledRectSpec` onto a `tiny-skia` `PixmapMut`.
pub fn render_styled_rect(
    pixmap: &mut PixmapMut<'_>,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    spec: &StyledRectSpec,
) {
    let Some(path) = rounded_rect_path(x, y, w, h, spec.radius as f32) else {
        return;
    };
    let op = spec.opacity.clamp(0.0, 1.0);
    let mut paint = Paint {
        anti_alias: true,
        ..Paint::default()
    };

    match spec.fill_mode {
        StyledRectFillMode::SolidSingleStop => {
            if let Some(first) = spec.stops.first() {
                paint.set_color(to_sk_color(first.color, op));
                pixmap.fill_path(
                    &path,
                    &paint,
                    FillRule::Winding,
                    Transform::identity(),
                    None,
                );
            }
        }
        StyledRectFillMode::SolidColor => {
            if let Some(c) = spec.solid_color {
                paint.set_color(to_sk_color(c, op));
                pixmap.fill_path(
                    &path,
                    &paint,
                    FillRule::Winding,
                    Transform::identity(),
                    None,
                );
            }
        }
        StyledRectFillMode::LinearGradient => {
            let mut raw_stops = spec.stops.iter().take(8).copied().collect::<Vec<_>>();
            raw_stops.sort_by(|a, b| a.pos.total_cmp(&b.pos));
            let stops: Vec<_> = raw_stops
                .into_iter()
                .map(|s| SkStop::new(s.pos.clamp(0.0, 1.0) as f32, to_sk_color(s.color, op)))
                .collect();
            let start = Point::from_xy(x + spec.start.0 as f32 * w, y + spec.start.1 as f32 * h);
            let end = Point::from_xy(x + spec.end.0 as f32 * w, y + spec.end.1 as f32 * h);
            if let Some(shader) =
                LinearGradient::new(start, end, stops, SpreadMode::Pad, Transform::identity())
            {
                paint.shader = shader;
                pixmap.fill_path(
                    &path,
                    &paint,
                    FillRule::Winding,
                    Transform::identity(),
                    None,
                );
            }
        }
        StyledRectFillMode::RadialGradient => {
            let mut raw_stops = spec.stops.iter().take(8).copied().collect::<Vec<_>>();
            raw_stops.sort_by(|a, b| a.pos.total_cmp(&b.pos));
            let stops: Vec<_> = raw_stops
                .into_iter()
                .map(|s| SkStop::new(s.pos.clamp(0.0, 1.0) as f32, to_sk_color(s.color, op)))
                .collect();
            let center = Point::from_xy(x + spec.start.0 as f32 * w, y + spec.start.1 as f32 * h);
            let radius = w.max(h) * 0.7;
            if let Some(shader) = RadialGradient::new(
                center,
                center,
                radius,
                stops,
                SpreadMode::Pad,
                Transform::identity(),
            ) {
                paint.shader = shader;
                pixmap.fill_path(
                    &path,
                    &paint,
                    FillRule::Winding,
                    Transform::identity(),
                    None,
                );
            }
        }
        StyledRectFillMode::Halftone | StyledRectFillMode::Transparent => {}
    }

    if spec.border_width > 0.0
        && let Some(bc) = spec.border_color
    {
        let mut stroke_paint = Paint {
            anti_alias: true,
            ..Paint::default()
        };
        stroke_paint.set_color(to_sk_color(bc, op));
        let stroke = Stroke {
            width: spec.border_width as f32,
            ..Stroke::default()
        };
        pixmap.stroke_path(&path, &stroke_paint, &stroke, Transform::identity(), None);
    }
}
