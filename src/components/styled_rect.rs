use super::*;

pub use wiredos_style_ir::{StyledRectFillMode, halftone_dot_radius};

pub fn styled_rect_fill_mode(cfg: &crate::theme::StyledRectFullConfig) -> StyledRectFillMode {
    wiredos_style_ir::styled_rect_fill_mode_from_parts(
        cfg.gradient_type.as_str(),
        cfg.gradient_stops.len(),
        cfg.solid_color.is_some(),
    )
}

pub fn fill_styled_rect_pattern(
    cr: &gtk4::cairo::Context,
    w: f64,
    h: f64,
    cfg: &crate::theme::StyledRectFullConfig,
    rect_opacity: f64,
) {
    let op = rect_opacity.clamp(0.0, 1.0);
    let sorted_stops = |stops: &[(String, f64)]| -> Vec<(String, f64)> {
        let mut s: Vec<(String, f64)> = stops.iter().take(8).cloned().collect();
        s.sort_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal));
        s
    };
    match styled_rect_fill_mode(cfg) {
        StyledRectFillMode::SolidSingleStop => {
            if let Some((col, _)) = cfg.gradient_stops.first() {
                let (r, g, b, a) = crate::theme::parse_hex_rgba(col);
                cr.set_source_rgba(r, g, b, op * a);
                let _ = cr.paint();
            }
        }
        StyledRectFillMode::SolidColor => {
            if let Some(col) = cfg.solid_color.as_deref() {
                let (r, g, b, a) = crate::theme::parse_hex_rgba(col);
                cr.set_source_rgba(r, g, b, op * a);
                let _ = cr.paint();
            }
        }
        StyledRectFillMode::LinearGradient => {
            let angle_rad = cfg.gradient_angle.to_radians();
            let dx = angle_rad.sin();
            let dy = angle_rad.cos();
            let cx = w * 0.5;
            let cy = h * 0.5;
            let corners = [(-cx, -cy), (cx, -cy), (-cx, cy), (cx, cy)];
            let (mut min_p, mut max_p) = (f64::INFINITY, f64::NEG_INFINITY);
            for &(px, py) in &corners {
                let proj = px * dx + py * dy;
                min_p = min_p.min(proj);
                max_p = max_p.max(proj);
            }
            let pat = gtk4::cairo::LinearGradient::new(
                cx + dx * min_p,
                cy + dy * min_p,
                cx + dx * max_p,
                cy + dy * max_p,
            );
            for (col, pos) in sorted_stops(&cfg.gradient_stops) {
                let (r, g, b, a) = crate::theme::parse_hex_rgba(&col);
                pat.add_color_stop_rgba(pos.clamp(0.0, 1.0), r, g, b, op * a);
            }
            let _ = cr.set_source(&pat);
            let _ = cr.paint();
        }
        StyledRectFillMode::RadialGradient => {
            let cx = cfg.gradient_center_x * w;
            let cy = cfg.gradient_center_y * h;
            let max_r = [(0.0, 0.0), (w, 0.0), (0.0, h), (w, h)]
                .iter()
                .map(|&(px, py)| ((px - cx).powi(2) + (py - cy).powi(2)).sqrt())
                .fold(1.0_f64, f64::max);
            let pat = gtk4::cairo::RadialGradient::new(cx, cy, 0.0, cx, cy, max_r);
            for (col, pos) in sorted_stops(&cfg.gradient_stops) {
                let (r, g, b, a) = crate::theme::parse_hex_rgba(&col);
                pat.add_color_stop_rgba(pos.clamp(0.0, 1.0), r, g, b, op * a);
            }
            let _ = cr.set_source(&pat);
            let _ = cr.paint();
        }
        StyledRectFillMode::Halftone => {
            let (br, bg, bb, ba) = crate::theme::parse_hex_rgba(&cfg.halftone_background_color);
            cr.set_source_rgba(br, bg, bb, op * ba);
            let _ = cr.paint();
        }
        StyledRectFillMode::Transparent => {}
    }
}

