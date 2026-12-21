//! `form_entry` / `layout_tag` / popover de acciones. Builder 1:1 cohesivo
//! (prehispano de cohesión documentado: precedente `bar_popup` 981L).

use super::*;

/// `editContainer` (:800-1789) — scroller → titlebar + form column.
pub(super) fn build_edit_view(ui: &Rc<BindsUi>) -> Box {
    let container = Box::new(Orientation::Vertical, 0);
    container.set_hexpand(true);
    container.set_vexpand(true);

    // `editFlickable` (:843-848) — StopAtBounds ≡ GTK default; the titlebar
    // and form are `contentWidth`-capped, so the scroller applies the cap.
    let scroller = ScrolledWindow::new();
    scroller.set_policy(gtk4::PolicyType::Never, gtk4::PolicyType::Automatic);
    scroller.set_hexpand(true);
    scroller.set_vexpand(true);
    scroller.set_max_content_width(ui.max_content_width.get());
    container.append(&scroller);

    let edit_col = Box::new(Orientation::Vertical, 8);
    edit_col.set_hexpand(true);
    scroller.set_child(Some(&edit_col));

    let is_wiredos = ui.editing_wiredos.get();
    let is_creating_new = ui.creating_new.get();
    let keys = ui.edit_keys.borrow().clone();
    let actions = ui.edit_actions.borrow().clone();

    // ── Titlebar (:860-1037) ──
    let titlebar = Box::new(Orientation::Horizontal, 8);
    titlebar.set_size_request(-1, 36);

    let back = {
        let ui = Rc::clone(ui);
        pill_button(
            (36, 36),
            -2,
            Some((icons::CARET_LEFT, 16.0)),
            None,
            PillVariant::CommonFocus,
            "",
            0,
            0,
            None,
            Rc::new(move || close_edit(&ui)),
        )
    };
    titlebar.append(&back.overlay);

    let title = markup_label(
        if is_creating_new {
            "New Keybind"
        } else {
            "Edit Keybind"
        },
        font_size(0),
        Some(500),
        &ThemePalette::load().over_background,
    );
    title.set_hexpand(true);
    title.set_halign(gtk4::Align::Start);
    titlebar.append(&title);

    // Delete (existing custom binds only, :901-930).
    if !is_wiredos && !is_creating_new {
        let delete = {
            let ui = Rc::clone(ui);
            pill_button(
                (36, 36),
                -2,
                Some((icons::TRASH, 16.0)),
                None,
                PillVariant::CommonFocus,
                &ThemePalette::load().error,
                0,
                0,
                Some(&crate::shell::i18n::t("binds.delete_keybind")),
                Rc::new(move || delete_bind(&ui)),
            )
        };
        titlebar.append(&delete.overlay);
    }

    // Reset (WiredOS binds only, :932-996) — Pressable variant.
    if is_wiredos {
        let reset = {
            let ui = Rc::clone(ui);
            pill_button(
                (-1, 36),
                -2,
                Some((icons::ARROW_COUNTER_CLOCKWISE, 14.0)),
                Some((
                    &crate::shell::i18n::t("common.reset_default"),
                    font_size(0),
                    Some(500),
                )),
                PillVariant::Pressable,
                "",
                12,
                6,
                None,
                Rc::new(move || reset_wiredos_bind(&ui)),
            )
        };
        titlebar.append(&reset.overlay);
    }

    // Save (:998-1036) — Primary variant.
    let save = {
        let ui = Rc::clone(ui);
        pill_button(
            (-1, 36),
            -2,
            Some((icons::ACCEPT, 14.0)),
            Some((
                &crate::shell::i18n::t("common.save"),
                font_size(0),
                Some(500),
            )),
            PillVariant::Primary,
            "",
            12,
            6,
            None,
            Rc::new(move || save_edit(&ui)),
        )
    };
    titlebar.append(&save.overlay);
    edit_col.append(&titlebar);

    // ── Form column (:1045-1787, spacing 16) ──
    let form = Box::new(Orientation::Vertical, 16);
    form.set_hexpand(true);
    edit_col.append(&form);

    // Custom name input (:1051-1096, custom binds only).
    if !is_wiredos {
        let name_col = Box::new(Orientation::Vertical, 8);
        let name_label = markup_label(
            &crate::shell::i18n::t("binds.name_optional"),
            font_size(-1),
            Some(500),
            &ThemePalette::load().over_surface_variant,
        );
        name_label.set_halign(gtk4::Align::Start);
        name_col.append(&name_label);
        let name_entry = form_entry(
            ui,
            &crate::shell::i18n::t("binds.keybind_name_placeholder"),
            &ui.edit_name.borrow().clone(),
            false,
            Rc::new(move |ui: &Rc<BindsUi>, text: String| {
                if let Ok(mut cur) = ui.edit_name.try_borrow_mut() {
                    *cur = text;
                } else {
                    // Re-entrant borrow: defer one idle tick (never panic).
                    let ui2 = Rc::clone(ui);
                    let t = text.clone();
                    glib::idle_add_local_once(move || {
                        if let Ok(mut cur) = ui2.edit_name.try_borrow_mut() {
                            *cur = t;
                        }
                    });
                }
            }),
        );
        name_col.append(&name_entry.overlay);
        form.append(&name_col);
    } else {
        // WiredOS bind name/info (:1098-1106).
        let name = markup_label(
            &ui.edit_bind_name.borrow().clone(),
            font_size(1),
            Some(500),
            &ThemePalette::load().over_background,
        );
        name.set_halign(gtk4::Align::Start);
        form.append(&name);
    }

    // Preview (:1108-1137) — all keys of the bind.
    let preview_rect = StyledRect::new("common");
    preview_rect.set_radius(styling_radius(-2));
    preview_rect.overlay.set_size_request(-1, 56);
    let preview_label = markup_label(
        &preview_keys_text(&keys),
        font_size(if keys.len() > 2 { 0 } else { 2 }),
        Some(700),
        &ThemePalette::load().sr_item("overprimary"),
    );
    preview_label.set_halign(gtk4::Align::Center);
    preview_label.set_justify(gtk4::Justification::Center);
    preview_label.set_ellipsize(pango::EllipsizeMode::End);
    preview_label.set_margin_start(12);
    preview_label.set_margin_end(12);
    preview_label.set_vexpand(true);
    preview_rect.set_child(&preview_label);
    *ui.preview_label.borrow_mut() = Some(preview_label.clone());
    form.append(&preview_rect.overlay);

    // ── KEYS section (:1142-1373) ──
    let keys_section = Box::new(Orientation::Vertical, 8);
    form.append(&keys_section);

    // Header row with pager (:1147-1292).
    let keys_header = Box::new(Orientation::Horizontal, 8);
    let keys_title = markup_label(
        &crate::shell::i18n::t("binds.key_combination"),
        font_size(-1),
        Some(500),
        &ThemePalette::load().over_surface_variant,
    );
    keys_title.set_hexpand(true);
    keys_title.set_halign(gtk4::Align::Start);
    keys_header.append(&keys_title);

    if keys.len() > 1 {
        let indicator = markup_label(
            &format!("{} / {}", ui.current_key_page.get() + 1, keys.len()),
            font_size(-1),
            None,
            &ThemePalette::load().over_surface_variant,
        );
        keys_header.append(&indicator);
    }
    if keys.len() > 1 && !is_wiredos {
        let remove_key = {
            let ui = Rc::clone(ui);
            pill_button(
                (28, 28),
                -4,
                Some((icons::TRASH, 12.0)),
                None,
                PillVariant::CommonFocus,
                &ThemePalette::load().error,
                0,
                0,
                Some("Remove this key"),
                Rc::new(move || remove_key_page(&ui)),
            )
        };
        keys_header.append(&remove_key.overlay);
    }
    if keys.len() > 1 {
        // Prev (:1200-1229) — dimmed 0.3 at page 0.
        let prev = {
            let ui = Rc::clone(ui);
            pill_button(
                (28, 28),
                -4,
                Some((icons::CARET_LEFT, 12.0)),
                None,
                PillVariant::CommonFocus,
                "",
                0,
                0,
                None,
                Rc::new(move || {
                    let page = ui.current_key_page.get();
                    if page > 0 {
                        ui.current_key_page.set(page - 1);
                        rebuild_edit_view(&ui);
                    }
                }),
            )
        };
        if ui.current_key_page.get() == 0 {
            prev.overlay.set_opacity(0.3);
        }
        keys_header.append(&prev.overlay);

        // Next (:1231-1260) — dimmed 0.3 at the last page.
        let next = {
            let ui = Rc::clone(ui);
            pill_button(
                (28, 28),
                -4,
                Some((icons::CARET_RIGHT, 12.0)),
                None,
                PillVariant::CommonFocus,
                "",
                0,
                0,
                None,
                Rc::new(move || {
                    let page = ui.current_key_page.get();
                    let len = ui.edit_keys.borrow().len();
                    if page + 1 < len {
                        ui.current_key_page.set(page + 1);
                        rebuild_edit_view(&ui);
                    }
                }),
            )
        };
        if ui.current_key_page.get() + 1 >= keys.len() {
            next.overlay.set_opacity(0.3);
        }
        keys_header.append(&next.overlay);
    }
    if !is_wiredos {
        let add_key = {
            let ui = Rc::clone(ui);
            pill_button(
                (28, 28),
                -4,
                Some((icons::PLUS, 12.0)),
                None,
                PillVariant::Primary,
                "",
                0,
                0,
                Some(&crate::shell::i18n::t("binds.add_key")),
                Rc::new(move || add_key_page(&ui)),
            )
        };
        keys_header.append(&add_key.overlay);
    }
    keys_section.append(&keys_header);

    // Modifiers Flow (:1294-1335): SUPER/SHIFT/CTRL/ALT tags h40.
    let mods_row = Box::new(Orientation::Horizontal, 8);
    for modifier in ["SUPER", "SHIFT", "CTRL", "ALT"] {
        let selected = has_modifier(ui, modifier);
        let tag = {
            let ui = Rc::clone(ui);
            pill_button(
                (-1, 40),
                -2,
                None,
                Some((
                    modifier,
                    font_size(0),
                    Some(if selected { 700 } else { 400 }),
                )),
                if selected {
                    PillVariant::StaticPrimary
                } else {
                    PillVariant::CommonFocus
                },
                "",
                16,
                0,
                None,
                Rc::new(move || toggle_modifier(&ui, modifier)),
            )
        };
        mods_row.append(&tag.overlay);
    }
    keys_section.append(&mods_row);

    // Key input (:1337-1372).
    let current_key = keys
        .get(ui.current_key_page.get())
        .and_then(|k| k.get("key"))
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let key_entry = form_entry(
        ui,
        &crate::shell::i18n::t("binds.key_placeholder"),
        &current_key,
        false,
        Rc::new(move |ui: &Rc<BindsUi>, text: String| {
            if !update_current_key(ui, &text) {
                // Re-entrant borrow: defer one idle tick (never panic).
                let ui2 = Rc::clone(ui);
                let t = text.clone();
                glib::idle_add_local_once(move || {
                    update_current_key(&ui2, &t);
                });
            }
        }),
    );
    keys_section.append(&key_entry.overlay);

    // ── ACTIONS section (:1378-1677) ──
    let actions_section = Box::new(Orientation::Vertical, 8);
    form.append(&actions_section);

    // Header row with pager (:1384-1529) — pager controls only for custom
    // multi-action binds; WiredOS keeps a single action.
    let actions_header = Box::new(Orientation::Horizontal, 8);
    let actions_title = markup_label(
        &crate::shell::i18n::t("binds.action"),
        font_size(-1),
        Some(500),
        &ThemePalette::load().over_surface_variant,
    );
    actions_title.set_hexpand(true);
    actions_title.set_halign(gtk4::Align::Start);
    actions_header.append(&actions_title);

    if actions.len() > 1 && !is_wiredos {
        let indicator = markup_label(
            &format!("{} / {}", ui.current_action_page.get() + 1, actions.len()),
            font_size(-1),
            None,
            &ThemePalette::load().over_surface_variant,
        );
        actions_header.append(&indicator);

        let remove_action = {
            let ui = Rc::clone(ui);
            pill_button(
                (28, 28),
                -4,
                Some((icons::TRASH, 12.0)),
                None,
                PillVariant::CommonFocus,
                &ThemePalette::load().error,
                0,
                0,
                Some("Remove this action"),
                Rc::new(move || remove_action_page(&ui)),
            )
        };
        actions_header.append(&remove_action.overlay);

        let prev_action = {
            let ui = Rc::clone(ui);
            pill_button(
                (28, 28),
                -4,
                Some((icons::CARET_LEFT, 12.0)),
                None,
                PillVariant::CommonFocus,
                "",
                0,
                0,
                None,
                Rc::new(move || {
                    let page = ui.current_action_page.get();
                    if page > 0 {
                        ui.current_action_page.set(page - 1);
                        rebuild_edit_view(&ui);
                    }
                }),
            )
        };
        if ui.current_action_page.get() == 0 {
            prev_action.overlay.set_opacity(0.3);
        }
        actions_header.append(&prev_action.overlay);

        let next_action = {
            let ui = Rc::clone(ui);
            pill_button(
                (28, 28),
                -4,
                Some((icons::CARET_RIGHT, 12.0)),
                None,
                PillVariant::CommonFocus,
                "",
                0,
                0,
                None,
                Rc::new(move || {
                    let page = ui.current_action_page.get();
                    let len = ui.edit_actions.borrow().len();
                    if page + 1 < len {
                        ui.current_action_page.set(page + 1);
                        rebuild_edit_view(&ui);
                    }
                }),
            )
        };
        if ui.current_action_page.get() + 1 >= actions.len() {
            next_action.overlay.set_opacity(0.3);
        }
        actions_header.append(&next_action.overlay);
    }
    if !is_wiredos {
        let add_action = {
            let ui = Rc::clone(ui);
            pill_button(
                (28, 28),
                -4,
                Some((icons::PLUS, 12.0)),
                None,
                PillVariant::Primary,
                "",
                0,
                0,
                Some(&crate::shell::i18n::t("binds.add_action")),
                Rc::new(move || add_action_page(&ui)),
            )
        };
        actions_header.append(&add_action.overlay);
    }
    actions_section.append(&actions_header);

    // (redundant header); reproduced faithfully.
    let actions_title_2 = markup_label(
        &crate::shell::i18n::t("binds.action"),
        font_size(-1),
        Some(500),
        &ThemePalette::load().over_surface_variant,
    );
    actions_title_2.set_halign(gtk4::Align::Start);
    actions_section.append(&actions_title_2);

    // Action dropdown (:1539-1582).
    let action_id = current_action_id(ui);
    let options = action_options_for(&action_id);
    let opt_refs: Vec<(&str, &str, &str)> = options
        .iter()
        .map(|(id, l, c)| (id.as_str(), l.as_str(), c.as_str()))
        .collect();
    let dropdown_label = action_label_for(&opt_refs, &action_id);
    let dropdown = StyledRect::new("common");
    dropdown.set_radius(styling_radius(-2));
    dropdown.overlay.set_size_request(-1, 44);
    let dropdown_row = Box::new(Orientation::Horizontal, 8);
    dropdown_row.set_margin_start(12);
    dropdown_row.set_margin_end(12);
    let dropdown_text = markup_label(
        &dropdown_label,
        font_size(0),
        None,
        &ThemePalette::load().over_background,
    );
    dropdown_text.set_hexpand(true);
    dropdown_text.set_halign(gtk4::Align::Start);
    dropdown_text.set_ellipsize(pango::EllipsizeMode::End);
    dropdown_row.append(&dropdown_text);
    let caret = phosphor_icon(
        icons::CARET_DOWN,
        14.0,
        18,
        18,
        Rc::new(RefCell::new(ThemePalette::load().over_surface_variant)),
    );
    caret.set_valign(gtk4::Align::Center);
    dropdown_row.append(&caret);
    dropdown.set_child(&dropdown_row);
    {
        let hover = Rc::new(Cell::new(false));
        let rect_c = dropdown.clone();
        let hover_c = Rc::clone(&hover);
        let sync: Rc<dyn Fn()> = Rc::new(move || {
            rect_c.set_variant(if hover_c.get() { "focus" } else { "common" });
            rect_c.set_radius(styling_radius(-2));
            rect_c.overlay.queue_draw();
        });
        add_motion_hover(&dropdown, &hover, &sync);
        let gesture = GestureClick::new();
        let ui = Rc::clone(ui);
        let dropdown_c = dropdown.clone();
        gesture.connect_released(move |g, _, _, _| {
            if g.current_button() == gdk::BUTTON_PRIMARY {
                build_action_popover(&ui, &dropdown_c);
            }
        });
        dropdown.overlay.add_controller(gesture);
    }
    actions_section.append(&dropdown.overlay);

    // Action argument fields (:1631-1677).
    for field in action_fields(&action_id) {
        let field_col = Box::new(Orientation::Vertical, 6);
        let field_label = markup_label(
            field.label,
            font_size(-1),
            Some(500),
            &ThemePalette::load().over_surface_variant,
        );
        field_label.set_halign(gtk4::Align::Start);
        field_col.append(&field_label);
        let initial = {
            let actions = ui.edit_actions.borrow();
            actions
                .get(ui.current_action_page.get())
                .and_then(|a| a.get("args"))
                .and_then(|args| args.get(field.key))
                .map(|v| match v {
                    Value::String(s) => s.clone(),
                    other => other.to_string(),
                })
                .unwrap_or_default()
        };
        let key = field.key.to_string();
        let field_entry = form_entry(
            ui,
            field.placeholder,
            &initial,
            false,
            Rc::new(move |ui: &Rc<BindsUi>, text: String| {
                if !update_current_action_arg(ui, &key, &text) {
                    // Re-entrant borrow: defer one idle tick (never panic).
                    let ui2 = Rc::clone(ui);
                    let k = key.clone();
                    let v = text.clone();
                    glib::idle_add_local_once(move || {
                        update_current_action_arg(&ui2, &k, &v);
                    });
                }
            }),
        );
        field_col.append(&field_entry.overlay);
        actions_section.append(&field_col);
    }

    // ── Layout selector (:1679-1787, AxctlService) ──
    let layouts_title = markup_label(
        &crate::shell::i18n::t("binds.layouts_wiredos"),
        font_size(-1),
        Some(500),
        &ThemePalette::load().over_surface_variant,
    );
    layouts_title.set_halign(gtk4::Align::Start);
    layouts_title.set_margin_top(8);
    actions_section.append(&layouts_title);

    let layouts_hint = markup_label(
        &crate::shell::i18n::t("binds.layouts_hint"),
        font_size(-2),
        None,
        &ThemePalette::load().over_surface_variant,
    );
    layouts_hint.set_halign(gtk4::Align::Start);
    layouts_hint.set_margin_top(-4);
    actions_section.append(&layouts_hint);

    let layouts_row = Box::new(Orientation::Horizontal, 8);
    for layout in ["dwindle", "master", "scrolling"] {
        let tag = layout_tag(ui, layout);
        layouts_row.append(&tag.overlay);
    }
    actions_section.append(&layouts_row);

    container
}

