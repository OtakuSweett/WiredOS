use super::*;

pub(super) fn with_alpha(color: &str, alpha: f64) -> String {
    let (r, g, b) = parse_hex_rgb(color);
    format!("rgba({r:.3}, {g:.3}, {b:.3}, {alpha:.3})")
}

/// en_US here, i.e. 12-hour), 1 day → "Yesterday", <7 → "{n} d", else
/// short-month + day. Unparseable / empty → "".
pub(super) fn format_timestamp(iso: &str) -> String {
    if iso.is_empty() {
        return String::new();
    }
    let Ok(date) = chrono::DateTime::parse_from_rfc3339(iso) else {
        return String::new();
    };
    let local = date.with_timezone(&chrono::Local);
    let diff_ms = chrono::Local::now()
        .signed_duration_since(local)
        .num_milliseconds();
    let diff_days = diff_ms.div_euclid(86_400_000);
    if diff_days == 0 {
        return local.format("%I:%M %p").to_string();
    }
    if diff_days == 1 {
        return crate::shell::i18n::t("notifications.yesterday");
    }
    if diff_days < 7 {
        return format!("{diff_days} d");
    }
    local.format("%b %-d").to_string()
}

pub(super) fn scroll_list_to_top(ui: &Rc<NotesUi>) {
    if let Some(adj) = ui.list_vadjustment.borrow().as_ref() {
        adj.set_value(0.0);
    }
}

/// (36×3) for the expanded height regardless of the create-button's 2.
pub(super) fn adjust_scroll_for_expanded(ui: &Rc<NotesUi>, index: i32) {
    let Some(adj) = ui.list_vadjustment.borrow().as_ref().cloned() else {
        return;
    };
    let count = ui.filtered_notes.borrow().len() as i32;
    if index < 0 || index >= count {
        return;
    }
    let item_y = f64::from(index) * f64::from(ROW_HEIGHT);
    let expanded_height = f64::from(ROW_HEIGHT) + 4.0 + 36.0 * 3.0 + 8.0;
    let viewport_height = adj.page_size();
    let max_content_y = (adj.upper() - viewport_height).max(0.0);
    let viewport_top = adj.value();
    let viewport_bottom = viewport_top + viewport_height;
    let item_bottom = item_y + expanded_height;
    if item_y < viewport_top {
        adj.set_value(item_y);
    } else if item_bottom > viewport_bottom {
        adj.set_value((item_bottom - viewport_height).min(max_content_y));
    }
}

/// runs when the value actually changes) + runs `onSelectedIndexChanged`
pub(super) fn set_selected_index(ui: &Rc<NotesUi>, index: i32) {
    if ui.selected_index.get() == index {
        return;
    }
    ui.selected_index.set(index);

    if index == -1 && !ui.filtered_notes.borrow().is_empty() {
        scroll_list_to_top(ui);
    }
    if ui.expanded_item_index.get() >= 0 && index != ui.expanded_item_index.get() {
        ui.expanded_item_index.set(-1);
        ui.selected_option_index.set(0);
    }

    let target_id = {
        let notes = ui.filtered_notes.borrow();
        if selected_note_opens_editor(index, &notes) {
            Some(notes[index as usize].id.clone())
        } else {
            None
        }
    };
    if let Some(id) = target_id {
        load_note_content(ui, &id);
    } else {
        *ui.current_note_id.borrow_mut() = String::new();
        *ui.current_note_content.borrow_mut() = String::new();
        *ui.current_note_title.borrow_mut() = String::new();
    }
    rebuild_list(ui);
    rebuild_right_panel(ui);
}

