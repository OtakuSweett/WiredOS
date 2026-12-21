//! Pomodoro de la barra — temporización: cuenta atrás, progreso,

use super::*;

impl PomodoroController {
    pub(super) fn toggle_timer(self: &Rc<Self>) {
        if self.alarm_active.get() {
            self.stop_alarm();
            self.next_session();
            self.sync_views();
            return;
        }
        if !self.is_running.get() {
            let cfg_time = {
                let cfg = self.config.borrow();
                if self.is_work_session.get() {
                    cfg.work_time
                } else {
                    cfg.rest_time
                }
            };
            if self.time_left.get() == cfg_time {
                self.total_time.set(self.time_left.get());
            }
            self.set_running(true);
        } else {
            self.set_running(false);
        }
        self.resync_inputs(true);
        self.sync_views();
    }

    pub(super) fn reset_timer(self: &Rc<Self>) {
        self.stop_alarm();
        self.set_running(false);
        self.is_work_session.set(true);
        let work_time = self.config.borrow().work_time;
        self.time_left.set(work_time);
        self.total_time.set(work_time);
        self.visual_progress.set(1.0);
        self.update_spotify();
        self.resync_inputs(true);
        self.sync_views();
    }

    pub(super) fn set_running(self: &Rc<Self>, running: bool) {
        let was_running = self.is_running.replace(running);
        self.stop_run_timers();
        if running && self.time_left.get() > 0 {
            let total = self.total_time.get().max(1);
            let left = self.time_left.get();
            self.progress_start_ratio
                .set((f64::from(left) / f64::from(total)).clamp(0.0, 1.0));
            self.progress_started_at
                .set(Some(std::time::Instant::now()));
            self.progress_duration_secs.set(f64::from(left));

            let weak_cd = Rc::downgrade(self);
            let cd_id = glib::timeout_add_local(Duration::from_millis(1000), move || {
                let Some(this) = weak_cd.upgrade() else {
                    return glib::ControlFlow::Break;
                };
                if !this.is_running.get() {
                    return glib::ControlFlow::Break;
                }
                let rem = this.time_left.get();
                if rem > 0 {
                    let next = rem - 1;
                    this.time_left.set(next);
                    if next == 0 {
                        this.start_alarm();
                        return glib::ControlFlow::Break;
                    }
                    this.resync_inputs(false);
                    this.sync_views();
                }
                glib::ControlFlow::Continue
            });
            *self.countdown_source.borrow_mut() = Some(cd_id);

            let weak_pr = Rc::downgrade(self);
            let pr_id = glib::timeout_add_local(Duration::from_millis(16), move || {
                let Some(this) = weak_pr.upgrade() else {
                    return glib::ControlFlow::Break;
                };
                if !this.is_running.get() {
                    return glib::ControlFlow::Break;
                }
                if let Some(started) = this.progress_started_at.get() {
                    let dur = this.progress_duration_secs.get().max(0.001);
                    let frac = (started.elapsed().as_secs_f64() / dur).clamp(0.0, 1.0);
                    let start = this.progress_start_ratio.get();
                    this.visual_progress.set((start * (1.0 - frac)).max(0.0));
                    for v in this.views.borrow().iter() {
                        v.progress_area.queue_draw();
                    }
                }
                glib::ControlFlow::Continue
            });
            *self.progress_source.borrow_mut() = Some(pr_id);
        } else if !self.alarm_active.get() {
            let total = self.total_time.get();
            self.visual_progress.set(if total > 0 {
                f64::from(self.time_left.get()) / f64::from(total)
            } else {
                0.0
            });
        }
        if was_running != running {
            self.update_spotify();
            if running {
                self.resync_inputs(false);
            }
        }
    }

    pub(super) fn stop_run_timers(&self) {
        if let Some(id) = self.countdown_source.borrow_mut().take() {
            crate::shell::animation::safe_remove_source(id);
        }
        if let Some(id) = self.progress_source.borrow_mut().take() {
            crate::shell::animation::safe_remove_source(id);
        }
    }

