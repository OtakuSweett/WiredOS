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
    let active_bus: Rc<RefCell<String>> = Rc::new(RefCell::new(String::new()));
    let start_if_active: Rc<dyn Fn()> = {
        let active_timer = Rc::clone(&active_timer);
        let active_bus = Rc::clone(&active_bus);
        Rc::new(move || {
            let Some(pill) = pill_w.upgrade() else {
                return;
            };
            let track = MprisService::get_current_track();
            let bus_changed = active_bus.try_borrow().is_ok_and(|b| *b != track.dbus_name);
            if bus_changed {
                if let Ok(mut b) = active_bus.try_borrow_mut() {
                    *b = track.dbus_name.clone();
                }
                if let Ok(mut slot) = active_timer.try_borrow_mut()
                    && let Some(id) = slot.take()
                {
                    crate::shell::animation::safe_remove_source(id);
                }
                if let Some(st) = state_w.upgrade()
                    && let Ok(mut cfg) = st.try_borrow_mut()
                {
                    cfg.dbus_name = track.dbus_name.clone();
                    cfg.position_us = track.position_us;
                    cfg.duration_us = track.duration_us;
                    cfg.is_playing = track.is_playing;
                }
                slider_loop.update_player(
                    !track.dbus_name.is_empty(),
                    track.is_playing,
                    track.can_seek,
                    track.position_us as f64 / 1e6,
                    track.duration_us as f64 / 1e6,
                );
            }
            let show_mpris = MprisService::get_show_mpris();
            if !pill.is_mapped()
                || !pill.is_visible()
                || !show_mpris
                || track.dbus_name.is_empty()
                || !track.is_playing
            {
                if let Ok(mut slot) = active_timer.try_borrow_mut()
                    && let Some(id) = slot.take()
                {
                    crate::shell::animation::safe_remove_source(id);
                }
                return;
            }
            if active_timer.try_borrow().is_ok_and(|s| s.is_some()) {
                return;
            }
            let pill_tick = pill.downgrade();
            let slider_tick = slider_loop.clone();
            let state_tick = state_w.clone();
            let timer_slot = Rc::clone(&active_timer);
            let bus_tick = Rc::clone(&active_bus);
            let id = glib::timeout_add_local(Duration::from_millis(1000), move || {
                let Some(p) = pill_tick.upgrade() else {
                    if let Ok(mut slot) = timer_slot.try_borrow_mut() {
                        *slot = None;
                    }
                    return glib::ControlFlow::Break;
                };
                let track = MprisService::get_current_track();
                let matches_bus = bus_tick
                    .try_borrow()
                    .is_ok_and(|b| !b.is_empty() && *b == track.dbus_name);
                if !p.is_mapped()
                    || !p.is_visible()
                    || !MprisService::get_show_mpris()
                    || !matches_bus
                    || !track.is_playing
                {
                    if let Ok(mut slot) = timer_slot.try_borrow_mut() {
                        *slot = None;
                    }
                    return glib::ControlFlow::Break;
                }
                if let Some(st) = state_tick.upgrade() {
                    if let Ok(mut cfg) = st.try_borrow_mut() {
                        cfg.dbus_name = track.dbus_name.clone();
                        cfg.position_us = track.position_us;
                        cfg.duration_us = track.duration_us;
                        cfg.is_playing = track.is_playing;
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
            if let Ok(mut slot) = active_timer.try_borrow_mut() {
                *slot = Some(id);
            } else {
                crate::shell::animation::safe_remove_source(id);
            }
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