#[allow(clippy::too_many_arguments)]
pub fn draw_styled_rect(
    cr: &gtk4::cairo::Context,
    w: f64,
    h: f64,
    radius: f64,
    cfg: &crate::theme::StyledRectFullConfig,
    background_opacity: f64,
    enable_border: bool,
    enable_shadow: bool,
) {
    if w <= 0.0 || h <= 0.0 {
        return;
    }
    let rect_opacity = if background_opacity >= 0.0 {
        background_opacity.clamp(0.0, 1.0)
    } else {
        cfg.opacity.clamp(0.0, 1.0)
    };

    if enable_shadow {
        let sh = theme_shadow_spec();
        draw_bg_shadow(cr, 0.0, 0.0, w, h, radius, &sh);
    }

    let _ = cr.save();
    rounded_rect(cr, 0.0, 0.0, w, h, radius);
    cr.clip();

    match styled_rect_fill_mode(cfg) {
        StyledRectFillMode::SolidSingleStop
        | StyledRectFillMode::SolidColor
        | StyledRectFillMode::LinearGradient
        | StyledRectFillMode::RadialGradient => {
            fill_styled_rect_pattern(cr, w, h, cfg, rect_opacity);
        }
        StyledRectFillMode::Halftone => {
            let (br, bg, bb, ba) = crate::theme::parse_hex_rgba(&cfg.halftone_background_color);
            cr.set_source_rgba(br, bg, bb, rect_opacity * ba);
            let _ = cr.paint();

            let (dr, dg, db, da) = crate::theme::parse_hex_rgba(&cfg.halftone_dot_color);
            cr.set_source_rgba(dr, dg, db, rect_opacity * da);
            let cell_size = (cfg.halftone_dot_max.max(0.5)) * 2.0;
            let angle_rad = cfg.gradient_angle.to_radians();
            let (sin_a, cos_a) = (angle_rad.sin(), angle_rad.cos());
            let (cx, cy) = (w * 0.5, h * 0.5);
            let corners = [(-cx, -cy), (cx, -cy), (-cx, cy), (cx, cy)];
            let (mut min_p, mut max_p) = (f64::INFINITY, f64::NEG_INFINITY);
            for &(px, py) in &corners {
                let proj = px * sin_a + py * cos_a;
                min_p = min_p.min(proj);
                max_p = max_p.max(proj);
            }
            let total_range = max_p - min_p;
            let active_start = min_p + cfg.halftone_start * total_range;
            let active_end = min_p + cfg.halftone_end * total_range;

            let bound_r = ((cx * cx + cy * cy).sqrt() / cell_size).ceil() as i32 + 1;
            for gx in -bound_r..=bound_r {
                for gy in -bound_r..=bound_r {
                    let rx = f64::from(gx) * cell_size;
                    let ry = f64::from(gy) * cell_size;
                    let rel_x = cos_a * rx + sin_a * ry;
                    let rel_y = -sin_a * rx + cos_a * ry;
                    let proj = rel_x * sin_a + rel_y * cos_a;
                    let r_dot = halftone_dot_radius(
                        proj,
                        active_start,
                        active_end,
                        cfg.halftone_dot_min,
                        cfg.halftone_dot_max,
                    );
                    if r_dot > 0.05 {
                        cr.new_sub_path();
                        cr.arc(cx + rel_x, cy + rel_y, r_dot, 0.0, 2.0 * PI);
                        let _ = cr.fill();
                    }
                }
            }
        }
        StyledRectFillMode::Transparent => {}
    }

    let _ = cr.restore();

    if enable_border && cfg.border_width > 0.0 {
        let (r, g, b, a) = crate::theme::parse_hex_rgba(&cfg.border_color);
        let inset = cfg.border_width * 0.5;
        rounded_rect(
            cr,
            inset,
            inset,
            (w - cfg.border_width).max(0.0),
            (h - cfg.border_width).max(0.0),
            (radius - inset).max(0.0),
        );
        cr.set_source_rgba(r, g, b, a);
        cr.set_line_width(cfg.border_width);
        let _ = cr.stroke();
    }
}

struct StyledRectInner {
    bg_area: glib::WeakRef<DrawingArea>,
    variant: RefCell<String>,
    config: RefCell<crate::theme::StyledRectFullConfig>,
    background_opacity: Cell<f64>,
    enable_border: Cell<bool>,
    enable_shadow: Cell<bool>,
    animate_radius: Cell<bool>,
    explicit_radius: Cell<Option<f64>>,
    radius_track: RefCell<AnimTrack>,
    ticking: Cell<bool>,
    epoch: Cell<u64>,
}

impl StyledRectInner {
    fn sync_epoch(&self) {
        let cur_epoch = crate::theme::current_theme_epoch();
        if self.epoch.get() != cur_epoch {
            let variant = self.variant.borrow().clone();
            let cfg = ThemePalette::load().styled_rect_config(&variant);
            let base_r = cfg.radius.unwrap_or_else(|| styling_radius(0));
            let new_r = self.explicit_radius.get().unwrap_or(base_r);
            {
                let mut tr = self.radius_track.borrow_mut();
                tr.current = new_r;
                tr.target = new_r;
                tr.active = false;
            }
            *self.config.borrow_mut() = cfg;
            self.epoch.set(cur_epoch);
        }
    }

