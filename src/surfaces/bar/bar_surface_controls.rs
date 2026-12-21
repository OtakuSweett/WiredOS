//! BarSurface — clúster controls: telemetría de audio/brillo y pistas de

use super::*;

impl BarSurface {
    pub(super) fn trigger_hover_track<F>(
        state: &Rc<BarShellState>,
        area: &DrawingArea,
        hovered: bool,
        get_track: F,
    ) where
        F: Fn(&BarShellState) -> (&RefCell<AnimTrack>, &Cell<bool>) + 'static,
    {
        let dur = Motion::load().duration_ms / 2;
        let now = glib::monotonic_time();
        let need = {
            let (hover_t, tick_active) = get_track(state);
            let started =
                hover_t
                    .borrow_mut()
                    .set_target(if hovered { 1.0 } else { 0.0 }, dur, now);
            area.queue_draw();
            if started && !tick_active.get() {
                tick_active.set(true);
                true
            } else {
                false
            }
        };
        if need {
            let st_w = Rc::downgrade(state);
            area.add_tick_callback(move |area, _| {
                let Some(st) = st_w.upgrade() else {
                    return glib::ControlFlow::Break;
                };
                let now = glib::monotonic_time();
                let (hover_t, tick_active) = get_track(&st);
                let still = hover_t.borrow_mut().advance(now);
                area.queue_draw();
                if !still {
                    tick_active.set(false);
                    glib::ControlFlow::Break
                } else {
                    glib::ControlFlow::Continue
                }
            });
        }
    }

    pub(super) fn apply_volume_row(state: &BarShellState) {
        let vol = state.ctrl.sink_vol.get();
        let muted = state.ctrl.sink_muted.get();
        let pal = ThemePalette::load();
        state
            .ctrl
            .volume_row
            .set_icon(volume_slider_icon(vol, muted));
        state
            .ctrl
            .volume_row
            .set_progress_color(muted.then_some(pal.outline.as_str()));
        state
            .ctrl
            .volume_row
            .set_wavy_amplitude(audio_wavy_amplitude(vol, muted));
        state
            .ctrl
            .volume_row
            .set_wavy_frequency(audio_wavy_frequency(vol, muted));
    }

    pub(super) fn apply_mic_row(state: &BarShellState) {
        let vol = state.ctrl.src_vol.get();
        let muted = state.ctrl.src_muted.get();
        let pal = ThemePalette::load();
        state.ctrl.mic_row.set_icon(mic_slider_icon(muted));
        state
            .ctrl
            .mic_row
            .set_progress_color(muted.then_some(pal.outline.as_str()));
        state
            .ctrl
            .mic_row
            .set_wavy_amplitude(audio_wavy_amplitude(vol, muted));
        state
            .ctrl
            .mic_row
            .set_wavy_frequency(audio_wavy_frequency(vol, muted));
    }

    pub(super) fn apply_brightness_row(state: &BarShellState) {
        let val = state.ctrl.brightness.get().clamp(0.0, 1.0);
        state.ctrl.brightness_row.set_wavy_amplitude(1.5 * val);
        state.ctrl.brightness_row.set_wavy_frequency(8.0 * val);
        state
            .ctrl
            .brightness_row
            .set_icon_rotation(brightness_icon_rotation(val));
        state
            .ctrl
            .brightness_row
            .set_icon_scale(brightness_icon_scale(val));
    }

    pub(super) fn sync_controls_telemetry(st_weak: std::rc::Weak<BarShellState>) {
        let st_audio = st_weak.clone();
        crate::shell::backend::async_call("volume.get", serde_json::json!({}), move |resp| {
            let Some(st) = st_audio.upgrade() else {
                return;
            };
            let Ok(res) = resp else {
                return;
            };
            if let Some(vol_pct) = res.get("volume").and_then(|v| v.as_f64()) {
                let vol = (vol_pct / 100.0).clamp(0.0, 1.0);
                let muted = res.get("muted").and_then(|v| v.as_bool()).unwrap_or(false);
                st.ctrl.sink_vol.set(vol);
                st.ctrl.sink_muted.set(muted);
                st.ctrl.volume_row.set_value(vol);
                Self::apply_volume_row(&st);
            }
            if let Some(src_pct) = res.get("source_volume").and_then(|v| v.as_f64()) {
                let vol = (src_pct / 100.0).clamp(0.0, 1.0);
                let muted = res
                    .get("source_muted")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false);
                st.ctrl.src_vol.set(vol);
                st.ctrl.src_muted.set(muted);
                st.ctrl.mic_row.set_value(vol);
                Self::apply_mic_row(&st);
            }
        });

        crate::shell::backend::async_call("brightness.get", serde_json::json!({}), move |resp| {
            let Some(st) = st_weak.upgrade() else {
                return;
            };
            let Some(pct) = resp
                .ok()
                .and_then(|r| r.get("percent").and_then(|v| v.as_f64()))
            else {
                return;
            };
            let val = (pct / 100.0).clamp(0.0, 1.0);
            st.ctrl.brightness.set(val);
            st.ctrl.brightness_row.set_value(val);
            Self::apply_brightness_row(&st);
        });
    }
}