/// Styled text entry inside a focus-synced rect (name/key/field inputs):
/// `StyledRect` common→focus on keyboard focus, frameless `.tp-input` entry
/// with 12px margins and a placeholder.
/// In-place text-change handler (ui state + optional live label refresh).
pub(super) type EntryChange = Rc<dyn Fn(&Rc<BindsUi>, String)>;

pub(super) fn form_entry(
    ui: &Rc<BindsUi>,
    placeholder: &str,
    initial: &str,
    _monospace: bool,
    on_change: EntryChange,
) -> StyledRect {
    let rect = StyledRect::new("common");
    rect.set_radius(styling_radius(-2));
    rect.overlay.set_size_request(-1, 44);

    let entry = Entry::new();
    entry.add_css_class("tp-input");
    entry.set_has_frame(false);
    entry.set_text(initial);
    entry.set_placeholder_text(Some(placeholder));
    entry.set_margin_start(12);
    entry.set_margin_end(12);
    entry.set_margin_top(12);
    entry.set_margin_bottom(12);
    gtk4::prelude::EditableExt::set_alignment(&entry, 0.5);
    rect.set_child(&entry);

    // `activeFocus ? "focus" : "common"` (:1068/:1341/:1650).
    {
        let focus = EventControllerFocus::new();
        let rect_in = rect.clone();
        focus.connect_enter(move |_| {
            rect_in.set_variant("focus");
            rect_in.set_radius(styling_radius(-2));
            rect_in.overlay.queue_draw();
        });
        let rect_out = rect.clone();
        focus.connect_leave(move |_| {
            rect_out.set_variant("common");
            rect_out.set_radius(styling_radius(-2));
            rect_out.overlay.queue_draw();
        });
        entry.add_controller(focus);
    }

    // Text changes update state in place (no rebuild → no focus loss).
    {
        let ui = Rc::clone(ui);
        entry.connect_changed(move |entry| {
            on_change(&ui, entry.text().to_string());
        });
    }

    rect
}

