//! Operaciones del catálogo — `getActionById` / `getActionOptions` /
//! `getActionFields` / `defaultArgs` / `describeAction` /
//! `actionFromLegacy` / `ensureAction` / `normalizeCustomBinds`.

use super::*;

/// `KeybindActions.js`:145-147 — `getActionById`.
pub(super) fn action_by_id(id: &str) -> Option<&'static ActionMeta> {
    ACTION_CATALOG.iter().find(|a| a.id == id)
}

/// `KeybindActions.js`:149-155 — `getActionOptions` (hidden excluded).
pub(super) fn action_options() -> Vec<(&'static str, &'static str, &'static str)> {
    ACTION_CATALOG
        .iter()
        .filter(|a| !a.hidden)
        .map(|a| (a.id, a.label, a.category))
        .collect()
}

/// `legacy.dispatcher` appended (category "Advanced", label
/// `I18n.t("binds.legacy_dispatcher")`) while the edited action IS the legacy
/// dispatcher.
pub(super) fn action_options_for(edit_action_id: &str) -> Vec<(String, String, String)> {
    let mut options: Vec<(String, String, String)> = action_options()
        .into_iter()
        .map(|(id, label, category)| (id.to_string(), label.to_string(), category.to_string()))
        .collect();
    if edit_action_id == "legacy.dispatcher" {
        options.push((
            "legacy.dispatcher".to_string(),
            crate::shell::i18n::t("binds.legacy_dispatcher"),
            "Advanced".to_string(),
        ));
    }
    options
}

/// `KeybindActions.js`:157-166 — `getActionFields`.
pub(super) fn action_fields(id: &str) -> &'static [ActionField] {
    action_by_id(id).map(|a| a.fields).unwrap_or(&[])
}

/// `KeybindActions.js`:168-175 — `defaultArgs`.
pub(super) fn default_args(id: &str) -> Map<String, Value> {
    let mut args = Map::new();
    for field in action_fields(id) {
        args.insert(field.key.to_string(), json!(field.default_value));
    }
    args
}

/// `KeybindActions.js`:208-224 — `describeAction`: catalog label (+ " · " +
/// non-empty arg values in field order) or, for `legacy.dispatcher`,
/// "dispatcher argument". Unknown/missing id → "".
pub(super) fn describe_action(action: &Value) -> String {
    let Some(id) = action.get("id").and_then(Value::as_str) else {
        return String::new();
    };
    let Some(entry) = action_by_id(id) else {
        return String::new();
    };
    if entry.id == "legacy.dispatcher" {
        let dispatcher = action
            .pointer("/args/dispatcher")
            .and_then(Value::as_str)
            .unwrap_or("");
        let argument = action
            .pointer("/args/argument")
            .and_then(Value::as_str)
            .unwrap_or("");
        return if dispatcher.is_empty() {
            String::new()
        } else if argument.is_empty() {
            dispatcher.to_string()
        } else {
            format!("{dispatcher} {argument}")
        };
    }
    let fields = action_fields(entry.id);
    if fields.is_empty() {
        return entry.label.to_string();
    }
    let details: Vec<&str> = fields
        .iter()
        .filter_map(|f| {
            action
                .pointer("/args")
                .and_then(|args| args.get(f.key))
                .and_then(Value::as_str)
                .filter(|v| !v.is_empty())
        })
        .collect();
    if details.is_empty() {
        entry.label.to_string()
    } else {
        format!("{} · {}", entry.label, details.join(" "))
    }
}

