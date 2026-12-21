//! Sección idle (listeners, timeouts, textos).

use super::*;

pub(super) fn build_idle(_ui: &Rc<Ui>, content: &Box) {
    let column = Box::new(Orientation::Vertical, 8);
    column.set_hexpand(true);
    column.append(&section_header(&crate::shell::i18n::t(
        "settings.system.idle",
    )));

    // General commands (lines 722-756): `markShellChanged()` + write.
    column.append(&idle_text_row(
        "idle.lock_cmd_label",
        "idle.lock_cmd",
        "lock_cmd",
    ));
    column.append(&idle_text_row(
        "idle.before_sleep_label",
        "idle.before_sleep",
        "before_sleep_cmd",
    ));
    column.append(&idle_text_row(
        "idle.after_sleep_label",
        "idle.after_sleep",
        "after_sleep_cmd",
    ));

    // Listeners header (lines 758-764).
    let listeners_header = text_label(
        &crate::shell::i18n::t("idle.listeners"),
        &ui_font(),
        font_size(0),
        None,
        &theme_common::resolve_color("overBackground"),
    );
    listeners_header.set_halign(gtk4::Align::Start);
    listeners_header.set_margin_top(8);
    column.append(&listeners_header);

    // Listener items (lines 766-868).
    let listeners = idle_listeners();
    for (index, listener) in listeners.iter().enumerate() {
        let item = Box::new(Orientation::Vertical, 4);
        item.set_hexpand(true);
        item.set_margin_bottom(8);

        if index > 0 {
            item.append(&listener_separator());
        }

        // Header row: `Listener %1` + delete button (lines 784-825).
        let header = Box::new(Orientation::Horizontal, 8);
        header.set_hexpand(true);
        let title = text_label(
            &crate::shell::i18n::t("idle.listener_n").replace("%1", &(index + 1).to_string()),
            &ui_font(),
            font_size(-1),
            Some(700),
            &ThemePalette::load().sr_item("overprimary"),
        );
        title.set_halign(gtk4::Align::Start);
        header.append(&title);
        let spacer = Box::new(Orientation::Horizontal, 0);
        spacer.set_hexpand(true);
        header.append(&spacer);

        let delete = StyledRect::new("error");
        delete.set_radius(styling_radius(-2));
        delete.overlay.set_size_request(24, 24);
        delete.overlay.set_cursor_from_name(Some("pointer"));
        let trash = text_label(
            icons::TRASH,
            PHOSPHOR_FAMILY,
            font_size(0),
            None,
            &delete.item_color(),
        );
        trash.set_halign(gtk4::Align::Center);
        trash.set_valign(gtk4::Align::Center);
        delete.set_child(&trash);
        {
            let index_copy = index;
            let gesture = gtk4::GestureClick::new();
            gesture.connect_released(move |g, _, _, _| {
                if g.current_button() != gdk::BUTTON_PRIMARY {
                    return;
                }
                let mut list = idle_listeners();
                if index_copy < list.len() {
                    list.remove(index_copy);
                }
                write_idle_listeners(&list);
            });
            delete.overlay.add_controller(gesture);
        }
        header.append(&delete.overlay);
        item.append(&header);

        // Timeout (lines 827-840): 1..7200, no suffix.
        let timeout = listener
            .get("timeout")
            .and_then(Value::as_i64)
            .unwrap_or(0)
            .clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32;
        column_item_timeout(&item, index, timeout);
        column_item_text(&item, index, "idle.on_timeout", "onTimeout");
        column_item_text(&item, index, "idle.on_resume", "onResume");

        column.append(&item);
    }

    // Add listener button (lines 870-904).
    let add = StyledRect::new("common");
    add.set_radius(styling_radius(-2));
    add.overlay.set_size_request(-1, 32);
    add.overlay.set_hexpand(true);
    add.overlay.set_cursor_from_name(Some("pointer"));
    let add_label = text_label(
        &crate::shell::i18n::t("idle.add_listener"),
        &ui_font(),
        font_size(0),
        Some(700),
        &add.item_color(),
    );
    add_label.set_halign(gtk4::Align::Center);
    add_label.set_valign(gtk4::Align::Center);
    add.set_child(&add_label);
    {
        let gesture = gtk4::GestureClick::new();
        gesture.connect_released(move |g, _, _, _| {
            if g.current_button() != gdk::BUTTON_PRIMARY {
                return;
            }
            let mut list = idle_listeners();
            list.push(json!({ "timeout": 60, "onTimeout": "", "onResume": "" }));
            write_idle_listeners(&list);
        });
        add.overlay.add_controller(gesture);
    }
    column.append(&add.overlay);

    content.append(&column);
}

/// Timeout number row for listener `index` (rebuilds the idle section on
/// commit so sibling rows stay consistent).
fn column_item_timeout(item: &Box, index: usize, value: i32) {
    let row = number_row(
        "idle.timeout",
        value,
        1,
        7200,
        "",
        Rc::new(move |new_value| {
            let mut list = idle_listeners();
            if let Some(entry) = list.get_mut(index) {
                entry["timeout"] = Value::Number(new_value.into());
            }
            write_idle_listeners(&list);
        }),
    );
    item.append(&row);
}

/// Text row (onTimeout/onResume) for listener `index`.
fn column_item_text(item: &Box, index: usize, label_key: &str, field: &str) {
    let current = idle_listeners()
        .get(index)
        .and_then(|l| l.get(field))
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string();
    let field = field.to_string();
    let row = text_row(
        &crate::shell::i18n::t(label_key),
        &current,
        "",
        "common",
        Rc::new(move |new_value| {
            let mut list = idle_listeners();
            if let Some(entry) = list.get_mut(index) {
                entry[field.clone()] = Value::String(new_value);
            }
            write_idle_listeners(&list);
        }),
    );
    item.append(&row);
}
