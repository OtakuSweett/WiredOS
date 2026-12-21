use super::*;

#[derive(Clone, Debug, PartialEq)]
pub struct PositionSliderConfig {
    pub has_player: bool,
    pub is_playing: bool,
    pub can_seek: bool,
    pub position_secs: f64,
    pub length_secs: f64,
    pub has_artwork: bool,
    pub use_custom_colors: bool,
    pub custom_progress_color: String,
    pub custom_background_color: String,
}

impl Default for PositionSliderConfig {
    fn default() -> Self {
        let pal = ThemePalette::load();
        Self {
            has_player: false,
            is_playing: false,
            can_seek: false,
            position_secs: 0.0,
            length_secs: 1.0,
            has_artwork: false,
            use_custom_colors: false,
            custom_progress_color: pal.sr_item("overprimary"),
            custom_background_color: pal.shadow,
        }
    }
}

pub fn position_slider_value(has_player: bool, position: f64, length: f64) -> f64 {
    if !has_player || length <= 0.0 {
        0.0
    } else {
        (position / length).clamp(0.0, 1.0)
    }
}

pub fn position_slider_colors(pal: &ThemePalette, cfg: &PositionSliderConfig) -> (String, String) {
    if cfg.use_custom_colors {
        (
            pal.resolve_color(&cfg.custom_progress_color),
            pal.resolve_color(&cfg.custom_background_color),
        )
    } else {
        (pal.sr_item("overprimary"), pal.shadow.clone())
    }
}

pub fn position_slider_wavy_params(has_player: bool, is_playing: bool) -> (f64, f64, f64) {
    let amp = if is_playing { 1.0 } else { 0.0 };
    let freq = if is_playing { 8.0 } else { 0.0 };
    let height_mult = if has_player { 8.0 } else { 4.0 };
    (amp, freq, height_mult)
}

struct PositionSliderInner {
    area: DrawingArea,
    config: RefCell<PositionSliderConfig>,
    is_dragging: Cell<bool>,
    drag_value: Cell<f64>,
    drag_start_x: Cell<f64>,
    amp_track: RefCell<AnimTrack>,
    freq_track: RefCell<AnimTrack>,
    phase: Cell<f64>,
    ticking: Cell<bool>,
    on_seek: RefCell<ValueChangedCb>,
}

impl PositionSliderInner {
    fn ensure_tick(self: &Rc<Self>) {
        if self.ticking.get() {
            return;
        }
        self.ticking.set(true);
        let weak = Rc::downgrade(self);
        // 40 ms (25 FPS) keeps CPU usage minimal while matching the 2.5 rad/s
        // paused or unmapped.
        glib::timeout_add_local(Duration::from_millis(40), move || {
            let Some(inner) = weak.upgrade() else {
                return glib::ControlFlow::Break;
            };
            let now = glib::monotonic_time();
            let a = inner.amp_track.borrow_mut().advance(now);
            let b = inner.freq_track.borrow_mut().advance(now);
            let playing_flow = inner.config.borrow().is_playing
                && inner.amp_track.borrow().current > 0.001
                && inner.area.is_mapped();
            if playing_flow {
                inner.phase.set((inner.phase.get() + 0.10) % (2.0 * PI));
            }
            if a || b || playing_flow {
                inner.area.queue_draw();
                glib::ControlFlow::Continue
            } else {
                inner.ticking.set(false);
                glib::ControlFlow::Break
            }
        });
    }
}

#[derive(Clone)]
pub struct PositionSlider {
    pub area: DrawingArea,
    inner: Rc<PositionSliderInner>,
}

