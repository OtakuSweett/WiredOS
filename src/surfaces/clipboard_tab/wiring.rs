//! Wiring — search entry, botones clear/open, controlador de teclas y
//! suscripción al daemon (`wire_*`).

use super::*;

// Wiring

impl ClipboardTabView {
    pub(super) fn wire_search_entry(inner: &Rc<RefCell<Inner>>) {
        let weak = Rc::downgrade(inner);
        inner.borrow().search_entry.connect_changed(move |e| {
            let text = e.text().to_string();
            let Some(inner) = weak.upgrade() else {
                return;
            };
            if !Self::apply_search_text(&inner, &text) {
                // Re-entrant borrow: defer one idle tick (never panic).
                let weak_retry = Rc::downgrade(&inner);
                glib::idle_add_local_once(move || {
                    if let Some(inner) = weak_retry.upgrade() {
                        Self::apply_search_text(&inner, &text);
                    }
                });
            }
        });
    }

    /// Applies one search-text change and re-renders. Returns `false` when
    /// the state cell was temporarily borrowed by a re-entrant signal path,
    /// so the caller defers instead of panicking (zero `BorrowMutError`).
    fn apply_search_text(inner: &Rc<RefCell<Inner>>, text: &str) -> bool {
        {
            let Ok(mut st) = inner.try_borrow_mut() else {
                return false;
            };
            st.search_text = text.to_string();
        }
        filter_and_render(inner);
        true
    }

    pub(super) fn wire_clear_button(inner: &Rc<RefCell<Inner>>, holder: &Box) {
        // Click: first press arms the confirm state, second press clears.
        let weak = Rc::downgrade(inner);
        let click = GestureClick::new();
        click.set_button(1);
        click.connect_released(move |_, _, _, _| {
            let Some(inner) = weak.upgrade() else {
                return;
            };
            let confirm = inner.borrow().clear_confirm;
            if confirm {
                {
                    let mut st = inner.borrow_mut();
                    st.clear_confirm = false;
                    st.clear_hover = false;
                }
                clear_history(&inner);
            } else {
                inner.borrow_mut().clear_confirm = true;
            }
            render_clear(&inner);
        });
        // Hover: pane → focus variant while not confirming.
        let weak_in = Rc::downgrade(inner);
        let weak_out = Rc::downgrade(inner);
        let motion = EventControllerMotion::new();
        motion.connect_enter(move |_, _, _| {
            let Some(inner) = weak_in.upgrade() else {
                return;
            };
            if !inner.borrow().clear_confirm {
                inner.borrow_mut().clear_hover = true;
                render_clear(&inner);
            }
        });
        motion.connect_leave(move |_| {
            let Some(inner) = weak_out.upgrade() else {
                return;
            };
            if !inner.borrow().clear_confirm {
                inner.borrow_mut().clear_hover = false;
                render_clear(&inner);
            }
        });
        holder.add_controller(click);
        holder.add_controller(motion);
    }

    pub(super) fn wire_open_button(inner: &Rc<RefCell<Inner>>, holder: &Box) {
        let weak = Rc::downgrade(inner);
        let click = GestureClick::new();
        click.set_button(1);
        click.connect_released(move |_, _, _, _| {
            let Some(inner) = weak.upgrade() else {
                return;
            };
            open_selected(&inner);
        });
        let weak_in = Rc::downgrade(inner);
        let weak_out = Rc::downgrade(inner);
        let motion = EventControllerMotion::new();
        motion.connect_enter(move |_, _, _| {
            let Some(inner) = weak_in.upgrade() else {
                return;
            };
            let st = inner.borrow();
            st.open_btn.set_variant("focus");
            let g = st.open_glyph.clone();
            drop(st);
            swap_color_class(&g, &OPEN_GLYPH_CLASSES, "clip-open-glyph-hover");
        });
        motion.connect_leave(move |_| {
            let Some(inner) = weak_out.upgrade() else {
                return;
            };
            let st = inner.borrow();
            st.open_btn.set_variant("common");
            let g = st.open_glyph.clone();
            drop(st);
            swap_color_class(&g, &OPEN_GLYPH_CLASSES, "clip-open-glyph-normal");
        });
        holder.add_controller(click);
        holder.add_controller(motion);
        // File card click also opens the item.
        let weak_file = Rc::downgrade(inner);
        let file_click = GestureClick::new();
        file_click.set_button(1);
        file_click.connect_released(move |_, _, _, _| {
            let Some(inner) = weak_file.upgrade() else {
                return;
            };
            if inner.borrow().preview_file_box.is_visible() {
                open_selected(&inner);
            }
        });
        let file_box = inner.borrow().preview_file_box.clone();
        file_box.add_controller(file_click);
    }

    pub(super) fn wire_keys(root: &Box, inner: &Rc<RefCell<Inner>>) {
        let key_ctrl = EventControllerKey::new();
        key_ctrl.set_propagation_phase(gtk4::PropagationPhase::Capture);
        let weak = Rc::downgrade(inner);
        key_ctrl.connect_key_pressed(move |_, key, _, mods| {
            let Some(inner) = weak.upgrade() else {
                return glib::Propagation::Proceed;
            };
            handle_key(&inner, key, mods)
        });
        root.add_controller(key_ctrl);
    }

    pub(super) fn wire_subscription(inner: &Rc<RefCell<Inner>>) {
        let weak = Rc::downgrade(inner);
        let handle = crate::shell::backend::add_subscription(vec!["clipboard".to_string()], {
            move |svc, _data| {
                if svc != "clipboard.refresh" {
                    return;
                }
                // backend.rs delivers subscription events on the GLib main
                // loop, so borrowing here is safe.
                if let Some(inner) = weak.upgrade() {
                    refresh(&inner);
                }
            }
        });
        inner.borrow_mut().sub = Some(handle);
    }
}
