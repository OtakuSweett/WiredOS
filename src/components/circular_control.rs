use super::*;

#[derive(Clone, Debug, PartialEq)]
pub struct CircularControlConfig {
    pub show_background: bool,
    pub icon: String,
    pub value: f64,
    pub accent_color: String,
    pub is_toggleable: bool,
    pub is_toggled: bool,
    pub icon_rotation: f64,
    pub enable_icon_rotation: bool,
    pub icon_scale: f64,
    pub handle_spacing: f64,
    pub handle_size: f64,
    pub line_width: f64,
    pub gap_angle: f64,
    /// Radius (px) of the progress/remaining arcs. `16.0` matches
    /// hug the circular button's inner edge (user request).
    pub arc_radius: f64,
    /// dashboard column-5 controls use a smaller value (user request).
    pub icon_size: f64,
    /// dashboard shrinks it so the gray pane circle hugs the ring (user request).
    pub size: i32,
}

impl Default for CircularControlConfig {
    fn default() -> Self {
        Self {
            show_background: true,
            icon: String::new(),
            value: 0.0,
            accent_color: "sr:overprimary".to_string(),
            is_toggleable: false,
            is_toggled: false,
            icon_rotation: 0.0,
            enable_icon_rotation: false,
            icon_scale: 1.0,
            handle_spacing: 6.0,
            handle_size: 8.0,
            line_width: 4.0,
            gap_angle: 45.0,
            arc_radius: 16.0,
            icon_size: 18.0,
            size: 48,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CircularControlArcs {
    pub base_start_rad: f64,
    pub progress_end_rad: Option<f64>,
    pub handle_angle_rad: f64,
    pub remaining_arc: Option<(f64, f64)>,
}

pub fn circular_control_arcs(
    angle_deg: f64,
    radius: f64,
    gap_angle_deg: f64,
    handle_spacing: f64,
) -> CircularControlArcs {
    let base_start_rad = FRAC_PI_2 + gap_angle_deg.to_radians();
    let progress_angle_rad = angle_deg.to_radians();
    let handle_gap_rad = handle_spacing * (360.0 / (2.0 * PI * radius.max(1.0))) * PI / 180.0;
    let progress_end = base_start_rad + progress_angle_rad - handle_gap_rad;
    let progress_end_rad = if angle_deg > 1.0 && progress_end > base_start_rad + 0.01 {
        Some(progress_end)
    } else {
        None
    };
    let handle_angle_rad = base_start_rad + progress_angle_rad;
    let remaining_start = base_start_rad + progress_angle_rad + handle_gap_rad;
    let total_angle = (360.0 - 2.0 * gap_angle_deg).to_radians();
    let remaining_end = base_start_rad + total_angle;
    let remaining_arc = if remaining_start < remaining_end {
        Some((remaining_start, remaining_end))
    } else {
        None
    };
    CircularControlArcs {
        base_start_rad,
        progress_end_rad,
        handle_angle_rad,
        remaining_arc,
    }
}

pub fn circular_control_target_angle(value: f64, gap_angle_deg: f64) -> f64 {
    value.clamp(0.0, 1.0) * (360.0 - 2.0 * gap_angle_deg)
}

pub fn circular_control_drag_value(drag_start_value: f64, delta_y: f64) -> f64 {
    let delta_value = delta_y / 100.0;
    ((drag_start_value + delta_value).clamp(0.0, 1.0) * 100.0).round() / 100.0
}

pub fn circular_control_wheel_step(current: f64, gtk_dy: f64) -> Option<f64> {
    if !gtk_dy.is_finite() || gtk_dy.abs() <= f64::EPSILON {
        return None;
    }
    let next = if gtk_dy < 0.0 {
        (current + 0.1).min(1.0)
    } else {
        (current - 0.1).max(0.0)
    };
    Some((next * 100.0).round() / 100.0)
}

#[allow(clippy::too_many_arguments)]
pub fn draw_circular_control(
    cr: &gtk4::cairo::Context,
    w: f64,
    h: f64,
    angle_deg: f64,
    cfg: &CircularControlConfig,
    icon_rotation_deg: f64,
    icon_scale: f64,
) {
    let cx = w * 0.5;
    let cy = h * 0.5;
    let radius = cfg.arc_radius;
    let palette = ThemePalette::load();
    let accent = if let Some(variant) = cfg.accent_color.strip_prefix("sr:") {
        parse_hex_rgb(&palette.sr_item(variant))
    } else {
        parse_hex_rgb(&palette.resolve_color(&cfg.accent_color))
    };
    let over_bg = parse_hex_rgb(&palette.over_background);
    let outline = parse_hex_rgb(&palette.outline);
    let arcs = circular_control_arcs(angle_deg, radius, cfg.gap_angle, cfg.handle_spacing);

    cr.set_line_cap(gtk4::cairo::LineCap::Round);
    cr.set_line_width(cfg.line_width.max(0.5));

    if let Some(end) = arcs.progress_end_rad {
        cr.set_source_rgba(accent.0, accent.1, accent.2, 1.0);
        cr.new_sub_path();
        cr.arc(cx, cy, radius, arcs.base_start_rad, end);
        let _ = cr.stroke();
    }

    if angle_deg >= 0.0 {
        let inner_r = radius - 2.0;
        let outer_r = radius + 4.0;
        cr.set_source_rgba(over_bg.0, over_bg.1, over_bg.2, 1.0);
        cr.move_to(
            cx + inner_r * arcs.handle_angle_rad.cos(),
            cy + inner_r * arcs.handle_angle_rad.sin(),
        );
        cr.line_to(
            cx + outer_r * arcs.handle_angle_rad.cos(),
            cy + outer_r * arcs.handle_angle_rad.sin(),
        );
        let _ = cr.stroke();
    }

    if let Some((start, end)) = arcs.remaining_arc {
        cr.set_source_rgba(outline.0, outline.1, outline.2, 1.0);
        cr.new_sub_path();
        cr.arc(cx, cy, radius, start, end);
        let _ = cr.stroke();
    }

    let eff_rot = if cfg.enable_icon_rotation {
        icon_rotation_deg
    } else {
        0.0
    };
    draw_phosphor_icon(
        cr,
        cx,
        cy,
        &cfg.icon,
        cfg.icon_size,
        eff_rot,
        icon_scale,
        over_bg,
    );
}

// Aliases compartidos: los consumen `position_slider` (hermano) y el
// clúster CircularSeekBar aún inline en mod.rs, vía el reexport glob de
// `components`; por eso son `pub` (antes vivían privados en mod.rs).
pub type ValueChangedCb = Option<Rc<dyn Fn(f64)>>;
pub type DraggingChangedCb = Option<Rc<dyn Fn(bool)>>;

struct CircularControlInner {
    area: DrawingArea,
    config: RefCell<CircularControlConfig>,
    angle_track: RefCell<AnimTrack>,
    rot_track: RefCell<AnimTrack>,
    scale_track: RefCell<AnimTrack>,
    ticking: Cell<bool>,
    drag_start_value: Cell<f64>,
    is_dragging: Cell<bool>,
    was_dragging: Cell<bool>,
    pressed: Cell<bool>,
    on_value_changed: RefCell<ValueChangedCb>,
    on_toggled: RefCell<Option<Rc<dyn Fn()>>>,
    on_dragging_changed: RefCell<DraggingChangedCb>,
}

impl CircularControlInner {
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
            let a = inner.angle_track.borrow_mut().advance(now);
            let b = inner.rot_track.borrow_mut().advance(now);
            let c = inner.scale_track.borrow_mut().advance(now);
            inner.area.queue_draw();
            if a || b || c {
                glib::ControlFlow::Continue
            } else {
                inner.ticking.set(false);
                glib::ControlFlow::Break
            }
        });
    }
}

