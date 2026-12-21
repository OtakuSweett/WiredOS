//! Panel izquierdo: search input, lista de notas, filas, opciones y contenedores de acción.

use super::*;

/// Cairo rounded-rect fill (shared with `SystemPanel`'s checkbox convention).
pub(super) fn rounded_rect_fill(
    cr: &gtk4::cairo::Context,
    w: f64,
    h: f64,
    radius: f64,
    rgb: (f64, f64, f64),
    opacity: f64,
) {
    let r = radius.clamp(0.0, (w.min(h)) / 2.0);
    cr.set_source_rgba(rgb.0, rgb.1, rgb.2, opacity);
    let d = std::f64::consts::PI / 180.0;
    cr.new_sub_path();
    cr.arc(w - r, r, r, -90.0 * d, 0.0 * d);
    cr.arc(w - r, h - r, r, 0.0 * d, 90.0 * d);
    cr.arc(r, h - r, r, 90.0 * d, 180.0 * d);
    cr.arc(r, r, r, 180.0 * d, 270.0 * d);
    cr.close_path();
    let _ = cr.fill();
}

/// `pane` variant h48 radius(4); inner row margins 8 spacing 8: the prefix
/// pill (32×32 `primary` radius(-4), icon 18px `srItem("primary")`) then the
/// text entry (theme font, `overBackground`, `outline` placeholder).
pub(super) fn build_search_input(ui: &Rc<NotesUi>) -> (StyledRect, Entry) {
    let rect = StyledRect::new("pane");
    rect.set_radius(if styling_radius(4) > 0.0 {
        f64::from(SEARCH_INPUT_HEIGHT) * 0.5
    } else {
        0.0
    });
    rect.overlay.set_size_request(-1, SEARCH_INPUT_HEIGHT);
    rect.overlay.set_hexpand(true);
    rect.overlay.set_valign(gtk4::Align::Start);

    let row = Box::new(Orientation::Horizontal, PANEL_SPACING);
    row.set_margin_start(8);
    row.set_margin_end(8);
    row.set_margin_top(8);
    row.set_margin_bottom(8);

    let prefix = StyledRect::new("primary");
    prefix.set_radius(if styling_radius(0) > 0.0 {
        f64::from(PREFIX_PILL_SIZE) * 0.5
    } else {
        0.0
    });
    prefix
        .overlay
        .set_size_request(PREFIX_PILL_SIZE, PREFIX_PILL_SIZE);
    prefix.overlay.set_valign(gtk4::Align::Center);
    let icon = text_label(
        &ui.prefix_icon,
        PHOSPHOR_FAMILY,
        18,
        None,
        &theme_common::sr_item("primary"),
    );
    icon.set_halign(gtk4::Align::Center);
    icon.set_valign(gtk4::Align::Center);
    prefix.set_child(&icon);
    row.append(&prefix.overlay);

    let entry = Entry::new();
    entry.set_hexpand(true);
    entry.set_valign(gtk4::Align::Center);
    gtk4::prelude::EditableExt::set_alignment(&entry, 0.0);
    entry.set_has_frame(false);
    entry.add_css_class("nt-search");
    entry.set_placeholder_text(Some(&crate::shell::i18n::t("notes.search")));
    row.append(&entry);

    rect.set_child(&row);
    (rect, entry)
}

/// (`notesModel`); the GTK twin clears the container and re-appends one row
/// per filtered entry, which keeps the delegate modes (delete / rename /
/// expand) in sync with the state machine without incremental diffing.
pub(super) fn rebuild_list(ui: &Rc<NotesUi>) {
    let Some(list_box) = ui.list_box.borrow().as_ref().cloned() else {
        return;
    };
    while let Some(child) = list_box.first_child() {
        list_box.remove(&child);
    }

    let selected = ui.selected_index.get();
    let expanded = ui.expanded_item_index.get();
    let delete_mode = ui.delete_mode.get();
    let rename_mode = ui.rename_mode.get();
    let note_to_delete = ui.note_to_delete.borrow().clone();
    let note_to_rename = ui.note_to_rename.borrow().clone();

    let notes = ui.filtered_notes.borrow();
    for (index, note) in notes.iter().enumerate() {
        let row = note_row(
            ui,
            index,
            note,
            selected == index as i32,
            expanded == index as i32,
            delete_mode && note.id == note_to_delete,
            rename_mode && note.id == note_to_rename,
        );
        list_box.append(&row);
    }
}

