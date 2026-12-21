use super::*;

/// Wires the rich-text editor: dirty + debounce, pre-format-on-type, cursor
/// navigation resets, toolbar refresh, placeholders, keyboard shortcuts
pub(super) fn wire_html_editor(ui: &Rc<NotesUi>, tv: &TextView) {
    let buffer = tv.buffer();
    {
        let ui = Rc::clone(ui);
        buffer.connect_text_notify(move |b| {
            let len = b.bounds().1.offset();
            let prev = ui.last_len.get();
            ui.last_len.set(len);
            let cursor = b.cursor_position();
            ui.last_cursor.set(cursor);
            // just-typed character.
            if len > prev && !b.has_selection() && has_active_preformat(&ui) && cursor > 0 {
                apply_preformat_char(&ui, b, cursor - 1, cursor);
            }
            if !ui.current_note_id.borrow().is_empty() && !ui.loading_note.get() {
                ui.editor_dirty.set(true);
                restart_save_debounce(&ui);
            }
            update_editor_placeholders(&ui);
        });
    }
    {
        let ui = Rc::clone(ui);
        buffer.connect_cursor_position_notify(move |b| {
            let pos = b.cursor_position();
            let len = b.bounds().1.offset();
            // Pure navigation (text length unchanged since the last notify):
            // when the cursor moves by more than one position or backward.
            if len == ui.last_len.get() && pos != ui.last_cursor.get() {
                let delta = pos - ui.last_cursor.get();
                if !(0..=1).contains(&delta) {
                    reset_preformat(&ui);
                }
            }
            ui.last_cursor.set(pos);
            refresh_html_toolbar(&ui);
        });
    }
    {
        let ui = Rc::clone(ui);
        buffer.connect_has_selection_notify(move |_| refresh_html_toolbar(&ui));
    }
    wire_html_editor_keys(ui, tv);
}

pub(super) fn wire_html_editor_keys(ui: &Rc<NotesUi>, tv: &TextView) {
    let key = EventControllerKey::new();
    let ui = Rc::clone(ui);
    key.connect_key_pressed(move |_, keyval, _, state| {
        if state.contains(gdk::ModifierType::CONTROL_MASK) {
            match keyval {
                gdk::Key::b | gdk::Key::B => {
                    toggle_html_fmt(&ui, 1);
                    return glib::Propagation::Stop;
                }
                gdk::Key::i | gdk::Key::I => {
                    toggle_html_fmt(&ui, 2);
                    return glib::Propagation::Stop;
                }
                gdk::Key::u | gdk::Key::U => {
                    toggle_html_fmt(&ui, 4);
                    return glib::Propagation::Stop;
                }
                gdk::Key::d | gdk::Key::D => {
                    toggle_html_fmt(&ui, 8);
                    return glib::Propagation::Stop;
                }
                _ => {}
            }
        }
        if state.contains(gdk::ModifierType::ALT_MASK) {
            match keyval {
                gdk::Key::Up => {
                    let current = get_current_font_size(&ui);
                    set_font_size(&ui, (current + 2).min(200));
                    return glib::Propagation::Stop;
                }
                gdk::Key::Down => {
                    let current = get_current_font_size(&ui);
                    set_font_size(&ui, (current - 2).max(8));
                    return glib::Propagation::Stop;
                }
                gdk::Key::Left => {
                    let current = html_align_active(&ui);
                    let next = match current {
                        3 => 2,
                        2 => 1,
                        1 => 0,
                        _ => 0,
                    };
                    set_alignment(&ui, next);
                    return glib::Propagation::Stop;
                }
                gdk::Key::Right => {
                    let current = html_align_active(&ui);
                    let next = match current {
                        0 => 1,
                        1 => 2,
                        2 => 3,
                        _ => 3,
                    };
                    set_alignment(&ui, next);
                    return glib::Propagation::Stop;
                }
                _ => {}
            }
        }
        if keyval == gdk::Key::Escape {
            if let Some(entry) = ui.search_entry.borrow().as_ref() {
                entry.grab_focus();
            }
            return glib::Propagation::Stop;
        }
        glib::Propagation::Proceed
    });
    tv.add_controller(key);
}

