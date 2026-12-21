//! defecto, `repairKeybinds` y lecturas/escrituras atómicas.

use super::*;

pub fn binds_json_path() -> PathBuf {
    std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
        .unwrap_or_else(|| PathBuf::from("/tmp"))
        .join("wiredos/binds.json")
}

/// Bootstrap document (≡ `writeAdapter()` on a missing file): `wiredos`
/// defaults + the 99 default custom binds + the `defaultWiredOSBinds` mirror
/// (present in the on-disk document; preserved on every save).
pub(super) fn default_doc() -> Value {
    json!({
        "wiredos": wiredos_defaults(),
        "custom": default_custom_binds(),
        "defaultWiredOSBinds": {
            "wiredos": {
                "launcher": { "modifiers": ["SUPER"], "key": "Super_L", "action": { "id": "wiredos.launcher", "args": {} } },
                "dashboard": { "modifiers": ["SUPER"], "key": "D", "action": { "id": "wiredos.dashboard", "args": {} } },
                "clipboard": { "modifiers": ["SUPER"], "key": "V", "action": { "id": "wiredos.clipboard", "args": {} } },
                "emoji": { "modifiers": ["SUPER"], "key": "PERIOD", "action": { "id": "wiredos.emoji", "args": {} } },
                "notes": { "modifiers": ["SUPER"], "key": "N", "action": { "id": "wiredos.notes", "args": {} } },
                "tmux": { "modifiers": ["SUPER"], "key": "T", "action": { "id": "wiredos.tmux", "args": {} } },
                "wallpapers": { "modifiers": ["SUPER"], "key": "COMMA", "action": { "id": "wiredos.wallpapers", "args": {} } }
            },
            "system": {
                "config": { "modifiers": ["SUPER", "SHIFT"], "key": "C", "action": { "id": "wiredos.config", "args": {} } },
                "lockscreen": { "modifiers": ["SUPER"], "key": "L", "action": { "id": "system.lock", "args": {} } },
                "overview": { "modifiers": ["SUPER"], "key": "TAB", "action": { "id": "wiredos.overview", "args": {} } },
                "powermenu": { "modifiers": ["SUPER"], "key": "ESCAPE", "action": { "id": "wiredos.powermenu", "args": {} } },
                "tools": { "modifiers": ["SUPER"], "key": "S", "action": { "id": "wiredos.tools", "args": {} } },
                "screenshot": { "modifiers": ["SUPER", "SHIFT"], "key": "S", "action": { "id": "wiredos.screenshot", "args": {} } },
                "screenrecord": { "modifiers": ["SUPER", "SHIFT"], "key": "R", "action": { "id": "wiredos.screenrecord", "args": {} } },
                "lens": { "modifiers": ["SUPER", "SHIFT"], "key": "A", "action": { "id": "wiredos.lens", "args": {} } },
                "reload": { "modifiers": ["SUPER", "ALT"], "key": "B", "action": { "id": "wiredos.reload", "args": {} } },
                "bar": { "modifiers": ["SUPER", "SHIFT"], "key": "B", "action": { "id": "wiredos.bar", "args": {} } },
                "quit": { "modifiers": ["SUPER", "CTRL", "ALT"], "key": "B", "action": { "id": "wiredos.quit", "args": {} } }
            }
        }
    })
}

/// document changed (caller re-saves). Operates in place on the parsed file
/// document (unknown top-level keys preserved).
pub(super) fn repair_binds_doc(doc: &mut Value) -> bool {
    let mut needs_update = false;
    if doc.get("wiredos").is_none() {
        if let Some(obj) = doc.as_object_mut() {
            obj.insert("wiredos".to_string(), json!({}));
        }
        needs_update = true;
    }

    // Nested → flat migration (:1247-1291): a `wiredos.dashboard` object
    // WITHOUT `modifiers` is the old nested shape; its children move to flat
    // keys gaining `argument` + `action`, then the nested object is deleted.
    let is_nested = doc
        .pointer("/wiredos/dashboard")
        .is_some_and(|v| v.is_object() && v.get("modifiers").is_none());
    if is_nested {
        let nested = doc
            .pointer("/wiredos/dashboard")
            .cloned()
            .unwrap_or_default();
        for (old, key, argument) in [
            ("widgets", "launcher", "wiredos run launcher"),
            ("dashboard", "dashboard", "wiredos run dashboard"),
            ("clipboard", "clipboard", "wiredos run clipboard"),
            ("emoji", "emoji", "wiredos run emoji"),
            ("notes", "notes", "wiredos run notes"),
            ("tmux", "tmux", "wiredos run tmux"),
            ("wallpapers", "wallpapers", "wiredos run wallpapers"),
        ] {
            if let Some(bind) = nested.get(old).cloned() {
                let mut migrated = bind;
                if let Some(obj) = migrated.as_object_mut() {
                    obj.insert("argument".to_string(), json!(argument));
                }
                // nested legacy binds carry no `.action`, so this is
                // `actionFromLegacy(dispatcher, argument, flags)` over the
                // migrated fields.
                let action = create_action(&migrated);
                if let Some(obj) = migrated.as_object_mut() {
                    obj.insert("action".to_string(), action);
                }
                if let Some(wiredos) = doc.pointer_mut("/wiredos").and_then(Value::as_object_mut) {
                    wiredos.insert(key.to_string(), migrated);
                }
            }
        }
        if let Some(wiredos) = doc.pointer_mut("/wiredos").and_then(Value::as_object_mut) {
            wiredos.remove("dashboard");
        }
        needs_update = true;
    }

    if doc.pointer("/wiredos/system").is_none() {
        if let Some(wiredos) = doc.pointer_mut("/wiredos").and_then(Value::as_object_mut) {
            wiredos.insert("system".to_string(), json!({}));
        }
        needs_update = true;
    }

    let defaults = wiredos_defaults();
    // Core binds (:1318-1332).
    for key in WIREDOS_CORE_KEYS {
        let present = doc
            .pointer(&format!("/wiredos/{key}"))
            .is_some_and(Value::is_object);
        if !present {
            if let Some(default_bind) = defaults.get(*key).cloned() {
                if let Some(wiredos) = doc.pointer_mut("/wiredos").and_then(Value::as_object_mut) {
                    wiredos.insert((*key).to_string(), create_clean_bind(&default_bind));
                }
                needs_update = true;
            }
        } else if doc.pointer(&format!("/wiredos/{key}/action")).is_none() {
            convert_legacy_bind(doc, &format!("/wiredos/{key}"));
            needs_update = true;
        }
    }
    // System binds (:1334-1348).
    for key in WIREDOS_SYSTEM_KEYS {
        let present = doc
            .pointer(&format!("/wiredos/system/{key}"))
            .is_some_and(Value::is_object);
        if !present {
            if let Some(default_bind) = defaults.get("system").and_then(|s| s.get(*key)).cloned() {
                if let Some(system) = doc
                    .pointer_mut("/wiredos/system")
                    .and_then(Value::as_object_mut)
                {
                    system.insert((*key).to_string(), create_clean_bind(&default_bind));
                }
                needs_update = true;
            }
        } else if doc
            .pointer(&format!("/wiredos/system/{key}/action"))
            .is_none()
        {
            convert_legacy_bind(doc, &format!("/wiredos/system/{key}"));
            needs_update = true;
        }
    }

    // Custom normalization (:1350-1356).
    if let Some(custom) = doc.get("custom").and_then(Value::as_array)
        && !custom.is_empty()
    {
        let (changed, binds) = normalize_custom_binds(custom);
        if changed {
            if let Some(obj) = doc.as_object_mut() {
                obj.insert("custom".to_string(), Value::Array(binds));
            }
            needs_update = true;
        }
    }

    needs_update
}