/// 48+4+36n+8 when expanded); the GTK twin wraps the row column in a
/// `row_bg` StyledRect shown only for the selected row. The delete action
/// which covers only the top 48px), the rename container over the top-right
pub(super) fn note_row(
    ui: &Rc<NotesUi>,
    index: usize,
    note: &NoteEntry,
    is_selected: bool,
    is_expanded: bool,
    is_in_delete: bool,
    is_in_rename: bool,
) -> gtk4::Overlay {
    let overlay = gtk4::Overlay::new();
    overlay.set_vexpand(false);
    overlay.set_valign(gtk4::Align::Start);

    // secondary, expanded+selected→pane, else primary; visible only for the
    // selected row.
    let highlight_variant = if is_in_delete {
        "error"
    } else if is_in_rename {
        "secondary"
    } else if is_expanded && is_selected {
        "pane"
    } else {
        "primary"
    };
    let row_bg = StyledRect::new(if is_selected {
        highlight_variant
    } else {
        "transparent"
    });
    row_bg.set_radius(if styling_radius(4) > 0.0 {
        f64::from(ROW_HEIGHT) * 0.5
    } else {
        0.0
    });
    row_bg.overlay.set_hexpand(true);

    let column = Box::new(Orientation::Vertical, 0);
    column.set_hexpand(true);

    // height 32, spacing 8; rightMargin 84 in rename mode. ──
    let content = Box::new(Orientation::Horizontal, 8);
    content.set_margin_start(8);
    content.set_margin_end(if is_in_rename { 84 } else { 8 });
    content.set_margin_top(8);
    content.set_margin_bottom(8);
    content.set_size_request(-1, 32);
    content.set_hexpand(true);

    let text_color = if is_in_delete {
        theme_common::sr_item("error")
    } else if is_expanded {
        theme_common::sr_item("pane")
    } else if is_selected {
        theme_common::sr_item("primary")
    } else {
        theme_common::resolve_color("overSurface")
    };

    let icon_variant = if is_in_delete {
        "overerror"
    } else if is_in_rename {
        "oversecondary"
    } else if is_selected {
        "overprimary"
    } else if note.is_create_button {
        "primary"
    } else {
        "common"
    };
    let icon_rect = StyledRect::new(icon_variant);
    icon_rect.set_radius(if styling_radius(0) > 0.0 {
        f64::from(PREFIX_PILL_SIZE) * 0.5
    } else {
        0.0
    });
    icon_rect.overlay.set_size_request(32, 32);
    icon_rect.overlay.set_valign(gtk4::Align::Center);
    let glyph = if is_in_delete {
        icons::ALERT
    } else if is_in_rename {
        icons::EDIT
    } else if note.is_create_button {
        icons::PLUS
    } else if note.is_markdown {
        icons::MARKDOWN
    } else {
        icons::FILE
    };
    let icon_label = text_label(glyph, PHOSPHOR_FAMILY, 16, None, &icon_rect.item_color());
    icon_label.set_halign(gtk4::Align::Center);
    icon_label.set_valign(gtk4::Align::Center);
    icon_rect.set_child(&icon_label);
    content.append(&icon_rect.overlay);

    let text_column = Box::new(Orientation::Vertical, 2);
    text_column.set_hexpand(true);
    text_column.set_valign(gtk4::Align::Center);

    if is_in_rename {
        // background, selectByMouse; Enter confirm / Escape cancel /
        // Left-Right move the action-button highlight (NOT the text cursor).
        let entry = Entry::new();
        entry.add_css_class("nt-rename");
        entry.set_has_frame(false);
        entry.set_text(&ui.new_note_name.borrow());
        entry.set_hexpand(true);
        {
            let ui = Rc::clone(ui);
            let ui_activate = Rc::clone(&ui);
            entry.connect_changed(move |e| {
                let text = e.text().to_string();
                if let Ok(mut cur) = ui.new_note_name.try_borrow_mut() {
                    *cur = text;
                } else {
                    // Re-entrant borrow: defer one idle tick (never panic).
                    let ui_retry = Rc::clone(&ui);
                    glib::idle_add_local_once(move || {
                        if let Ok(mut cur) = ui_retry.new_note_name.try_borrow_mut() {
                            *cur = text;
                        }
                    });
                }
            });
            entry.connect_activate(move |_| confirm_rename_note(&ui_activate));
        }
        {
            let key = EventControllerKey::new();
            let ui = Rc::clone(ui);
            key.connect_key_pressed(move |_, keyval, _, _| {
                match keyval {
                    gdk::Key::Return | gdk::Key::KP_Enter => {
                        confirm_rename_note(&ui);
                        glib::Propagation::Stop
                    }
                    gdk::Key::Escape => {
                        cancel_rename_mode(&ui);
                        glib::Propagation::Stop
                    }
                    gdk::Key::Left | gdk::Key::Right => {
                        // In-place highlight move — rebuilding would destroy
                        let target = if keyval == gdk::Key::Left { 0 } else { 1 };
                        if let Some(setter) = ui.rename_setter.borrow().as_ref() {
                            setter(target);
                        }
                        glib::Propagation::Stop
                    }
                    _ => glib::Propagation::Proceed,
                }
            });
            entry.add_controller(key);
        }
        text_column.append(&entry);
        entry.grab_focus();
        entry.select_region(0, -1);
    } else {
        let display_text = if is_in_delete {
            let title = &note.title;
            let truncated: String = title.chars().take(20).collect();
            let suffix = if title.chars().count() > 20 {
                "..."
            } else {
                ""
            };
            format!("Delete \"{truncated}{suffix}\"?")
        } else if note.title.is_empty() {
            "Untitled".to_string()
        } else {
            note.title.clone()
        };
        let bold = is_in_delete || is_selected;
        let title_label = text_label(
            &display_text,
            &ui_font(),
            font_size(0),
            if bold { Some(700) } else { None },
            &text_color,
        );
        title_label.set_halign(gtk4::Align::Start);
        title_label.set_ellipsize(pango::EllipsizeMode::End);
        text_column.append(&title_label);
    }

    // rename mode; `Qt.rgba(textColor, 0.6)`, fontSize-2, elide right.
    if !note.is_create_button && !note.modified.is_empty() && !is_in_rename {
        let ts_color = with_alpha(&text_color, 0.6);
        let ts = text_label(
            &format_timestamp(&note.modified),
            &ui_font(),
            font_size(-2),
            None,
            &ts_color,
        );
        ts.set_halign(gtk4::Align::Start);
        ts.set_ellipsize(pango::EllipsizeMode::End);
        ts.set_single_line_mode(true);
        text_column.append(&ts);
    }

    content.append(&text_column);
    column.append(&content);

    // (background colour, margins 8/8/bottom 8, h36 per option). ──
    if is_expanded && !is_in_delete && !is_in_rename {
        let spacer = Box::new(Orientation::Horizontal, 0);
        spacer.set_size_request(-1, 4);
        column.append(&spacer);

        let option_count = if note.is_create_button { 2 } else { 3 };
        let options = Box::new(Orientation::Vertical, 0);
        options.add_css_class("nt-options");
        options.set_size_request(-1, 36 * option_count);
        options.set_margin_start(8);
        options.set_margin_end(8);
        options.set_margin_bottom(8);
        options.set_hexpand(true);

        let selected_option = ui.selected_option_index.get();
        for (opt_index, (label_key, glyph, color_token)) in
            note_options(note).into_iter().enumerate()
        {
            let row = option_row(
                ui,
                label_key,
                glyph,
                color_token,
                selected_option == opt_index as i32,
                index,
                opt_index,
            );
            options.append(&row.overlay);
        }
        column.append(&options);
    }

    row_bg.set_child(&column);
    overlay.set_child(Some(&row_bg.overlay));

    // the 48px head (mouseArea right + verticalCenter, rightMargin 8). In
    // delete mode the row is never expanded, so centring on the overlay is
    // equivalent. ──
    if is_in_delete {
        let ui2 = Rc::clone(ui);
        let ui3 = Rc::clone(&ui2);
        let actions = action_container(
            ui,
            ui.delete_button_index.get(),
            false,
            Rc::new(move || cancel_delete_mode(&ui2)),
            Rc::new(move || confirm_delete_note(&ui3)),
        );
        actions.set_halign(gtk4::Align::End);
        actions.set_valign(gtk4::Align::Center);
        actions.set_margin_end(8);
        overlay.add_overlay(&actions);
    }

    // (anchors.right/top, rightMargin 8, topMargin 8). ──
    if is_in_rename {
        let ui2 = Rc::clone(ui);
        let ui3 = Rc::clone(&ui2);
        let actions = action_container(
            ui,
            ui.rename_button_index.get(),
            true,
            Rc::new(move || cancel_rename_mode(&ui2)),
            Rc::new(move || confirm_rename_note(&ui3)),
        );
        actions.set_halign(gtk4::Align::End);
        actions.set_valign(gtk4::Align::Start);
        actions.set_margin_end(8);
        actions.set_margin_top(8);
        overlay.add_overlay(&actions);
    }

    // both scoped to the 48px head (`mouseArea` covers only the top 48px,
    // mouseArea is disabled in delete/rename mode.
    {
        let motion = EventControllerMotion::new();
        let ui = Rc::clone(ui);
        motion.connect_enter(move |_, _, _| {
            if !ui.delete_mode.get() && !ui.rename_mode.get() && ui.expanded_item_index.get() == -1
            {
                set_selected_index(&ui, index as i32);
            }
        });
        content.add_controller(motion);
    }
    {
        let gesture = gtk4::GestureClick::new();
        gesture.set_button(0);
        let ui = Rc::clone(ui);
        gesture.connect_released(move |g, _, _, _| {
            if g.current_button() == gdk::BUTTON_PRIMARY {
                handle_primary_click(&ui, index);
            } else if g.current_button() == gdk::BUTTON_SECONDARY {
                handle_secondary_click(&ui, index);
            }
        });
        content.add_controller(gesture);
    }

    overlay
}