    pub(super) fn start_alarm(self: &Rc<Self>) {
        let finished_session = if self.is_work_session.get() {
            "Work"
        } else {
            "Rest"
        };
        self.set_running(false);
        self.alarm_active.set(true);
        self.visual_progress.set(0.0);
        self.resync_inputs(true);

        let (auto_start, sync_spotify) = {
            let cfg = self.config.borrow();
            (cfg.auto_start, cfg.sync_spotify)
        };
        let has_spotify = crate::services::MprisService::has_player_matching("spotify");
        let loops = if auto_start { 2 } else { 255 };
        if pomodoro_should_play_alarm(self.is_work_session.get(), sync_spotify, has_spotify) {
            if let Some(ref play) = *self.alarm_play.borrow() {
                play(loops);
            }
        } else if auto_start {
            self.alarm_active.set(false);
        }

        if self.alarm_active.get() && self.blink_source.borrow().is_none() {
            // after the alarm starts, so the phase begins at `false`
            // (normal colors for the first half-second).
            self.blink_phase.set(false);
            let weak_blk = Rc::downgrade(self);
            let id = glib::timeout_add_local(Duration::from_millis(500), move || {
                let Some(this) = weak_blk.upgrade() else {
                    return glib::ControlFlow::Break;
                };
                if !this.alarm_active.get() {
                    this.blink_phase.set(false);
                    return glib::ControlFlow::Break;
                }
                this.blink_phase.set(!this.blink_phase.get());
                this.sync_views();
                glib::ControlFlow::Continue
            });
            *self.blink_source.borrow_mut() = Some(id);
        }

        if auto_start {
            self.next_session();
        }

        let tx = self.action_tx.clone();
        crate::surfaces::notifications::notify_internal(
            crate::surfaces::notifications::InternalNotificationRequest {
                app_name: "Pomodoro",
                summary: "Pomodoro",
                body: &format!("{finished_session} session finished!"),
                urgency: 1,
                history_priority: 0,
                expire_timeout: 60000,
                replace_key: &format!("pomodoro-{finished_session}"),
                actions: &[("check", "Check"), ("stop", "Stop")],
                on_action: std::sync::Arc::new(move |key| match key {
                    "check" => {
                        let _ = tx.send("check");
                    }
                    "stop" => {
                        let _ = tx.send("stop");
                    }
                    _ => {}
                }),
            },
        );
        self.sync_views();
    }

    pub(super) fn stop_alarm(&self) {
        if let Some(ref stop) = *self.alarm_stop.borrow() {
            stop();
        }
        self.alarm_active.set(false);
        self.blink_phase.set(false);
        if let Some(id) = self.blink_source.borrow_mut().take() {
            crate::shell::animation::safe_remove_source(id);
        }
    }

    pub(super) fn next_session(self: &Rc<Self>) {
        let next_work = !self.is_work_session.get();
        self.is_work_session.set(next_work);
        let (next_secs, auto_start) = {
            let cfg = self.config.borrow();
            (
                if next_work {
                    cfg.work_time
                } else {
                    cfg.rest_time
                },
                cfg.auto_start,
            )
        };
        self.time_left.set(next_secs);
        self.total_time.set(next_secs);
        self.visual_progress.set(1.0);
        self.update_spotify();
        self.resync_inputs(true);
        if auto_start {
            self.set_running(true);
        }
    }

    pub(super) fn resync_inputs(&self, force: bool) {
        let secs = self.time_left.get();
        let mins_s = format!("{:02}", secs / 60);
        let secs_s = format!("{:02}", secs % 60);
        for v in self.views.borrow().iter() {
            v.syncing_inputs.set(true);
            if force || !v.min_in.has_focus() {
                v.min_in.set_text(&mins_s);
            }
            if force || !v.sec_in.has_focus() {
                v.sec_in.set_text(&secs_s);
            }
            v.syncing_inputs.set(false);
        }
    }

    pub(super) fn sync_views(&self) {
        let running = self.is_running.get();
        let alarm = self.alarm_active.get();
        let work = self.is_work_session.get();
        let left = self.time_left.get();
        let blink = self.blink_phase.get();
        let cfg = self.config.borrow().clone();
        let resuming = pomodoro_is_resuming(running, alarm, left, work, &cfg);
        let play_text = pomodoro_play_button_label(running, alarm, work, resuming);
        let mode_text = if work {
            i18n::t("pomodoro.work_session")
        } else {
            i18n::t("pomodoro.rest_session")
        };

        for v in self.views.borrow().iter() {
            v.mode_btn.set_label(&mode_text);
            v.mode_btn.set_sensitive(!running && !alarm);
            if alarm {
                v.colon_lbl.add_css_class("alarm");
            } else {
                v.colon_lbl.remove_css_class("alarm");
            }
            for e in [&v.min_in, &v.sec_in] {
                if alarm && blink {
                    e.add_css_class("alarm-blink");
                } else {
                    e.remove_css_class("alarm-blink");
                }
            }
            v.play_btn.set_label(&play_text);
            if alarm {
                v.play_btn.add_css_class("alarm");
                v.play_btn.remove_css_class("running");
            } else if running {
                v.play_btn.remove_css_class("alarm");
                v.play_btn.add_css_class("running");
            } else {
                v.play_btn.remove_css_class("alarm");
                v.play_btn.remove_css_class("running");
            }
            v.auto_sw.set_active(cfg.auto_start);
            v.spotify_sw.set_active(cfg.sync_spotify);
            v.progress_area.queue_draw();
        }
    }
}
