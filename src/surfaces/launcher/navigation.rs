//! Navegación del launcher: teclas, cambio de pestañas y foco de la
//! búsqueda activa.

use super::*;

impl LauncherSurface {
    pub(super) fn handle_app_key(
        inner: &Rc<RefCell<LauncherInner>>,
        key: gdk::Key,
        mods: gdk::ModifierType,
    ) -> glib::Propagation {
        let is_shift = mods.contains(gdk::ModifierType::SHIFT_MASK);
        match key {
            gdk::Key::Return | gdk::Key::KP_Enter => {
                if is_shift {
                    let mut state = inner.borrow_mut();
                    let sel = state.nav.selected_index;
                    let count = state.rendered_rows.len() as i32;
                    if sel >= 0 && sel < count {
                        if state.nav.expanded_item_index == sel {
                            state.nav.expanded_item_index = -1;
                        } else {
                            state.nav.expanded_item_index = sel;
                        }
                        state.nav.selected_option_index = 0;
                        drop(state);
                        Self::refresh_row_styles(inner);
                        Self::scroll_to_selected(inner);
                    }
                    return glib::Propagation::Stop;
                }
                Self::activate_current(inner);
                glib::Propagation::Stop
            }
            gdk::Key::Escape => {
                let was_expanded = {
                    let mut state = inner.borrow_mut();
                    if state.nav.expanded_item_index >= 0 {
                        state.nav.expanded_item_index = -1;
                        state.nav.selected_option_index = 0;
                        true
                    } else {
                        false
                    }
                };
                if was_expanded {
                    Self::refresh_row_styles(inner);
                } else {
                    Self::dismiss(inner);
                }
                glib::Propagation::Stop
            }
            _ => {
                let nav_key = match key {
                    gdk::Key::Down => Some(NavKey::Down),
                    gdk::Key::Up => Some(NavKey::Up),
                    gdk::Key::Page_Down => Some(NavKey::PageDown),
                    gdk::Key::Page_Up => Some(NavKey::PageUp),
                    gdk::Key::Home => Some(NavKey::Home),
                    gdk::Key::End => Some(NavKey::End),
                    _ => None,
                };
                let Some(nk) = nav_key else {
                    return glib::Propagation::Proceed;
                };
                let changed = {
                    let mut state = inner.borrow_mut();
                    let count = state.rendered_rows.len();
                    let search_empty = state.app_entry.text().is_empty();
                    let viewport_h = state.scrolled.height().max(ROW_BASE_HEIGHT);
                    apply_nav_key(&mut state.nav, nk, count, search_empty, viewport_h)
                };
                if changed {
                    Self::refresh_row_styles(inner);
                    Self::scroll_to_selected(inner);
                }
                glib::Propagation::Stop
            }
        }
    }

    pub(super) fn wire_window_keys(
        window: &gtk4::ApplicationWindow,
        inner: &Rc<RefCell<LauncherInner>>,
    ) {
        let key_controller = EventControllerKey::new();
        let weak = Rc::downgrade(inner);
        key_controller.connect_key_pressed(move |_, key, _, _| {
            let Some(inner) = weak.upgrade() else {
                return glib::Propagation::Proceed;
            };
            let tab = inner.borrow().current_tab;
            if key == gdk::Key::Escape {
                // Clipboard tab handles Escape itself while busy (delete/alias
                // mode, expanded options, clear-confirm); otherwise dismiss.
                if tab == 1 {
                    let busy = inner
                        .borrow()
                        .clip_tab
                        .as_ref()
                        .is_some_and(|ct| ct.escape_busy());
                    if busy {
                        return glib::Propagation::Proceed;
                    }
                }
                if tab == 4 {
                    let busy = inner
                        .borrow()
                        .notes_tab
                        .as_ref()
                        .is_some_and(|nt| nt.escape_busy());
                    if busy {
                        return glib::Propagation::Proceed;
                    }
                }
                Self::dismiss(&inner);
                return glib::Propagation::Stop;
            }
            if tab == 3 && key == gdk::Key::BackSpace {
                Self::return_from_prefix_tab(&inner, 3);
                return glib::Propagation::Stop;
            }
            glib::Propagation::Proceed
        });
        window.add_controller(key_controller);
    }