/// `(i18n key, glyph, srItem colour token)`.
pub(super) fn note_options(note: &NoteEntry) -> Vec<(&'static str, &'static str, &'static str)> {
    if note.is_create_button {
        vec![
            ("notes.rich_text", icons::FILE, "primary"),
            ("notes.markdown", icons::MARKDOWN, "secondary"),
        ]
    } else {
        vec![
            ("common.edit", icons::EDIT, "primary"),
            ("common.rename", icons::EDIT, "secondary"),
            ("common.delete", icons::TRASH, "error"),
        ]
    }
}

/// 1898-1985): icon 14px bold + label, colour `srItem(token)` when current
/// else `overSurface`, label bold when current.
pub(super) fn option_row(
    ui: &Rc<NotesUi>,
    label_key: &str,
    glyph: &str,
    color_token: &str,
    is_current: bool,
    note_index: usize,
    option_index: usize,
) -> StyledRect {
    let variant = match color_token {
        "error" => "error",
        "secondary" => "secondary",
        _ => "primary",
    };
    let rect = StyledRect::new(if is_current { variant } else { "transparent" });
    rect.set_radius(styling_radius(0));
    rect.overlay.set_size_request(-1, 36);
    rect.overlay.set_hexpand(true);

    let row = Box::new(Orientation::Horizontal, 8);
    row.set_margin_start(8);
    row.set_margin_end(8);
    row.set_margin_top(8);
    row.set_margin_bottom(8);

    let icon_color = if is_current {
        theme_common::sr_item(color_token)
    } else {
        theme_common::resolve_color("overSurface")
    };
    let icon = text_label(glyph, PHOSPHOR_FAMILY, 14, Some(700), &icon_color);
    icon.set_valign(gtk4::Align::Center);
    row.append(&icon);

    let label = text_label(
        &crate::shell::i18n::t(label_key),
        &ui_font(),
        font_size(0),
        if is_current { Some(700) } else { None },
        &icon_color,
    );
    label.set_halign(gtk4::Align::Start);
    label.set_hexpand(true);
    label.set_ellipsize(pango::EllipsizeMode::End);
    row.append(&label);

    rect.set_child(&row);

    {
        let gesture = gtk4::GestureClick::new();
        gesture.set_button(gdk::BUTTON_PRIMARY);
        let ui = Rc::clone(ui);
        gesture.connect_pressed(move |g, _, _, _| {
            g.set_state(gtk4::EventSequenceState::Claimed);
            execute_option(&ui, note_index, option_index);
        });
        rect.overlay.add_controller(gesture);
    }
    {
        let motion = EventControllerMotion::new();
        let ui = Rc::clone(ui);
        motion.connect_enter(move |_, _, _| {
            if ui.selected_option_index.get() != option_index as i32 {
                ui.selected_option_index.set(option_index as i32);
                rebuild_list(&ui);
            }
        });
        rect.overlay.add_controller(motion);
    }
    rect
}

