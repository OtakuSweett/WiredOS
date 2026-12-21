use super::*;

impl PresetsSurface {
    /// G5 + G20 global guards.
    ///
    /// :1423-1518) — both cancel the active mode / collapse the expanded menu
    /// on clicks outside the active item. Row-level handlers cover clicks on
    /// rows; this gesture covers the remaining tab area (empty list space,
    /// margins, update-overlay background) for clicks no descendant claimed.
    ///
    pub(super) fn wire_list_guards(root_overlay: &Overlay, inner: &Rc<RefCell<PresetsInner>>) {
        let scrolled = inner.borrow().scrolled.clone();
        let outside = GestureClick::new();
        outside.set_button(0); // all buttons
        let weak_o = Rc::downgrade(inner);
        outside.connect_released(move |_, _, _, _| {
            let Some(inner) = weak_o.upgrade() else {
                return;
            };
            let (mode, exp) = {
                let s = inner.borrow();
                (s.mode, s.expanded_item_index)
            };
            if mode != ActiveMode::Normal {
                Self::exit_mode_restore(&inner);
            } else if exp >= 0 {
                {
                    let mut s = inner.borrow_mut();
                    s.expanded_item_index = -1;
                    s.selected_option_index = 0;
                }
                Self::refresh_styles(&inner);
            }
        });
        root_overlay.add_controller(outside);

        let scroll_block = EventControllerScroll::new(gtk4::EventControllerScrollFlags::BOTH_AXES);
        scroll_block.set_propagation_phase(gtk4::PropagationPhase::Capture);
        let weak_s = Rc::downgrade(inner);
        scroll_block.connect_scroll(move |_, _, _| {
            let Some(inner) = weak_s.upgrade() else {
                return glib::Propagation::Proceed;
            };
            if inner.borrow().expanded_item_index >= 0 {
                glib::Propagation::Stop
            } else {
                glib::Propagation::Proceed
            }
        });
        scrolled.add_controller(scroll_block);
    }

