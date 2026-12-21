//! BarSurface — render y animación del systray (`render_systray_items`,

use super::*;

impl BarSurface {
    pub(super) fn render_systray_items(state: &Rc<BarShellState>) {
        let items = state.systray.items.borrow();
        let has_items = !items.is_empty();
        state.widgets.tray_box.set_visible(has_items);

        while let Some(child) = state.systray.visible_box.first_child() {
            state.systray.visible_box.remove(&child);
        }
        while let Some(child) = state.systray.overflow_grid.first_child() {
            state.systray.overflow_grid.remove(&child);
        }

        if !has_items {
            // (including the popup) when the last item disappears.
            if state.systray.popup_open.get() {
                state.systray.popup_open.set(false);
                state.systray.overflow_pop.set_suspend_external_close(false);
                state.systray.overflow_pop.close();
                if let Some(child) = state.systray.active_child_menu.borrow_mut().take() {
                    child.close();
                }
                Self::sync_systray_anim(state);
            }
            return;
        }

        let hidden = state.systray.hidden_ids.borrow();
        let (visible, overflow) = crate::shell::tray::split_systray_items(&items, &hidden);
        // Tanda 2 deviation (user request): the expanded popup honors the
        // persisted drag order; unknown ids keep backend order at the end.
        let overflow = crate::shell::tray::order_systray_overflow(
            overflow,
            &state.systray.order.borrow(),
            |entry| &entry.id,
        );

        state.systray.visible_box.set_visible(!visible.is_empty());
        for entry in visible {
            let item_w = Self::build_systray_item_widget(state, entry, false);
            state.systray.visible_box.append(&item_w);
        }

        let ovf_count = overflow.len();
        state.systray.overflow_grid.set_visible(ovf_count > 0);
        state.systray.overflow_empty_lbl.set_visible(ovf_count == 0);
        // from `systray_overflow_grid_dims` plus `popupPadding * 2` on each
        // axis (`contentWidth = gridWidth + popupPadding * 2`). Pin it per
        // render so the card stays a compact pill while items come and go.
        if ovf_count > 0 {
            let (inner_w, inner_h, _card_w, _card_h, is_single_circle) =
                systray_overflow_card_dims(ovf_count, 10);
            let spacing = if is_single_circle { 0 } else { 8 };
            state.systray.overflow_grid.set_row_spacing(spacing);
            state.systray.overflow_grid.set_column_spacing(spacing);
            state
                .systray
                .overflow_drop_bg
                .set_size_request(inner_w, inner_h);
            let cb = state.systray.overflow_pop.content_box();
            if is_single_circle {
                cb.set_halign(gtk4::Align::Center);
                cb.set_valign(gtk4::Align::Center);
                state
                    .systray
                    .overflow_pop
                    .card()
                    .add_css_class("systray-single-circle");
            } else {
                cb.set_halign(gtk4::Align::Fill);
                cb.set_valign(gtk4::Align::Fill);
                state
                    .systray
                    .overflow_pop
                    .card()
                    .remove_css_class("systray-single-circle");
            }
            state
                .systray
                .overflow_pop
                .set_content_size(inner_w, inner_h);
        } else {
            state
                .systray
                .overflow_pop
                .card()
                .remove_css_class("systray-single-circle");
            let lbl_w = state
                .systray
                .overflow_empty_lbl
                .measure(Orientation::Horizontal, -1)
                .1;
            let lbl_h = state
                .systray
                .overflow_empty_lbl
                .measure(Orientation::Vertical, -1)
                .1;
            state.systray.overflow_pop.set_content_size(lbl_w, lbl_h);
        }
        if ovf_count > 0 {
            let (cols, _, _, _) = systray_overflow_grid_dims(ovf_count);
            for (idx, entry) in overflow.into_iter().enumerate() {
                let col = (idx as i32) % cols;
                let row = (idx as i32) / cols;
                let item_w = Self::build_systray_item_widget(state, entry, true);
                state.systray.overflow_grid.attach(&item_w, col, row, 1, 1);
            }
        }
        state.systray.pill_bg_area.queue_draw();
        state.systray.chevron_area.queue_draw();
    }

    pub(super) fn defer_systray_visibility(state: &Rc<BarShellState>, id: String, hide: bool) {
        let weak = Rc::downgrade(state);
        glib::idle_add_local_once(move || {
            let Some(st) = weak.upgrade() else {
                return;
            };
            {
                let mut hidden = st.systray.hidden_ids.borrow_mut();
                if hide {
                    if hidden.contains(&id) {
                        return;
                    }
                    hidden.push(id);
                } else {
                    hidden.retain(|entry| entry != &id);
                }
                crate::shell::backend::set_systray_hidden(&hidden);
            }
            Self::render_systray_items(&st);
        });
    }

    pub(super) fn sync_systray_anim(state: &Rc<BarShellState>) {
        let now = glib::monotonic_time();
        let m = Motion::load();
        let half_ms = m.duration(0.5);
        let full_ms = m.duration(1.0);

        let overlay_target = systray_chevron_overlay_alpha(
            state.systray.chev_drag_hot.get(),
            state.systray.chev_hovered.get(),
        );
        let opacity_target = systray_chevron_icon_opacity(state.systray.chev_drag_hot.get());
        let rot_target = if state.systray.popup_open.get() {
            180.0
        } else {
            0.0
        };
        let popup_target = if state.systray.popup_drag_hot.get() {
            0.15
        } else {
            0.0
        };

        state
            .systray
            .chev_overlay_t
            .borrow_mut()
            .set_target(overlay_target, half_ms, now);
        state
            .systray
            .chev_opacity_t
            .borrow_mut()
            .set_target(opacity_target, half_ms, now);
        state
            .systray
            .chev_rot_t
            .borrow_mut()
            .set_target(rot_target, full_ms, now);
        state
            .systray
            .popup_overlay_t
            .borrow_mut()
            .set_target(popup_target, half_ms, now);

        state.systray.chevron_area.queue_draw();
        state.systray.overflow_drop_bg.queue_draw();

        if !state.systray.anim_ticking.replace(true) {
            let st_weak = Rc::downgrade(state);
            glib::timeout_add_local(Duration::from_millis(16), move || {
                let Some(st) = st_weak.upgrade() else {
                    return glib::ControlFlow::Break;
                };
                let t = glib::monotonic_time();
                let a = st.systray.chev_overlay_t.borrow_mut().advance(t);
                let b = st.systray.chev_opacity_t.borrow_mut().advance(t);
                let c = st.systray.chev_rot_t.borrow_mut().advance(t);
                let d = st.systray.popup_overlay_t.borrow_mut().advance(t);
                st.systray.chevron_area.queue_draw();
                st.systray.overflow_drop_bg.queue_draw();
                if a || b || c || d {
                    glib::ControlFlow::Continue
                } else {
                    st.systray.anim_ticking.set(false);
                    glib::ControlFlow::Break
                }
            });
        }
    }
}