/// The mouseArea is disabled in delete/rename mode; clicks on the already
/// expanded row are inert; the create button toggles expansion, notes open.
pub(super) fn handle_primary_click(ui: &Rc<NotesUi>, index: usize) {
    if ui.delete_mode.get() || ui.rename_mode.get() {
        return;
    }
    let (is_create, id) = {
        let notes = ui.filtered_notes.borrow();
        match notes.get(index) {
            Some(note) => (note.is_create_button, note.id.clone()),
            None => return,
        }
    };
    if ui.expanded_item_index.get() == index as i32 {
        return;
    }
    if is_create {
        ui.expanded_item_index.set(index as i32);
        ui.selected_option_index.set(0);
        set_selected_index(ui, index as i32);
        rebuild_list(ui);
        adjust_scroll_for_expanded(ui, index as i32);
    } else {
        open_note_in_editor(ui, &id);
    }
}

/// (mouseArea disabled in delete mode), inert on the create button, toggles
/// the options expansion of regular notes.
pub(super) fn handle_secondary_click(ui: &Rc<NotesUi>, index: usize) {
    if ui.delete_mode.get() || ui.rename_mode.get() {
        return;
    }
    let is_create = {
        let notes = ui.filtered_notes.borrow();
        match notes.get(index) {
            Some(note) => note.is_create_button,
            None => return,
        }
    };
    if is_create {
        return;
    }
    if ui.expanded_item_index.get() == index as i32 {
        ui.expanded_item_index.set(-1);
        ui.selected_option_index.set(0);
        set_selected_index(ui, index as i32);
        rebuild_list(ui);
    } else {
        ui.expanded_item_index.set(index as i32);
        ui.selected_option_index.set(0);
        set_selected_index(ui, index as i32);
        rebuild_list(ui);
        adjust_scroll_for_expanded(ui, index as i32);
    }
}

/// 1784-1837). Unlike the keyboard path this does NOT reset
/// `selectedOptionIndex`.
pub(super) fn execute_option(ui: &Rc<NotesUi>, note_index: usize, option_index: usize) {
    let note = ui.filtered_notes.borrow().get(note_index).cloned();
    let Some(note) = note else {
        return;
    };
    if note.is_create_button {
        match option_index {
            0 => {
                ui.expanded_item_index.set(-1);
                create_new_note(ui, &note.note_name_to_create, false);
            }
            1 => {
                ui.expanded_item_index.set(-1);
                create_new_note(ui, &note.note_name_to_create, true);
            }
            _ => {}
        }
    } else {
        match option_index {
            0 => open_note_in_editor(ui, &note.id),
            1 => {
                enter_rename_mode(ui, &note.id);
                ui.expanded_item_index.set(-1);
            }
            2 => {
                enter_delete_mode(ui, &note.id);
                ui.expanded_item_index.set(-1);
            }
            _ => {}
        }
    }
    rebuild_list(ui);
}

/// then resets expansion + option index.
pub(super) fn accepted_expanded_option(ui: &Rc<NotesUi>) {
    let expanded = ui.expanded_item_index.get();
    if expanded < 0 {
        return;
    }
    let note = ui.filtered_notes.borrow().get(expanded as usize).cloned();
    let Some(note) = note else {
        ui.expanded_item_index.set(-1);
        ui.selected_option_index.set(0);
        rebuild_list(ui);
        return;
    };
    let option = ui.selected_option_index.get();
    if note.is_create_button {
        match option {
            0 => {
                ui.expanded_item_index.set(-1);
                create_new_note(ui, &note.note_name_to_create, false);
            }
            1 => {
                ui.expanded_item_index.set(-1);
                create_new_note(ui, &note.note_name_to_create, true);
            }
            _ => {}
        }
    } else {
        match option {
            0 => open_note_in_editor(ui, &note.id),
            1 => enter_rename_mode(ui, &note.id),
            2 => enter_delete_mode(ui, &note.id),
            _ => {}
        }
        ui.expanded_item_index.set(-1);
    }
    ui.selected_option_index.set(0);
    rebuild_list(ui);
}

pub(super) fn enter_delete_mode(ui: &Rc<NotesUi>, note_id: &str) {
    ui.original_selected_index.set(ui.selected_index.get());
    ui.delete_mode.set(true);
    *ui.note_to_delete.borrow_mut() = note_id.to_string();
    ui.delete_button_index.set(0);
    if let Some(root) = ui.root_widget.borrow().as_ref() {
        root.grab_focus();
    }
    rebuild_list(ui);
}

