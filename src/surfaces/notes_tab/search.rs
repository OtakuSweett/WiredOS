use super::*;

pub(super) fn wire_search_entry(entry: &Entry, ui: &Rc<NotesUi>) {
    // `onSearchTextChanged` → `root.searchText` → `updateFilteredNotes`.
    {
        let ui = Rc::clone(ui);
        entry.connect_changed(move |e| {
            let text = e.text().to_string();
            if let Ok(mut cur) = ui.search_text.try_borrow_mut() {
                *cur = text;
            } else {
                // Re-entrant borrow: defer one idle tick (never panic).
                let ui_retry = Rc::clone(&ui);
                glib::idle_add_local_once(move || {
                    if let Ok(mut cur) = ui_retry.search_text.try_borrow_mut() {
                        *cur = text;
                    }
                    update_filtered_notes(&ui_retry);
                });
                return;
            }
            update_filtered_notes(&ui);
        });
    }
    // `onAccepted` (Return / Enter).
    {
        let ui = Rc::clone(ui);
        entry.connect_activate(move |_| search_accepted(&ui));
    }
    {
        let key = EventControllerKey::new();
        let ui = Rc::clone(ui);
        let entry_c = entry.clone();
        key.connect_key_pressed(move |_, keyval, _, state| {
            search_key(&ui, keyval, state, &entry_c)
        });
        entry.add_controller(key);
    }
}

pub(super) fn search_key(
    ui: &Rc<NotesUi>,
    keyval: gdk::Key,
    state: gdk::ModifierType,
    entry: &Entry,
) -> glib::Propagation {
    let shift = state.contains(gdk::ModifierType::SHIFT_MASK);
    let ctrl = state.contains(gdk::ModifierType::CONTROL_MASK);

    // Backspace on empty text → `backspaceOnEmpty` (launcher: leave the
    // prefix tab).
    if keyval == gdk::Key::BackSpace && entry.text().is_empty() {
        (ui.on_backspace_empty)();
        return glib::Propagation::Stop;
    }
    // Tab navigation (`handleTabNavigation: true`).
    if keyval == gdk::Key::Tab || keyval == gdk::Key::ISO_Left_Tab {
        if shift || keyval == gdk::Key::ISO_Left_Tab {
            search_shift_accepted(ui);
        } else {
            search_tab_pressed(ui);
        }
        return glib::Propagation::Stop;
    }
    if keyval == gdk::Key::Return || keyval == gdk::Key::KP_Enter {
        if shift {
            search_shift_accepted(ui);
        } else {
            search_accepted(ui);
        }
        return glib::Propagation::Stop;
    }
    if ctrl && (keyval == gdk::Key::r || keyval == gdk::Key::R) {
        search_ctrl_r(ui);
        return glib::Propagation::Stop;
    }
    if ctrl && keyval == gdk::Key::Up {
        move_note_up(ui);
        return glib::Propagation::Stop;
    }
    if ctrl && keyval == gdk::Key::Down {
        move_note_down(ui);
        return glib::Propagation::Stop;
    }
    if keyval == gdk::Key::Escape {
        entry.set_text("");
        search_escape(ui);
        return glib::Propagation::Stop;
    }
    if keyval == gdk::Key::Down {
        search_down(ui);
        return glib::Propagation::Stop;
    }
    if keyval == gdk::Key::Up {
        search_up(ui);
        return glib::Propagation::Stop;
    }
    glib::Propagation::Proceed
}

