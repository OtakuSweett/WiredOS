//! Acciones — acción contextual, modos delete/rename/update con confirmación, `exit_mode_restore`, `reset_modal_state` y `dismiss`.

use super::*;

impl PresetsSurface {
    pub(super) fn run_context_action(
        inner: &Rc<RefCell<PresetsInner>>,
        row_idx: usize,
        opt_idx: usize,
    ) {
        let (preset, action) = {
            let s = inner.borrow();
            let Some(rw) = s.rows.get(row_idx) else {
                return;
            };
            let ListEntry::PresetItem(ref p) = rw.entry else {
                return;
            };
            let Some(opt) = rw.option_defs.get(opt_idx) else {
                return;
            };
            (p.clone(), opt.action)
        };
        match action {
            ContextAction::VisitAuthor => {
                let _ = crate::shared::app_launch::open_uri(&preset.author_url);
            }
            ContextAction::Rename => Self::enter_rename_mode(inner, &preset.name),
            ContextAction::Update => Self::enter_update_mode(inner, &preset),
            ContextAction::Delete => Self::enter_delete_mode(inner, &preset.name),
        }
    }

    pub(super) fn enter_delete_mode(inner: &Rc<RefCell<PresetsInner>>, name: &str) {
        {
            let mut s = inner.borrow_mut();
            s.saved_selected_index = s.selected_index;
            s.expanded_item_index = -1;
            s.mode = ActiveMode::Delete;
            s.target_preset = name.to_string();
            s.mode_button_index = 0;
            // inert and delete mode is mouse-only. Drop focusability so no
            // keystrokes reach the Entry.
            s.search.set_can_focus(false);
        }
        Self::refresh_styles(inner);
    }

    pub(super) fn confirm_delete(inner: &Rc<RefCell<PresetsInner>>) {
        let name = inner.borrow().target_preset.clone();
        if !name.is_empty() {
            let ok = inner.borrow().service.delete(&name).is_ok();
            notify_preset(PresetFeedback::Deleted { name: &name, ok });
            if ok {
                // `updateFilteredPresets` ends with `selectedIndex = -1`;
                // mirror that so `exit_mode_restore` does NOT restore the
                // saved selection after a successful delete.
                inner.borrow_mut().clear_selection_after_delete = true;
                Self::sync_file_monitors(inner);
            }
        }
        Self::exit_mode_restore(inner);
    }

    pub(super) fn enter_rename_mode(inner: &Rc<RefCell<PresetsInner>>, name: &str) {
        {
            let mut s = inner.borrow_mut();
            s.saved_selected_index = s.selected_index;
            s.expanded_item_index = -1;
            s.mode = ActiveMode::Rename;
            s.target_preset = name.to_string();
            s.rename_buffer = name.to_string();
            s.mode_button_index = 1;
        }
        Self::refresh_styles(inner);
        let re = {
            let s = inner.borrow();
            s.rows.iter().find_map(|rw| match &rw.entry {
                ListEntry::PresetItem(p) if p.name == name => rw.rename_entry.clone(),
                _ => None,
            })
        };
        if let Some(entry) = re {
            entry.set_text(name);
            let ew = entry.downgrade();
            glib::idle_add_local_once(move || {
                if let Some(e) = ew.upgrade() {
                    e.grab_focus();
                    e.select_region(0, -1);
                }
            });
        }
    }

    pub(super) fn confirm_rename(inner: &Rc<RefCell<PresetsInner>>) {
        let (old, new_name) = {
            let s = inner.borrow();
            (s.target_preset.clone(), s.rename_buffer.trim().to_string())
        };
        if !old.is_empty() && !new_name.is_empty() && new_name != old {
            if inner.borrow().service.is_official_name(&new_name) {
                notify_preset(PresetFeedback::ReservedRename {
                    new_name: &new_name,
                });
            } else {
                let ok = inner.borrow().service.rename(&old, &new_name).is_ok();
                notify_preset(PresetFeedback::Renamed {
                    new_name: &new_name,
                    ok,
                });
                if ok {
                    inner.borrow_mut().pending_rename_select = new_name;
                    Self::sync_file_monitors(inner);
                }
            }
        }
        Self::exit_mode_restore(inner);
    }