impl PositionSlider {
    pub fn new(config: PositionSliderConfig) -> Self {
        let area = DrawingArea::new();
        area.set_vexpand(true);
        area.set_hexpand(true);
        area.set_content_height(16);
        area.set_cursor_from_name(Some("pointer"));

        let (init_amp, init_freq, _) =
            position_slider_wavy_params(config.has_player, config.is_playing);
        let inner = Rc::new(PositionSliderInner {
            area: area.clone(),
            config: RefCell::new(config),
            is_dragging: Cell::new(false),
            drag_value: Cell::new(0.0),
            drag_start_x: Cell::new(0.0),
            amp_track: RefCell::new(AnimTrack::new(init_amp, EasingCurve::OutQuart)),
            freq_track: RefCell::new(AnimTrack::new(init_freq, EasingCurve::OutQuart)),
            phase: Cell::new(0.0),
            ticking: Cell::new(false),
            on_seek: RefCell::new(None),
        });

        let draw_w = Rc::downgrade(&inner);
        area.set_draw_func(move |_, cr, w, h| {
            let Some(inner) = draw_w.upgrade() else {
                return;
            };
            let wf = f64::from(w);
            let hf = f64::from(h);
            if wf <= 1.0 || hf <= 1.0 {
                return;
            }
            let cfg = inner.config.borrow();
            let pal = ThemePalette::load();
            let (prog_hex, bg_hex) = position_slider_colors(&pal, &cfg);
            let prog_rgb = parse_hex_rgb(&prog_hex);
            let bg_rgb = parse_hex_rgb(&bg_hex);
            let (_, _, height_mult) = position_slider_wavy_params(cfg.has_player, cfg.is_playing);
            let track_h = height_mult.min(hf);
            let bg_track_h = 2.5_f64.min(hf);
            let ty = (hf - bg_track_h) * 0.5;
            cr.set_source_rgba(bg_rgb.0, bg_rgb.1, bg_rgb.2, 0.25);
            rounded_rect(cr, 0.0, ty, wf, bg_track_h, bg_track_h * 0.5);
            let _ = cr.fill();

            let ratio = if inner.is_dragging.get() {
                inner.drag_value.get()
            } else {
                position_slider_value(cfg.has_player, cfg.position_secs, cfg.length_secs)
            };
            let fill_len = wf * ratio;
            draw_wavy_wave_bar_with_width(
                cr,
                0.0,
                hf * 0.5,
                fill_len,
                wf,
                inner.amp_track.borrow().current,
                inner.freq_track.borrow().current,
                inner.phase.get(),
                (track_h * 0.5).clamp(2.5, 4.0),
                prog_rgb,
            );
        });

        let drag = GestureDrag::new();
        drag.set_button(1);
        let begin_w = Rc::downgrade(&inner);
        drag.connect_drag_begin(move |gesture, sx, _| {
            let Some(inner) = begin_w.upgrade() else {
                return;
            };
            if !inner.config.borrow().has_player || !inner.config.borrow().can_seek {
                return;
            }
            inner.drag_start_x.set(sx);
            let w = f64::from(gesture.widget().map_or(1, |w| w.width()).max(1));
            inner.is_dragging.set(true);
            inner.drag_value.set((sx / w).clamp(0.0, 1.0));
            inner.area.queue_draw();
        });
        let upd_w = Rc::downgrade(&inner);
        drag.connect_drag_update(move |gesture, dx, _| {
            let Some(inner) = upd_w.upgrade() else {
                return;
            };
            if !inner.is_dragging.get() {
                return;
            }
            let w = f64::from(gesture.widget().map_or(1, |w| w.width()).max(1));
            inner
                .drag_value
                .set(((inner.drag_start_x.get() + dx) / w).clamp(0.0, 1.0));
            inner.area.queue_draw();
        });
        let end_w = Rc::downgrade(&inner);
        drag.connect_drag_end(move |_, _, _| {
            let Some(inner) = end_w.upgrade() else {
                return;
            };
            if !inner.is_dragging.replace(false) {
                return;
            }
            let val = inner.drag_value.get();
            let (has_player, can_seek, len_secs) = {
                let c = inner.config.borrow();
                (c.has_player, c.can_seek, c.length_secs)
            };
            if has_player && can_seek && len_secs > 0.0 {
                let target_us = (val * len_secs * 1_000_000.0).round() as i64;
                crate::services::MprisService::seek(target_us);
                let cb = inner.on_seek.borrow().as_ref().cloned();
                if let Some(cb) = cb {
                    cb(val);
                }
            }
            inner.area.queue_draw();
        });
        area.add_controller(drag);
        inner.ensure_tick();

        Self { area, inner }
    }

    pub fn update_player(
        &self,
        has_player: bool,
        is_playing: bool,
        can_seek: bool,
        position_secs: f64,
        length_secs: f64,
    ) {
        {
            let mut cfg = self.inner.config.borrow_mut();
            cfg.has_player = has_player;
            cfg.is_playing = is_playing;
            cfg.can_seek = can_seek;
            cfg.position_secs = position_secs;
            cfg.length_secs = length_secs;
        }
        let (amp, freq, _) = position_slider_wavy_params(has_player, is_playing);
        // wavyFrequency`, whose Behaviors run the full `Config.animDuration`
        // (≡ `Motion::duration(1.0)`), not half of it.
        let dur = Motion::load().duration(1.0);
        let now = glib::monotonic_time();
        self.inner.amp_track.borrow_mut().set_target(amp, dur, now);
        self.inner
            .freq_track
            .borrow_mut()
            .set_target(freq, dur, now);
        self.inner.ensure_tick();
    }
}