/// paths are mutually exclusive by focus).
pub(super) fn cancel_delete_mode(ui: &Rc<NotesUi>) {
    if !ui.delete_mode.get() {
        return;
    }
    ui.delete_mode.set(false);
    *ui.note_to_delete.borrow_mut() = String::new();
    ui.delete_button_index.set(0);
    if let Some(entry) = ui.search_entry.borrow().as_ref() {
        entry.grab_focus();
    }
    update_filtered_notes(ui);
    set_selected_index(ui, ui.original_selected_index.get());
    ui.original_selected_index.set(-1);
}

pub(super) fn confirm_delete_note(ui: &Rc<NotesUi>) {
    let to_delete = ui.note_to_delete.borrow().clone();
    if !to_delete.is_empty() {
        let ui2 = Rc::clone(ui);
        let id = to_delete.clone();
        crate::shell::backend::async_call("notes.delete", json!({ "id": id }), move |_| {
            ui2.all_notes.borrow_mut().retain(|n| n.id != to_delete);
            if *ui2.current_note_id.borrow() == to_delete {
                *ui2.current_note_id.borrow_mut() = String::new();
                *ui2.current_note_content.borrow_mut() = String::new();
                *ui2.current_note_title.borrow_mut() = String::new();
            }
            update_filtered_notes(&ui2);
        });
    }
    cancel_delete_mode(ui);
}

pub(super) fn enter_rename_mode(ui: &Rc<NotesUi>, note_id: &str) {
    ui.rename_selected_index.set(ui.selected_index.get());
    ui.rename_mode.set(true);
    *ui.note_to_rename.borrow_mut() = note_id.to_string();
    if let Some(note) = ui.all_notes.borrow().iter().find(|n| n.id == note_id) {
        *ui.new_note_name.borrow_mut() = note.title.clone();
    }
    ui.rename_button_index.set(1);
    if let Some(root) = ui.root_widget.borrow().as_ref() {
        root.grab_focus();
    }
    rebuild_list(ui);
}

pub(super) fn cancel_rename_mode(ui: &Rc<NotesUi>) {
    if !ui.rename_mode.get() {
        return;
    }
    ui.rename_mode.set(false);
    *ui.note_to_rename.borrow_mut() = String::new();
    *ui.new_note_name.borrow_mut() = String::new();
    ui.rename_button_index.set(1);
    *ui.rename_setter.borrow_mut() = None;
    if let Some(entry) = ui.search_entry.borrow().as_ref() {
        entry.grab_focus();
    }
    if ui.pending_renamed_note.borrow().is_empty() {
        update_filtered_notes(ui);
        set_selected_index(ui, ui.rename_selected_index.get());
    }
    ui.rename_selected_index.set(-1);
}

pub(super) fn confirm_rename_note(ui: &Rc<NotesUi>) {
    let name = ui.new_note_name.borrow().clone();
    let note_id = ui.note_to_rename.borrow().clone();
    if !name.trim().is_empty() && !note_id.is_empty() {
        *ui.pending_renamed_note.borrow_mut() = note_id.clone();
        update_note_title(ui, &note_id, name.trim());
    }
    cancel_rename_mode(ui);
}