    pub(super) fn enter_update_mode(inner: &Rc<RefCell<PresetsInner>>, preset: &BoxPreset) {
        {
            let mut s = inner.borrow_mut();
            s.saved_selected_index = s.selected_index;
            s.expanded_item_index = -1;
            s.mode = ActiveMode::Update;
            s.target_preset = preset.name.clone();
            s.selected_config_files = preset.files.iter().cloned().collect();
            s.update_title
                .set_text(&format_i18n_arg("presets.update_title", &preset.name));
            // update mode is mouse-only (Cancel/Update buttons + grid).
            s.search.set_can_focus(false);
        }
        Self::rebuild_update_grid(inner);
        Self::refresh_styles(inner);
    }

    pub(super) fn rebuild_update_grid(inner: &Rc<RefCell<PresetsInner>>) {
        let (grid, files_list) = {
            let s = inner.borrow();
            while let Some(c) = s.update_grid.first_child() {
                s.update_grid.remove(&c);
            }
            // entries; the model never grows (no extra rows for detected or
            // selected files outside the base set). Internal keys stay `.json`
            // (the service normalises `.js`→`.json`); only the display label
            let list: Vec<String> = AVAILABLE_CONFIG_FILES
                .iter()
                .map(|f| (*f).to_string())
                .collect();
            (s.update_grid.clone(), list)
        };

        for (i, fname) in files_list.into_iter().enumerate() {
            let row = Box::new(Orientation::Horizontal, 8);
            row.set_size_request(-1, 28);
            row.set_cursor_from_name(Some("pointer"));

            let check_box = Box::new(Orientation::Vertical, 0);
            check_box.set_size_request(18, 18);
            check_box.set_valign(gtk4::Align::Center);
            check_box.add_css_class("presets-check-box");
            let glyph = Label::new(Some(icons::ACCEPT));
            glyph.set_hexpand(true);
            glyph.set_vexpand(true);
            glyph.set_halign(gtk4::Align::Center);
            glyph.set_valign(gtk4::Align::Center);
            glyph.add_css_class("presets-check-glyph");
            check_box.append(&glyph);

            let display = if let Some(stem) = fname.strip_suffix(".json") {
                format!("{stem}.js")
            } else {
                fname.clone()
            };
            let lbl = Label::new(Some(&display));
            lbl.set_hexpand(true);
            lbl.set_halign(gtk4::Align::Start);
            lbl.add_css_class("presets-file-label");

            row.append(&check_box);
            row.append(&lbl);

            let sync_cell = |checked: bool, cb: &Box, gl: &Label, lb: &Label| {
                if checked {
                    cb.add_css_class("checked");
                    lb.add_css_class("checked");
                    gl.set_visible(true);
                } else {
                    cb.remove_css_class("checked");
                    lb.remove_css_class("checked");
                    gl.set_visible(false);
                }
            };
            let initially_checked = inner.borrow().selected_config_files.contains(&fname);
            sync_cell(initially_checked, &check_box, &glyph, &lbl);

            let click = GestureClick::new();
            click.set_button(gdk::BUTTON_PRIMARY);
            let weak_i = Rc::downgrade(inner);
            let cb_w = check_box.downgrade();
            let gl_w = glyph.downgrade();
            let lb_w = lbl.downgrade();
            let f_clone = fname.clone();
            click.connect_released(move |_, _, _, _| {
                let Some(inner) = weak_i.upgrade() else {
                    return;
                };
                let now_checked = {
                    let mut s = inner.borrow_mut();
                    if s.selected_config_files.contains(&f_clone) {
                        s.selected_config_files.remove(&f_clone);
                        false
                    } else {
                        s.selected_config_files.insert(f_clone.clone());
                        true
                    }
                };
                if let (Some(cb), Some(gl), Some(lb)) =
                    (cb_w.upgrade(), gl_w.upgrade(), lb_w.upgrade())
                {
                    sync_cell(now_checked, &cb, &gl, &lb);
                }
                Self::refresh_update_button(&inner);
            });
            row.add_controller(click);
            grid.attach(&row, (i % 2) as i32, (i / 2) as i32, 1, 1);
        }
        Self::refresh_update_button(inner);
    }