pub(super) fn search_accepted(ui: &Rc<NotesUi>) {
    if ui.delete_mode.get() {
        if ui.delete_button_index.get() == 1 {
            confirm_delete_note(ui);
        } else {
            cancel_delete_mode(ui);
        }
        return;
    }
    if ui.rename_mode.get() {
        if ui.rename_button_index.get() == 1 {
            confirm_rename_note(ui);
        } else {
            cancel_rename_mode(ui);
        }
        return;
    }
    if ui.expanded_item_index.get() >= 0 {
        accepted_expanded_option(ui);
        return;
    }
    let selected = ui.selected_index.get();
    let notes = ui.filtered_notes.borrow();
    if selected >= 0 && (selected as usize) < notes.len() {
        let note = &notes[selected as usize];
        if note.is_create_button {
            // Expand to show create options instead of creating directly.
            ui.expanded_item_index.set(selected);
            ui.selected_option_index.set(0);
            rebuild_list(ui);
        } else {
            let id = note.id.clone();
            open_note_in_editor(ui, &id);
        }
    }
}

/// row (create button and regular notes alike).
pub(super) fn search_shift_accepted(ui: &Rc<NotesUi>) {
    let selected = ui.selected_index.get();
    let notes = ui.filtered_notes.borrow();
    if selected >= 0 && (selected as usize) < notes.len() {
        if ui.expanded_item_index.get() == selected {
            ui.expanded_item_index.set(-1);
            ui.selected_option_index.set(0);
        } else {
            ui.expanded_item_index.set(selected);
            ui.selected_option_index.set(0);
        }
        rebuild_list(ui);
    }
}

pub(super) fn search_ctrl_r(ui: &Rc<NotesUi>) {
    let selected = ui.selected_index.get();
    let notes = ui.filtered_notes.borrow();
    if selected >= 0 && (selected as usize) < notes.len() {
        let note = &notes[selected as usize];
        if !note.is_create_button && !ui.delete_mode.get() && !ui.rename_mode.get() {
            let id = note.id.clone();
            enter_rename_mode(ui, &id);
        }
    }
}

pub(super) fn search_escape(ui: &Rc<NotesUi>) {
    if ui.delete_mode.get() {
        cancel_delete_mode(ui);
    } else if ui.rename_mode.get() {
        cancel_rename_mode(ui);
    } else if ui.expanded_item_index.get() >= 0 {
        ui.expanded_item_index.set(-1);
        ui.selected_option_index.set(0);
        rebuild_list(ui);
    } else {
        (ui.on_escape_close)();
    }
}

pub(super) fn search_down(ui: &Rc<NotesUi>) {
    if ui.delete_mode.get() || ui.rename_mode.get() {
        return;
    }
    if ui.expanded_item_index.get() >= 0 {
        let expanded = ui.expanded_item_index.get();
        let is_create = ui
            .filtered_notes
            .borrow()
            .get(expanded as usize)
            .is_some_and(|n| n.is_create_button);
        let max_index = if is_create { 1 } else { 2 };
        if ui.selected_option_index.get() < max_index {
            ui.selected_option_index
                .set(ui.selected_option_index.get() + 1);
            rebuild_list(ui);
        }
    } else {
        let count = ui.filtered_notes.borrow().len() as i32;
        if count > 0 {
            if ui.selected_index.get() == -1 {
                set_selected_index(ui, 0);
            } else if ui.selected_index.get() < count - 1 {
                set_selected_index(ui, ui.selected_index.get() + 1);
            }
        }
    }
}

pub(super) fn search_up(ui: &Rc<NotesUi>) {
    if ui.delete_mode.get() || ui.rename_mode.get() {
        return;
    }
    if ui.expanded_item_index.get() >= 0 {
        if ui.selected_option_index.get() > 0 {
            ui.selected_option_index
                .set(ui.selected_option_index.get() - 1);
            rebuild_list(ui);
        }
    } else if ui.selected_index.get() > 0 {
        set_selected_index(ui, ui.selected_index.get() - 1);
    } else if ui.selected_index.get() == 0 && ui.search_text.borrow().is_empty() {
        set_selected_index(ui, -1);
    }
}

pub(super) fn search_tab_pressed(ui: &Rc<NotesUi>) {
    if !ui.current_note_id.borrow().is_empty() {
        focus_active_editor(ui);
    }
}
