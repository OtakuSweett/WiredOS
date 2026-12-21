//! Pomodoro de la barra — struct, ciclo de vida (new/IPC), attach al bar,
//! persistencia de config, integración Spotify y edición de entradas.

use super::*;

#[derive(Clone)]
pub(super) struct PomodoroSwitch {
    pub(super) area: DrawingArea,
    pub(super) track: Rc<RefCell<AnimTrack>>,
    pub(super) ticking: Rc<Cell<bool>>,
    pub(super) active: Rc<Cell<bool>>,
}

impl PomodoroSwitch {
    pub(super) fn new(initial: bool, on_toggle: Rc<dyn Fn()>) -> Self {
        let area = DrawingArea::new();
        area.set_size_request(36, 20);
        area.set_valign(gtk4::Align::Center);
        area.set_cursor_from_name(Some("pointer"));
        let start = if initial { 1.0 } else { 0.0 };
        let track = Rc::new(RefCell::new(AnimTrack::new(start, EasingCurve::OutQuart)));
        let ticking = Rc::new(Cell::new(false));
        let active = Rc::new(Cell::new(initial));

        let t_draw = Rc::clone(&track);
        let active_draw = Rc::clone(&active);
        area.set_draw_func(move |_, cr, w, h| {
            let t = t_draw.borrow().current.clamp(0.0, 1.0);
            let p = ThemePalette::load();
            // the config value (`active ? srItem("overprimary"):surfaceBright`
            // / `active ? 1.0:0.4`); only the knob `x` animates (200ms
            // OutQuart). The knob is a child of the track Rectangle, so it
            // inherits the same opacity.
            let (tr, tg, tb, ta) = if active_draw.get() {
                let (r, g, b) = parse_hex_rgb(&p.sr_item("overprimary"));
                (r, g, b, 1.0)
            } else {
                let (r, g, b) = parse_hex_rgb(&p.surface_bright);
                (r, g, b, 0.4)
            };
            cr.set_source_rgba(tr, tg, tb, ta);
            rounded_rect(cr, 0.0, 0.0, w as f64, h as f64, 10.0);
            let _ = cr.fill();

            let (kr, kg, kb) = parse_hex_rgb(&p.background);
            cr.set_source_rgba(kr, kg, kb, ta);
            let thumb_x = 2.0 + ((w as f64 - 20.0).max(0.0)) * t;
            rounded_rect(cr, thumb_x, 2.0, 16.0, 16.0, 8.0);
            let _ = cr.fill();
        });

        let click = GestureClick::new();
        click.connect_released(move |_, _, _, _| on_toggle());
        area.add_controller(click);

        Self {
            area,
            track,
            ticking,
            active,
        }
    }

    pub(super) fn set_active(&self, value: bool) {
        if self.active.replace(value) == value {
            return;
        }
        let target = if value { 1.0 } else { 0.0 };
        self.track
            .borrow_mut()
            .set_target(target, 200, glib::monotonic_time());
        if !self.ticking.replace(true) {
            let t_weak = Rc::downgrade(&self.track);
            let tick_weak = Rc::downgrade(&self.ticking);
            let area_weak = self.area.downgrade();
            glib::timeout_add_local(Duration::from_millis(16), move || {
                let Some(track) = t_weak.upgrade() else {
                    return glib::ControlFlow::Break;
                };
                let Some(area) = area_weak.upgrade() else {
                    if let Some(tick) = tick_weak.upgrade() {
                        tick.set(false);
                    }
                    return glib::ControlFlow::Break;
                };
                let running = track.borrow_mut().advance(glib::monotonic_time());
                area.queue_draw();
                if running {
                    glib::ControlFlow::Continue
                } else {
                    if let Some(tick) = tick_weak.upgrade() {
                        tick.set(false);
                    }
                    glib::ControlFlow::Break
                }
            });
        } else {
            self.area.queue_draw();
        }
    }
}

pub(super) type PomodoroAlarmPlayCb = Rc<dyn Fn(u32)>;