    pub(super) fn refresh_update_button(inner: &Rc<RefCell<PresetsInner>>) {
        let s = inner.borrow();
        let n = s.selected_config_files.len();
        s.update_confirm_lbl
            .set_text(&format!("{} ({n})", i18n::t("presets.update")));
        if n > 0 {
            s.update_confirm_btn.remove_css_class("disabled");
        } else {
            s.update_confirm_btn.add_css_class("disabled");
        }
    }

    pub(super) fn confirm_update(inner: &Rc<RefCell<PresetsInner>>) {
        let (target, files) = {
            let s = inner.borrow();
            (
                s.target_preset.clone(),
                s.selected_config_files.iter().cloned().collect::<Vec<_>>(),
            )
        };
        if !target.is_empty() && !files.is_empty() {
            if inner.borrow().service.is_official_name(&target) {
                let custom_name = format!("{target} (Custom)");
                Self::save_with_feedback(inner, &custom_name, &files);
            } else {
                let ok = inner.borrow().service.update(&target, &files).is_ok();
                notify_preset(PresetFeedback::Updated { name: &target, ok });
                if ok {
                    Self::sync_file_monitors(inner);
                }
            }
        }
        Self::exit_mode_restore(inner);
    }

    pub(super) fn exit_mode_restore(inner: &Rc<RefCell<PresetsInner>>) {
        let (restore_idx, delete_cleared) = {
            let mut s = inner.borrow_mut();
            s.mode = ActiveMode::Normal;
            s.target_preset.clear();
            s.selected_config_files.clear();
            s.rename_buffer.clear();
            let saved = s.saved_selected_index;
            s.saved_selected_index = -1;
            let cleared = s.clear_selection_after_delete;
            s.clear_selection_after_delete = false;
            (saved, cleared)
        };
        // when a rename is pending (`pendingRenamedPreset !== ""`) — the
        // post-rename rescan selects the renamed row instead. `rebuild_list`
        // consumes `pending_rename_select` and selects that row, so capturing
        // this flag BEFORE the rebuild prevents the saved-index overwrite.
        let had_pending_rename = !inner.borrow().pending_rename_select.is_empty();
        Self::rebuild_list(inner);
        {
            let mut s = inner.borrow_mut();
            if delete_cleared {
                // scanProcess) fires `updateFilteredPresets` with empty search
                // the cancel-restore.
                s.selected_index = -1;
            } else if !had_pending_rename && restore_idx >= 0 {
                s.selected_index = restore_idx.min(s.rows.len().saturating_sub(1) as i32);
            }
            // G6: delete/update modes dropped search focusability on entry;
            s.search.set_can_focus(true);
            s.search.grab_focus();
        }
        Self::refresh_styles(inner);
        Self::scroll_to_selected(inner);
    }

    pub(super) fn reset_modal_state(inner: &Rc<RefCell<PresetsInner>>) {
        {
            let mut s = inner.borrow_mut();
            s.mode = ActiveMode::Normal;
            s.target_preset.clear();
            s.selected_config_files.clear();
            s.rename_buffer.clear();
            s.expanded_item_index = -1;
            s.selected_option_index = 0;
            s.selected_index = -1;
            s.saved_selected_index = -1;
            s.clear_selection_after_delete = false;
            s.search.set_can_focus(true);
            s.update_overlay.set_visible(false);
        }
    }

    pub(super) fn dismiss(inner: &Rc<RefCell<PresetsInner>>) {
        Self::reset_modal_state(inner);
        if let Some(win) = inner.borrow().window_weak.upgrade() {
            win.set_keyboard_mode(KeyboardMode::None);
            win.set_visible(false);
        }
        let coord = crate::shell::global_states::GlobalStatesCoordinator::shared();
        let mut gs = coord.state().borrow_mut();
        if gs.get_active_presets() {
            gs.set_active_module("", None, None, &[], None);
        }
    }
}