/// a 28×28 highlight that follows the active button (`x = idx*36+2`,
/// `y = 2`) plus the cancel/accept glyph pair (32×32 each, spacing 4,
/// radius 6). Glyph colour depends only on `isHighlighted`; hover moves the
/// registered so Left/Right keys never rebuild the focused row.
pub(super) fn action_container(
    ui: &Rc<NotesUi>,
    active_button: i32,
    is_rename: bool,
    on_cancel: Rc<dyn Fn()>,
    on_confirm: Rc<dyn Fn()>,
) -> gtk4::Overlay {
    let container = gtk4::Overlay::new();
    container.set_size_request(68, 32);

    // Highlight base (deleteHighlight / renameHighlight), radius(-4).
    let highlight = StyledRect::new(if is_rename {
        "oversecondary"
    } else {
        "overerror"
    });
    highlight.set_radius(styling_radius(-4));
    highlight.overlay.set_size_request(28, 28);
    highlight.overlay.set_halign(gtk4::Align::Start);
    highlight.overlay.set_valign(gtk4::Align::Start);
    highlight.overlay.set_margin_start(active_button * 36 + 2);
    highlight.overlay.set_margin_top(2);
    container.set_child(Some(&highlight.overlay));

    // Button row (actionButtons / renameActionButtons).
    let buttons = Box::new(Orientation::Horizontal, 4);
    buttons.set_halign(gtk4::Align::Fill);
    buttons.set_valign(gtk4::Align::Fill);
    let mut glyph_labels: Vec<Label> = Vec::with_capacity(2);
    let glyph_texts: [&str; 2] = [icons::CANCEL, icons::ACCEPT];
    let mut clicks: [Option<Rc<dyn Fn()>>; 2] = [None, None];
    for (idx, on_click) in [(0usize, on_cancel), (1usize, on_confirm)] {
        let highlighted = active_button == idx as i32;
        let color = if is_rename {
            if highlighted {
                theme_common::resolve_color("overSecondaryContainer")
            } else {
                theme_common::resolve_color("overSecondary")
            }
        } else if highlighted {
            theme_common::resolve_color("overErrorContainer")
        } else {
            theme_common::resolve_color("overError")
        };
        let btn = StyledRect::new("transparent");
        btn.set_radius(6.0);
        btn.overlay.set_size_request(32, 32);
        let glyph_label = text_label(glyph_texts[idx], PHOSPHOR_FAMILY, 14, None, &color);
        glyph_label.set_halign(gtk4::Align::Center);
        glyph_label.set_valign(gtk4::Align::Center);
        btn.set_child(&glyph_label);
        glyph_labels.push(glyph_label);
        // Clone before the move so the gesture below never has to re-read
        // `clicks[idx]` (no expect() needed).
        let click = on_click.clone();
        clicks[idx] = Some(on_click);
        buttons.append(&btn.overlay);

        {
            let gesture = gtk4::GestureClick::new();
            gesture.connect_released(move |g, _, _, _| {
                if g.current_button() == gdk::BUTTON_PRIMARY {
                    click();
                }
            });
            btn.overlay.add_controller(gesture);
        }
        // the in-place setter (no rebuild — the focused entry must survive);
        // delete mode rebuilds (no focused widget to preserve).
        {
            let hover = Rc::new(Cell::new(false));
            let hover_c = Rc::clone(&hover);
            let ui = Rc::clone(ui);
            let is_rename_cell = is_rename;
            let sync: Rc<dyn Fn()> = Rc::new(move || {
                if !hover_c.get() {
                    return;
                }
                let current = if is_rename_cell {
                    ui.rename_button_index.get()
                } else {
                    ui.delete_button_index.get()
                };
                if current == idx as i32 {
                    return;
                }
                if is_rename_cell {
                    if let Some(setter) = ui.rename_setter.borrow().as_ref() {
                        setter(idx as i32);
                    }
                } else {
                    ui.delete_button_index.set(idx as i32);
                    rebuild_list(&ui);
                }
            });
            add_motion_hover(&btn, &hover, &sync);
        }
    }
    container.add_overlay(&buttons);

    // Register the rename in-place setter (highlight position + glyph
    // colours), consumed by the rename entry keys and the root key handler.
    if is_rename {
        let highlight_overlay = highlight.overlay.clone();
        let ui2 = Rc::clone(ui);
        let labels = glyph_labels;
        let texts = glyph_texts;
        let setter: Rc<dyn Fn(i32)> = Rc::new(move |idx_new| {
            ui2.rename_button_index.set(idx_new);
            highlight_overlay.set_margin_start(idx_new * 36 + 2);
            for (i, glyph_label) in labels.iter().enumerate() {
                let color = if idx_new == i as i32 {
                    theme_common::resolve_color("overSecondaryContainer")
                } else {
                    theme_common::resolve_color("overSecondary")
                };
                glyph_label.set_markup(&markup(texts[i], PHOSPHOR_FAMILY, 14, None, &color));
            }
        });
        *ui.rename_setter.borrow_mut() = Some(setter);
    }

    container
}
