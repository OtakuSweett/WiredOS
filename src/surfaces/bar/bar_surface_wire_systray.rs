//! BarSurface — cableado de señales (wire) de widgets de sistema:
//! SysTray, PinButton, fondo de Workspaces y fondo de la barra (draw/
//! cambios de comportamiento.

use super::*;

impl BarSurface {
    pub(super) fn wire_workspaces_bg(state: Rc<BarShellState>, ws_bg_area: &DrawingArea) {
        // Wire Workspaces `"bg"` draw via Weak and populate initial slots
        {
            let st_wsbg = Rc::downgrade(&state);
            ws_bg_area.set_draw_func(move |_, cr, w, h| {
                let Some(st) = st_wsbg.upgrade() else {
                    return;
                };
                draw_systray_pill_bg(
                    cr,
                    f64::from(w),
                    f64::from(h),
                    &st.bg_config.borrow(),
                    false,
                );
            });
            let empty_cd = crate::shared::hypr_ipc::CompositorData::default();
            Self::sync_workspaces_state(&state, &empty_cd, false);
        }
    }

    pub(super) fn wire_bg(state: Rc<BarShellState>, bg_area: &DrawingArea) {
        // Wire background draw (`BarBg` + `BarBgShadow`) via Weak
        {
            let st_weak = Rc::downgrade(&state);
            bg_area.set_draw_func(move |_, cr, w, h| {
                let Some(st) = st_weak.upgrade() else {
                    return;
                };
                draw_bar_bg(cr, f64::from(w), f64::from(h), &st.bg_config.borrow());
            });
        }
    }

    pub(super) fn wire_systray(state: Rc<BarShellState>) {
        {
            let st_bg = Rc::downgrade(&state);
            state
                .systray
                .pill_bg_area
                .set_draw_func(move |_, cr, w, h| {
                    let Some(st) = st_bg.upgrade() else {
                        return;
                    };
                    let cfg = st.bg_config.borrow();
                    draw_systray_pill_bg(cr, f64::from(w), f64::from(h), &cfg, true);
                });

            let st_chev = Rc::downgrade(&state);
            state
                .systray
                .chevron_area
                .set_draw_func(move |_, cr, w, h| {
                    let Some(st) = st_chev.upgrade() else {
                        return;
                    };
                    draw_systray_chevron(cr, f64::from(w), f64::from(h), &st);
                });

            let st_pop_bg = Rc::downgrade(&state);
            state
                .systray
                .overflow_drop_bg
                .set_draw_func(move |_, cr, w, h| {
                    let Some(st) = st_pop_bg.upgrade() else {
                        return;
                    };
                    let alpha = st.systray.popup_overlay_t.borrow().current;
                    if alpha > 0.001 && w > 1 && h > 1 {
                        let p = ThemePalette::load();
                        let (r, g, b) = parse_hex_rgb(&p.primary);
                        cr.set_source_rgba(r, g, b, alpha);
                        let rad = styling_radius(8).min(f64::from(w.min(h)) / 2.0);
                        rounded_rect(cr, 0.0, 0.0, f64::from(w), f64::from(h), rad);
                        let _ = cr.fill();
                    }
                });

            let chev_motion = EventControllerMotion::new();
            let st_ce = Rc::downgrade(&state);
            chev_motion.connect_enter(move |_, _, _| {
                if let Some(st) = st_ce.upgrade() {
                    st.systray.chev_hovered.set(true);
                    Self::sync_systray_anim(&st);
                }
            });
            let st_cl = Rc::downgrade(&state);
            chev_motion.connect_leave(move |_| {
                if let Some(st) = st_cl.upgrade() {
                    st.systray.chev_hovered.set(false);
                    Self::sync_systray_anim(&st);
                }
            });
            state.systray.chevron_wrap.add_controller(chev_motion);

            let chev_click = GestureClick::new();
            chev_click.set_button(gtk4::gdk::BUTTON_PRIMARY);
            let st_ck = Rc::downgrade(&state);
            chev_click.connect_released(move |_, _, _, _| {
                let Some(st) = st_ck.upgrade() else {
                    return;
                };
                Self::toggle_systray_overflow_state(&st);
            });
            state.systray.chevron_wrap.add_controller(chev_click);

            // the "bar" group mutual exclusion reset the tray state.
            let st_pc = Rc::downgrade(&state);
            state.systray.overflow_pop.on_closed_externally(move || {
                if let Some(st) = st_pc.upgrade() {
                    st.systray.popup_open.set(false);
                    st.systray.popup_drag_hot.set(false);
                    st.systray.overflow_pop.set_suspend_external_close(false);
                    if let Some(child) = st.systray.active_child_menu.borrow_mut().take() {
                        child.close();
                    }
                    Self::sync_systray_anim(&st);
                }
            });

            // Drop 1: Anywhere over SysTray pill -> show hidden item back in bar
            let st_p_drop = Rc::downgrade(&state);
            attach_tray_drop_target(
                &state.widgets.tray_box,
                |_| {},
                move |id| {
                    let Some(st) = st_p_drop.upgrade() else {
                        return;
                    };
                    if st.systray.hidden_ids.borrow().contains(&id) {
                        Self::defer_systray_visibility(&st, id, false);
                    }
                },
            );

            // Drop 2: Over ChevronButton -> toggle hidden state
            let st_c_hot = Rc::downgrade(&state);
            let st_c_drop = Rc::downgrade(&state);
            attach_tray_drop_target(
                &state.systray.chevron_wrap,
                move |hot| {
                    if let Some(st) = st_c_hot.upgrade() {
                        st.systray.chev_drag_hot.set(hot);
                        Self::sync_systray_anim(&st);
                    }
                },
                move |id| {
                    let Some(st) = st_c_drop.upgrade() else {
                        return;
                    };
                    let hide = !st.systray.hidden_ids.borrow().contains(&id);
                    Self::defer_systray_visibility(&st, id, hide);
                },
            );

            // Drop 3: Over Overflow BarPopup -> hide visible item into overflow grid
            let st_o_hot = Rc::downgrade(&state);
            let st_o_drop = Rc::downgrade(&state);
            attach_tray_drop_target(
                &state.systray.overflow_overlay,
                move |hot| {
                    if let Some(st) = st_o_hot.upgrade() {
                        st.systray.popup_drag_hot.set(hot);
                        Self::sync_systray_anim(&st);
                    }
                },
                move |id| {
                    let Some(st) = st_o_drop.upgrade() else {
                        return;
                    };
                    if !st.systray.hidden_ids.borrow().contains(&id) {
                        Self::defer_systray_visibility(&st, id, true);
                    }
                },
            );
        }
    }