    /// `surfaceContainer` @0.3 + thumb `overprimary` (hover = Qt.lighter 1.2),
    /// both radius(-10); wheel over the container moves `contentY` by ±150;
    /// dragging the thumb sets `contentY = position * contentHeight`.
    pub(super) fn wire_scrollbar(
        sb_container: &Box,
        sb_draw: &DrawingArea,
        inner: &Rc<RefCell<PresetsInner>>,
    ) {
        // Draw: track + thumb from the live Vadjustment.
        let weak_d = Rc::downgrade(inner);
        sb_draw.set_draw_func(move |_, cr, w, h| {
            let Some(inner) = weak_d.upgrade() else {
                return;
            };
            let s = inner.borrow();
            let adj = s.scrolled.vadjustment();
            let wf = f64::from(w);
            let hf = f64::from(h);
            if wf <= 0.0 || hf <= 0.0 {
                return;
            }
            let radius = crate::theme::styling_radius(-10);
            crate::surfaces::network::wifi::rounded_rect(cr, 0.0, 0.0, wf, hf, radius);
            let (tr, tg, tb) = crate::theme::parse_hex_rgb(
                &crate::surfaces::theme_common::resolve_color("surfaceContainer"),
            );
            cr.set_source_rgba(tr, tg, tb, 0.3);
            let _ = cr.fill();
            let upper = adj.upper() - adj.lower();
            let page = adj.page_size();
            if upper <= 0.0 || page <= 0.0 {
                return;
            }
            // → thumb_y = position * (h - thumb_h), thumb_h = size * h.
            let size = page / upper;
            let pos = (adj.value() - adj.lower()) / upper;
            let thumb_h = size * hf;
            let thumb_y = pos * (hf - thumb_h);
            crate::surfaces::network::wifi::rounded_rect(cr, 0.0, thumb_y, wf, thumb_h, radius);
            let (mut r, mut g, mut b) =
                crate::theme::parse_hex_rgb(&crate::surfaces::theme_common::sr_item("overprimary"));
            if s.scrollbar_hover {
                r = (r * 1.2).min(1.0);
                g = (g * 1.2).min(1.0);
                b = (b * 1.2).min(1.0);
            }
            cr.set_source_rgb(r, g, b);
            let _ = cr.fill();
        });

        let hover = EventControllerMotion::new();
        let weak_h = Rc::downgrade(inner);
        hover.connect_enter(move |_, _, _| {
            if let Some(inner) = weak_h.upgrade() {
                inner.borrow_mut().scrollbar_hover = true;
                inner.borrow().scrollbar_draw.queue_draw();
            }
        });
        let weak_h2 = Rc::downgrade(inner);
        hover.connect_leave(move |_| {
            if let Some(inner) = weak_h2.upgrade() {
                inner.borrow_mut().scrollbar_hover = false;
                inner.borrow().scrollbar_draw.queue_draw();
            }
        });
        sb_draw.add_controller(hover);

        // delta = angleDelta.y > 0 ? -150 : 150, clamped to content range.
        let wheel = EventControllerScroll::new(gtk4::EventControllerScrollFlags::VERTICAL);
        let weak_w = Rc::downgrade(inner);
        wheel.connect_scroll(move |_, _, dy| {
            let Some(inner) = weak_w.upgrade() else {
                return glib::Propagation::Proceed;
            };
            let s = inner.borrow();
            let adj = s.scrolled.vadjustment();
            let delta = if dy > 0.0 { -150.0 } else { 150.0 };
            let upper = adj.upper() - adj.lower();
            let max_off = (upper - adj.page_size()).max(0.0);
            adj.set_value((adj.value() + delta).clamp(adj.lower(), adj.lower() + max_off));
            glib::Propagation::Proceed
        });
        sb_container.add_controller(wheel);

        // contentHeight; position clamped to [0, 1 - size].
        let drag = GestureDrag::new();
        let weak_b = Rc::downgrade(inner);
        drag.connect_drag_begin(move |_, _, _| {
            let Some(inner) = weak_b.upgrade() else {
                return;
            };
            let start_p = {
                let s = inner.borrow();
                let adj = s.scrolled.vadjustment();
                let upper = adj.upper() - adj.lower();
                if upper <= 0.0 {
                    f64::MIN
                } else {
                    (adj.value() - adj.lower()) / upper
                }
            };
            if start_p > f64::MIN {
                inner.borrow_mut().scrollbar_drag_start_p = start_p;
            }
        });
        let weak_u = Rc::downgrade(inner);
        drag.connect_drag_update(move |_, _, oy| {
            let Some(inner) = weak_u.upgrade() else {
                return;
            };
            let s = inner.borrow();
            let adj = s.scrolled.vadjustment();
            let upper = adj.upper() - adj.lower();
            let page = adj.page_size();
            if upper <= 0.0 || page <= 0.0 {
                return;
            }
            let size = page / upper;
            // sb_draw is a fixed 12×248 widget.
            let span = (248.0 - size * 248.0).max(1.0);
            let p = (s.scrollbar_drag_start_p + oy / span).clamp(0.0, 1.0 - size);
            adj.set_value(adj.lower() + p * upper);
        });
        sb_draw.add_controller(drag);

        // Keep visibility + thumb in sync with the adjustment (content height
        // changes on rebuild/resize; `needsScrollbar` = contentHeight > height).
        let adj = inner.borrow().scrolled.vadjustment();
        let weak_a = Rc::downgrade(inner);
        adj.connect_changed(move |_| {
            let Some(inner) = weak_a.upgrade() else {
                return;
            };
            // Skip the refresh when the state cell is temporarily borrowed by
            // a re-entrant signal path — the next rebuild/resize re-syncs it
            // (zero `BorrowMutError` rule; a skipped tick is harmless here).
            let Ok(s) = inner.try_borrow() else {
                return;
            };
            let a = s.scrolled.vadjustment();
            let needs = (a.upper() - a.lower()) > a.page_size() + 0.5;
            s.scrollbar_container.set_visible(needs);
            s.scrollbar_draw.queue_draw();
        });
    }

    pub(super) fn wire_update_buttons(
        cancel: &Box,
        confirm: &Box,
        inner: &Rc<RefCell<PresetsInner>>,
    ) {
        let click_cancel = GestureClick::new();
        click_cancel.set_button(gdk::BUTTON_PRIMARY);
        let weak_c = Rc::downgrade(inner);
        click_cancel.connect_released(move |_, _, _, _| {
            if let Some(inner) = weak_c.upgrade() {
                Self::exit_mode_restore(&inner);
            }
        });
        cancel.add_controller(click_cancel);

        let click_confirm = GestureClick::new();
        click_confirm.set_button(gdk::BUTTON_PRIMARY);
        let weak_u = Rc::downgrade(inner);
        click_confirm.connect_released(move |_, _, _, _| {
            if let Some(inner) = weak_u.upgrade() {
                Self::confirm_update(&inner);
            }
        });
        confirm.add_controller(click_confirm);
    }
}
