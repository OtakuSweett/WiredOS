//! BarSurface — clúster reveal/pin: animación de revelado por hover,
//! estado de pin y su visual, entrada de reserva de inputs y setters de

use super::*;

impl BarSurface {
    pub(super) fn update_reveal(state: &Rc<BarShellState>) {
        let cfg = state.bg_config.borrow().clone();
        let on_screen = cfg.should_show_on_screen(&state.connector);
        if state.window.is_visible() != on_screen {
            state.window.set_visible(on_screen);
        }
        if !on_screen {
            state.revealed.set(false);
            state.revealer.set_reveal_child(false);
            return;
        }

        let pinned = state.pinned.get();
        let fs = state.fullscreen.get();
        state.window.set_exclusive_zone(-1);

        let want_reveal = cfg.compute_reveal(
            pinned,
            state.mouse_over.get(),
            state.hover_active.get(),
            fs,
            state.notch_hovered.get(),
            state.notch_open.get(),
        );
        state.revealed.set(want_reveal);
        state
            .revealer
            .set_transition_duration(Motion::load().duration(0.5));
        if state.revealer.reveals_child() != want_reveal {
            state.revealer.set_reveal_child(want_reveal);
        }
    }

    pub(super) fn sync_pin_visual(state: &Rc<BarShellState>) {
        let pinned = state.pinned.get();
        let target = if pinned { 1.0 } else { 0.0 };
        let tip = if pinned {
            i18n::t("bar.tooltip.unpin_bar")
        } else {
            i18n::t("bar.tooltip.pin_bar")
        };
        state.widgets.pin_btn.set_tooltip_text(Some(&tip));

        let dur_ms = Motion::load().duration(0.5);
        let mut anim = state.pin_anim.borrow_mut();
        if (anim.target - target).abs() > 1e-6 || (anim.progress - target).abs() > 1e-6 {
            if dur_ms == 0 {
                anim.progress = target;
                anim.from = target;
                anim.target = target;
                anim.active = false;
                state.widgets.pin_area.queue_draw();
            } else {
                anim.from = anim.progress;
                anim.target = target;
                anim.start_us = -1;
                let need_tick = !anim.active;
                anim.active = true;
                drop(anim);
                if need_tick {
                    let anim_weak = Rc::downgrade(&state.pin_anim);
                    let dur_us = f64::from(dur_ms) * 1000.0;
                    state.widgets.pin_area.add_tick_callback(move |w, clock| {
                        let Some(anim_rc) = anim_weak.upgrade() else {
                            return glib::ControlFlow::Break;
                        };
                        let now = clock.frame_time();
                        let mut a = anim_rc.borrow_mut();
                        if !a.active {
                            return glib::ControlFlow::Break;
                        }
                        if a.start_us < 0 {
                            a.start_us = now;
                        }
                        let t = ((now - a.start_us) as f64 / dur_us).clamp(0.0, 1.0);
                        a.progress = a.from + (a.target - a.from) * t;
                        w.queue_draw();
                        if t >= 1.0 {
                            a.progress = a.target;
                            a.active = false;
                            return glib::ControlFlow::Break;
                        }
                        glib::ControlFlow::Continue
                    });
                }
            }
        } else {
            state.widgets.pin_area.queue_draw();
        }
    }
    pub fn set_fullscreen(&self, fullscreen: bool) {
        if self.state.fullscreen.replace(fullscreen) != fullscreen {
            if !fullscreen && self.state.pinned.get() {
                self.state.hover_active.set(false);
                if let Some(id) = self.state.hide_delay_timer.borrow_mut().take() {
                    crate::shell::animation::safe_remove_source(id);
                }
            }
            Self::update_reveal(&self.state);
        }
    }

    pub fn set_notch_sync(&self, notch_open: bool, notch_hovered: bool) {
        let changed = self.state.notch_open.replace(notch_open) != notch_open
            || self.state.notch_hovered.replace(notch_hovered) != notch_hovered;
        if changed {
            Self::update_reveal(&self.state);
        }
    }

    pub fn set_active_module(&self, module: Option<&str>) {
        let mut active = self.state.active_module.borrow_mut();
        if active.as_deref() != module {
            *active = module.map(str::to_owned);
        }
    }

    pub fn is_revealed(&self) -> bool {
        self.state.revealed.get()
    }

    pub fn is_pinned(&self) -> bool {
        self.state.pinned.get()
    }

    pub fn reservation_inputs_part(
        &self,
    ) -> (
        bool,
        crate::surfaces::overlays::reservation::ReservationSide,
        bool,
        i32,
        i32,
        bool,
        bool,
        i32,
    ) {
        let cfg = self.state.bg_config.borrow();
        let enabled = WiredConfig::qml_module_bool("bar", "enabled", true)
            && cfg.should_show_on_screen(&self.state.connector);
        let position = crate::surfaces::overlays::reservation::ReservationSide::from_config(
            &cfg.position,
            crate::surfaces::overlays::reservation::ReservationSide::Top,
        );
        let pinned = self.state.pinned.get();
        let spad = cfg.shadow_pad();
        let measured = if cfg.is_vertical() {
            self.state.bg_area.width()
        } else {
            self.state.bg_area.height()
        };
        let fallback = if cfg.show_background() { 44 } else { 40 };
        let bar_size = if measured > spad + 20 {
            measured - spad
        } else {
            fallback
        };
        (
            enabled,
            position,
            pinned,
            bar_size,
            cfg.outer_margin(),
            cfg.contain_bar,
            cfg.frame_enabled,
            cfg.frame_thickness,
        )
    }

    pub fn toggle_pin(&self) {
        Self::toggle_pin_internal(&self.state);
    }

    pub(super) fn toggle_pin_internal(state: &Rc<BarShellState>) {
        let next = !state.pinned.get();
        state.pinned.set(next);
        if !next {
            state.hover_active.set(false);
            state.hover_state.set(false);
            if let Some(id) = state.hide_delay_timer.borrow_mut().take() {
                crate::shell::animation::safe_remove_source(id);
            }
        }
        let _ = WiredConfig::set_qml_module_value(
            "bar",
            "pinnedOnStartup",
            serde_json::Value::Bool(next),
        );
        Self::sync_pin_visual(state);
        Self::update_reveal(state);
    }
}