    pub(super) fn wire_pin(
        state: Rc<BarShellState>,
        outer_overlay: &Overlay,
        pin_area: &DrawingArea,
        pin_btn: &Button,
    ) {
        // Wire PinButton custom draw (rotation 0/45 deg, radii, hover/pressed tint) & click
        {
            let st_weak = Rc::downgrade(&state);
            pin_area.set_draw_func(move |_, cr, w, h| {
                let Some(st) = st_weak.upgrade() else {
                    return;
                };
                draw_bar_pin_button(cr, f64::from(w), f64::from(h), &st);
            });
            let st_click = Rc::downgrade(&state);
            pin_btn.connect_clicked(move |_| {
                if let Some(st) = st_click.upgrade() {
                    Self::toggle_pin_internal(&st);
                }
            });
            let pin_motion = EventControllerMotion::new();
            let st_pe = Rc::downgrade(&state);
            pin_motion.connect_enter(move |_, _, _| {
                if let Some(st) = st_pe.upgrade() {
                    st.pin_hovered.set(true);
                    st.widgets.pin_area.queue_draw();
                }
            });
            let st_pl = Rc::downgrade(&state);
            pin_motion.connect_leave(move |_| {
                if let Some(st) = st_pl.upgrade() {
                    st.pin_hovered.set(false);
                    st.pin_pressed.set(false);
                    st.widgets.pin_area.queue_draw();
                }
            });
            pin_btn.add_controller(pin_motion);

            let pin_press = GestureClick::new();
            pin_press.set_button(gtk4::gdk::BUTTON_PRIMARY);
            let st_pp = Rc::downgrade(&state);
            pin_press.connect_pressed(move |_, _, _, _| {
                if let Some(st) = st_pp.upgrade() {
                    st.pin_pressed.set(true);
                    st.widgets.pin_area.queue_draw();
                }
            });
            let st_pr = Rc::downgrade(&state);
            pin_press.connect_released(move |_, _, _, _| {
                if let Some(st) = st_pr.upgrade() {
                    st.pin_pressed.set(false);
                    st.widgets.pin_area.queue_draw();
                }
            });
            pin_btn.add_controller(pin_press);
        }

        {
            let motion = EventControllerMotion::new();
            let st_enter = Rc::downgrade(&state);
            motion.connect_enter(move |_, _, _| {
                let Some(st) = st_enter.upgrade() else {
                    return;
                };
                if let Some(id) = st.hide_delay_timer.borrow_mut().take() {
                    crate::shell::animation::safe_remove_source(id);
                }
                st.mouse_over.set(true);
                st.hover_active.set(true);
                st.hover_state.set(true);
                Self::update_reveal(&st);
            });
            let st_leave = Rc::downgrade(&state);
            let motion_weak = motion.downgrade();
            motion.connect_leave(move |_| {
                let Some(st) = st_leave.upgrade() else {
                    return;
                };
                if motion_weak.upgrade().is_some_and(|m| m.contains_pointer()) {
                    return;
                }
                st.mouse_over.set(false);
                let should_auto_hide = !st.pinned.get() || st.fullscreen.get();
                if should_auto_hide {
                    if let Some(id) = st.hide_delay_timer.borrow_mut().take() {
                        crate::shell::animation::safe_remove_source(id);
                    }
                    let st_t = Rc::downgrade(&st);
                    let id = glib::timeout_add_local_once(Duration::from_millis(1000), move || {
                        let Some(st) = st_t.upgrade() else {
                            return;
                        };
                        *st.hide_delay_timer.borrow_mut() = None;
                        if !st.mouse_over.get() {
                            st.hover_active.set(false);
                            st.hover_state.set(false);
                            Self::update_reveal(&st);
                        }
                    });
                    *st.hide_delay_timer.borrow_mut() = Some(id);
                } else {
                    st.hover_active.set(false);
                    st.hover_state.set(false);
                    Self::update_reveal(&st);
                }
            });
            outer_overlay.add_controller(motion);
        }
    }
}
