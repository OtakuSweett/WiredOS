//! Control slider de la barra — widget de fila reutilizable

use super::*;

#[derive(Clone)]
pub struct ControlSliderRow {
    pub container: Box,
    pub(super) state: Rc<RefCell<ControlSliderRowState>>,
    pub(super) icon_area: DrawingArea,
    pub(super) slider_area: DrawingArea,
}
impl ControlSliderRow {
    pub(super) fn ensure_tick(
        state: &Rc<RefCell<ControlSliderRowState>>,
        icon_area: &DrawingArea,
        slider_area: &DrawingArea,
    ) {
        {
            let mut st = state.borrow_mut();
            if st.tick_active || !st.needs_animation() {
                return;
            }
            st.tick_active = true;
            st.last_tick_us = Some(glib::monotonic_time());
        }
        let st_w = Rc::downgrade(state);
        let ic_w = icon_area.downgrade();
        let sl_w = slider_area.downgrade();
        slider_area.add_tick_callback(move |sl, _| {
            let Some(st_rc) = st_w.upgrade() else {
                return glib::ControlFlow::Break;
            };
            let now = glib::monotonic_time();
            let (icon_dirty, slider_dirty, keep_running, pressed, slider_w) = {
                let mut st = st_rc.borrow_mut();
                let dt_s = st
                    .last_tick_us
                    .map(|prev| ((now - prev).max(0) as f64) / 1_000_000.0)
                    .unwrap_or(0.0);
                st.last_tick_us = Some(now);

                let ic_d = st.icon_rotation.advance(now)
                    | st.icon_scale.advance(now)
                    | st.icon_hover_t.advance(now);
                let sl_anim = st.wavy_amplitude.advance(now)
                    | st.wavy_frequency.advance(now)
                    | st.animated_progress.advance(now)
                    | st.handle_w.advance(now)
                    | st.handle_h.advance(now);

                let wavy_flow = st.wavy && st.wavy_amplitude.current > 0.001 && sl.is_mapped();
                if wavy_flow {
                    // 2.5 rad/s (same rate as the WavyLine/StyledSlider ports).
                    st.wave_phase = (st.wave_phase + dt_s * 2.5) % (2.0 * PI);
                }
                let need = st.needs_animation() && (sl.is_mapped() || sl_anim || ic_d);
                if !need {
                    st.tick_active = false;
                }
                (
                    ic_d,
                    sl_anim || wavy_flow,
                    need,
                    st.pressed,
                    f64::from(sl.width()),
                )
            };
            if icon_dirty && let Some(ic) = ic_w.upgrade() {
                ic.queue_draw();
            }
            if slider_dirty && let Some(sl_up) = sl_w.upgrade() {
                if pressed {
                    st_rc.borrow().update_tooltip(slider_w);
                }
                sl_up.queue_draw();
            }
            if keep_running {
                glib::ControlFlow::Continue
            } else {
                glib::ControlFlow::Break
            }
        });
    }

    pub fn set_icon(&self, icon: &str) {
        self.state.borrow_mut().icon = icon.to_owned();
        self.icon_area.queue_draw();
    }

    pub fn set_value(&self, value: f64) {
        let val = value.clamp(0.0, 1.0);
        let dur = Motion::load().duration_ms;
        let now = glib::monotonic_time();
        let need = {
            let mut st = self.state.borrow_mut();
            st.slider_value = val;
            st.animated_progress.set_target(val, dur, now)
        };
        self.slider_area.queue_draw();
        if need {
            Self::ensure_tick(&self.state, &self.icon_area, &self.slider_area);
        }
    }

    pub fn set_progress_color(&self, color_hex: Option<&str>) {
        self.state.borrow_mut().progress_color = color_hex.map(str::to_owned);
        self.slider_area.queue_draw();
    }

    pub fn set_wavy(&self, wavy: bool) {
        self.state.borrow_mut().wavy = wavy;
        self.slider_area.queue_draw();
        Self::ensure_tick(&self.state, &self.icon_area, &self.slider_area);
    }

    pub fn set_wavy_amplitude(&self, amp: f64) {
        let dur = Motion::load().duration_ms;
        let now = glib::monotonic_time();
        let need = self
            .state
            .borrow_mut()
            .wavy_amplitude
            .set_target(amp, dur, now);
        self.slider_area.queue_draw();
        if need || amp > 0.001 {
            Self::ensure_tick(&self.state, &self.icon_area, &self.slider_area);
        }
    }

    pub fn set_wavy_frequency(&self, freq: f64) {
        let dur = Motion::load().duration_ms;
        let now = glib::monotonic_time();
        let need = self
            .state
            .borrow_mut()
            .wavy_frequency
            .set_target(freq, dur, now);
        self.slider_area.queue_draw();
        if need {
            Self::ensure_tick(&self.state, &self.icon_area, &self.slider_area);
        }
    }

    pub fn set_icon_rotation(&self, deg: f64) {
        let dur = if Motion::load().duration_ms > 0 {
            400
        } else {
            0
        };
        let now = glib::monotonic_time();
        let need = self
            .state
            .borrow_mut()
            .icon_rotation
            .set_target(deg, dur, now);
        self.icon_area.queue_draw();
        if need {
            Self::ensure_tick(&self.state, &self.icon_area, &self.slider_area);
        }
    }

    pub fn set_icon_scale(&self, scale: f64) {
        let dur = if Motion::load().duration_ms > 0 {
            400
        } else {
            0
        };
        let now = glib::monotonic_time();
        let need = self
            .state
            .borrow_mut()
            .icon_scale
            .set_target(scale, dur, now);
        self.icon_area.queue_draw();
        if need {
            Self::ensure_tick(&self.state, &self.icon_area, &self.slider_area);
        }
    }

    pub fn connect_value_changed(&self, f: impl Fn(f64) + 'static) {
        self.state.borrow_mut().on_value_changed = Some(Rc::new(f));
    }

    pub fn connect_tooltip_formatter(&self, f: impl Fn(f64) -> String + 'static) {
        self.state.borrow_mut().tooltip_formatter = Some(Rc::new(f));
    }

    pub fn connect_icon_clicked(&self, f: impl Fn() + 'static) {
        self.state.borrow_mut().on_icon_clicked = Some(Rc::new(f));
    }

    pub fn dismiss_tooltip(&self) {
        let mut st = self.state.borrow_mut();
        st.pressed = false;
        st.tip_pop.popdown();
    }
}
