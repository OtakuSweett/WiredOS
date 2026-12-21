use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StyledSliderSnapMode {
    None,
    Always,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StyledSliderIconPos {
    Start,
    End,
}

/// `Clone` only — `tooltip_formatter` holds an `Rc<dyn Fn>` closure, which
/// implements neither `Debug` nor `PartialEq` (no consumer compares or
/// prints configs).
#[derive(Clone)]
pub struct StyledSliderConfig {
    pub vertical: bool,
    pub icon: String,
    pub value: f64,
    pub progress_color: String,
    pub background_color: String,
    pub wavy: bool,
    pub playing: bool,
    pub wavy_amplitude: f64,
    pub wavy_frequency: f64,
    pub smooth_drag: bool,
    pub scroll: bool,
    pub tooltip: bool,
    pub update_on_release: bool,
    pub icon_pos: StyledSliderIconPos,
    pub size: f64,
    pub thickness: f64,
    pub icon_color: String,
    pub handle_spacing: f64,
    pub resize_parent: bool,
    pub icon_rotation: f64,
    pub icon_scale: f64,
    pub slider_visible: bool,
    pub icon_clickable: bool,
    pub step_size: f64,
    pub snap_mode: StyledSliderSnapMode,
    /// value; `None` keeps the default `N%` format.
    pub tooltip_formatter: Option<std::rc::Rc<dyn Fn(f64) -> String>>,
}

impl Default for StyledSliderConfig {
    fn default() -> Self {
        Self {
            vertical: false,
            icon: String::new(),
            value: 0.0,
            progress_color: "sr:overprimary".to_string(),
            background_color: "surfaceBright".to_string(),
            wavy: false,
            playing: false,
            wavy_amplitude: 0.8,
            wavy_frequency: 8.0,
            smooth_drag: true,
            scroll: true,
            tooltip: true,
            update_on_release: false,
            icon_pos: StyledSliderIconPos::Start,
            size: 100.0,
            thickness: 4.0,
            icon_color: "overBackground".to_string(),
            handle_spacing: 4.0,
            resize_parent: true,
            icon_rotation: 0.0,
            icon_scale: 1.0,
            slider_visible: true,
            icon_clickable: true,
            step_size: 0.0,
            snap_mode: StyledSliderSnapMode::None,
            tooltip_formatter: None,
        }
    }
}

pub fn styled_slider_apply_step(val: f64, step_size: f64) -> f64 {
    if step_size <= 0.0 {
        val.clamp(0.0, 1.0)
    } else {
        ((val / step_size).round() * step_size).clamp(0.0, 1.0)
    }
}

pub fn styled_slider_handle_dims(dragging: bool, thickness: f64, vertical: bool) -> (f64, f64) {
    let minor = if dragging { 2.0 } else { 4.0 };
    let major = if dragging {
        20.0_f64.max(thickness + 12.0)
    } else {
        16.0_f64.max(thickness + 8.0)
    };
    if vertical {
        (major, minor)
    } else {
        (minor, major)
    }
}

pub fn styled_slider_wheel_step(current: f64, gtk_dy: f64, step_size: f64) -> Option<f64> {
    if !gtk_dy.is_finite() || gtk_dy.abs() <= f64::EPSILON {
        return None;
    }
    let step = if step_size > 0.0 { step_size } else { 0.1 };
    let next = if gtk_dy < 0.0 {
        (current + step).min(1.0)
    } else {
        (current - step).max(0.0)
    };
    Some(styled_slider_apply_step(next, step_size))
}

#[allow(clippy::too_many_arguments)]
pub fn draw_styled_slider(
    cr: &gtk4::cairo::Context,
    w: f64,
    h: f64,
    cfg: &StyledSliderConfig,
    animated_progress: f64,
    handle_w: f64,
    handle_h: f64,
    amp: f64,
    freq: f64,
    phase: f64,
    slider_op: f64,
    icon_hovered: bool,
) {
    if w <= 1.0 || h <= 1.0 {
        return;
    }
    let pal = ThemePalette::load();
    let prog_rgb = parse_hex_rgb(&pal.resolve_color(&cfg.progress_color));
    let bg_rgb = parse_hex_rgb(&pal.resolve_color(&cfg.background_color));
    let handle_rgb = parse_hex_rgb(&if cfg.vertical {
        pal.resolve_color(&cfg.icon_color)
    } else {
        pal.over_background.clone()
    });
    let track_r = styling_radius(0) / 4.0;
    let handle_r = styling_radius(0);
    let icon_space = if cfg.icon.is_empty() { 0.0 } else { 24.0 };

    if !cfg.icon.is_empty() {
        let ic_rgb = parse_hex_rgb(&if icon_hovered && cfg.icon_clickable {
            pal.sr_item("overprimary")
        } else {
            pal.resolve_color(&cfg.icon_color)
        });
        let (icx, icy) = if !cfg.vertical {
            let x = if cfg.icon_pos == StyledSliderIconPos::Start {
                10.0
            } else {
                w - 10.0
            };
            (x, h * 0.5)
        } else {
            let y = if cfg.icon_pos == StyledSliderIconPos::Start {
                10.0
            } else {
                h - 10.0
            };
            (w * 0.5, y)
        };
        draw_phosphor_icon(
            cr,
            icx,
            icy,
            &cfg.icon,
            18.0,
            cfg.icon_rotation,
            cfg.icon_scale,
            ic_rgb,
        );
    }

    if slider_op <= 0.001 {
        return;
    }
    let _ = cr.save();
    let prog = animated_progress.clamp(0.0, 1.0);
    let lw = cfg.thickness.max(1.0);

    if !cfg.vertical {
        let start_x = if cfg.icon_pos == StyledSliderIconPos::Start {
            icon_space
        } else {
            0.0
        };
        let end_x = if cfg.icon_pos == StyledSliderIconPos::End {
            (w - icon_space).max(start_x + 1.0)
        } else {
            w
        };
        let track_len = (end_x - start_x).max(1.0);
        let hx = start_x + track_len * prog - handle_w * 0.5;
        let hy = (h - handle_h) * 0.5;

        let bg_start = (hx + handle_w + cfg.handle_spacing).min(end_x);
        if end_x - bg_start > 0.5 {
            cr.set_source_rgba(bg_rgb.0, bg_rgb.1, bg_rgb.2, slider_op);
            rounded_rect(cr, bg_start, (h - lw) * 0.5, end_x - bg_start, lw, track_r);
            let _ = cr.fill();
        }

        let fill_end = (hx - cfg.handle_spacing).max(start_x);
        let fill_len = (fill_end - start_x).max(0.0);
        if fill_len > 0.5 {
            if cfg.wavy {
                draw_wavy_wave_bar_with_width(
                    cr,
                    start_x,
                    h * 0.5,
                    fill_len,
                    track_len,
                    amp,
                    freq,
                    phase,
                    lw,
                    prog_rgb,
                );
            } else {
                cr.set_source_rgba(prog_rgb.0, prog_rgb.1, prog_rgb.2, slider_op);
                rounded_rect(cr, start_x, (h - lw) * 0.5, fill_len, lw, track_r);
                let _ = cr.fill();
            }
        }

        cr.set_source_rgba(handle_rgb.0, handle_rgb.1, handle_rgb.2, slider_op);
        rounded_rect(cr, hx, hy, handle_w, handle_h, handle_r);
        let _ = cr.fill();
    } else {
        let start_y = if cfg.icon_pos == StyledSliderIconPos::Start {
            icon_space
        } else {
            0.0
        };
        let end_y = if cfg.icon_pos == StyledSliderIconPos::End {
            (h - icon_space).max(start_y + 1.0)
        } else {
            h
        };
        let track_len = (end_y - start_y).max(1.0);
        let hy = start_y + track_len * (1.0 - prog) - handle_h * 0.5;
        let hx = (w - handle_w) * 0.5;

        let bg_end = (hy - cfg.handle_spacing).max(start_y);
        if bg_end - start_y > 0.5 {
            cr.set_source_rgba(bg_rgb.0, bg_rgb.1, bg_rgb.2, slider_op);
            rounded_rect(cr, (w - lw) * 0.5, start_y, lw, bg_end - start_y, track_r);
            let _ = cr.fill();
        }

        let fill_top = (hy + handle_h + cfg.handle_spacing).min(end_y);
        let fill_len = (end_y - fill_top).max(0.0);
        if fill_len > 0.5 {
            if cfg.wavy {
                let _ = cr.save();
                cr.translate(w * 0.5, end_y);
                cr.rotate(-FRAC_PI_2);
                draw_wavy_wave_bar_with_width(
                    cr, 0.0, 0.0, fill_len, track_len, amp, freq, phase, lw, prog_rgb,
                );
                let _ = cr.restore();
            } else {
                cr.set_source_rgba(prog_rgb.0, prog_rgb.1, prog_rgb.2, slider_op);
                rounded_rect(cr, (w - lw) * 0.5, fill_top, lw, fill_len, track_r);
                let _ = cr.fill();
            }
        }

        cr.set_source_rgba(handle_rgb.0, handle_rgb.1, handle_rgb.2, slider_op);
        rounded_rect(cr, hx, hy, handle_w, handle_h, handle_r);
        let _ = cr.fill();
    }

    let _ = cr.restore();
}

struct StyledSliderInner {
    area: DrawingArea,
    tip_pop: gtk4::Popover,
    tip_label: Label,
    config: RefCell<StyledSliderConfig>,
    is_dragging: Cell<bool>,
    drag_position: Cell<f64>,
    drag_start_coord: Cell<f64>,
    icon_hovered: Cell<bool>,
    prog_track: RefCell<AnimTrack>,
    handle_w_track: RefCell<AnimTrack>,
    handle_h_track: RefCell<AnimTrack>,
    amp_track: RefCell<AnimTrack>,
    freq_track: RefCell<AnimTrack>,
    op_track: RefCell<AnimTrack>,
    phase: Cell<f64>,
    ticking: Cell<bool>,
    on_value_changed: RefCell<ValueChangedCb>,
    on_icon_clicked: RefCell<Option<Rc<dyn Fn()>>>,
    on_icon_hovered: RefCell<DraggingChangedCb>,
}

impl StyledSliderInner {
    fn in_icon_area(&self, x: f64, y: f64, w: f64, h: f64) -> bool {
        let cfg = self.config.borrow();
        if cfg.icon.is_empty() {
            return false;
        }
        if !cfg.vertical {
            (cfg.icon_pos == StyledSliderIconPos::Start && x < 24.0)
                || (cfg.icon_pos == StyledSliderIconPos::End && x > w - 24.0)
        } else {
            (cfg.icon_pos == StyledSliderIconPos::Start && y < 24.0)
                || (cfg.icon_pos == StyledSliderIconPos::End && y > h - 24.0)
        }
    }

    fn pointer_ratio(&self, x: f64, y: f64, w: f64, h: f64) -> f64 {
        let cfg = self.config.borrow();
        let icon_space = if cfg.icon.is_empty() { 0.0 } else { 24.0 };
        if !cfg.vertical {
            let start = if cfg.icon_pos == StyledSliderIconPos::Start {
                icon_space
            } else {
                0.0
            };
            let len = (w - icon_space).max(1.0);
            ((x - start) / len).clamp(0.0, 1.0)
        } else {
            let start = if cfg.icon_pos == StyledSliderIconPos::Start {
                icon_space
            } else {
                0.0
            };
            let len = (h - icon_space).max(1.0);
            1.0 - ((y - start) / len).clamp(0.0, 1.0)
        }
    }

    fn ensure_tick(self: &Rc<Self>) {
        if self.ticking.get() {
            return;
        }
        self.ticking.set(true);
        let weak = Rc::downgrade(self);
        // 40 ms (25 FPS) avoids burning CPU on Cairo wave redraws while
        // preserving the 2.5 rad/s wave speed (`40 / 400 = 0.10 rad`).
        glib::timeout_add_local(Duration::from_millis(40), move || {
            let Some(inner) = weak.upgrade() else {
                return glib::ControlFlow::Break;
            };
            let now = glib::monotonic_time();
            let mut active = inner.prog_track.borrow_mut().advance(now);
            active |= inner.handle_w_track.borrow_mut().advance(now);
            active |= inner.handle_h_track.borrow_mut().advance(now);
            active |= inner.amp_track.borrow_mut().advance(now);
            active |= inner.freq_track.borrow_mut().advance(now);
            active |= inner.op_track.borrow_mut().advance(now);

            let wavy_flow = {
                let c = inner.config.borrow();
                c.wavy
                    && c.playing
                    && inner.amp_track.borrow().current > 0.001
                    && inner.area.is_mapped()
            };
            if wavy_flow {
                inner.phase.set((inner.phase.get() + 0.10) % (2.0 * PI));
                active = true;
            }
            if active {
                inner.area.queue_draw();
                glib::ControlFlow::Continue
            } else {
                inner.ticking.set(false);
                glib::ControlFlow::Break
            }
        });
    }

    fn sync_targets(self: &Rc<Self>) {
        let cfg = self.config.borrow();
        let dur_anim = Motion::load().duration(1.0);
        let prog_dur = if cfg.smooth_drag { dur_anim } else { 0 };
        let handle_dur = if cfg.smooth_drag { dur_anim } else { 0 };
        let ratio = if self.is_dragging.get() {
            self.drag_position.get()
        } else {
            cfg.value
        };
        let (hw, hh) =
            styled_slider_handle_dims(self.is_dragging.get(), cfg.thickness, cfg.vertical);
        let now = glib::monotonic_time();
        self.prog_track
            .borrow_mut()
            .set_target(ratio, prog_dur, now);
        self.handle_w_track
            .borrow_mut()
            .set_target(hw, handle_dur, now);
        self.handle_h_track
            .borrow_mut()
            .set_target(hh, handle_dur, now);
        self.amp_track
            .borrow_mut()
            .set_target(cfg.wavy_amplitude, dur_anim, now);
        self.freq_track
            .borrow_mut()
            .set_target(cfg.wavy_frequency, dur_anim, now);
        self.op_track.borrow_mut().set_target(
            if cfg.slider_visible { 1.0 } else { 0.0 },
            dur_anim,
            now,
        );
        drop(cfg);
        self.ensure_tick();
    }
}

#[derive(Clone)]
pub struct StyledSlider {
    pub area: DrawingArea,
    inner: Rc<StyledSliderInner>,
}

impl StyledSlider {
    pub fn new(config: StyledSliderConfig) -> Self {
        let area = DrawingArea::new();
        if config.resize_parent {
            if config.vertical {
                area.set_size_request(28, config.size.round().max(24.0) as i32);
            } else {
                area.set_size_request(config.size.round().max(24.0) as i32, 28);
            }
        }
        area.set_hexpand(!config.resize_parent || !config.vertical);
        area.set_vexpand(!config.resize_parent || config.vertical);
        area.set_cursor_from_name(Some("pointer"));

        let tip_pop = gtk4::Popover::new();
        tip_pop.set_parent(&area);
        // DrawingArea is not a container: GTK never releases a popover
        // parented to one, leaking tooltip + label. Detach it while the area
        // is being destroyed (same guard as ControlSliderRow in bar.rs).
        let tip_pop_destroy = tip_pop.downgrade();
        area.connect_destroy(move |_| {
            if let Some(p) = tip_pop_destroy.upgrade() {
                p.unparent();
            }
        });
        tip_pop.set_has_arrow(false);
        tip_pop.set_autohide(false);
        tip_pop.add_css_class("styled-slider-tooltip");
        let tip_pop_unmap = tip_pop.downgrade();
        area.connect_unmap(move |_| {
            if let Some(pop) = tip_pop_unmap.upgrade() {
                pop.popdown();
            }
        });
        let tip_label = Label::new(None);
        tip_label.add_css_class("styled-slider-tooltip-label");
        tip_pop.set_child(Some(&tip_label));

        let (hw, hh) = styled_slider_handle_dims(false, config.thickness, config.vertical);
        let init_op = if config.slider_visible { 1.0 } else { 0.0 };
        let init_val = config.value;
        let init_amp = config.wavy_amplitude;
        let init_freq = config.wavy_frequency;

        let inner = Rc::new(StyledSliderInner {
            area: area.clone(),
            tip_pop,
            tip_label,
            config: RefCell::new(config),
            is_dragging: Cell::new(false),
            drag_position: Cell::new(0.0),
            drag_start_coord: Cell::new(0.0),
            icon_hovered: Cell::new(false),
            prog_track: RefCell::new(AnimTrack::new(init_val, EasingCurve::OutQuart)),
            handle_w_track: RefCell::new(AnimTrack::new(hw, EasingCurve::OutQuart)),
            handle_h_track: RefCell::new(AnimTrack::new(hh, EasingCurve::OutQuart)),
            amp_track: RefCell::new(AnimTrack::new(init_amp, EasingCurve::OutQuart)),
            freq_track: RefCell::new(AnimTrack::new(init_freq, EasingCurve::OutQuart)),
            op_track: RefCell::new(AnimTrack::new(init_op, EasingCurve::OutQuart)),
            phase: Cell::new(0.0),
            ticking: Cell::new(false),
            on_value_changed: RefCell::new(None),
            on_icon_clicked: RefCell::new(None),
            on_icon_hovered: RefCell::new(None),
        });

        let draw_w = Rc::downgrade(&inner);
        area.set_draw_func(move |_, cr, w, h| {
            let Some(inner) = draw_w.upgrade() else {
                return;
            };
            draw_styled_slider(
                cr,
                f64::from(w),
                f64::from(h),
                &inner.config.borrow(),
                inner.prog_track.borrow().current,
                inner.handle_w_track.borrow().current,
                inner.handle_h_track.borrow().current,
                inner.amp_track.borrow().current,
                inner.freq_track.borrow().current,
                inner.phase.get(),
                inner.op_track.borrow().current,
                inner.icon_hovered.get(),
            );
        });

        let motion = EventControllerMotion::new();
        let mot_w = Rc::downgrade(&inner);
        motion.connect_motion(move |_, x, y| {
            let Some(inner) = mot_w.upgrade() else {
                return;
            };
            let w = f64::from(inner.area.width().max(1));
            let h = f64::from(inner.area.height().max(1));
            let in_icon = inner.config.borrow().icon_clickable && inner.in_icon_area(x, y, w, h);
            if inner.icon_hovered.replace(in_icon) != in_icon {
                let cb = inner.on_icon_hovered.borrow().as_ref().cloned();
                if let Some(cb) = cb {
                    cb(in_icon);
                }
                inner.area.queue_draw();
            }
        });
        let leave_w = Rc::downgrade(&inner);
        motion.connect_leave(move |_| {
            let Some(inner) = leave_w.upgrade() else {
                return;
            };
            if inner.icon_hovered.replace(false) {
                let cb = inner.on_icon_hovered.borrow().as_ref().cloned();
                if let Some(cb) = cb {
                    cb(false);
                }
                inner.area.queue_draw();
            }
        });
        area.add_controller(motion);

        let drag = GestureDrag::new();
        drag.set_button(1);
        let begin_w = Rc::downgrade(&inner);
        drag.connect_drag_begin(move |_, x, y| {
            let Some(inner) = begin_w.upgrade() else {
                return;
            };
            let w = f64::from(inner.area.width().max(1));
            let h = f64::from(inner.area.height().max(1));
            if inner.in_icon_area(x, y, w, h) {
                if inner.config.borrow().icon_clickable {
                    let cb = inner.on_icon_clicked.borrow().as_ref().cloned();
                    if let Some(cb) = cb {
                        cb();
                    }
                }
                return;
            }
            inner
                .drag_start_coord
                .set(if inner.config.borrow().vertical { y } else { x });
            inner.is_dragging.set(true);
            let mut pos = inner.pointer_ratio(x, y, w, h);
            let (snap, step, update_on_release, tooltip_on) = {
                let c = inner.config.borrow();
                (c.snap_mode, c.step_size, c.update_on_release, c.tooltip)
            };
            if snap == StyledSliderSnapMode::Always {
                pos = styled_slider_apply_step(pos, step);
            }
            inner.drag_position.set(pos);
            if !update_on_release {
                inner.config.borrow_mut().value = pos;
                let cb = inner.on_value_changed.borrow().as_ref().cloned();
                if let Some(cb) = cb {
                    cb(pos);
                }
            }
            if tooltip_on {
                let text = {
                    let c = inner.config.borrow();
                    match &c.tooltip_formatter {
                        Some(f) => f(pos),
                        None => format!("{}%", (pos * 100.0).round() as i32),
                    }
                };
                inner.tip_label.set_text(&text);
                inner.tip_pop.popup();
            }
            inner.sync_targets();
        });
        let upd_w = Rc::downgrade(&inner);
        drag.connect_drag_update(move |g, dx, dy| {
            let Some(inner) = upd_w.upgrade() else {
                return;
            };
            if !inner.is_dragging.get() {
                return;
            }
            let Some((sx, sy)) = g.start_point() else {
                return;
            };
            let w = f64::from(inner.area.width().max(1));
            let h = f64::from(inner.area.height().max(1));
            let mut pos = inner.pointer_ratio(sx + dx, sy + dy, w, h);
            let (snap, step, update_on_release, tooltip_on) = {
                let c = inner.config.borrow();
                (c.snap_mode, c.step_size, c.update_on_release, c.tooltip)
            };
            if snap == StyledSliderSnapMode::Always {
                pos = styled_slider_apply_step(pos, step);
            }
            inner.drag_position.set(pos);
            if !update_on_release {
                inner.config.borrow_mut().value = pos;
                let cb = inner.on_value_changed.borrow().as_ref().cloned();
                if let Some(cb) = cb {
                    cb(pos);
                }
            }
            if tooltip_on {
                let text = {
                    let c = inner.config.borrow();
                    match &c.tooltip_formatter {
                        Some(f) => f(pos),
                        None => format!("{}%", (pos * 100.0).round() as i32),
                    }
                };
                inner.tip_label.set_text(&text);
            }
            inner.sync_targets();
        });
        let end_w = Rc::downgrade(&inner);
        drag.connect_drag_end(move |_, _, _| {
            let Some(inner) = end_w.upgrade() else {
                return;
            };
            if !inner.is_dragging.replace(false) {
                return;
            }
            let (snap, step) = {
                let c = inner.config.borrow();
                (c.snap_mode, c.step_size)
            };
            let mut final_val = inner.drag_position.get();
            if matches!(snap, StyledSliderSnapMode::Always) {
                final_val = styled_slider_apply_step(final_val, step);
            }
            inner.config.borrow_mut().value = final_val;
            inner.drag_position.set(final_val);
            inner.tip_pop.popdown();
            let cb = inner.on_value_changed.borrow().as_ref().cloned();
            if let Some(cb) = cb {
                cb(final_val);
            }
            inner.sync_targets();
        });
        area.add_controller(drag);

        let scroll = EventControllerScroll::new(EventControllerScrollFlags::VERTICAL);
        let scr_w = Rc::downgrade(&inner);
        scroll.connect_scroll(move |_, _, dy| {
            let Some(inner) = scr_w.upgrade() else {
                return glib::Propagation::Proceed;
            };
            let (enabled, cur, step) = {
                let c = inner.config.borrow();
                (c.scroll, c.value, c.step_size)
            };
            if !enabled {
                return glib::Propagation::Proceed;
            }
            if let Some(next) = styled_slider_wheel_step(cur, dy, step) {
                inner.config.borrow_mut().value = next;
                let cb = inner.on_value_changed.borrow().as_ref().cloned();
                if let Some(cb) = cb {
                    cb(next);
                }
                inner.sync_targets();
            }
            glib::Propagation::Stop
        });
        area.add_controller(scroll);
        inner.ensure_tick();

        Self { area, inner }
    }

    pub fn set_value(&self, value: f64) {
        self.inner.config.borrow_mut().value = value.clamp(0.0, 1.0);
        self.inner.sync_targets();
    }

    /// Updates the progress color (e.g. muted → outline, protection →
    /// warning). Drawn from the config every frame, so a repaint suffices.
    pub fn set_progress_color(&self, color_hex: &str) {
        self.inner.config.borrow_mut().progress_color = color_hex.to_owned();
        self.inner.area.queue_draw();
    }

    pub fn on_value_changed<F: Fn(f64) + 'static>(&self, cb: F) {
        *self.inner.on_value_changed.borrow_mut() = Some(Rc::new(cb));
    }
}