/// filter refresh + `Qt.callLater(openNoteInEditor)`.
pub(super) fn create_new_note(ui: &Rc<NotesUi>, title: &str, is_markdown: bool) {
    let note_id = format!(
        "note_{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis())
            .unwrap_or(0)
    );
    let note_title = if title.is_empty() {
        "Untitled Note"
    } else {
        title
    };
    let initial_content = if is_markdown {
        format!("# {note_title}\n\n")
    } else {
        format!("<h1>{note_title}</h1><p></p>")
    };

    let ui2 = Rc::clone(ui);
    let id2 = note_id.clone();
    let title2 = note_title.to_string();
    crate::shell::backend::async_call(
        "notes.save",
        json!({ "id": note_id, "title": note_title, "content": initial_content }),
        move |_| {
            let now_iso = chrono::Utc::now()
                .format("%Y-%m-%dT%H:%M:%S%.3fZ")
                .to_string();
            ui2.all_notes.borrow_mut().insert(
                0,
                NoteEntry {
                    id: id2.clone(),
                    title: title2.clone(),
                    preview: String::new(),
                    modified: now_iso,
                    is_markdown,
                    is_create_button: false,
                    note_name_to_create: String::new(),
                },
            );
            update_filtered_notes(&ui2);
            *ui2.pending_renamed_note.borrow_mut() = id2.clone();
            update_filtered_notes(&ui2);
            let ui3 = Rc::clone(&ui2);
            let id3 = id2.clone();
            glib::timeout_add_local_once(std::time::Duration::ZERO, move || {
                open_note_in_editor(&ui3, &id3);
            });
        },
    );
}

/// loading, fetches the new content. The old content stays visible until the
/// in place (no structural rebuild → focus survives).
pub(super) fn load_note_content(ui: &Rc<NotesUi>, note_id: &str) {
    if note_id.is_empty() || note_id == "__create__" {
        return;
    }
    if !ui.current_note_id.borrow().is_empty() && ui.editor_dirty.get() {
        save_current_note(ui);
    }
    let is_markdown = ui
        .all_notes
        .borrow()
        .iter()
        .find(|n| n.id == note_id)
        .is_some_and(|n| n.is_markdown);
    ui.loading_note.set(true);
    *ui.current_note_id.borrow_mut() = note_id.to_string();
    ui.current_note_is_markdown.set(is_markdown);

    let id = note_id.to_string();
    let ui2 = Rc::clone(ui);
    crate::shell::backend::async_call("notes.get", json!({ "id": id }), move |res| {
        let (content, title) = match res {
            Ok(value) => (
                value
                    .get("content")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string(),
                value
                    .get("title")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string(),
            ),
            Err(_) => (String::new(), String::new()),
        };
        *ui2.current_note_content.borrow_mut() = content;
        *ui2.current_note_title.borrow_mut() = title;
        // Editor update while `loading_note` is still true: the text-notify
        // `!loadingNote` the same way).
        update_editor_content(&ui2);
        ui2.editor_dirty.set(false);
        ui2.loading_note.set(false);
        update_loading_overlay(&ui2);
    });
}

pub(super) fn save_current_note(ui: &Rc<NotesUi>) {
    let id = ui.current_note_id.borrow().clone();
    if id.is_empty() || id == "__create__" {
        return;
    }
    let content = if ui.current_note_is_markdown.get() {
        ui.md_editor
            .borrow()
            .as_ref()
            .map(|tv| {
                let buffer = tv.buffer();
                let (start, end) = buffer.bounds();
                buffer.text(&start, &end, true).to_string()
            })
            .unwrap_or_default()
    } else {
        ui.html_editor
            .borrow()
            .as_ref()
            .map(|tv| serialize_html_editor(ui, tv))
            .unwrap_or_default()
    };
    let title = ui.current_note_title.borrow().clone();
    let ui2 = Rc::clone(ui);
    crate::shell::backend::async_call(
        "notes.save",
        json!({ "id": id, "title": title, "content": content }),
        move |_| {
            ui2.editor_dirty.set(false);
        },
    );
}

pub(super) fn update_note_title(ui: &Rc<NotesUi>, note_id: &str, new_title: &str) {
    {
        let mut notes = ui.all_notes.borrow_mut();
        if let Some(note) = notes.iter_mut().find(|n| n.id == note_id) {
            note.title = new_title.to_string();
            note.modified = chrono::Utc::now()
                .format("%Y-%m-%dT%H:%M:%S%.3fZ")
                .to_string();
        }
    }
    update_filtered_notes(ui);
    let content = ui.current_note_content.borrow().clone();
    let id = note_id.to_string();
    let title = new_title.to_string();
    crate::shell::backend::async_call(
        "notes.save",
        json!({ "id": id, "title": title, "content": content }),
        move |_| {},
    );
}

