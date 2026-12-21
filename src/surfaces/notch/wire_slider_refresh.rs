//! Refresco del fill del slider MPRIS (`Position` no emite señal).
use super::*;

pub(super) fn wire_slider_refresh(
    ctl_state: &Rc<RefCell<DefaultViewPlayerCtl>>,
    pill_controls: &Box,
    ctl_slider: &PositionSlider,
) -> Rc<dyn Fn()> {
    // MPRIS `Position` emits no signal; run the 1s refresh ONLY while the
    // transport row is mapped, visible, AND actively playing (0 Hz when
    // hidden, unmapped, or paused).
    let pill_w = pill_controls.downgrade();
    let slider_loop = ctl_slider.clone();
    let state_w = Rc::downgrade(ctl_state);
    let active_timer: Rc<RefCell<Option<glib::SourceId>>> = Rc::new(RefCell::new(None));
    let start_if_active: Rc<dyn Fn()> = {
        let active_timer = Rc::clone(&active_timer);
        Rc::new(move || {
            let Some(pill) = pill_w.upgrade() else {
                return;
            };
            let is_playing = MprisService::get_current_track().is_playing;
            if !pill.is_mapped() || !pill.is_visible() || !is_playing {
                if let Some(id) = active_timer.borrow_mut().take() {
                    crate::shell::animation::safe_remove_source(id);
                }
                return;
            }
            if active_timer.borrow().is_some() {
                return;
            }
            let pill_tick = pill.downgrade();
            let slider_tick = slider_loop.clone();
            let state_tick = state_w.clone();
            let timer_slot = Rc::clone(&active_timer);
            let id = glib::timeout_add_local(Duration::from_millis(1000), move || {
                let Some(p) = pill_tick.upgrade() else {
                    *timer_slot.borrow_mut() = None;
                    return glib::ControlFlow::Break;
                };
                let track = MprisService::get_current_track();
                if !p.is_mapped() || !p.is_visible() || !track.is_playing {
                    *timer_slot.borrow_mut() = None;
                    return glib::ControlFlow::Break;
                }
                if let Some(st) = state_tick.upgrade() {
                    {
                        let mut cfg = st.borrow_mut();
                        cfg.position_us = track.position_us;
                        cfg.duration_us = track.duration_us;
                    }
                    slider_tick.update_player(
                        !track.dbus_name.is_empty(),
                        track.is_playing,
                        track.can_seek,
                        track.position_us as f64 / 1e6,
                        track.duration_us as f64 / 1e6,
                    );
                }
                glib::ControlFlow::Continue
            });
            *active_timer.borrow_mut() = Some(id);
        })
    };
    let sync_vis = Rc::clone(&start_if_active);
    pill_controls.connect_notify_local(Some("visible"), move |_, _| {
        sync_vis();
    });
    let sync_map = Rc::clone(&start_if_active);
    pill_controls.connect_map(move |_| {
        sync_map();
    });
    let stop_unmap = Rc::clone(&active_timer);
    pill_controls.connect_unmap(move |_| {
        if let Some(id) = stop_unmap.borrow_mut().take() {
            crate::shell::animation::safe_remove_source(id);
        }
    });
    let stop_destroy = Rc::clone(&active_timer);
    pill_controls.connect_destroy(move |_| {
        if let Some(id) = stop_destroy.borrow_mut().take() {
            crate::shell::animation::safe_remove_source(id);
        }
    });
    start_if_active();
    start_if_active
}