    pub(super) fn return_from_prefix_tab(inner: &Rc<RefCell<LauncherInner>>, from_tab: usize) {
        let prefix_text = {
            let mut state = inner.borrow_mut();
            state.prefix_disabled = true;
            state
                .prefixes
                .prefix_with_space(from_tab)
                .unwrap_or_default()
        };
        Self::switch_tab(inner, 0, None);
        let app_entry = inner.borrow().app_entry.clone();
        app_entry.set_text(&prefix_text);
        app_entry.set_position(-1);
        app_entry.grab_focus();
    }

    pub(super) fn switch_tab(
        inner: &Rc<RefCell<LauncherInner>>,
        tab: usize,
        initial_query: Option<&str>,
    ) {
        let (w, h) = tab_dimensions(tab);
        let entry_to_set = {
            let mut state = inner.borrow_mut();
            state.current_tab = tab;
            state.root_box.set_size_request(w, h);
            state.stack.set_visible_child_name(&format!("tab-{tab}"));
            initial_query.and_then(|q| match tab {
                1 => Some((state.clip_entry.clone(), q)),
                _ => None,
            })
        };
        if let Some((entry, q)) = entry_to_set {
            entry.set_text(q);
        }
        crate::surfaces::effects::morph::set_open_size("launcher", w, h);
        if crate::surfaces::effects::morph::is_module_active("launcher") {
            crate::surfaces::effects::morph::resize_active_to(w, h);
        }
        match tab {
            1 => {
                let q = inner.borrow().clip_entry.text().to_string();
                if let Some(ct) = inner.borrow().clip_tab.as_ref() {
                    ct.prepare(&q);
                }
            }
            2 => {
                let q = initial_query.unwrap_or("");
                if let Some(et) = inner.borrow().emoji_tab.as_ref() {
                    et.prepare(q);
                }
            }
            4 => {
                let q = initial_query.unwrap_or("");
                if let Some(nt) = inner.borrow().notes_tab.as_ref() {
                    nt.prepare(q);
                }
            }
            _ => {}
        }
        Self::focus_active_search_input(inner);
    }

    fn focus_active_search_input(inner: &Rc<RefCell<LauncherInner>>) {
        {
            let mut state = inner.borrow_mut();
            if let Some(id) = state.focus_retry_timer.take() {
                crate::shell::animation::safe_remove_source(id);
            }
        }
        let retries = Rc::new(Cell::new(0u8));
        let weak = Rc::downgrade(inner);
        let retries_weak = Rc::downgrade(&retries);
        let timer_id = glib::timeout_add_local(Duration::from_millis(50), move || {
            let (Some(inner), Some(retries)) = (weak.upgrade(), retries_weak.upgrade()) else {
                return glib::ControlFlow::Break;
            };
            let count = retries.get();
            if count > 10 {
                inner.borrow_mut().focus_retry_timer = None;
                return glib::ControlFlow::Break;
            }
            retries.set(count + 1);
            let focused = {
                let state = inner.borrow();
                match state.current_tab {
                    0 => state.app_entry.grab_focus(),
                    1 => state.clip_entry.grab_focus(),
                    2 => state
                        .emoji_tab
                        .as_ref()
                        .map(|et| et.entry.grab_focus())
                        .unwrap_or(true),
                    4 => state
                        .notes_tab
                        .as_ref()
                        .map(|nt| nt.search_entry.grab_focus())
                        .unwrap_or(true),
                    _ => true,
                }
            };
            if focused {
                inner.borrow_mut().focus_retry_timer = None;
                glib::ControlFlow::Break
            } else {
                glib::ControlFlow::Continue
            }
        });
        inner.borrow_mut().focus_retry_timer = Some(timer_id);
    }
}