/// (`title || "Untitled"`, `updated_at * 1000` → ISO, `isMarkdown: false`).
pub(super) fn refresh_notes(ui: &Rc<NotesUi>) {
    let ui2 = Rc::clone(ui);
    crate::shell::backend::async_call("notes.list", json!({}), move |res| {
        let Ok(value) = res else {
            return;
        };
        let Some(items) = value.as_array() else {
            return;
        };
        let mut loaded = Vec::with_capacity(items.len());
        for item in items {
            let updated_at = item.get("updated_at").and_then(Value::as_u64).unwrap_or(0);
            loaded.push(NoteEntry {
                id: item
                    .get("id")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string(),
                title: item
                    .get("title")
                    .and_then(Value::as_str)
                    .filter(|s| !s.is_empty())
                    .unwrap_or("Untitled")
                    .to_string(),
                preview: String::new(),
                modified: if updated_at > 0 {
                    chrono::DateTime::from_timestamp(updated_at.cast_signed(), 0)
                        .map(|dt| dt.format("%Y-%m-%dT%H:%M:%S%.3fZ").to_string())
                        .unwrap_or_default()
                } else {
                    String::new()
                },
                is_markdown: false,
                is_create_button: false,
                note_name_to_create: String::new(),
            });
        }
        *ui2.all_notes.borrow_mut() = loaded;
        update_filtered_notes(&ui2);
    });
}

/// the load) then focus the active editor.
pub(super) fn open_note_in_editor(ui: &Rc<NotesUi>, note_id: &str) {
    let index = ui
        .filtered_notes
        .borrow()
        .iter()
        .position(|n| n.id == note_id);
    let Some(index) = index else {
        return;
    };
    set_selected_index(ui, index as i32);
    focus_active_editor(ui);
}

pub(super) fn focus_active_editor(ui: &Rc<NotesUi>) {
    if ui.current_note_id.borrow().is_empty() {
        return;
    }
    if ui.current_note_is_markdown.get() {
        if let Some(tv) = ui.md_editor.borrow().as_ref() {
            tv.grab_focus();
        }
    } else if let Some(tv) = ui.html_editor.borrow().as_ref() {
        tv.grab_focus();
    }
}

/// the native Rust manager orders by `updated_at`).
pub(super) fn move_note_up(ui: &Rc<NotesUi>) {
    let selected = ui.selected_index.get();
    if selected <= 1 {
        return;
    }
    let note = ui.filtered_notes.borrow().get(selected as usize).cloned();
    let Some(note) = note else {
        return;
    };
    if note.is_create_button {
        return;
    }
    let note_idx = ui.all_notes.borrow().iter().position(|n| n.id == note.id);
    let Some(note_idx) = note_idx else {
        return;
    };
    if note_idx > 0 {
        {
            let mut all = ui.all_notes.borrow_mut();
            let item = all.remove(note_idx);
            all.insert(note_idx - 1, item);
        }
        update_filtered_notes(ui);
        let new_index = ui.selected_index.get() - 1;
        set_selected_index(ui, new_index);
        rebuild_list(ui);
    }
}

pub(super) fn move_note_down(ui: &Rc<NotesUi>) {
    let selected = ui.selected_index.get();
    let count = ui.filtered_notes.borrow().len() as i32;
    if selected < 1 || selected >= count - 1 {
        return;
    }
    let note = ui.filtered_notes.borrow().get(selected as usize).cloned();
    let Some(note) = note else {
        return;
    };
    if note.is_create_button {
        return;
    }
    let note_idx = ui.all_notes.borrow().iter().position(|n| n.id == note.id);
    let Some(note_idx) = note_idx else {
        return;
    };
    let all_len = ui.all_notes.borrow().len();
    if note_idx < all_len - 1 {
        {
            let mut all = ui.all_notes.borrow_mut();
            let item = all.remove(note_idx);
            all.insert(note_idx + 1, item);
        }
        update_filtered_notes(ui);
        let new_index = ui.selected_index.get() + 1;
        set_selected_index(ui, new_index);
        rebuild_list(ui);
    }
}