pub(super) struct PomodoroView {
    pub(super) mode_btn: Button,
    pub(super) min_in: gtk4::Entry,
    pub(super) colon_lbl: Label,
    pub(super) sec_in: gtk4::Entry,
    pub(super) progress_area: DrawingArea,
    pub(super) play_btn: Button,
    pub(super) auto_sw: PomodoroSwitch,
    pub(super) spotify_sw: PomodoroSwitch,
    pub(super) syncing_inputs: Rc<Cell<bool>>,
}

pub struct PomodoroController {
    pub(super) config: RefCell<crate::shell::config::PomodoroConfig>,
    pub(super) is_running: Cell<bool>,
    pub(super) is_work_session: Cell<bool>,
    pub(super) alarm_active: Cell<bool>,
    pub(super) blink_phase: Cell<bool>,
    pub(super) time_left: Cell<u32>,
    pub(super) total_time: Cell<u32>,
    pub(super) visual_progress: Cell<f64>,
    pub(super) progress_start_ratio: Cell<f64>,
    pub(super) progress_started_at: Cell<Option<std::time::Instant>>,
    pub(super) progress_duration_secs: Cell<f64>,
    pub(super) countdown_source: RefCell<Option<glib::SourceId>>,
    pub(super) progress_source: RefCell<Option<glib::SourceId>>,
    pub(super) blink_source: RefCell<Option<glib::SourceId>>,
    pub(super) open_popup: Rc<dyn Fn()>,
    pub(super) alarm_play: RefCell<Option<PomodoroAlarmPlayCb>>,
    pub(super) alarm_stop: RefCell<Option<Rc<dyn Fn()>>>,
    pub(super) action_tx: tokio::sync::mpsc::UnboundedSender<&'static str>,
    pub(super) views: RefCell<Vec<PomodoroView>>,
}

impl PomodoroController {
    pub fn new(open_popup: Rc<dyn Fn()>) -> Rc<Self> {
        let cfg = WiredConfig::load_pomodoro();
        let initial_time = cfg.work_time;
        let (action_tx, mut action_rx) = tokio::sync::mpsc::unbounded_channel();
        let ctrl = Rc::new(Self {
            config: RefCell::new(cfg),
            is_running: Cell::new(false),
            is_work_session: Cell::new(true),
            alarm_active: Cell::new(false),
            blink_phase: Cell::new(false),
            time_left: Cell::new(initial_time),
            total_time: Cell::new(initial_time),
            visual_progress: Cell::new(1.0),
            progress_start_ratio: Cell::new(1.0),
            progress_started_at: Cell::new(None),
            progress_duration_secs: Cell::new(0.0),
            countdown_source: RefCell::new(None),
            progress_source: RefCell::new(None),
            blink_source: RefCell::new(None),
            open_popup,
            alarm_play: RefCell::new(None),
            alarm_stop: RefCell::new(None),
            action_tx,
            views: RefCell::new(Vec::new()),
        });

        let weak = Rc::downgrade(&ctrl);
        glib::MainContext::default().spawn_local(async move {
            while let Some(act) = action_rx.recv().await {
                let Some(this) = weak.upgrade() else {
                    break;
                };
                match act {
                    "check" => this.ipc_check(),
                    "stop" => this.ipc_stop(),
                    "sound_finished"
                        if this.alarm_active.get() && this.config.borrow().auto_start =>
                    {
                        this.stop_alarm();
                        this.sync_views();
                    }
                    _ => {}
                }
            }
        });

        let sound_player = Rc::new(crate::shared::audio_feedback::PomodoroSoundPlayer::new());
        let sound_play_ref = Rc::clone(&sound_player);
        let sound_tx = ctrl.action_tx.clone();
        let sound_stop_ref = sound_player;
        ctrl.set_alarm_handlers(
            Rc::new(move |loops| {
                let tx = sound_tx.clone();
                sound_play_ref.play(loops, move || {
                    let _ = tx.send("sound_finished");
                });
            }),
            Rc::new(move || {
                sound_stop_ref.stop();
            }),
        );
        ctrl
    }

