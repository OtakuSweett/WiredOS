use super::*;

pub(super) fn js_truthy(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().unwrap_or(0.0) != 0.0,
        Value::String(s) => !s.is_empty(),
        _ => true,
    }
}

pub(super) fn setting_value(ui: &Rc<ModsUi>, key: &str) -> Value {
    ui.settings_values
        .borrow()
        .get(key)
        .cloned()
        .unwrap_or(Value::Null)
}

/// Rebuilds the details card body. Visible only with at least one installed
/// mod (:850); the selected mod falls back to `mods[0]`.
pub(super) fn rebuild_details(ui: &Rc<ModsUi>) {
    let guard = ui.details_card.borrow();
    let Some(card) = guard.as_ref() else {
        return;
    };
    let selected = selected_mod(&ui.mods.borrow(), &ui.selected_id.borrow());
    let visible = selected.is_some();
    card.overlay.set_visible(visible);
    let guard = ui.details_box.borrow();
    let Some(box_) = guard.as_ref() else {
        return;
    };
    while let Some(child) = box_.first_child() {
        box_.remove(&child);
    }
    ui.setting_inputs.borrow_mut().clear();
    let Some(m) = selected else {
        return;
    };

    let pal = ThemePalette::load();

    // Header (:864-910): name + id·version, state chip.
    let header = Box::new(Orientation::Horizontal, 10);
    let head_texts = Box::new(Orientation::Vertical, 2);
    head_texts.set_hexpand(true);
    let name_label = markup_label(
        &mod_str(&m, "name"),
        font_size(1),
        Some(600),
        &pal.over_background,
    );
    name_label.set_ellipsize(pango::EllipsizeMode::End);
    name_label.set_xalign(0.0);
    head_texts.append(&name_label);
    let id_version = format!("{} · {}", mod_str(&m, "id"), mod_str(&m, "version"));
    let id_version_label = mono_label(&id_version, font_size(-2), None, &pal.outline);
    id_version_label.set_ellipsize(pango::EllipsizeMode::End);
    id_version_label.set_xalign(0.0);
    head_texts.append(&id_version_label);
    header.append(&head_texts);

    let chip = StyledRect::new("focus");
    chip.set_radius(styling_radius(-2));
    chip.overlay.set_valign(gtk4::Align::Center);
    let chip_label = markup_label(
        &state_label(Some(&m)),
        font_size(-2),
        Some(500),
        &state_color(Some(&m)),
    );
    chip_label.set_halign(gtk4::Align::Center);
    chip.set_child(&chip_label);
    chip_label.set_margin_start(10);
    chip_label.set_margin_end(10);
    header.append(&chip.overlay);
    box_.append(&header);

    // Description / error / untested / unknown-fields texts (:912-952).
    let description = mod_str(&m, "description");
    if !description.is_empty() {
        let label = markup_label(&description, font_size(-1), None, &pal.over_background);
        label.set_wrap(true);
        label.set_wrap_mode(pango::WrapMode::Word);
        label.set_xalign(0.0);
        box_.append(&label);
    }
    let error = mod_str(&m, "error");
    let compatibility_error = mod_str(&m, "compatibilityError");
    if !error.is_empty() || !compatibility_error.is_empty() {
        let detail = if !error.is_empty() {
            error
        } else if !compatibility_error.is_empty() {
            compatibility_error
        } else {
            tr("mods.unknown_error")
        };
        let label = markup_label(
            &format!("{}: {}", tr("mods.package_status"), detail),
            font_size(-2),
            None,
            &pal.error,
        );
        label.set_wrap(true);
        label.set_wrap_mode(pango::WrapMode::Char);
        label.set_xalign(0.0);
        box_.append(&label);
    }
    let untested_message = mod_str(&m, "untestedMessage");
    if !untested_message.is_empty() {
        let label = markup_label(
            &tr_arg("mods.untested_base", &untested_message),
            font_size(-2),
            None,
            &pal.yellow,
        );
        label.set_wrap(true);
        label.set_wrap_mode(pango::WrapMode::Word);
        label.set_xalign(0.0);
        box_.append(&label);
    }
    let unknown_fields = mod_arr(&m, "unknownFields");
    if !unknown_fields.is_empty() {
        let joined: Vec<String> = unknown_fields
            .iter()
            .map(|f| f.as_str().unwrap_or("").to_string())
            .collect();
        let label = markup_label(
            &tr_arg("mods.unknown_fields", &joined.join(", ")),
            font_size(-2),
            None,
            &pal.yellow,
        );
        label.set_wrap(true);
        label.set_wrap_mode(pango::WrapMode::Word);
        label.set_xalign(0.0);
        box_.append(&label);
    }

    box_.append(&separator());

    // Author / license / source / homepage / revision meta rows (:956-1003).
    let author = mod_str(&m, "author");
    if !author.is_empty() {
        let author_url = mod_str(&m, "authorUrl");
        let mut trailing = Vec::new();
        if !author_url.is_empty() {
            trailing.push(
                open_link_button(ui, &author_url)
                    .overlay
                    .upcast::<gtk4::Widget>(),
            );
        }
        box_.append(&meta_row(&tr("mods.author"), &author, false, trailing));
    }
    let license = mod_str(&m, "license");
    if !license.is_empty() {
        box_.append(&meta_row(&tr("mods.license"), &license, false, Vec::new()));
    }
    {
        let source = mod_str(&m, "source");
        let value = if source.is_empty() {
            tr("mods.unknown")
        } else {
            source.clone()
        };
        let mut trailing = Vec::new();
        if source.starts_with("http") {
            trailing.push(
                open_link_button(ui, &source)
                    .overlay
                    .upcast::<gtk4::Widget>(),
            );
        }
        box_.append(&meta_row(&tr("mods.source"), &value, true, trailing));
    }
    let homepage = mod_str(&m, "homepage");
    if !homepage.is_empty() {
        box_.append(&meta_row(
            &tr("mods.homepage"),
            &homepage,
            true,
            vec![
                open_link_button(ui, &homepage)
                    .overlay
                    .upcast::<gtk4::Widget>(),
            ],
        ));
    }
    let revision = mod_str(&m, "revision");
    if !revision.is_empty() {
        let short: String = revision.chars().take(12).collect();
        box_.append(&meta_row(&tr("mods.revision"), &short, true, Vec::new()));
    }

    // Load order (:1005-1021): order+1, Move up/down.
    {
        let order = m.get("order").and_then(Value::as_i64).unwrap_or(0);
        let mods_len = ui.mods.borrow().len();
        let id = mod_str(&m, "id");
        let mut trailing = Vec::new();
        {
            let ui2 = Rc::clone(ui);
            let order_copy = order;
            let ui2_click = Rc::clone(ui);
            let id2_click = id.clone();
            let btn = action_button(
                ui,
                &tr("mods.move_up"),
                false,
                false,
                true,
                Some(Rc::new(move || !ui2.busy.get() && order_copy > 0)),
                Rc::new(move || op_move(&ui2_click, &id2_click, "up")),
            );
            trailing.push(btn.overlay.upcast::<gtk4::Widget>());
        }
        {
            let ui3 = Rc::clone(ui);
            let order_copy = order;
            let mods_len_copy = mods_len;
            let ui3_click = Rc::clone(ui);
            let id3_click = id.clone();
            let btn = action_button(
                ui,
                &tr("mods.move_down"),
                false,
                false,
                true,
                Some(Rc::new(move || {
                    !ui3.busy.get() && order_copy < mods_len_copy as i64 - 1
                })),
                Rc::new(move || op_move(&ui3_click, &id3_click, "down")),
            );
            trailing.push(btn.overlay.upcast::<gtk4::Widget>());
        }
        box_.append(&meta_row(
            &tr("mods.load_order"),
            &(order + 1).to_string(),
            false,
            trailing,
        ));
    }

    // Permissions / requirements / conflicts (:1023-1041).
    let permissions = mod_arr(&m, "permissions");
    if !permissions.is_empty() {
        let joined: Vec<String> = permissions
            .iter()
            .map(|p| p.as_str().unwrap_or("").to_string())
            .collect();
        box_.append(&meta_row(
            &tr("mods.permissions"),
            &joined.join(", "),
            false,
            Vec::new(),
        ));
    }
    let commands = mod_arr(&m, "commands");
    if !commands.is_empty() {
        let joined: Vec<String> = commands
            .iter()
            .map(|c| c.as_str().unwrap_or("").to_string())
            .collect();
        box_.append(&meta_row(
            &tr("mods.requirements"),
            &joined.join(", "),
            true,
            Vec::new(),
        ));
    }
    let conflicts = mod_arr(&m, "conflicts");
    if !conflicts.is_empty() {
        let joined: Vec<String> = conflicts
            .iter()
            .map(|c| c.as_str().unwrap_or("").to_string())
            .collect();
        box_.append(&meta_row(
            &tr("mods.conflicts"),
            &joined.join(", "),
            true,
            Vec::new(),
        ));
    }

    // Dependency state (:1043-1078).
    let dependency_state = mod_arr(&m, "dependencyState");
    if !dependency_state.is_empty() {
        let dep_col = Box::new(Orientation::Vertical, 4);
        for (index, dep) in dependency_state.iter().enumerate() {
            let label = if index == 0 {
                tr("mods.required_mods")
            } else {
                String::new()
            };
            let dep_id = dep.get("id").and_then(Value::as_str).unwrap_or("");
            let dep_enabled = dep.get("enabled").and_then(Value::as_bool).unwrap_or(false);
            let dep_installed = dep
                .get("installed")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let status_text = if dep_enabled {
                tr("mods.dependency_ready")
            } else if dep_installed {
                tr("mods.dependency_disabled")
            } else {
                tr("mods.dependency_missing")
            };
            let status_color = if dep_enabled {
                pal.green.clone()
            } else {
                pal.yellow.clone()
            };
            let status = markup_label(&status_text, font_size(-2), Some(500), &status_color);
            let row = meta_row(&label, dep_id, true, vec![status.upcast::<gtk4::Widget>()]);
            dep_col.append(&row);
        }
        if !dependencies_ready(&m) {
            let ui2 = Rc::clone(ui);
            let id = mod_str(&m, "id");
            let btn = action_button(
                ui,
                &tr("mods.install_dependencies"),
                true,
                false,
                true,
                None,
                Rc::new(move || op_install_dependencies(&ui2, &id)),
            );
            btn.overlay.set_margin_start(128);
            dep_col.append(&btn.overlay);
        }
        box_.append(&dep_col);
    }

    // Affected files (:1080-1123).
    {
        let affected = mod_arr(&m, "affectedFiles");
        let value = if affected.is_empty() {
            tr("mods.none")
        } else {
            String::new()
        };
        let mut trailing = Vec::new();
        if !affected.is_empty() {
            let expanded = ui.files_expanded.get();
            let text = if expanded {
                tr("mods.hide_files")
            } else {
                tr_arg("mods.show_files", &affected.len().to_string())
            };
            let ui2 = Rc::clone(ui);
            let btn = action_button(
                ui,
                &text,
                false,
                false,
                true,
                None,
                Rc::new(move || {
                    ui2.files_expanded.set(!ui2.files_expanded.get());
                    rebuild_all(&ui2);
                }),
            );
            trailing.push(btn.overlay.upcast::<gtk4::Widget>());
        }
        box_.append(&meta_row(
            &tr("mods.affected_files"),
            &value,
            false,
            trailing,
        ));

        if ui.files_expanded.get() && !affected.is_empty() {
            let file_card = StyledRect::new("common");
            file_card.set_radius(styling_radius(-2));
            file_card.overlay.set_hexpand(true);
            file_card.overlay.set_margin_start(128);
            let file_col = Box::new(Orientation::Vertical, 2);
            file_col.set_margin_start(8);
            file_col.set_margin_end(8);
            file_col.set_margin_top(8);
            file_col.set_margin_bottom(8);
            for file in &affected {
                let path = file.as_str().unwrap_or("");
                let label = mono_label(path, font_size(-2), None, &pal.over_background);
                label.set_ellipsize(pango::EllipsizeMode::Start);
                label.set_xalign(0.0);
                file_col.append(&label);
            }
            file_card.set_child(&file_col);
            box_.append(&file_card.overlay);
        }
    }

    // Settings (:1125-1268).
    let has_settings = m
        .get("hasSettings")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    if has_settings {
        let settings_col = Box::new(Orientation::Vertical, 6);
        settings_col.append(&separator());
        let title = markup_label(
            &tr("mods.settings"),
            font_size(-1),
            Some(600),
            &pal.over_background,
        );
        title.set_xalign(0.0);
        settings_col.append(&title);
        if ui.settings_busy.get() {
            let loading = markup_label(
                &tr("mods.loading_settings"),
                font_size(-2),
                None,
                &pal.outline,
            );
            loading.set_xalign(0.0);
            settings_col.append(&loading);
        }
        let fields = ui.settings_fields.borrow().clone();
        for field in &fields {
            settings_col.append(&setting_row(ui, &m, field));
        }
        box_.append(&settings_col);
    }

    box_.append(&separator());

    // Footer actions (:1272-1311): enable/disable, Update, spacer, Remove.
    {
        let row = Box::new(Orientation::Horizontal, 8);
        row.set_hexpand(true);
        let enabled = mod_bool(&m, "enabled");
        let valid = mod_bool(&m, "valid");
        let compatible = mod_bool(&m, "compatible");
        let deps_ready = dependencies_ready(&m);
        let id = mod_str(&m, "id");
        let source = mod_str(&m, "source");

        let ui2 = Rc::clone(ui);
        let enable_text = if enabled {
            tr("mods.disable")
        } else {
            tr("mods.enable")
        };
        let enable_btn = action_button(
            ui,
            &enable_text,
            !enabled,
            false,
            true,
            Some(Rc::new(move || {
                enabled
                    || (valid
                        && (compatible || ui2.bypass_version_check.get())
                        && deps_ready
                        && !ui2.busy.get())
            })),
            {
                let ui3 = Rc::clone(ui);
                let id3 = id.clone();
                Rc::new(move || {
                    if enabled {
                        op_set_enabled(&ui3, &id3, false);
                    } else {
                        ask_confirm(&ui3, "enable", None, &source);
                    }
                })
            },
        );
        row.append(&enable_btn.overlay);

        let ui4 = Rc::clone(ui);
        let id4 = id.clone();
        let update_btn = action_button(
            ui,
            &tr("mods.update"),
            false,
            false,
            true,
            None,
            Rc::new(move || op_update(&ui4, &id4, enabled)),
        );
        row.append(&update_btn.overlay);

        let spacer = Box::new(Orientation::Horizontal, 0);
        spacer.set_hexpand(true);
        row.append(&spacer);

        let armed = ui.remove_armed_id.borrow().as_str() == id.as_str();
        let ui5 = Rc::clone(ui);
        let id5 = id.clone();
        let remove_text = if armed {
            tr("mods.confirm_remove")
        } else {
            tr("mods.remove")
        };
        let remove_btn = action_button(
            ui,
            &remove_text,
            false,
            true,
            true,
            None,
            Rc::new(move || {
                if *ui5.remove_armed_id.borrow() != id5 {
                    *ui5.remove_armed_id.borrow_mut() = id5.clone();
                    rebuild_all(&ui5);
                    return;
                }
                op_remove(&ui5, &id5, enabled);
                *ui5.remove_armed_id.borrow_mut() = String::new();
            }),
        );
        row.append(&remove_btn.overlay);
        box_.append(&row);
    }
}

/// `Qt.openUrlExternally` ActionButton (MetaRow trailing Open).
pub(super) fn open_link_button(ui: &Rc<ModsUi>, url: &str) -> StyledRect {
    let url2 = url.to_string();
    action_button(
        ui,
        &tr("mods.open_link"),
        false,
        false,
        true,
        None,
        Rc::new(move || {
            let _ = crate::shared::app_launch::open_uri(&url2);
        }),
    )
}