/// `repairKeybinds` `createAction` (:1303-1308): `.action` when present
/// (`ensureAction`), else `actionFromLegacy(dispatcher, argument, flags)`.
pub(super) fn create_action(bind: &Value) -> Value {
    if let Some(action) = bind.get("action")
        && let Some(fixed) = ensure_action(action)
    {
        return fixed;
    }
    let dispatcher = bind.get("dispatcher").and_then(Value::as_str).unwrap_or("");
    let argument = bind.get("argument").and_then(Value::as_str).unwrap_or("");
    let flags = bind.get("flags").and_then(Value::as_str).unwrap_or("");
    action_from_legacy(dispatcher, argument, flags)
}

/// `repairKeybinds` legacy → clean bind conversion (:1325-1331): add
/// `action`, remove `dispatcher`/`argument`/`flags`.
pub(super) fn convert_legacy_bind(doc: &mut Value, pointer: &str) {
    let action = doc.pointer(pointer).map(create_action);
    let Some(action) = action else { return };
    if let Some(obj) = doc.pointer_mut(pointer).and_then(Value::as_object_mut) {
        obj.insert("action".to_string(), action);
        obj.remove("dispatcher");
        obj.remove("argument");
        obj.remove("flags");
    }
}

/// `repairKeybinds` `createCleanBind` (:1310-1316).
pub(super) fn create_clean_bind(bind: &Value) -> Value {
    let modifiers = bind
        .get("modifiers")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let key = bind.get("key").and_then(Value::as_str).unwrap_or("");
    json!({
        "modifiers": modifiers,
        "key": key,
        "action": create_action(bind),
    })
}

/// Load the binds document (bootstrap + repair + normalize). Missing or
/// malformed file → the bootstrap defaults (≡ `createKeybindsTimer` /
/// `onLoaded` writing the adapter); repairs are persisted immediately
/// (≡ `setText(JSON.stringify(current, null, 2))`).
pub fn load_binds_doc() -> Value {
    load_binds_doc_at(&binds_json_path())
}

/// Path-parameterized core (testable).
pub fn load_binds_doc_at(path: &Path) -> Value {
    let parsed = std::fs::read_to_string(path)
        .ok()
        .and_then(|raw| serde_json::from_str::<Value>(raw.trim()).ok())
        .filter(|v| v.is_object());
    let mut doc = match parsed {
        Some(doc) => doc,
        None => default_doc(),
    };
    let mut needs_update = doc.get("custom").is_none() || doc.get("wiredos").is_none();
    if repair_binds_doc(&mut doc) {
        needs_update = true;
    }
    if needs_update {
        let _ = save_binds_doc_at(path, &doc);
    }
    doc
}

/// Atomic write ≡ `FileView { atomicWrites: true }` +
/// `JSON.stringify(current, null, 2)` (2-space indent = `to_vec_pretty`).
pub fn save_binds_doc(doc: &Value) -> std::io::Result<()> {
    save_binds_doc_at(&binds_json_path(), doc)
}

/// Path-parameterized core (testable).
pub fn save_binds_doc_at(path: &Path, doc: &Value) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let bytes = serde_json::to_vec_pretty(doc)
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
    let temporary = path.with_extension("json.tmp");
    std::fs::write(&temporary, bytes)?;
    std::fs::rename(temporary, path)
}