    pub(crate) fn set_alarm_handlers(&self, play: Rc<dyn Fn(u32)>, stop: Rc<dyn Fn()>) {
        *self.alarm_play.borrow_mut() = Some(play);
        *self.alarm_stop.borrow_mut() = Some(stop);
    }

    pub fn ipc_check(&self) {
        (self.open_popup)();
    }

    pub fn ipc_stop(self: &Rc<Self>) {
        self.stop_alarm();
        self.set_running(false);
        self.sync_views();
    }

    pub(super) fn save_config(&self) {
        let cfg = self.config.borrow().clone();
        let _ = WiredConfig::save_pomodoro(&cfg);
    }

    pub(super) fn update_spotify(&self) {
        if !self.config.borrow().sync_spotify {
            return;
        }
        let should_play = self.is_running.get() && self.is_work_session.get();
        crate::services::MprisService::sync_player_playback("spotify", should_play);
    }

    pub(super) fn toggle_auto_start(&self) {
        {
            let mut cfg = self.config.borrow_mut();
            cfg.auto_start = !cfg.auto_start;
        }
        self.save_config();
        self.sync_views();
    }

    pub(super) fn toggle_sync_spotify(&self) {
        {
            let mut cfg = self.config.borrow_mut();
            cfg.sync_spotify = !cfg.sync_spotify;
        }
        self.save_config();
        self.update_spotify();
        self.sync_views();
    }

    pub(super) fn toggle_session_mode(self: &Rc<Self>) {
        if self.is_running.get() || self.alarm_active.get() {
            return;
        }
        let work = !self.is_work_session.get();
        self.is_work_session.set(work);
        let cfg_time = {
            let cfg = self.config.borrow();
            if work { cfg.work_time } else { cfg.rest_time }
        };
        self.time_left.set(cfg_time);
        self.total_time.set(cfg_time);
        self.visual_progress
            .set(if cfg_time > 0 { 1.0 } else { 0.0 });
        self.update_spotify();
        self.resync_inputs(true);
        self.sync_views();
    }

    pub(super) fn on_input_edited(&self, is_minutes: bool, val: u32) {
        let cur = self.time_left.get();
        let new_secs = if is_minutes {
            (val * 60) + (cur % 60)
        } else {
            ((cur / 60) * 60) + val
        };
        // nor alarming, the assignment above synchronously rebases
        // `visualProgress` to `timeLeft / totalTime` — with the OLD total,
        // because `totalTime` is only updated below afterwards.
        if !self.is_running.get() && !self.alarm_active.get() {
            let old_total = self.total_time.get();
            self.visual_progress.set(if old_total > 0 {
                f64::from(new_secs) / f64::from(old_total)
            } else {
                0.0
            });
        }
        self.time_left.set(new_secs);
        if !self.is_running.get() {
            self.total_time.set(new_secs);
            {
                let mut cfg = self.config.borrow_mut();
                if self.is_work_session.get() {
                    cfg.work_time = new_secs;
                } else {
                    cfg.rest_time = new_secs;
                }
            }
            self.save_config();
        }
        self.sync_views();
    }

    pub(super) fn adjust_minutes(&self, delta_mins: i32) {
        let cur = self.time_left.get();
        let new_secs = if delta_mins < 0 {
            if cur < 60 {
                return;
            }
            cur - 60
        } else {
            cur.saturating_add(60)
        };
        self.time_left.set(new_secs);
        // nor alarming, the progress rebases to `timeLeft / totalTime` with
        if !self.is_running.get() && !self.alarm_active.get() {
            let old_total = self.total_time.get();
            self.visual_progress.set(if old_total > 0 {
                f64::from(new_secs) / f64::from(old_total)
            } else {
                0.0
            });
        }
        if !self.is_running.get() {
            self.total_time.set(new_secs);
            {
                let mut cfg = self.config.borrow_mut();
                if self.is_work_session.get() {
                    cfg.work_time = new_secs;
                } else {
                    cfg.rest_time = new_secs;
                }
            }
            self.save_config();
        }
        self.resync_inputs(true);
        self.sync_views();
    }
}
