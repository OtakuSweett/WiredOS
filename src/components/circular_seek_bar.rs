use super::*;

#[derive(Clone, Debug, PartialEq)]
pub struct CircularSeekBarConfig {
    pub value: f64,
    pub start_angle_deg: f64,
    pub span_angle_deg: f64,
    pub accent_color: String,
    pub track_color: String,
    pub line_width: f64,
    pub ring_padding: f64,
    pub enabled: bool,
    pub dashed: bool,
    pub dashed_active: bool,
    pub wavy: bool,
    pub wave_amplitude: f64,
    pub wave_frequency: f64,
    pub handle_spacing: f64,
    pub target_spacing: f64,
}

impl Default for CircularSeekBarConfig {
    fn default() -> Self {
        let pal = ThemePalette::load();
        Self {
            value: 0.0,
            start_angle_deg: 180.0,
            span_angle_deg: 180.0,
            accent_color: pal.primary,
            track_color: pal.outline,
            line_width: 6.0,
            ring_padding: 12.0,
            enabled: true,
            dashed: false,
            dashed_active: false,
            wavy: false,
            wave_amplitude: 0.0,
            wave_frequency: 0.0,
            handle_spacing: 10.0,
            target_spacing: 6.0,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CircularSeekBarGeometry {
    pub cx: f64,
    pub cy: f64,
    pub radius: f64,
    pub gap_angle_deg: f64,
    pub current_angle_rad: f64,
    pub progress_start_deg: f64,
    pub progress_sweep_deg: f64,
    pub track_start_deg: f64,
    pub track_sweep_deg: f64,
    pub handle_start: (f64, f64),
    pub handle_end: (f64, f64),
}

pub fn circular_seek_bar_geometry(
    width: f64,
    height: f64,
    cfg: &CircularSeekBarConfig,
    effective_value: f64,
    handle_offset: f64,
) -> CircularSeekBarGeometry {
    let cx = width * 0.5;
    let cy = height * 0.5;
    let radius = ((width.min(height) * 0.5) - cfg.ring_padding).max(1.0);
    let eff = effective_value.clamp(0.0, 1.0);
    let gap_angle_rad = (cfg.handle_spacing * 0.5) / radius.max(1.0);
    let gap_angle_deg = gap_angle_rad.to_degrees();
    let current_angle_rad = (cfg.start_angle_deg + cfg.span_angle_deg * eff).to_radians();

    let progress_start_deg = cfg.start_angle_deg;
    let progress_sweep_deg = ((cfg.span_angle_deg * eff) - gap_angle_deg).max(0.0);
    let track_start_deg = cfg.start_angle_deg + (cfg.span_angle_deg * eff) + gap_angle_deg;
    let track_sweep_deg = ((cfg.span_angle_deg * (1.0 - eff)) - gap_angle_deg).max(0.0);

    let cos_a = current_angle_rad.cos();
    let sin_a = current_angle_rad.sin();
    let handle_start = (
        cx + (radius - handle_offset) * cos_a,
        cy + (radius - handle_offset) * sin_a,
    );
    let handle_end = (
        cx + (radius + handle_offset) * cos_a,
        cy + (radius + handle_offset) * sin_a,
    );

    CircularSeekBarGeometry {
        cx,
        cy,
        radius,
        gap_angle_deg,
        current_angle_rad,
        progress_start_deg,
        progress_sweep_deg,
        track_start_deg,
        track_sweep_deg,
        handle_start,
        handle_end,
    }
}

#[allow(clippy::too_many_arguments)]
pub fn circular_seek_bar_wavy_arc_points(
    cx: f64,
    cy: f64,
    base_radius: f64,
    start_deg: f64,
    end_deg: f64,
    wave_freq: f64,
    wave_amp: f64,
    phase: f64,
) -> Vec<(f64, f64)> {
    if start_deg >= end_deg - 0.1 {
        return Vec::new();
    }
    let mut points = Vec::new();
    let step = 0.5;
    let mut angle_deg = start_deg;
    while angle_deg <= end_deg + 0.001 {
        let clamped_deg = angle_deg.min(end_deg);
        let angle_rad = clamped_deg.to_radians();
        let wave_offset = (angle_rad * wave_freq + phase).sin() * wave_amp;
        let r = base_radius + wave_offset;
        points.push((cx + r * angle_rad.cos(), cy + r * angle_rad.sin()));
        if clamped_deg >= end_deg {
            break;
        }
        angle_deg += step;
    }
    points
}

pub fn circular_seek_bar_value_from_point(
    mouse_x: f64,
    mouse_y: f64,
    width: f64,
    height: f64,
    start_angle_deg: f64,
    span_angle_deg: f64,
) -> f64 {
    let center_x = width * 0.5;
    let center_y = height * 0.5;
    let mut angle = (mouse_y - center_y).atan2(mouse_x - center_x);
    if angle < 0.0 {
        angle += 2.0 * PI;
    }
    let start_rad = start_angle_deg.to_radians();
    let span_rad = span_angle_deg.to_radians().max(1e-6);
    let mut rel_angle = angle - start_rad;
    while rel_angle < 0.0 {
        rel_angle += 2.0 * PI;
    }
    while rel_angle >= 2.0 * PI {
        rel_angle -= 2.0 * PI;
    }
    if rel_angle <= span_rad {
        (rel_angle / span_rad).clamp(0.0, 1.0)
    } else {
        let dist_to_end = rel_angle - span_rad;
        let dist_to_start = 2.0 * PI - rel_angle;
        if dist_to_end < dist_to_start {
            1.0
        } else {
            0.0
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub fn draw_circular_seek_bar(
    cr: &gtk4::cairo::Context,
    w: f64,
    h: f64,
    cfg: &CircularSeekBarConfig,
    effective_value: f64,
    handle_offset: f64,
    handle_width: f64,
    dash_len: f64,
    gap_len: f64,
    dash_phase: f64,
    wave_phase: f64,
) {
    let geom = circular_seek_bar_geometry(w, h, cfg, effective_value, handle_offset);
    let pal = ThemePalette::load();
    let accent = parse_hex_rgb(&pal.resolve_color(&cfg.accent_color));
    let track = parse_hex_rgb(&pal.resolve_color(&cfg.track_color));
    let handle_rgb = parse_hex_rgb(&pal.over_background);

    cr.set_line_cap(gtk4::cairo::LineCap::Round);
    cr.set_line_join(gtk4::cairo::LineJoin::Round);

    // 1. Progress arc (wavy polyline OR solid/dashed arc)
    if geom.progress_sweep_deg > 0.01 {
        cr.set_source_rgba(accent.0, accent.1, accent.2, 1.0);
        cr.set_line_width(cfg.line_width.max(0.5));
        if cfg.dashed && gap_len > 0.01 {
            // `phase` animating 0 → -cycleLength ("move forward along the
            // path"). Cairo/Qt share the dash-offset convention (positive
            // offset shifts the pattern backward), so the offset must be the
            // raw (negative, decreasing) phase, NOT its negation.
            cr.set_dash(&[dash_len.max(0.5), gap_len.max(0.0)], dash_phase);
        } else {
            cr.set_dash(&[], 0.0);
        }
        if cfg.wavy {
            let pts = circular_seek_bar_wavy_arc_points(
                geom.cx,
                geom.cy,
                geom.radius,
                geom.progress_start_deg,
                geom.progress_start_deg + geom.progress_sweep_deg,
                cfg.wave_frequency,
                cfg.wave_amplitude,
                wave_phase,
            );
            if let Some(&(x0, y0)) = pts.first() {
                cr.new_sub_path();
                cr.move_to(x0, y0);
                for &(px, py) in &pts[1..] {
                    cr.line_to(px, py);
                }
                let _ = cr.stroke();
            }
        } else {
            cr.new_sub_path();
            cr.arc(
                geom.cx,
                geom.cy,
                geom.radius,
                geom.progress_start_deg.to_radians(),
                (geom.progress_start_deg + geom.progress_sweep_deg).to_radians(),
            );
            let _ = cr.stroke();
        }
        cr.set_dash(&[], 0.0);
    }

    // 2. Track (Background)
    if geom.track_sweep_deg > 0.01 {
        cr.set_source_rgba(track.0, track.1, track.2, 1.0);
        cr.set_line_width(cfg.line_width.max(0.5));
        cr.new_sub_path();
        cr.arc(
            geom.cx,
            geom.cy,
            geom.radius,
            geom.track_start_deg.to_radians(),
            (geom.track_start_deg + geom.track_sweep_deg).to_radians(),
        );
        let _ = cr.stroke();
    }

    // 3. Handle (Line)
    cr.set_source_rgba(handle_rgb.0, handle_rgb.1, handle_rgb.2, 1.0);
    cr.set_line_width(handle_width.max(0.5));
    cr.new_sub_path();
    cr.move_to(geom.handle_start.0, geom.handle_start.1);
    cr.line_to(geom.handle_end.0, geom.handle_end.1);
    let _ = cr.stroke();
}

struct CircularSeekBarInner {
    area: DrawingArea,
    config: RefCell<CircularSeekBarConfig>,
    is_dragging: Cell<bool>,
    drag_value: Cell<f64>,
    handle_offset: RefCell<AnimTrack>,
    handle_width: RefCell<AnimTrack>,
    dash_len: RefCell<AnimTrack>,
    gap_len: RefCell<AnimTrack>,
    marquee_phase: Cell<f64>,
    wave_phase: Cell<f64>,
    last_wave_step_ms: Cell<i64>,
    last_tick_ms: Cell<Option<i64>>,
    ticking: Cell<bool>,
    on_value_edited: RefCell<ValueChangedCb>,
    on_dragging_changed: RefCell<DraggingChangedCb>,
}

impl CircularSeekBarInner {
    fn dash_targets(cfg: &CircularSeekBarConfig) -> (f64, f64, f64) {
        let base_dash = cfg.line_width * 2.5;
        let cycle = base_dash + cfg.target_spacing;
        if cfg.dashed_active {
            (base_dash, cfg.target_spacing, cycle)
        } else {
            (base_dash + cfg.target_spacing, 0.0, cycle)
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
            let now_us = glib::monotonic_time();
            let now_ms = now_us / 1000;
            let dt_ms = inner
                .last_tick_ms
                .replace(Some(now_ms))
                .map_or(16, |prev| (now_ms - prev).clamp(1, 100));

            let mut running = inner.handle_offset.borrow_mut().advance(now_us);
            running |= inner.handle_width.borrow_mut().advance(now_us);
            running |= inner.dash_len.borrow_mut().advance(now_us);
            running |= inner.gap_len.borrow_mut().advance(now_us);

            let (cycle_len, marquee_on, wave_on) = {
                let cfg = inner.config.borrow();
                let (_, _, cycle) = Self::dash_targets(&cfg);
                let visible = inner.area.is_mapped();
                let mq = (cfg.dashed_active || cfg.wavy) && visible && cycle > 0.0;
                let wv = cfg.wavy && visible && (cfg.value > 0.0 || inner.is_dragging.get());
                (cycle, mq, wv)
            };

            if marquee_on {
                let next_p =
                    (inner.marquee_phase.get() - (dt_ms as f64 / 1000.0) * cycle_len) % cycle_len;
                inner.marquee_phase.set(next_p);
                running = true;
            }
            if wave_on {
                if now_ms - inner.last_wave_step_ms.get() >= 32 {
                    inner.last_wave_step_ms.set(now_ms);
                    inner
                        .wave_phase
                        .set((inner.wave_phase.get() + 0.1) % (2.0 * PI));
                }
                running = true;
            }

            inner.area.queue_draw();
            if running {
                glib::ControlFlow::Continue
            } else {
                inner.last_tick_ms.set(None);
                inner.ticking.set(false);
                glib::ControlFlow::Break
            }
        });
    }

    fn update_value_from_pointer(&self, x: f64, y: f64) {
        let (start_deg, span_deg) = {
            let cfg = self.config.borrow();
            (cfg.start_angle_deg, cfg.span_angle_deg)
        };
        let w = f64::from(self.area.width().max(1));
        let h = f64::from(self.area.height().max(1));
        let progress = circular_seek_bar_value_from_point(x, y, w, h, start_deg, span_deg);
        self.drag_value.set(progress);
        self.area.queue_draw();
    }
}

#[derive(Clone)]
pub struct CircularSeekBar {
    pub area: DrawingArea,
    inner: Rc<CircularSeekBarInner>,
}

impl CircularSeekBar {
    pub fn new(config: CircularSeekBarConfig) -> Self {
        let area = DrawingArea::new();
        area.set_cursor_from_name(Some(if config.enabled { "pointer" } else { "default" }));
        let (init_dash, init_gap, _) = CircularSeekBarInner::dash_targets(&config);
        let lw = config.line_width;

        let inner = Rc::new(CircularSeekBarInner {
            area: area.clone(),
            config: RefCell::new(config),
            is_dragging: Cell::new(false),
            drag_value: Cell::new(0.0),
            handle_offset: RefCell::new(AnimTrack::new(6.0, EasingCurve::OutCubic)),
            handle_width: RefCell::new(AnimTrack::new(lw, EasingCurve::OutCubic)),
            dash_len: RefCell::new(AnimTrack::new(init_dash, EasingCurve::InOutQuad)),
            gap_len: RefCell::new(AnimTrack::new(init_gap, EasingCurve::InOutQuad)),
            marquee_phase: Cell::new(0.0),
            wave_phase: Cell::new(0.0),
            last_wave_step_ms: Cell::new(0),
            last_tick_ms: Cell::new(None),
            ticking: Cell::new(false),
            on_value_edited: RefCell::new(None),
            on_dragging_changed: RefCell::new(None),
        });

        let draw_w = Rc::downgrade(&inner);
        area.set_draw_func(move |_, cr, w, h| {
            let Some(inner) = draw_w.upgrade() else {
                return;
            };
            let cfg = inner.config.borrow();
            let eff = if inner.is_dragging.get() {
                inner.drag_value.get()
            } else {
                cfg.value
            };
            draw_circular_seek_bar(
                cr,
                f64::from(w),
                f64::from(h),
                &cfg,
                eff,
                inner.handle_offset.borrow().current,
                inner.handle_width.borrow().current,
                inner.dash_len.borrow().current,
                inner.gap_len.borrow().current,
                inner.marquee_phase.get(),
                inner.wave_phase.get(),
            );
        });

        let drag = GestureDrag::new();
        drag.set_button(1);
        let begin_w = Rc::downgrade(&inner);
        drag.connect_drag_begin(move |_, sx, sy| {
            let Some(inner) = begin_w.upgrade() else {
                return;
            };
            if !inner.config.borrow().enabled {
                return;
            }
            inner.is_dragging.set(true);
            let (cur_v, lw) = {
                let c = inner.config.borrow();
                (c.value, c.line_width)
            };
            inner.drag_value.set(cur_v);
            let now = glib::monotonic_time();
            inner.handle_offset.borrow_mut().set_target(9.0, 200, now);
            inner
                .handle_width
                .borrow_mut()
                .set_target(lw * 0.5, 200, now);
            if let Some(cb) = inner.on_dragging_changed.borrow().as_ref().cloned() {
                cb(true);
            }
            inner.update_value_from_pointer(sx, sy);
            inner.ensure_tick();
        });
        let upd_w = Rc::downgrade(&inner);
        drag.connect_drag_update(move |gesture, dx, dy| {
            let Some(inner) = upd_w.upgrade() else {
                return;
            };
            if !inner.is_dragging.get() {
                return;
            }
            if let Some((sx, sy)) = gesture.start_point() {
                inner.update_value_from_pointer(sx + dx, sy + dy);
            }
        });
        let end_w = Rc::downgrade(&inner);
        drag.connect_drag_end(move |_, _, _| {
            let Some(inner) = end_w.upgrade() else {
                return;
            };
            if !inner.is_dragging.replace(false) {
                return;
            }
            let lw = inner.config.borrow().line_width;
            let now = glib::monotonic_time();
            inner.handle_offset.borrow_mut().set_target(6.0, 200, now);
            inner.handle_width.borrow_mut().set_target(lw, 200, now);
            inner.ensure_tick();
            if let Some(cb) = inner.on_dragging_changed.borrow().as_ref().cloned() {
                cb(false);
            }
            let edited = inner.drag_value.get();
            let cb = inner.on_value_edited.borrow().as_ref().cloned();
            if let Some(cb) = cb {
                cb(edited);
            }
        });
        area.add_controller(drag);

        Self { area, inner }
    }

    pub fn set_value(&self, value: f64) {
        self.inner.config.borrow_mut().value = value.clamp(0.0, 1.0);
        self.inner.area.queue_draw();
        // the value from zero must (re)start the wave tick.
        self.inner.ensure_tick();
    }

    pub fn set_enabled(&self, enabled: bool) {
        self.inner.config.borrow_mut().enabled = enabled;
        self.inner
            .area
            .set_cursor_from_name(Some(if enabled { "pointer" } else { "default" }));
    }

    pub fn set_wave_amplitude(&self, amplitude: f64) {
        self.inner.config.borrow_mut().wave_amplitude = amplitude;
        self.inner.area.queue_draw();
    }

    pub fn set_colors(&self, accent_color: &str, track_color: &str) {
        let mut changed = false;
        if let Ok(mut cfg) = self.inner.config.try_borrow_mut() {
            if cfg.accent_color != accent_color {
                cfg.accent_color = accent_color.to_owned();
                changed = true;
            }
            if cfg.track_color != track_color {
                cfg.track_color = track_color.to_owned();
                changed = true;
            }
        }
        if changed {
            self.inner.area.queue_draw();
        }
    }

    pub fn on_value_edited<F: Fn(f64) + 'static>(&self, cb: F) {
        *self.inner.on_value_edited.borrow_mut() = Some(Rc::new(cb));
    }

    pub fn on_dragging_changed<F: Fn(bool) + 'static>(&self, cb: F) {
        *self.inner.on_dragging_changed.borrow_mut() = Some(Rc::new(cb));
    }
}
