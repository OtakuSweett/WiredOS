//! BarSurface — cableado de señales (wire) de los botones centrales:
//! Clock y LayoutSelector (draw/hover/click/popup vía Weak), port 1:1

use super::*;

impl BarSurface {
    pub(super) fn wire_clock(state: Rc<BarShellState>, clock_bg: &DrawingArea, clock_btn: &Box) {
        // Wire Clock draw, hover, click toggle & BarPopup close via Weak
        {
            Self::sync_weather_debug_grid(&state);
            let st_cd = Rc::downgrade(&state);
            clock_bg.set_draw_func(move |_, cr, w, h| {
                if let Some(st) = st_cd.upgrade() {
                    draw_bar_pill_surface(
                        cr,
                        f64::from(w),
                        f64::from(h),
                        st.bg_config.borrow().inner_pill_radius(),
                        st.clock.popup_open.get(),
                        st.clock.hover_t.borrow().current,
                    );
                }
            });

            let c_motion = EventControllerMotion::new();
            let st_ce = Rc::downgrade(&state);
            c_motion.connect_enter(move |_, _, _| {
                if let Some(st) = st_ce.upgrade() {
                    Self::trigger_hover_track(&st, &st.widgets.clock_bg, true, |s| {
                        (&s.clock.hover_t, &s.clock.hover_tick_active)
                    });
                }
            });
            let st_cl = Rc::downgrade(&state);
            c_motion.connect_leave(move |_| {
                if let Some(st) = st_cl.upgrade() {
                    Self::trigger_hover_track(&st, &st.widgets.clock_bg, false, |s| {
                        (&s.clock.hover_t, &s.clock.hover_tick_active)
                    });
                }
            });
            clock_btn.add_controller(c_motion);

            let c_click = GestureClick::new();
            c_click.set_button(1);
            let st_ck = Rc::downgrade(&state);
            c_click.connect_released(move |g, _, x, y| {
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
                if let Some(st) = st_ck.upgrade() {
                    if st.clock.popup_open.get() {
                        st.clock.popup_open.set(false);
                        st.widgets.clock_btn.remove_css_class("popup-open");
                        st.clock.clock_pop.close();
                        st.widgets.clock_bg.queue_draw();
                    } else {
                        Self::open_clock_popup(&st);
                    }
                }
            });
            clock_btn.add_controller(c_click);

            // loss and the "bar" group mutual exclusion reset the button
            // state (programmatic closes are handled inline above).
            let st_closed = Rc::downgrade(&state);
            state.clock.clock_pop.on_closed_externally(move || {
                if let Some(st) = st_closed.upgrade() {
                    st.clock.popup_open.set(false);
                    st.widgets.clock_btn.remove_css_class("popup-open");
                    st.widgets.clock_bg.queue_draw();
                }
            });

            // value * 24`. Mutating the service runtime propagates the new
            state
                .clock
                .debug_time_slider
                .connect_value_changed(move |v| {
                    crate::services::weather_set_debug_hour(v * 24.0);
                });
            state
                .clock
                .debug_time_slider
                .connect_tooltip_formatter(|v| clock_debug_time_tooltip(v * 24.0));
        }
    }

    pub(super) fn wire_layout(
        state: Rc<BarShellState>,
        layout_area: &DrawingArea,
        layout_btn: &Box,
    ) {
        // Wire LayoutSelectorButton draw, hover, left click toggle, and BarPopup buttons via Weak
        {
            Self::sync_layout_popup_rows(&state);

            let st_draw = Rc::downgrade(&state);
            layout_area.set_draw_func(move |_, cr, w, h| {
                if let Some(st) = st_draw.upgrade() {
                    let cfg = st.bg_config.borrow();
                    let glyph = layout_selector_icon(&st.layout.compositor_layout.borrow());
                    let hover_t = st.layout.hover_t.borrow().current;
                    // (start, start, end, end), horizontal maps
                    // (vertical): start = outerRadius, end = innerRadius.
                    // innerRadius, end = pinButtonVisible ? innerRadius :
                    // (dockAtStart ? innerRadius : outerRadius).
                    let inner = cfg.inner_pill_radius();
                    let outer = cfg.outer_pill_radius();
                    let radii = if cfg.is_vertical() {
                        (outer, outer, inner, inner)
                    } else {
                        let dock_at_start = cfg.integrated_dock
                            && cfg.integrated_dock_slot() == IntegratedDockSlot::Start;
                        let end_r = if cfg.show_pin_button || dock_at_start {
                            inner
                        } else {
                            outer
                        };
                        (inner, end_r, inner, end_r)
                    };
                    draw_bar_icon_button(
                        cr,
                        f64::from(w),
                        f64::from(h),
                        radii,
                        st.layout.popup_open.get(),
                        hover_t,
                        glyph,
                    );
                }
            });

            let l_motion = EventControllerMotion::new();
            let st_le = Rc::downgrade(&state);
            l_motion.connect_enter(move |_, _, _| {
                if let Some(st) = st_le.upgrade() {
                    Self::trigger_hover_track(&st, &st.widgets.layout_area, true, |s| {
                        (&s.layout.hover_t, &s.layout.hover_tick_active)
                    });
                }
            });
            let st_ll = Rc::downgrade(&state);
            l_motion.connect_leave(move |_| {
                if let Some(st) = st_ll.upgrade() {
                    Self::trigger_hover_track(&st, &st.widgets.layout_area, false, |s| {
                        (&s.layout.hover_t, &s.layout.hover_tick_active)
                    });
                }
            });
            layout_btn.add_controller(l_motion);

            let l_click = GestureClick::new();
            l_click.set_button(1);
            let st_click = Rc::downgrade(&state);
            l_click.connect_released(move |g, _, x, y| {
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
                if let Some(st) = st_click.upgrade() {
                    if st.layout.popup_open.get() {
                        st.layout.popup_open.set(false);
                        st.layout.layout_popup.close();
                        let tip =
                            layout_selector_button_tooltip(&st.layout.compositor_layout.borrow());
                        st.widgets.layout_btn.set_tooltip_text(Some(&tip));
                        st.widgets.layout_area.queue_draw();
                    } else {
                        st.layout.popup_open.set(true);
                        st.widgets.layout_btn.set_tooltip_text(None);
                        Self::sync_layout_popup_rows(&st);
                        st.widgets.layout_area.queue_draw();
                        st.layout.layout_popup.open();
                    }
                }
            });
            layout_btn.add_controller(l_click);

            // the button state (programmatic closes are handled inline above).
            {
                let st_lclosed = Rc::downgrade(&state);
                state.layout.layout_popup.on_closed_externally(move || {
                    if let Some(st) = st_lclosed.upgrade() {
                        st.layout.popup_open.set(false);
                        let tip =
                            layout_selector_button_tooltip(&st.layout.compositor_layout.borrow());
                        st.widgets.layout_btn.set_tooltip_text(Some(&tip));
                        st.widgets.layout_area.queue_draw();
                    }
                });
            }
        }
    }
}