#[derive(Clone)]
pub struct CircularControl {
    pub container: Box,
    inner: Rc<CircularControlInner>,
}

impl CircularControl {
    pub fn new(config: CircularControlConfig) -> Self {
        let size = config.size;
        let container = Box::new(Orientation::Vertical, 0);
        container.set_size_request(size, size);
        // Keep the button at its requested size and centered in the column so
        // a shrunk circle is not stretched to the column width. Both axes:
        // without valign the vertical Box stretches the container taller than
        // wide and the 999px border-radius renders an oval, not a circle.
        container.set_halign(gtk4::Align::Center);
        container.set_valign(gtk4::Align::Center);
        container.add_css_class("circular-control");
        if !config.show_background {
            container.add_css_class("no-bg");
        }
        container.set_cursor_from_name(Some("pointer"));

        let area = DrawingArea::new();
        area.set_size_request(size, size);
        area.set_hexpand(true);
        area.set_vexpand(true);
        container.append(&area);

        let init_angle = circular_control_target_angle(config.value, config.gap_angle);
        let init_rot = if config.enable_icon_rotation {
            config.icon_rotation
        } else {
            0.0
        };
        let init_scale = config.icon_scale;

        let inner = Rc::new(CircularControlInner {
            area: area.clone(),
            config: RefCell::new(config),
            angle_track: RefCell::new(AnimTrack::new(init_angle, EasingCurve::OutCubic)),
            rot_track: RefCell::new(AnimTrack::new(init_rot, EasingCurve::OutCubic)),
            scale_track: RefCell::new(AnimTrack::new(init_scale, EasingCurve::OutCubic)),
            ticking: Cell::new(false),
            drag_start_value: Cell::new(0.0),
            is_dragging: Cell::new(false),
            was_dragging: Cell::new(false),
            pressed: Cell::new(false),
            on_value_changed: RefCell::new(None),
            on_toggled: RefCell::new(None),
            on_dragging_changed: RefCell::new(None),
        });

        let draw_w = Rc::downgrade(&inner);
        area.set_draw_func(move |_, cr, w, h| {
            let Some(inner) = draw_w.upgrade() else {
                return;
            };
            let cfg = inner.config.borrow();
            draw_circular_control(
                cr,
                f64::from(w),
                f64::from(h),
                inner.angle_track.borrow().current,
                &cfg,
                inner.rot_track.borrow().current,
                inner.scale_track.borrow().current,
            );
        });

        let drag = GestureDrag::new();
        drag.set_button(1);
        let begin_w = Rc::downgrade(&inner);
        drag.connect_drag_begin(move |_, _, _| {
            let Some(inner) = begin_w.upgrade() else {
                return;
            };
            inner.pressed.set(true);
            inner.drag_start_value.set(inner.config.borrow().value);
            inner.is_dragging.set(false);
            inner.was_dragging.set(false);
        });
        let upd_w = Rc::downgrade(&inner);
        drag.connect_drag_update(move |_, _dx, dy| {
            let Some(inner) = upd_w.upgrade() else {
                return;
            };
            let delta_y = -dy;
            if delta_y.abs() > 3.0 {
                if !inner.is_dragging.get() {
                    inner.is_dragging.set(true);
                    inner.was_dragging.set(true);
                    if let Some(cb) = inner.on_dragging_changed.borrow().as_ref().cloned() {
                        cb(true);
                    }
                }
                let new_val = circular_control_drag_value(inner.drag_start_value.get(), delta_y);
                if let Some(cb) = inner.on_value_changed.borrow().as_ref().cloned() {
                    cb(new_val);
                }
            }
        });
        let end_w = Rc::downgrade(&inner);
        drag.connect_drag_end(move |_, _, _| {
            let Some(inner) = end_w.upgrade() else {
                return;
            };
            let was_drag_active = inner.is_dragging.replace(false);
            let was_dragged = inner.was_dragging.replace(false);
            let was_pressed = inner.pressed.replace(false);
            if was_drag_active {
                if let Some(cb) = inner.on_dragging_changed.borrow().as_ref().cloned() {
                    cb(false);
                }
            } else if was_pressed
                && inner.config.borrow().is_toggleable
                && !was_dragged
                && let Some(cb) = inner.on_toggled.borrow().as_ref().cloned()
            {
                cb();
            }
        });
        area.add_controller(drag);

        let scroll = EventControllerScroll::new(EventControllerScrollFlags::VERTICAL);
        let scroll_w = Rc::downgrade(&inner);
        scroll.connect_scroll(move |_, _dx, dy| {
            let Some(inner) = scroll_w.upgrade() else {
                return glib::Propagation::Proceed;
            };
            let cur = inner.config.borrow().value;
            if let Some(next) = circular_control_wheel_step(cur, dy)
                && let Some(cb) = inner.on_value_changed.borrow().as_ref().cloned()
            {
                cb(next);
            }
            glib::Propagation::Stop
        });
        area.add_controller(scroll);

        Self { container, inner }
    }

