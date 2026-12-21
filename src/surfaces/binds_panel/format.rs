//! entradas wiredos del doc y `unbind` vía hyprctl.

use super::*;

/// String array field (missing/null → empty).
pub(super) fn string_vec(value: Option<&Value>) -> Vec<String> {
    value
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default()
}

/// `formatModifiers` (:399-403) — `modifiers.join(" + ")`.
pub(super) fn format_modifiers(modifiers: &[String]) -> String {
    modifiers.join(" + ")
}

/// `formatSingleKey` (:405-408) — `keyObj: {modifiers, key}`.
pub(super) fn format_single_key(key_obj: &Value) -> String {
    let mods = format_modifiers(&string_vec(key_obj.get("modifiers")));
    let key = key_obj.get("key").and_then(Value::as_str).unwrap_or("");
    if mods.is_empty() {
        key.to_string()
    } else {
        format!("{mods} + {key}")
    }
}

/// `formatKeybind` (:410-422) — new format `keys[]` joined with ", ", else
/// the old `{modifiers, key}` fallback (WiredOS binds use the old format).
pub fn format_keybind(bind: &Value) -> String {
    if let Some(keys) = bind.get("keys").and_then(Value::as_array)
        && !keys.is_empty()
    {
        return keys
            .iter()
            .map(format_single_key)
            .collect::<Vec<_>>()
            .join(", ");
    }
    format_single_key(bind)
}

/// Edit preview text (:1117-1128) — every key page joined with ", "; missing
/// key renders "?" (`k.key || "?"`); no pages → "?".
pub(super) fn preview_keys_text(keys: &[Value]) -> String {
    if keys.is_empty() {
        return "?".to_string();
    }
    keys.iter()
        .map(|k| {
            let mods = format_modifiers(&string_vec(k.get("modifiers")));
            let key = k
                .get("key")
                .and_then(Value::as_str)
                .filter(|s| !s.is_empty())
                .unwrap_or("?");
            if mods.is_empty() {
                key.to_string()
            } else {
                format!("{mods} + {key}")
            }
        })
        .collect::<Vec<_>>()
        .join(", ")
}

/// `getUniqueLayouts` (:736-752) — unique layouts across all actions
/// (insertion order preserved).
pub(super) fn unique_layouts(bind: &Value) -> Vec<String> {
    let mut all: Vec<String> = Vec::new();
    if let Some(actions) = bind.get("actions").and_then(Value::as_array) {
        for action in actions {
            for layout in string_vec(action.get("layouts")) {
                if !all.contains(&layout) {
                    all.push(layout);
                }
            }
        }
    }
    all
}

/// `getWiredOSBinds` (:425-462) — flat ordered list of `(name, path, bind)`:
/// core keys first, then system keys; name = key capitalised.
pub(super) fn wiredos_bind_entries(doc: &Value) -> Vec<(String, String, Value)> {
    let mut binds = Vec::new();
    let Some(wiredos) = doc.get("wiredos") else {
        return binds;
    };
    for key in WIREDOS_CORE_KEYS {
        if let Some(bind) = wiredos.get(*key).filter(|v| v.is_object()) {
            binds.push((capitalize(key), format!("wiredos.{key}"), bind.clone()));
        }
    }
    if let Some(system) = wiredos.get("system").filter(|v| v.is_object()) {
        for key in WIREDOS_SYSTEM_KEYS {
            if let Some(bind) = system.get(*key).filter(|v| v.is_object()) {
                binds.push((
                    capitalize(key),
                    format!("wiredos.system.{key}"),
                    bind.clone(),
                ));
            }
        }
    }
    binds
}

/// `key.charAt(0).toUpperCase() + key.slice(1)`.
pub(super) fn capitalize(s: &str) -> String {
    let mut chars = s.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
        None => String::new(),
    }
}

/// `defaultWiredOSBinds` mirror entry with `action` ensured, or `None`.
pub(super) fn wiredos_default_for(doc: &Value, section: &str, key: &str) -> Option<Value> {
    let bind = doc.pointer(&format!("/defaultWiredOSBinds/{section}/{key}"))?;
    if !bind.is_object() {
        return None;
    }
    Some(json!({
        "modifiers": bind.get("modifiers").and_then(Value::as_array).cloned().unwrap_or_default(),
        "key": bind.get("key").and_then(Value::as_str).unwrap_or(""),
        "action": bind.get("action").and_then(ensure_action).unwrap_or(Value::Null),
    }))
}

/// `unbindKeybind` (:24-42) — `hyprctl keyword unbind "MODS,KEY"` detached
/// per key (new format `keys[]`, else the old `{modifiers, key}` fallback).
pub(super) fn unbind_keybind(bind: &Value) {
    let combos: Vec<Value> = match bind.get("keys").and_then(Value::as_array) {
        Some(keys) if !keys.is_empty() => keys.clone(),
        _ => vec![bind.clone()],
    };
    let Some(hypr) = crate::shared::hypr_ipc::HyprIpc::new() else {
        return;
    };
    for key_obj in combos {
        let mods = string_vec(key_obj.get("modifiers"));
        let combo = format!(
            "{},{}",
            if mods.is_empty() {
                String::new()
            } else {
                mods.join(" ")
            },
            key_obj.get("key").and_then(Value::as_str).unwrap_or("")
        );
        let _ = hypr.keyword("unbind", &combo);
    }
}
