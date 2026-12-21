//! Fila de un ajuste (:1151-1266): control booleano/enum o input de texto
//! + Save para string/integer/number.

use super::*;

/// One settings field row (:1151-1266): label/description column with the
/// boolean or enum control, plus the text input + Save for string/integer/
/// number fields.
pub(super) fn setting_row(ui: &Rc<ModsUi>, m: &Value, field: &Value) -> Box {
    let col = Box::new(Orientation::Vertical, 3);
    col.set_hexpand(true);
    let field_type = field.get("type").and_then(Value::as_str).unwrap_or("");
    let key = field.get("key").and_then(Value::as_str).unwrap_or("");
    let label_text = field.get("label").and_then(Value::as_str).unwrap_or("");
    let description = field
        .get("description")
        .and_then(Value::as_str)
        .unwrap_or("");
    let mod_id = mod_str(m, "id");
    let pal = ThemePalette::load();

    let top = Box::new(Orientation::Horizontal, 8);
    top.set_hexpand(true);
    let texts = Box::new(Orientation::Vertical, 1);
    texts.set_hexpand(true);
    let label = markup_label(label_text, font_size(-1), Some(500), &pal.over_background);
    label.set_wrap(true);
    label.set_wrap_mode(pango::WrapMode::Word);
    label.set_xalign(0.0);
    texts.append(&label);
    if !description.is_empty() {
        let desc = markup_label(description, font_size(-2), None, &pal.outline);
        desc.set_wrap(true);
        desc.set_wrap_mode(pango::WrapMode::Word);
        desc.set_xalign(0.0);
        texts.append(&desc);
    }
    top.append(&texts);

    if field_type == "boolean" {
        let value = setting_value(ui, key);
        let truthy = js_truthy(&value);
        let ui2 = Rc::clone(ui);
        let ui2_click = Rc::clone(ui);
        let key2_click = key.to_string();
        let mod_id2_click = mod_id.clone();
        let toggle_text = if truthy {
            tr("common.on")
        } else {
            tr("common.off")
        };
        let btn = action_button(
            ui,
            &toggle_text,
            truthy,
            false,
            true,
            Some(Rc::new(move || !ui2.busy.get() && !ui2.settings_busy.get())),
            Rc::new(move || {
                let current = setting_value(&ui2_click, &key2_click);
                let next = !js_truthy(&current);
                set_setting(&ui2_click, &mod_id2_click, &key2_click, Value::Bool(next));
            }),
        );
        top.append(&btn.overlay);
    } else if field_type == "enum" {
        let options = field
            .get("options")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        let value = setting_value(ui, key);
        let mut text = String::new();
        let mut found: Option<Value> = None;
        for option in &options {
            if option.get("value") == Some(&value) {
                text = option
                    .get("label")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string();
                found = option.get("value").cloned();
                break;
            }
        }
        if found.is_none() {
            text = if value.is_null() {
                tr("mods.select")
            } else {
                value.to_string()
            };
        }
        let ui2 = Rc::clone(ui);
        let ui2_click = Rc::clone(ui);
        let key2_click = key.to_string();
        let mod_id2_click = mod_id.clone();
        let options2 = options.clone();
        let options2_click = options.clone();
        let btn = action_button(
            ui,
            &text,
            false,
            false,
            true,
            Some(Rc::new(move || !ui2.busy.get() && !options2.is_empty())),
            Rc::new(move || {
                if options2_click.is_empty() {
                    return;
                }
                let current = setting_value(&ui2_click, &key2_click);
                let index = options2_click
                    .iter()
                    .position(|o| o.get("value") == Some(&current));
                // `findIndex` returns -1 when absent; `(index + 1) % len`
                // then wraps to the first option.
                let index =
                    (index.map(|i| i as i64).unwrap_or(-1) + 1) as usize % options2_click.len();
                let next = options2_click[index]
                    .get("value")
                    .cloned()
                    .unwrap_or(Value::Null);
                set_setting(&ui2_click, &mod_id2_click, &key2_click, next);
            }),
        );
        top.append(&btn.overlay);
    }
    col.append(&top);

    if field_type == "string" || field_type == "integer" || field_type == "number" {
        let input_row = Box::new(Orientation::Horizontal, 6);
        input_row.set_hexpand(true);
        let wrapper = StyledRect::new("common");
        wrapper.set_radius(styling_radius(-2));
        wrapper.overlay.set_hexpand(true);
        let entry = Entry::new();
        entry.add_css_class("mods-input");
        entry.set_has_frame(false);
        entry.set_size_request(-1, 34);
        let value = setting_value(ui, key);
        let initial = if value.is_null() {
            String::new()
        } else if let Some(s) = value.as_str() {
            s.to_string()
        } else {
            value.to_string()
        };
        entry.set_text(&initial);
        entry.set_margin_start(12);
        entry.set_margin_end(12);
        entry.set_margin_top(6);
        entry.set_margin_bottom(6);
        wrapper.set_child(&entry);
        ui.setting_inputs.borrow_mut().push(SettingInputHandle {
            entry: entry.clone(),
        });
        {
            let focus = EventControllerFocus::new();
            let wrapper_in = wrapper.clone();
            focus.connect_enter(move |_| {
                wrapper_in.set_variant("focus");
                wrapper_in.set_radius(styling_radius(-2));
                wrapper_in.overlay.queue_draw();
            });
            let wrapper_out = wrapper.clone();
            focus.connect_leave(move |_| {
                wrapper_out.set_variant("common");
                wrapper_out.set_radius(styling_radius(-2));
                wrapper_out.overlay.queue_draw();
            });
            entry.add_controller(focus);
        }
        input_row.append(&wrapper.overlay);
        {
            let ui2 = Rc::clone(ui);
            let ui2_click = Rc::clone(ui);
            let key2_click = key.to_string();
            let mod_id2 = mod_id.clone();
            let entry_c = entry.downgrade();
            let save_btn = action_button(
                ui,
                &tr("common.save"),
                false,
                false,
                true,
                Some(Rc::new(move || !ui2.busy.get() && !ui2.settings_busy.get())),
                Rc::new(move || {
                    let Some(entry) = entry_c.upgrade() else {
                        return;
                    };
                    let Some(field_ref) = ui2_click
                        .settings_fields
                        .borrow()
                        .iter()
                        .find(|f| f.get("key").and_then(Value::as_str) == Some(key2_click.as_str()))
                        .cloned()
                    else {
                        return;
                    };
                    save_text_value(&ui2_click, &mod_id2, &field_ref, &entry);
                }),
            );
            input_row.append(&save_btn.overlay);
        }
        col.append(&input_row);
    }
    col
}