/// `KeybindActions.js`:241-308 — `actionFromLegacy`.
pub(super) fn action_from_legacy(dispatcher: &str, argument: &str, flags: &str) -> Value {
    let arg = argument.trim();
    if dispatcher == "killactive" {
        return json!({ "id": "window.close", "args": {} });
    }
    if dispatcher == "workspace" {
        if let Some(rest) = arg.strip_prefix('e') {
            return json!({ "id": "workspace.switch-occupied", "args": { "offset": rest } });
        }
        if arg.starts_with('+') || arg.starts_with('-') {
            return json!({ "id": "workspace.switch-relative", "args": { "offset": arg } });
        }
        return json!({ "id": "workspace.switch", "args": { "index": arg } });
    }
    if dispatcher == "movetoworkspace" {
        if arg == "special" {
            return json!({ "id": "workspace.move-window-special", "args": {} });
        }
        return json!({ "id": "workspace.move-window", "args": { "index": arg } });
    }
    if dispatcher == "movetoworkspacesilent" {
        if arg == "special" {
            return json!({ "id": "workspace.move-window-special-silent", "args": {} });
        }
        return json!({ "id": "workspace.move-window-silent", "args": { "index": arg } });
    }
    if dispatcher == "togglespecialworkspace" {
        return json!({ "id": "workspace.toggle-special", "args": {} });
    }
    if dispatcher == "movewindow" && flags == "m" {
        return json!({ "id": "window.drag", "args": {} });
    }
    if dispatcher == "resizewindow" && flags == "m" {
        return json!({ "id": "window.resize-drag", "args": {} });
    }
    if dispatcher == "movewindow" {
        return json!({ "id": "window.move", "args": { "direction": arg } });
    }
    if dispatcher == "movefocus" {
        return json!({ "id": "window.focus", "args": { "direction": arg } });
    }
    if dispatcher == "resizeactive" {
        return json!({ "id": "window.resize", "args": { "delta": arg } });
    }
    if dispatcher == "togglefloating" {
        return json!({ "id": "window.toggle-float", "args": {} });
    }
    if dispatcher == "layoutmsg" {
        if let Some(rest) = arg.strip_prefix("focus ") {
            return json!({ "id": "scrolling.focus", "args": { "direction": rest.split(' ').next().unwrap_or("") } });
        }
        if let Some(rest) = arg.strip_prefix("movewindowto ") {
            return json!({ "id": "scrolling.move-window", "args": { "direction": rest.split(' ').next().unwrap_or("") } });
        }
        if let Some(rest) = arg.strip_prefix("colresize ") {
            let delta = rest.split(' ').next().unwrap_or("");
            if delta == "+conf" {
                return json!({ "id": "scrolling.toggle-full-column", "args": {} });
            }
            return json!({ "id": "scrolling.resize-column", "args": { "delta": delta } });
        }
        if arg == "promote" {
            return json!({ "id": "scrolling.promote", "args": {} });
        }
        if arg == "togglefit" {
            return json!({ "id": "scrolling.toggle-fit", "args": {} });
        }
        if let Some(rest) = arg.strip_prefix("swapcol ") {
            return json!({ "id": "scrolling.swap-column", "args": { "direction": rest.split(' ').next().unwrap_or("") } });
        }
        if let Some(rest) = arg.strip_prefix("movecoltoworkspace ") {
            return json!({ "id": "scrolling.move-column-workspace", "args": { "index": rest.split(' ').next().unwrap_or("") } });
        }
    }
    if dispatcher == "exec" {
        if arg == "playerctl play-pause" && flags == "l" {
            return json!({ "id": "media.play-pause-locked", "args": {} });
        }
        if arg == "playerctl play-pause" {
            return json!({ "id": "media.play-pause", "args": {} });
        }
        if arg == "playerctl previous" {
            return json!({ "id": "media.prev", "args": {} });
        }
        if arg == "playerctl next" {
            return json!({ "id": "media.next", "args": {} });
        }
        if arg == "playerctl stop" && flags == "l" {
            return json!({ "id": "media.stop-locked", "args": {} });
        }
        if arg.starts_with("wpctl set-volume -l 1 @DEFAULT_AUDIO_SINK@ 10%+") {
            return json!({ "id": "audio.volume-up", "args": {} });
        }
        if arg.starts_with("wpctl set-volume -l 1 @DEFAULT_AUDIO_SINK@ 10%-") {
            return json!({ "id": "audio.volume-down", "args": {} });
        }
        if arg.starts_with("wpctl set-mute @DEFAULT_AUDIO_SINK@ toggle") {
            return json!({ "id": "audio.mute-toggle", "args": {} });
        }
        if arg.starts_with("wiredos brightness +5") {
            return json!({ "id": "brightness.up", "args": {} });
        }
        if arg.starts_with("wiredos brightness -5") {
            return json!({ "id": "brightness.down", "args": {} });
        }
        if arg == "notify-send \"Soon\"" {
            return json!({ "id": "system.calculator", "args": {} });
        }
        if arg == "loginctl lock-session" && flags == "l" {
            return json!({ "id": "system.lock-locked", "args": {} });
        }
        if arg == "loginctl lock-session" {
            return json!({ "id": "system.lock", "args": {} });
        }
        if arg == "axctl monitor set-dpms 0 0" {
            return json!({ "id": "system.dpms-off", "args": {} });
        }
        if arg == "axctl monitor set-dpms 0 1" {
            return json!({ "id": "system.dpms-on", "args": {} });
        }
        return json!({ "id": "command.run", "args": { "command": arg } });
    }
    json!({
        "id": "legacy.dispatcher",
        "args": {
            "dispatcher": dispatcher,
            "argument": arg,
            "flags": flags,
        }
    })
}