/// Layout tag (:1706-1787): h36 radius(-2), optional check icon when
/// selected (content spacing 4), capitalized label Bold/Normal, width
/// content+24 (+check+4). The width `Behavior` (animDuration/3 OutCubic,
/// :1719-1725) is transient — the final state is what matters.
pub(super) fn layout_tag(ui: &Rc<BindsUi>, layout: &str) -> StyledRect {
    let selected = has_layout(ui, layout);
    let rect = StyledRect::new(if selected { "primary" } else { "common" });
    rect.set_radius(styling_radius(-2));
    rect.overlay.set_size_request(-1, 36);

    let content = Box::new(Orientation::Horizontal, if selected { 4 } else { 0 });
    content.set_margin_start(12);
    content.set_margin_end(12);
    content.set_halign(gtk4::Align::Center);

    let icon_color = Rc::new(RefCell::new(item_color(if selected {
        "primary"
    } else {
        "common"
    })));
    if selected {
        let check = phosphor_icon(icons::ACCEPT, 14.0, 0, 0, Rc::clone(&icon_color));
        check.set_valign(gtk4::Align::Center);
        content.append(&check);
    }
    let label = markup_label(
        &capitalize(layout),
        font_size(0),
        Some(if selected { 700 } else { 400 }),
        &icon_color.borrow().clone(),
    );
    label.set_valign(gtk4::Align::Center);
    content.append(&label);
    rect.set_child(&content);

    if !selected {
        let label_c = label.clone();
        let hover = Rc::new(Cell::new(false));
        let rect_c = rect.clone();
        let icon_c = Rc::clone(&icon_color);
        let hover_c = Rc::clone(&hover);
        let layout_owned = layout.to_string();
        let sync: Rc<dyn Fn()> = Rc::new(move || {
            let variant = if hover_c.get() { "focus" } else { "common" };
            rect_c.set_variant(variant);
            rect_c.set_radius(styling_radius(-2));
            let color = item_color(variant);
            *icon_c.borrow_mut() = color.clone();
            label_c.set_markup(&span_markup(
                &capitalize(&layout_owned),
                font_size(0),
                Some(400),
                &color,
            ));
            rect_c.overlay.queue_draw();
        });
        add_motion_hover(&rect, &hover, &sync);
    }

    {
        let ui = Rc::clone(ui);
        let layout_owned = layout.to_string();
        let gesture = GestureClick::new();
        gesture.connect_released(move |g, _, _, _| {
            if g.current_button() == gdk::BUTTON_PRIMARY {
                toggle_layout(&ui, &layout_owned);
            }
        });
        rect.overlay.add_controller(gesture);
    }
    rect
}

