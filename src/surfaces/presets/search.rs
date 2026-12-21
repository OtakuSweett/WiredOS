//! Búsqueda — `apply_search_text` (cero BorrowMutError), `wire_search`, `handle_search_key` y `wire_window_keys` (PropagationPhase::Capture).

use super::*;

impl PresetsSurface {
    /// Applies one search-text change and rebuilds the list. Returns `false`
    /// when the state cell was temporarily borrowed by a re-entrant signal
    /// path (the `changed` emission raced another borrow), so the caller can
    /// defer the update to the next idle tick instead of panicking — the
    /// shell rule is zero `BorrowMutError`. Borrows here are synchronous and
    /// short-lived, so one idle tick always finds the cell free.
    pub(super) fn apply_search_text(inner: &Rc<RefCell<PresetsInner>>, text: &str) -> bool {
        {
            let Ok(mut state) = inner.try_borrow_mut() else {
                return false;
            };
            if state.mode == ActiveMode::Normal {
                state.expanded_item_index = -1;
                state.selected_option_index = 0;
                state.selected_index = if text.is_empty() { -1 } else { 0 };
            }
        }
        Self::rebuild_list(inner);
        true
    }

    pub(super) fn wire_search(search: &Entry, inner: &Rc<RefCell<PresetsInner>>) {
        let weak_changed = Rc::downgrade(inner);
        search.connect_changed(move |e| {
            let text = e.text().to_string();
            let Some(inner) = weak_changed.upgrade() else {
                return;
            };
            if !Self::apply_search_text(&inner, &text) {
                let weak_retry = Rc::downgrade(&inner);
                glib::idle_add_local_once(move || {
                    if let Some(inner) = weak_retry.upgrade() {
                        Self::apply_search_text(&inner, &text);
                    }
                });
            }
        });

        let key_ctrl = EventControllerKey::new();
        key_ctrl.set_propagation_phase(gtk4::PropagationPhase::Capture);
        let weak_keys = Rc::downgrade(inner);
        key_ctrl.connect_key_pressed(move |_, key, _, mods| {
            let Some(inner) = weak_keys.upgrade() else {
                return glib::Propagation::Proceed;
            };
            Self::handle_search_key(&inner, key, mods)
        });
        search.add_controller(key_ctrl);
    }

    pub(super) fn handle_search_key(
        inner: &Rc<RefCell<PresetsInner>>,
        key: gdk::Key,
        mods: gdk::ModifierType,
    ) -> glib::Propagation {
        let is_shift = mods.contains(gdk::ModifierType::SHIFT_MASK);
        let (mode, exp, count) = {
            let s = inner.borrow();
            (s.mode, s.expanded_item_index, s.rows.len() as i32)
        };
        if mode != ActiveMode::Normal {
            return glib::Propagation::Proceed;
        }
        match key {
            gdk::Key::Return | gdk::Key::KP_Enter => {
                if is_shift {
                    let toggle_idx = {
                        let s = inner.borrow();
                        let sel = s.selected_index;
                        if sel >= 0
                            && sel < count
                            && matches!(s.rows[sel as usize].entry, ListEntry::PresetItem(_))
                        {
                            Some(sel)
                        } else {
                            None
                        }
                    };
                    if let Some(sel) = toggle_idx {
                        {
                            let mut s = inner.borrow_mut();
                            s.expanded_item_index = if s.expanded_item_index == sel {
                                -1
                            } else {
                                sel
                            };
                            s.selected_option_index = 0;
                        }
                        Self::refresh_styles(inner);
                        Self::scroll_to_selected(inner);
                    }
                    return glib::Propagation::Stop;
                }
                Self::activate_current(inner);
                glib::Propagation::Stop
            }
            gdk::Key::Escape => {
                // clears the text FIRST (which re-filters via `changed`),
                // then emits `escapePressed` → collapse/close
                let search = inner.borrow().search.clone();
                if !search.text().is_empty() {
                    search.set_text("");
                }
                if exp >= 0 {
                    {
                        let mut s = inner.borrow_mut();
                        s.expanded_item_index = -1;
                        s.selected_option_index = 0;
                    }
                    Self::refresh_styles(inner);
                } else {
                    Self::dismiss(inner);
                }
                glib::Propagation::Stop
            }
            gdk::Key::Down => {
                {
                    let mut s = inner.borrow_mut();
                    if s.expanded_item_index >= 0 {
                        let opt_len = s
                            .rows
                            .get(s.expanded_item_index as usize)
                            .map(|r| r.option_defs.len() as i32)
                            .unwrap_or(0);
                        // only prevents out-of-range on official presets.
                        if s.selected_option_index < 2 && s.selected_option_index + 1 < opt_len {
                            s.selected_option_index += 1;
                        }
                    } else if count > 0 {
                        if s.selected_index == -1 {
                            s.selected_index = 0;
                        } else if s.selected_index + 1 < count {
                            s.selected_index += 1;
                        }
                    }
                }
                Self::refresh_styles(inner);
                Self::scroll_to_selected(inner);
                glib::Propagation::Stop
            }
            gdk::Key::Up => {
                let search_empty = inner.borrow().search.text().is_empty();
                {
                    let mut s = inner.borrow_mut();
                    if s.expanded_item_index >= 0 {
                        if s.selected_option_index > 0 {
                            s.selected_option_index -= 1;
                        }
                    } else if s.selected_index > 0 {
                        s.selected_index -= 1;
                    } else if s.selected_index == 0 && search_empty {
                        s.selected_index = -1;
                    }
                }
                Self::refresh_styles(inner);
                Self::scroll_to_selected(inner);
                glib::Propagation::Stop
            }
            _ => glib::Propagation::Proceed,
        }
    }

    pub(super) fn wire_window_keys(
        window: &gtk4::ApplicationWindow,
        inner: &Rc<RefCell<PresetsInner>>,
    ) {
        let key_ctrl = EventControllerKey::new();
        key_ctrl.set_propagation_phase(gtk4::PropagationPhase::Capture);
        let weak = Rc::downgrade(inner);
        key_ctrl.connect_key_pressed(move |_, key, _, _| {
            let Some(inner) = weak.upgrade() else {
                return glib::Propagation::Proceed;
            };
            if key == gdk::Key::Escape {
                Self::dismiss(&inner);
                return glib::Propagation::Stop;
            }
            let _ = inner.borrow().mode;
            glib::Propagation::Proceed
        });
        window.add_controller(key_ctrl);
    }
}