/// `KeybindActions.js`:226-239 — `ensureAction`: `{id, args?}` → clone with
/// default args filled; `{dispatcher, …}` → `actionFromLegacy`; else `None`.
pub(super) fn ensure_action(action: &Value) -> Option<Value> {
    if action.get("id").and_then(Value::as_str).is_some() {
        let mut fixed = action.clone();
        if fixed.get("args").is_none() {
            let id = fixed
                .get("id")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            if let Some(obj) = fixed.as_object_mut() {
                obj.insert("args".to_string(), Value::Object(default_args(&id)));
            }
        }
        return Some(fixed);
    }
    if let Some(dispatcher) = action.get("dispatcher").and_then(Value::as_str) {
        let argument = action.get("argument").and_then(Value::as_str).unwrap_or("");
        let flags = action.get("flags").and_then(Value::as_str).unwrap_or("");
        return Some(action_from_legacy(dispatcher, argument, flags));
    }
    None
}

/// `KeybindActions.js`:310-364 — `normalizeCustomBinds`: legacy binds
/// (`{name, modifiers, key, dispatcher, argument, flags}`) and legacy-shaped
/// actions become the new `{name, keys[], actions[], enabled}` format.
/// Returns `(changed, binds)`.
pub(super) fn normalize_custom_binds(binds: &[Value]) -> (bool, Vec<Value>) {
    let mut changed = false;
    let mut normalized = Vec::with_capacity(binds.len());
    for bind in binds {
        let bind = if bind.is_object() {
            bind.clone()
        } else {
            json!({})
        };
        if bind.get("keys").is_none() || bind.get("actions").is_none() {
            changed = true;
            let name = bind.get("name").and_then(Value::as_str).unwrap_or("");
            let modifiers: Vec<Value> = bind
                .get("modifiers")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();
            let key = bind.get("key").and_then(Value::as_str).unwrap_or("");
            let dispatcher = bind.get("dispatcher").and_then(Value::as_str).unwrap_or("");
            let argument = bind.get("argument").and_then(Value::as_str).unwrap_or("");
            let flags = bind.get("flags").and_then(Value::as_str).unwrap_or("");
            let mut action = action_from_legacy(dispatcher, argument, flags);
            if let Some(obj) = action.as_object_mut() {
                obj.insert("layouts".to_string(), json!([]));
            }
            normalized.push(json!({
                "name": name,
                "keys": [{ "modifiers": modifiers, "key": key }],
                "actions": [action],
                "enabled": bind.get("enabled") != Some(&json!(false)),
            }));
            continue;
        }
        let mut actions = Vec::new();
        let mut action_changed = false;
        if let Some(list) = bind.get("actions").and_then(Value::as_array) {
            for action in list {
                let action = if action.is_object() {
                    action
                } else {
                    &json!({})
                };
                // `action.layouts || []` (JS truthiness): keep the value
                // verbatim when present, empty list otherwise.
                let layouts = match action.get("layouts") {
                    Some(v) if !v.is_null() => v.clone(),
                    _ => json!([]),
                };
                if action.get("dispatcher").and_then(Value::as_str).is_some() {
                    action_changed = true;
                    let dispatcher = action
                        .get("dispatcher")
                        .and_then(Value::as_str)
                        .unwrap_or("");
                    let argument = action.get("argument").and_then(Value::as_str).unwrap_or("");
                    let flags = action.get("flags").and_then(Value::as_str).unwrap_or("");
                    let mut mapped = action_from_legacy(dispatcher, argument, flags);
                    if let Some(obj) = mapped.as_object_mut() {
                        obj.insert("layouts".to_string(), json!(layouts));
                    }
                    actions.push(mapped);
                } else if action.get("id").and_then(Value::as_str).is_none() {
                    action_changed = true;
                    let mut mapped = action_from_legacy("", "", "");
                    if let Some(obj) = mapped.as_object_mut() {
                        obj.insert("layouts".to_string(), json!(layouts));
                    }
                    actions.push(mapped);
                } else {
                    let mut fixed = ensure_action(action)
                        .unwrap_or_else(|| json!({ "id": "legacy.dispatcher", "args": {} }));
                    if let Some(obj) = fixed.as_object_mut() {
                        obj.insert("layouts".to_string(), json!(layouts));
                    }
                    actions.push(fixed);
                }
            }
        }
        if action_changed {
            changed = true;
        }
        let keys = bind
            .get("keys")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        normalized.push(json!({
            "name": bind.get("name").and_then(Value::as_str).unwrap_or(""),
            "keys": keys,
            "actions": actions,
            "enabled": bind.get("enabled") != Some(&json!(false)),
        }));
    }
    (changed, normalized)
}