    pub fn set_value(&self, value: f64) {
        let clamped = value.clamp(0.0, 1.0);
        let gap = {
            let mut cfg = self.inner.config.borrow_mut();
            cfg.value = clamped;
            cfg.gap_angle
        };
        let dur = if Motion::load().duration(1.0) > 0 {
            200
        } else {
            0
        };
        let now = glib::monotonic_time();
        self.inner.angle_track.borrow_mut().set_target(
            circular_control_target_angle(clamped, gap),
            dur,
            now,
        );
        self.inner.ensure_tick();
    }

    pub fn set_icon(&self, icon: &str, rotation: f64, scale: f64) {
        let eff_rot = {
            let mut cfg = self.inner.config.borrow_mut();
            cfg.icon = icon.to_owned();
            cfg.icon_rotation = rotation;
            cfg.icon_scale = scale;
            if cfg.enable_icon_rotation {
                rotation
            } else {
                0.0
            }
        };
        let dur = if Motion::load().duration(1.0) > 0 {
            400
        } else {
            0
        };
        let now = glib::monotonic_time();
        self.inner
            .rot_track
            .borrow_mut()
            .set_target(eff_rot, dur, now);
        self.inner
            .scale_track
            .borrow_mut()
            .set_target(scale, dur, now);
        self.inner.ensure_tick();
    }

    /// `ThemePalette` token or a raw hex string; [`draw_circular_control`]
    /// resolves it at paint time.
    pub fn set_accent_color(&self, color: &str) {
        self.inner.config.borrow_mut().accent_color = color.to_owned();
        self.inner.area.queue_draw();
    }

    pub fn set_toggled(&self, toggled: bool) {
        self.inner.config.borrow_mut().is_toggled = toggled;
        self.inner.area.queue_draw();
    }

    pub fn on_value_changed<F: Fn(f64) + 'static>(&self, cb: F) {
        *self.inner.on_value_changed.borrow_mut() = Some(Rc::new(cb));
    }

    pub fn on_toggled<F: Fn() + 'static>(&self, cb: F) {
        *self.inner.on_toggled.borrow_mut() = Some(Rc::new(cb));
    }
}