/// Reset button handler (:969-994) — `getWiredOSDefault(section, bindName)`;
/// when found, the form is reset to the defaults and saved immediately.
/// (getWiredOSDefault returns `{modifiers, key, action}`), so the action
/// becomes the legacy empty `{dispatcher:"", argument:"", flags:""}`.
pub(super) fn reset_wiredos_bind(ui: &Rc<BindsUi>) {
    let path = ui.edit_path.borrow().clone();
    let parts: Vec<&str> = path.split('.').collect();
    if parts.len() != 3 {
        return;
    }
    let default_bind = wiredos_default_for(&ui.doc.borrow(), parts[1], parts[2]);
    let Some(default_bind) = default_bind else {
        return;
    };

    *ui.edit_keys.borrow_mut() = vec![json!({
        "modifiers": default_bind.get("modifiers").cloned().unwrap_or_else(|| json!([])),
        "key": default_bind.get("key").cloned().unwrap_or_else(|| json!("")),
    })];
    *ui.edit_actions.borrow_mut() = vec![json!({
        "dispatcher": "",
        "argument": "",
        "flags": "",
    })];
    ui.current_key_page.set(0);
    ui.current_action_page.set(0);
    save_edit(ui);
}

/// `ActionMenuItem` component (:1791-1837) — h36 radius(-4) row: label
/// `fontSize(0)` overBackground elide + category `fontSize(-2)`
/// overSurfaceVariant; hover focus/common.
pub(super) fn action_menu_item(label: &str, category: &str, on_select: Rc<dyn Fn()>) -> StyledRect {
    let rect = StyledRect::new("common");
    rect.set_radius(styling_radius(-4));
    rect.overlay.set_size_request(-1, 36);

    let row = Box::new(Orientation::Horizontal, 8);
    row.set_margin_start(10);
    row.set_margin_end(10);
    let label_widget = markup_label(
        label,
        font_size(0),
        None,
        &ThemePalette::load().over_background,
    );
    label_widget.set_hexpand(true);
    label_widget.set_halign(gtk4::Align::Start);
    label_widget.set_ellipsize(pango::EllipsizeMode::End);
    row.append(&label_widget);
    let category_widget = markup_label(
        category,
        font_size(-2),
        None,
        &ThemePalette::load().over_surface_variant,
    );
    category_widget.set_valign(gtk4::Align::Center);
    row.append(&category_widget);
    rect.set_child(&row);

    {
        let hover = Rc::new(Cell::new(false));
        let rect_c = rect.clone();
        let hover_c = Rc::clone(&hover);
        let sync: Rc<dyn Fn()> = Rc::new(move || {
            rect_c.set_variant(if hover_c.get() { "focus" } else { "common" });
            rect_c.set_radius(styling_radius(-4));
            rect_c.overlay.queue_draw();
        });
        add_motion_hover(&rect, &hover, &sync);
        let gesture = GestureClick::new();
        gesture.connect_released(move |g, _, _, _| {
            if g.current_button() == gdk::BUTTON_PRIMARY {
                on_select();
            }
        });
        rect.overlay.add_controller(gesture);
    }
    rect
}

