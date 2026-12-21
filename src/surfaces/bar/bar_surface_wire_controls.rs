//! BarSurface — cableado de señales (wire) del clúster derecho:
//! ControlsButton, BatteryIndicator e IntegratedDock (draw/hover/click/

use super::*;

impl BarSurface {
    pub(super) fn wire_controls(
        state: Rc<BarShellState>,
        controls_area: &DrawingArea,
        controls_btn: &Box,
    ) {
        // Wire ControlsButton draw, hover, left/right clicks, popup, and slider callbacks via Weak
        {
            let st_draw = Rc::downgrade(&state);
            controls_area.set_draw_func(move |_, cr, w, h| {
                if let Some(st) = st_draw.upgrade() {
                    draw_controls_button(cr, f64::from(w), f64::from(h), &st);
                }
            });

            let ctrl_motion = EventControllerMotion::new();
            let st_ce = Rc::downgrade(&state);
            ctrl_motion.connect_enter(move |_, _, _| {
                if let Some(st) = st_ce.upgrade() {
                    Self::trigger_hover_track(&st, &st.widgets.controls_area, true, |s| {
                        (&s.ctrl.hover_t, &s.ctrl.hover_tick_active)
                    });
                }
            });
            let st_cl = Rc::downgrade(&state);
            ctrl_motion.connect_leave(move |_| {
                if let Some(st) = st_cl.upgrade() {
                    Self::trigger_hover_track(&st, &st.widgets.controls_area, false, |s| {
                        (&s.ctrl.hover_t, &s.ctrl.hover_tick_active)
                    });
                }
            });
            controls_btn.add_controller(ctrl_motion);

            let ctrl_click = GestureClick::new();
            ctrl_click.set_button(0);
            let st_click = Rc::downgrade(&state);
            ctrl_click.connect_released(move |g, _, x, y| {
                let inside = g
                    .widget()
                    .map(|w| {
                        x >= 0.0
                            && y >= 0.0
                            && x <= f64::from(w.width())
                            && y <= f64::from(w.height())
                    })
                    .unwrap_or(false);
                if !inside {
                    return;
                }
                let btn = g.current_button();
                if btn == 3 {
                    let _ = crate::shared::app_launch::launch_exec(
                        "pavucontrol",
                        "PulseAudio Volume Control",
                        false,
                    );
                    return;
                }
                if btn == 1
                    && let Some(st) = st_click.upgrade()
                {
                    if st.ctrl.popup_open.get() {
                        st.ctrl.popup_open.set(false);
                        st.ctrl.ctrl_popup.close();
                        st.ctrl.volume_row.dismiss_tooltip();
                        st.ctrl.mic_row.dismiss_tooltip();
                        st.ctrl.brightness_row.dismiss_tooltip();
                        st.widgets
                            .controls_btn
                            .set_tooltip_text(Some(&i18n::t("bar.tooltip.controls")));
                        st.widgets.controls_area.queue_draw();
                    } else {
                        st.ctrl.popup_open.set(true);
                        st.widgets.controls_btn.set_tooltip_text(None);
                        st.widgets.controls_area.queue_draw();
                        Self::sync_controls_telemetry(Rc::downgrade(&st));
                        st.ctrl.ctrl_popup.open();
                    }
                }
            });
            controls_btn.add_controller(ctrl_click);

            {
                let st_closed = Rc::downgrade(&state);
                state.ctrl.ctrl_popup.on_closed_externally(move || {
                    if let Some(st) = st_closed.upgrade() {
                        st.ctrl.popup_open.set(false);
                        st.ctrl.volume_row.dismiss_tooltip();
                        st.ctrl.mic_row.dismiss_tooltip();
                        st.ctrl.brightness_row.dismiss_tooltip();
                        st.widgets
                            .controls_btn
                            .set_tooltip_text(Some(&i18n::t("bar.tooltip.controls")));
                        st.widgets.controls_area.queue_draw();
                    }
                });
            }

            // Volume row
            let st_vol_chg = Rc::downgrade(&state);
            state.ctrl.volume_row.connect_value_changed(move |pct| {
                if let Some(st) = st_vol_chg.upgrade() {
                    st.ctrl.sink_vol.set(pct);
                    Self::apply_volume_row(&st);
                }
                let value = format!("{}%", (pct * 100.0).round() as u32);
                crate::shell::backend::async_call(
                    "volume.set",
                    serde_json::json!({"action": value, "source": false}),
                    |_| {},
                );
            });
            let st_vol_ico = Rc::downgrade(&state);
            state.ctrl.volume_row.connect_icon_clicked(move || {
                if let Some(st) = st_vol_ico.upgrade() {
                    let next = !st.ctrl.sink_muted.get();
                    st.ctrl.sink_muted.set(next);
                    Self::apply_volume_row(&st);
                }
                crate::shell::backend::async_call(
                    "volume.set",
                    serde_json::json!({"action": "mute", "source": false}),
                    |_| {},
                );
            });

            // Mic row
            let st_mic_chg = Rc::downgrade(&state);
            state.ctrl.mic_row.connect_value_changed(move |pct| {
                if let Some(st) = st_mic_chg.upgrade() {
                    st.ctrl.src_vol.set(pct);
                    Self::apply_mic_row(&st);
                }
                let value = format!("{}%", (pct * 100.0).round() as u32);
                crate::shell::backend::async_call(
                    "volume.set",
                    serde_json::json!({"action": value, "source": true}),
                    |_| {},
                );
            });
            let st_mic_ico = Rc::downgrade(&state);
            state.ctrl.mic_row.connect_icon_clicked(move || {
                if let Some(st) = st_mic_ico.upgrade() {
                    let next = !st.ctrl.src_muted.get();
                    st.ctrl.src_muted.set(next);
                    Self::apply_mic_row(&st);
                }
                crate::shell::backend::async_call(
                    "volume.set",
                    serde_json::json!({"action": "mute", "source": true}),
                    |_| {},
                );
            });

            // Brightness row
            let st_bri_chg = Rc::downgrade(&state);
            state.ctrl.brightness_row.connect_value_changed(move |pct| {
                if let Some(st) = st_bri_chg.upgrade() {
                    st.ctrl.brightness.set(pct);
                    Self::apply_brightness_row(&st);
                }
                let sync = WiredConfig::qml_module_bool("brightness", "syncBrightness", false);
                crate::shell::backend::async_call(
                    "brightness.set",
                    serde_json::json!({
                        "value": (pct * 100.0).round().to_string(),
                        "sync": sync,
                    }),
                    |_| {},
                );
            });
            state.ctrl.brightness_row.connect_icon_clicked(|| {});
        }
    }

