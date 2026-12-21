//! Ajustes por mod y reinicio: `load_settings`, `set_setting`, `restart`
//! (desviación `Command::new` preexistente documentada), `save_text_value`
//! y parsers numéricos estilo JS.

use super::*;

/// `ModsService.loadSettings` (:125-143) — clears the cached fields/values,
/// fetches `mods.settings`, and guards against a stale response when the
/// selection moved on while the request was in flight.
pub(super) fn load_settings(ui: &Rc<ModsUi>, id: &str) {
    ui.settings_mod_id.replace(id.to_string());
    ui.settings_fields.replace(Vec::new());
    ui.settings_values
        .replace(Value::Object(serde_json::Map::new()));
    if id.is_empty() {
        return;
    }
    ui.settings_busy.set(true);
    sync_action_buttons(ui);
    let ui2 = Rc::clone(ui);
    let id2 = id.to_string();
    crate::shell::backend::async_call(
        "mods.settings",
        serde_json::json!({ "id": id }),
        move |result| {
            if ui2.settings_mod_id.borrow().as_str() != id2.as_str() {
                return;
            }
            ui2.settings_busy.set(false);
            match result {
                Err(err) => {
                    ui2.error_message.replace(err);
                }
                Ok(value) => {
                    ui2.settings_fields.replace(
                        value
                            .get("fields")
                            .and_then(Value::as_array)
                            .cloned()
                            .unwrap_or_default(),
                    );
                    ui2.settings_values.replace(
                        value
                            .get("values")
                            .cloned()
                            .unwrap_or_else(|| Value::Object(serde_json::Map::new())),
                    );
                }
            }
            sync_action_buttons(&ui2);
            rebuild_all(&ui2);
        },
    );
}

/// `ModsService.setSetting` (:151-169). The `settingChanged` signal has no
/// Rust consumer; the saved-value echo lands in `settingsValues`.
pub(super) fn set_setting(ui: &Rc<ModsUi>, id: &str, key: &str, value: Value) {
    if ui.settings_busy.get() {
        return;
    }
    ui.settings_busy.set(true);
    ui.error_message.replace(String::new());
    sync_action_buttons(ui);
    let ui2 = Rc::clone(ui);
    crate::shell::backend::async_call(
        "mods.setSetting",
        serde_json::json!({ "id": id, "key": key, "value": value }),
        move |result| {
            ui2.settings_busy.set(false);
            match result {
                Err(err) => {
                    ui2.error_message.replace(err);
                }
                Ok(value) => {
                    ui2.settings_fields.replace(
                        value
                            .get("fields")
                            .and_then(Value::as_array)
                            .cloned()
                            .unwrap_or_default(),
                    );
                    ui2.settings_values.replace(
                        value
                            .get("values")
                            .cloned()
                            .unwrap_or_else(|| Value::Object(serde_json::Map::new())),
                    );
                    ui2.status_message_key
                        .replace("mods.status_setting_saved".to_string());
                    if value
                        .get("restartRequired")
                        .and_then(Value::as_bool)
                        .unwrap_or(false)
                    {
                        ui2.restart_required.set(true);
                    }
                }
            }
            sync_action_buttons(&ui2);
            rebuild_all(&ui2);
        },
    );
}

/// `ModsService.restart` (:171-174): clears the flag and triggers native
/// IPC reload (zero `Command::new`).
pub(super) fn restart(ui: &Rc<ModsUi>) {
    ui.restart_required.set(false);
    let _ = crate::shell::ipc_server::send_ipc_command("reload");
    sync_action_buttons(ui);
    rebuild_all(ui);
}

/// `settingRow.saveTextValue` (:1157-1168) — JS `parseInt`/`parseFloat`
/// semantics: a leading numeric prefix is accepted, anything else is NaN →
/// the `mods.invalid_number` error, no request sent.
pub(super) fn save_text_value(ui: &Rc<ModsUi>, mod_id: &str, field: &Value, entry: &Entry) {
    let text = entry.text().to_string();
    let field_type = field.get("type").and_then(Value::as_str).unwrap_or("");
    let key = field.get("key").and_then(Value::as_str).unwrap_or("");
    let value = match field_type {
        "integer" => match js_parse_int(&text) {
            Some(v) => Value::Number(v.into()),
            None => {
                ui.error_message.replace(tr("mods.invalid_number"));
                return;
            }
        },
        "number" => match js_parse_float(&text) {
            Some(v) if v.is_finite() => serde_json::Number::from_f64(v)
                .map(Value::Number)
                .unwrap_or(Value::Null),
            _ => {
                ui.error_message.replace(tr("mods.invalid_number"));
                return;
            }
        },
        _ => Value::String(text),
    };
    set_setting(ui, mod_id, key, value);
}

/// JS `parseInt(text, 10)`: optional sign + leading digits, rest ignored;
/// `None` ≡ NaN.
pub(super) fn js_parse_int(text: &str) -> Option<i64> {
    let bytes = text.as_bytes();
    let mut i = 0;
    let mut negative = false;
    if i < bytes.len() && (bytes[i] == b'+' || bytes[i] == b'-') {
        negative = bytes[i] == b'-';
        i += 1;
    }
    let start = i;
    while i < bytes.len() && bytes[i].is_ascii_digit() {
        i += 1;
    }
    if i == start {
        return None;
    }
    let parsed: i64 = text[start..i].parse().ok()?;
    Some(if negative { -parsed } else { parsed })
}

/// JS `parseFloat(text)`: optional sign, digits with one optional dot,
/// optional exponent; `None` ≡ NaN (the caller also rejects non-finite).
pub(super) fn js_parse_float(text: &str) -> Option<f64> {
    let bytes = text.as_bytes();
    let mut i = 0;
    if i < bytes.len() && (bytes[i] == b'+' || bytes[i] == b'-') {
        i += 1;
    }
    let int_start = i;
    while i < bytes.len() && bytes[i].is_ascii_digit() {
        i += 1;
    }
    let mut saw_digit = i > int_start;
    if i < bytes.len() && bytes[i] == b'.' {
        i += 1;
        let frac_start = i;
        while i < bytes.len() && bytes[i].is_ascii_digit() {
            i += 1;
        }
        saw_digit |= i > frac_start;
    }
    if !saw_digit {
        return None;
    }
    if i < bytes.len() && (bytes[i] == b'e' || bytes[i] == b'E') {
        let mut j = i + 1;
        if j < bytes.len() && (bytes[j] == b'+' || bytes[j] == b'-') {
            j += 1;
        }
        let exp_start = j;
        while j < bytes.len() && bytes[j].is_ascii_digit() {
            j += 1;
        }
        if j > exp_start {
            i = j;
        }
    }
    text[..i].parse().ok()
}