/// `actionPopup` (:1584-1629) — non-modal popover anchored to the dropdown,
/// width ≡ dropdown width, `min(list+16, 280)` tall, 8px padding, popup
/// variant background. Items = `actionOptions` (legacy appended while it is
/// the selected action).
pub(super) fn build_action_popover(ui: &Rc<BindsUi>, dropdown: &StyledRect) {
    let action_id = current_action_id(ui);
    let options = action_options_for(&action_id);

    let popover = Popover::new();
    popover.set_parent(&dropdown.overlay);
    popover.set_has_arrow(false);
    popover.set_autohide(true);

    let width = dropdown.overlay.allocated_width().max(240);
    let scroller = ScrolledWindow::new();
    scroller.set_policy(gtk4::PolicyType::Never, gtk4::PolicyType::Automatic);
    scroller.set_size_request(width, 264);
    let list = Box::new(Orientation::Vertical, 4);
    list.set_margin_start(8);
    list.set_margin_end(8);
    list.set_margin_top(8);
    list.set_margin_bottom(8);
    scroller.set_child(Some(&list));
    popover.set_child(Some(&scroller));

    for (id, label, category) in &options {
        let ui = Rc::clone(ui);
        let id = id.clone();
        let popover_c = popover.clone();
        let item = action_menu_item(
            label,
            category,
            Rc::new(move || {
                popover_c.popdown();
                set_current_action(&ui, &id);
            }),
        );
        list.append(&item.overlay);
    }
    popover.popup();
}