    pub(super) fn wire_dock(
        state: Rc<BarShellState>,
        integrated_dock_bg: &DrawingArea,
        integrated_dock_scroll: &ScrolledWindow,
    ) {
        // Wire IntegratedDock background & horizontal wheel scrolling via Weak
        {
            let st_dock_bg = Rc::downgrade(&state);
            integrated_dock_bg.set_draw_func(move |_, cr, w, h| {
                let Some(st) = st_dock_bg.upgrade() else {
                    return;
                };
                draw_integrated_dock_bg(cr, f64::from(w), f64::from(h), &st.bg_config.borrow());
            });

            let dock_wheel = EventControllerScroll::new(EventControllerScrollFlags::VERTICAL);
            let st_dw = Rc::downgrade(&state);
            let scroll_w = integrated_dock_scroll.downgrade();
            dock_wheel.connect_scroll(move |_, _, dy| {
                let (Some(st), Some(sw)) = (st_dw.upgrade(), scroll_w.upgrade()) else {
                    return glib::Propagation::Proceed;
                };
                if st.bg_config.borrow().is_vertical() {
                    return glib::Propagation::Proceed;
                }
                let hadj = sw.hadjustment();
                hadj.set_value(
                    (hadj.value() + dy * 28.0)
                        .clamp(hadj.lower(), (hadj.upper() - hadj.page_size()).max(0.0)),
                );
                glib::Propagation::Stop
            });
            integrated_dock_scroll.add_controller(dock_wheel);
        }
    }