    fn queue_draw(&self) {
        if let Some(bg) = self.bg_area.upgrade() {
            bg.queue_draw();
        }
    }

    fn ensure_tick(self: &Rc<Self>) {
        if self.ticking.get() {
            return;
        }
        self.ticking.set(true);
        let weak = Rc::downgrade(self);
        glib::timeout_add_local(Duration::from_millis(16), move || {
            let Some(inner) = weak.upgrade() else {
                return glib::ControlFlow::Break;
            };
            let now = glib::monotonic_time();
            let active = inner.radius_track.borrow_mut().advance(now);
            inner.queue_draw();
            if active {
                glib::ControlFlow::Continue
            } else {
                inner.ticking.set(false);
                glib::ControlFlow::Break
            }
        });
    }
}

#[derive(Clone)]
pub struct StyledRect {
    pub overlay: Overlay,
    inner: Rc<StyledRectInner>,
}

impl StyledRect {
    pub fn new(variant: &str) -> Self {
        let cfg = ThemePalette::load().styled_rect_config(variant);
        let init_radius = cfg.radius.unwrap_or_else(|| styling_radius(0));

        let overlay = Overlay::new();
        let bg_area = DrawingArea::new();
        bg_area.set_can_target(false);
        overlay.set_child(Some(&bg_area));

        let inner = Rc::new(StyledRectInner {
            bg_area: bg_area.downgrade(),
            variant: RefCell::new(variant.to_owned()),
            config: RefCell::new(cfg),
            background_opacity: Cell::new(-1.0),
            enable_border: Cell::new(true),
            enable_shadow: Cell::new(false),
            animate_radius: Cell::new(true),
            explicit_radius: Cell::new(None),
            radius_track: RefCell::new(AnimTrack::new(init_radius, EasingCurve::Linear)),
            ticking: Cell::new(false),
            epoch: Cell::new(crate::theme::current_theme_epoch()),
        });

        let draw_inner = Rc::clone(&inner);
        bg_area.set_draw_func(move |_, cr, w, h| {
            if w <= 0 || h <= 0 {
                return;
            }
            draw_inner.sync_epoch();
            let fw = f64::from(w);
            let fh = f64::from(h);
            let raw_r = draw_inner
                .explicit_radius
                .get()
                .filter(|_| !draw_inner.animate_radius.get())
                .unwrap_or_else(|| draw_inner.radius_track.borrow().current);
            let clamped_r = raw_r.max(0.0).min(fw.min(fh) * 0.5);
            draw_styled_rect(
                cr,
                fw,
                fh,
                clamped_r,
                &draw_inner.config.borrow(),
                draw_inner.background_opacity.get(),
                draw_inner.enable_border.get(),
                draw_inner.enable_shadow.get(),
            );
        });

        let map_inner = Rc::clone(&inner);
        overlay.connect_map(move |_| {
            map_inner.sync_epoch();
            map_inner.queue_draw();
        });

        Self { overlay, inner }
    }

    pub fn set_child(&self, widget: &impl IsA<gtk4::Widget>) {
        self.overlay.add_overlay(widget);
        self.overlay.set_measure_overlay(widget, true);
    }

    pub fn set_variant(&self, variant: &str) {
        *self.inner.variant.borrow_mut() = variant.to_owned();
        let cfg = ThemePalette::load().styled_rect_config(variant);
        if let Some(r) = self.inner.explicit_radius.get().or(cfg.radius) {
            self.set_radius(r);
        }
        *self.inner.config.borrow_mut() = cfg;
        self.inner.queue_draw();
    }

    pub fn set_radius(&self, radius: f64) {
        let r = radius.max(0.0);
        self.inner.explicit_radius.set(Some(r));
        let dur = if self.inner.animate_radius.get() {
            Motion::load().duration(0.25)
        } else {
            0
        };
        let now = glib::monotonic_time();
        self.inner.radius_track.borrow_mut().set_target(r, dur, now);
        self.inner.ensure_tick();
    }

    /// instantly (no Motion-driven transition); callers driving the radius
    /// with their own [`AnimTrack`] (e.g. the FullPlayer play/pause button,
    pub fn set_animate_radius(&self, enabled: bool) {
        self.inner.animate_radius.set(enabled);
    }

    pub fn set_background_opacity(&self, opacity: f64) {
        self.inner.background_opacity.set(opacity);
        self.inner.queue_draw();
    }

    pub fn set_enable_shadow(&self, enable: bool) {
        self.inner.enable_shadow.set(enable);
        self.inner.queue_draw();
    }

    pub fn item_color(&self) -> String {
        self.inner.sync_epoch();
        self.inner.config.borrow().item_color.clone()
    }
}