/// create-button unshift (outside delete/rename modes), selection rules and
/// pending-rename reselection.
pub(super) fn update_filtered_notes(ui: &Rc<NotesUi>) {
    let search = ui.search_text.borrow().clone();

    let mut filtered = if search.is_empty() {
        ui.all_notes.borrow().clone()
    } else {
        filter_notes(&ui.all_notes.borrow(), &search)
    };

    let mut create_button_text = "Create new note".to_string();
    let mut note_name_to_create = String::new();
    if !search.is_empty() {
        let exact = ui
            .all_notes
            .borrow()
            .iter()
            .any(|n| n.title.to_lowercase() == search.to_lowercase());
        if !exact {
            create_button_text = format!("Create note \"{search}\"");
            note_name_to_create = search.clone();
        }
    }

    if !ui.delete_mode.get() && !ui.rename_mode.get() {
        filtered.insert(
            0,
            NoteEntry {
                id: "__create__".to_string(),
                title: create_button_text,
                preview: String::new(),
                modified: String::new(),
                is_markdown: false,
                is_create_button: true,
                note_name_to_create,
            },
        );
    }

    *ui.filtered_notes.borrow_mut() = filtered.clone();
    scroll_list_to_top(ui);
    rebuild_list(ui);

    if !ui.delete_mode.get() && !ui.rename_mode.get() {
        if !search.is_empty() && !filtered.is_empty() {
            set_selected_index(ui, 0);
        } else if search.is_empty() {
            set_selected_index(ui, -1);
        }
    }

    let pending = ui.pending_renamed_note.borrow().clone();
    if !pending.is_empty() {
        if let Some(i) = filtered.iter().position(|n| n.id == pending) {
            set_selected_index(ui, i as i32);
        }
        *ui.pending_renamed_note.borrow_mut() = String::new();
    }
}

pub(super) fn filter_notes(notes: &[NoteEntry], text: &str) -> Vec<NoteEntry> {
    if text.is_empty() {
        return notes.to_vec();
    }
    let lower = text.to_lowercase();
    notes
        .iter()
        .filter(|n| {
            (!n.title.is_empty() && n.title.to_lowercase().contains(&lower))
                || (!n.preview.is_empty() && n.preview.to_lowercase().contains(&lower))
        })
        .cloned()
        .collect()
}

/// Rename Left/Right use the in-place setter (the focused entry survives);
/// delete mode rebuilds (no focused widget to preserve).
pub(super) fn handle_root_key(ui: &Rc<NotesUi>, keyval: gdk::Key) -> glib::Propagation {
    if ui.delete_mode.get() {
        match keyval {
            gdk::Key::Left => {
                ui.delete_button_index.set(0);
                rebuild_list(ui);
                glib::Propagation::Stop
            }
            gdk::Key::Right => {
                ui.delete_button_index.set(1);
                rebuild_list(ui);
                glib::Propagation::Stop
            }
            gdk::Key::Return | gdk::Key::KP_Enter | gdk::Key::space => {
                if ui.delete_button_index.get() == 0 {
                    cancel_delete_mode(ui);
                } else {
                    confirm_delete_note(ui);
                }
                glib::Propagation::Stop
            }
            gdk::Key::Escape => {
                cancel_delete_mode(ui);
                glib::Propagation::Stop
            }
            _ => glib::Propagation::Proceed,
        }
    } else if ui.rename_mode.get() {
        match keyval {
            gdk::Key::Left => {
                if let Some(setter) = ui.rename_setter.borrow().as_ref() {
                    setter(0);
                }
                glib::Propagation::Stop
            }
            gdk::Key::Right => {
                if let Some(setter) = ui.rename_setter.borrow().as_ref() {
                    setter(1);
                }
                glib::Propagation::Stop
            }
            gdk::Key::Escape => {
                cancel_rename_mode(ui);
                glib::Propagation::Stop
            }
            _ => glib::Propagation::Proceed,
        }
    } else {
        glib::Propagation::Proceed
    }
}