    pub(super) fn wire_battery(
        state: Rc<BarShellState>,
        battery_area: &DrawingArea,
        battery_btn: &Button,
    ) {
        // Wire BatteryIndicator draw, hover, click, and popup close via Weak
        {
            let st_weak = Rc::downgrade(&state);
            battery_area.set_draw_func(move |_, cr, w, h| {
                let Some(st) = st_weak.upgrade() else {
                    return;
                };
                draw_battery_button(cr, f64::from(w), f64::from(h), &st);
            });
            let st_click = Rc::downgrade(&state);
            battery_btn.connect_clicked(move |_| {
                let Some(st) = st_click.upgrade() else {
                    return;
                };
                if st.bat_popup_open.get() {
                    st.bat_popup_open.set(false);
                    // Icon color animates back to overBackground; the overlay
                    // target returns to the hover state (`animDuration / 2`).
                    let still_hovered = st.bat_hovered.get();
                    Self::trigger_hover_track(&st, &st.widgets.battery_area, false, |s| {
                        (&s.bat_icon_t, &s.bat_icon_tick)
                    });
                    Self::trigger_hover_track(&st, &st.widgets.battery_area, still_hovered, |s| {
                        (&s.bat_hover_t, &s.bat_hover_tick)
                    });
                    Self::sync_battery_ui(&st, false);
                    st.bat_popup.close();
                } else {
                    Self::sync_battery_ui(&st, true);
                    st.bat_popup_open.set(true);
                    st.widgets.battery_btn.set_tooltip_text(None);
                    // overBackground → overPrimary (item of the "primary"
                    // variant) over `animDuration / 2` while open.
                    Self::trigger_hover_track(&st, &st.widgets.battery_area, true, |s| {
                        (&s.bat_icon_t, &s.bat_icon_tick)
                    });
                    // Overlay opacity target drops to 0 while the popup is open.
                    Self::trigger_hover_track(&st, &st.widgets.battery_area, false, |s| {
                        (&s.bat_hover_t, &s.bat_hover_tick)
                    });
                    st.widgets.battery_area.queue_draw();
                    st.bat_popup.open();
                }
            });
            {
                let st_closed = Rc::downgrade(&state);
                state.bat_popup.on_closed_externally(move || {
                    let Some(st) = st_closed.upgrade() else {
                        return;
                    };
                    st.bat_popup_open.set(false);
                    // Icon color animates back to overBackground; the overlay
                    // target returns to the hover state (`animDuration / 2`).
                    let still_hovered = st.bat_hovered.get();
                    Self::trigger_hover_track(&st, &st.widgets.battery_area, false, |s| {
                        (&s.bat_icon_t, &s.bat_icon_tick)
                    });
                    Self::trigger_hover_track(&st, &st.widgets.battery_area, still_hovered, |s| {
                        (&s.bat_hover_t, &s.bat_hover_tick)
                    });
                    Self::sync_battery_ui(&st, false);
                });
            }
            let bat_motion = EventControllerMotion::new();
            let st_be = Rc::downgrade(&state);
            bat_motion.connect_enter(move |_, _, _| {
                if let Some(st) = st_be.upgrade() {
                    st.bat_hovered.set(true);
                    // `animDuration / 2`; target 0 while the popup is open.
                    let target = !st.bat_popup_open.get();
                    Self::trigger_hover_track(&st, &st.widgets.battery_area, target, |s| {
                        (&s.bat_hover_t, &s.bat_hover_tick)
                    });
                }
            });
            let st_bl = Rc::downgrade(&state);
            bat_motion.connect_leave(move |_| {
                if let Some(st) = st_bl.upgrade() {
                    st.bat_hovered.set(false);
                    Self::trigger_hover_track(&st, &st.widgets.battery_area, false, |s| {
                        (&s.bat_hover_t, &s.bat_hover_tick)
                    });
                }
            });
            battery_btn.add_controller(bat_motion);
        }
    }
}