/// Wires the markdown editor: dirty + debounce, heading display, preview
pub(super) fn wire_md_editor(ui: &Rc<NotesUi>, tv: &TextView) {
    let buffer = tv.buffer();
    {
        let ui = Rc::clone(ui);
        buffer.connect_text_notify(move |b| {
            ui.last_len.set(b.bounds().1.offset());
            ui.last_cursor.set(b.cursor_position());
            if !ui.current_note_id.borrow().is_empty()
                && !ui.loading_note.get()
                && ui.current_note_is_markdown.get()
            {
                ui.editor_dirty.set(true);
                restart_save_debounce(&ui);
            }
            md_update_heading_display(&ui);
            render_markdown_preview(&ui);
            update_editor_placeholders(&ui);
        });
    }
    {
        let ui = Rc::clone(ui);
        buffer.connect_cursor_position_notify(move |_| {
            md_update_heading_display(&ui);
        });
    }

    let key = EventControllerKey::new();
    let ui = Rc::clone(ui);
    key.connect_key_pressed(move |_, keyval, _, state| {
        if state.contains(gdk::ModifierType::CONTROL_MASK) {
            match keyval {
                gdk::Key::b | gdk::Key::B => {
                    md_toggle_bold(&ui);
                    return glib::Propagation::Stop;
                }
                gdk::Key::i | gdk::Key::I => {
                    md_toggle_italic(&ui);
                    return glib::Propagation::Stop;
                }
                gdk::Key::u | gdk::Key::U => {
                    md_toggle_underline(&ui);
                    return glib::Propagation::Stop;
                }
                gdk::Key::d | gdk::Key::D => {
                    md_toggle_strikethrough(&ui);
                    return glib::Propagation::Stop;
                }
                gdk::Key::e | gdk::Key::E => {
                    md_toggle_code(&ui);
                    return glib::Propagation::Stop;
                }
                gdk::Key::k | gdk::Key::K => {
                    md_insert_link(&ui);
                    return glib::Propagation::Stop;
                }
                _ => {}
            }
        }
        if state.contains(gdk::ModifierType::ALT_MASK) {
            match keyval {
                gdk::Key::Up => {
                    md_increase_heading(&ui);
                    return glib::Propagation::Stop;
                }
                gdk::Key::Down => {
                    md_decrease_heading(&ui);
                    return glib::Propagation::Stop;
                }
                _ => {}
            }
        }
        if keyval == gdk::Key::Escape {
            if let Some(entry) = ui.search_entry.borrow().as_ref() {
                entry.grab_focus();
            }
            return glib::Propagation::Stop;
        }
        glib::Propagation::Proceed
    });
    tv.add_controller(key);
}

/// Ratio-based bidirectional scroll sync between the markdown editor and the
/// visibility timer (3135-3149) is omitted (documented deviation).
pub(super) fn wire_scroll_sync(ui: &Rc<NotesUi>) {
    if let Some(scroll) = ui.md_editor_scroll.borrow().as_ref() {
        let adj = scroll.vadjustment();
        {
            let ui = Rc::clone(ui);
            adj.connect_value_notify(move |_| sync_editor_to_preview(&ui));
        }
    }
    if let Some(scroll) = ui.md_preview_scroll.borrow().as_ref() {
        let adj = scroll.vadjustment();
        {
            let ui = Rc::clone(ui);
            adj.connect_value_notify(move |_| sync_preview_to_editor(&ui));
        }
    }
}

pub(super) fn sync_editor_to_preview(ui: &Rc<NotesUi>) {
    if ui.syncing_scroll.get() {
        return;
    }
    let (Some(ed), Some(pv)) = (
        ui.md_editor_scroll.borrow().as_ref().cloned(),
        ui.md_preview_scroll.borrow().as_ref().cloned(),
    ) else {
        return;
    };
    let ed_adj = ed.vadjustment();
    let pv_adj = pv.vadjustment();
    if ed_adj.upper() <= ed_adj.page_size() {
        return;
    }
    let ratio = ed_adj.value() / (ed_adj.upper() - ed_adj.page_size()).max(1.0);
    if pv_adj.upper() > pv_adj.page_size() {
        let pv_range = pv_adj.upper() - pv_adj.page_size();
        ui.syncing_scroll.set(true);
        pv_adj.set_value((ratio * pv_range).clamp(0.0, pv_range));
        ui.syncing_scroll.set(false);
    }
}

pub(super) fn sync_preview_to_editor(ui: &Rc<NotesUi>) {
    if ui.syncing_scroll.get() {
        return;
    }
    let (Some(ed), Some(pv)) = (
        ui.md_editor_scroll.borrow().as_ref().cloned(),
        ui.md_preview_scroll.borrow().as_ref().cloned(),
    ) else {
        return;
    };
    let ed_adj = ed.vadjustment();
    let pv_adj = pv.vadjustment();
    if pv_adj.upper() <= pv_adj.page_size() {
        return;
    }
    let ratio = pv_adj.value() / (pv_adj.upper() - pv_adj.page_size()).max(1.0);
    if ed_adj.upper() > ed_adj.page_size() {
        let ed_range = ed_adj.upper() - ed_adj.page_size();
        ui.syncing_scroll.set(true);
        ed_adj.set_value((ratio * ed_range).clamp(0.0, ed_range));
        ui.syncing_scroll.set(false);
    }
}

/// Pushes the freshly loaded content into the active editor (called while
/// `loading_note` is still true so the dirty guard skips it).
pub(super) fn update_editor_content(ui: &Rc<NotesUi>) {
    if ui.current_note_is_markdown.get() {
        if let Some(tv) = ui.md_editor.borrow().as_ref().cloned() {
            tv.buffer().set_text(&ui.current_note_content.borrow());
        }
        md_update_heading_display(ui);
        render_markdown_preview(ui);
        update_editor_placeholders(ui);
    } else if let Some(tv) = ui.html_editor.borrow().as_ref().cloned() {
        load_html_into_editor(ui, &tv);
    }
}
