//! Control slider de la barra — controllers de entrada de la fila

use super::*;

pub(super) fn attach_icon_controllers(
    icon_area: &DrawingArea,
    slider_area: &DrawingArea,
    state: &Rc<RefCell<ControlSliderRowState>>,
) {
    // Icon hover + click (`anchors.margins: -4`, `animDuration / 2` ColorAnimation)
    let icon_motion = EventControllerMotion::new();
    let st_enter = Rc::downgrade(state);
    let icon_enter_w = icon_area.downgrade();
    let slider_enter_w = slider_area.downgrade();
    icon_motion.connect_enter(move |_, _, _| {
        if let (Some(st), Some(ic), Some(sl)) = (
            st_enter.upgrade(),
            icon_enter_w.upgrade(),
            slider_enter_w.upgrade(),
        ) {
            let dur = Motion::load().duration_ms / 2;
            let now = glib::monotonic_time();
            let need = st.borrow_mut().icon_hover_t.set_target(1.0, dur, now);
            ic.queue_draw();
            if need {
                ControlSliderRow::ensure_tick(&st, &ic, &sl);
            }
        }
    });
    let st_leave = Rc::downgrade(state);
    let icon_leave_w = icon_area.downgrade();
    let slider_leave_w = slider_area.downgrade();
    icon_motion.connect_leave(move |_| {
        if let (Some(st), Some(ic), Some(sl)) = (
            st_leave.upgrade(),
            icon_leave_w.upgrade(),
            slider_leave_w.upgrade(),
        ) {
            let dur = Motion::load().duration_ms / 2;
            let now = glib::monotonic_time();
            let need = st.borrow_mut().icon_hover_t.set_target(0.0, dur, now);
            ic.queue_draw();
            if need {
                ControlSliderRow::ensure_tick(&st, &ic, &sl);
            }
        }
    });
    icon_area.add_controller(icon_motion);

    let icon_click = GestureClick::new();
    let st_ic_click = Rc::downgrade(state);
    icon_click.connect_released(move |g, _, x, y| {
        let inside = g
            .widget()
            .map(|w| {
                x >= 0.0 && y >= 0.0 && x <= f64::from(w.width()) && y <= f64::from(w.height())
            })
            .unwrap_or(false);
        if !inside {
            return;
        }
        if let Some(st) = st_ic_click.upgrade() {
            let cb = st.borrow().on_icon_clicked.clone();
            if let Some(cb) = cb {
                cb();
            }
        }
    });
    icon_area.add_controller(icon_click);
}

pub(super) fn attach_drag_controller(
    slider_area: &DrawingArea,
    icon_area: &DrawingArea,
    state: &Rc<RefCell<ControlSliderRowState>>,
) {
    // Slider drag (`pressed`, `positionChanged` while pressed, tooltip on pressed)
    let drag = GestureDrag::new();
    let st_begin = Rc::downgrade(state);
    let icon_begin_w = icon_area.downgrade();
    let slider_begin_w = slider_area.downgrade();
    drag.connect_drag_begin(move |_, start_x, _| {
        if let (Some(st), Some(ic), Some(sl)) = (
            st_begin.upgrade(),
            icon_begin_w.upgrade(),
            slider_begin_w.upgrade(),
        ) {
            let w = f64::from(sl.width().max(1));
            let val = control_slider_value_at(start_x, w);
            let dur = Motion::load().duration_ms;
            let now = glib::monotonic_time();
            let (cb, need_tick) = {
                let mut st_mut = st.borrow_mut();
                st_mut.pressed = true;
                st_mut.drag_start_x = start_x;
                st_mut.slider_value = val;
                let a = st_mut.animated_progress.set_target(val, dur, now);
                let b = st_mut.handle_w.set_target(2.0, dur, now);
                let c = st_mut.handle_h.set_target(20.0, dur, now);
                st_mut.update_tooltip(w);
                if sl.is_mapped() {
                    st_mut.tip_pop.popup();
                }
                (st_mut.on_value_changed.clone(), a || b || c)
            };
            sl.queue_draw();
            if need_tick {
                ControlSliderRow::ensure_tick(&st, &ic, &sl);
            }
            if let Some(cb) = cb {
                cb(val);
            }
        }
    });

    let st_upd = Rc::downgrade(state);
    let icon_upd_w = icon_area.downgrade();
    let slider_upd_w = slider_area.downgrade();
    drag.connect_drag_update(move |_, dx, _| {
        if let (Some(st), Some(ic), Some(sl)) = (
            st_upd.upgrade(),
            icon_upd_w.upgrade(),
            slider_upd_w.upgrade(),
        ) {
            let w = f64::from(sl.width().max(1));
            let dur = Motion::load().duration_ms;
            let now = glib::monotonic_time();
            let (val, cb, need_tick) = {
                let mut st_mut = st.borrow_mut();
                if !st_mut.pressed {
                    return;
                }
                let x = st_mut.drag_start_x + dx;
                let val = control_slider_value_at(x, w);
                st_mut.slider_value = val;
                let a = st_mut.animated_progress.set_target(val, dur, now);
                st_mut.update_tooltip(w);
                (val, st_mut.on_value_changed.clone(), a)
            };
            sl.queue_draw();
            if need_tick {
                ControlSliderRow::ensure_tick(&st, &ic, &sl);
            }
            if let Some(cb) = cb {
                cb(val);
            }
        }
    });

    let st_end = Rc::downgrade(state);
    let icon_end_w = icon_area.downgrade();
    let slider_end_w = slider_area.downgrade();
    drag.connect_drag_end(move |_, _, _| {
        if let (Some(st), Some(ic), Some(sl)) = (
            st_end.upgrade(),
            icon_end_w.upgrade(),
            slider_end_w.upgrade(),
        ) {
            let dur = Motion::load().duration_ms;
            let now = glib::monotonic_time();
            let need_tick = {
                let mut st_mut = st.borrow_mut();
                st_mut.pressed = false;
                let b = st_mut.handle_w.set_target(4.0, dur, now);
                let c = st_mut.handle_h.set_target(16.0, dur, now);
                st_mut.tip_pop.popdown();
                b || c
            };
            sl.queue_draw();
            if need_tick {
                ControlSliderRow::ensure_tick(&st, &ic, &sl);
            }
        }
    });
    slider_area.add_controller(drag);
}
