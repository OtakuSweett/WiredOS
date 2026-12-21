use super::{
    ACTION_CATALOG, action_fields, action_from_legacy, action_options, action_options_for,
    binds_json_path, capitalize, create_clean_bind, default_args, default_custom_binds,
    describe_action, ensure_action, format_keybind, load_binds_doc_at, normalize_custom_binds,
    preview_keys_text, repair_binds_doc, save_binds_doc_at, string_vec, unique_layouts,
    wiredos_bind_entries, wiredos_default_for, wiredos_defaults,
};
use serde_json::json;

fn temp_path(name: &str) -> std::path::PathBuf {
    std::env::temp_dir().join(format!(
        "wiredos_binds_test_{}_{}_{}.json",
        name,
        std::process::id(),
        // Unique per test to survive parallel runs.
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.subsec_nanos())
            .unwrap_or(0)
    ))
}

#[test]
fn catalog_has_60_entries_with_one_hidden() {
    assert_eq!(ACTION_CATALOG.len(), 60);
    let hidden = ACTION_CATALOG.iter().filter(|a| a.hidden).count();
    assert_eq!(hidden, 1);
    // Only `legacy.dispatcher` is hidden and it is the last entry.
    assert_eq!(ACTION_CATALOG.last().unwrap().id, "legacy.dispatcher");
}

#[test]
fn action_options_exclude_hidden_legacy() {
    let options = action_options();
    assert_eq!(options.len(), 59);
    assert!(options.iter().all(|(id, _, _)| *id != "legacy.dispatcher"));
}

#[test]
fn action_options_for_appends_legacy_when_selected() {
    let base = action_options_for("wiredos.launcher");
    assert_eq!(base.len(), 59);
    let with_legacy = action_options_for("legacy.dispatcher");
    assert_eq!(with_legacy.len(), 60);
    assert_eq!(with_legacy.last().unwrap().0, "legacy.dispatcher");
    assert_eq!(with_legacy.last().unwrap().2, "Advanced");
}

#[test]
fn default_args_fills_catalog_fields() {
    let args = default_args("command.run");
    assert_eq!(args.get("command").and_then(|v| v.as_str()), Some(""));
    assert!(default_args("window.close").is_empty());
    let legacy = default_args("legacy.dispatcher");
    assert_eq!(legacy.len(), 3);
    assert!(legacy.contains_key("dispatcher"));
}

#[test]
fn action_fields_lookup() {
    assert_eq!(action_fields("command.run").len(), 1);
    assert_eq!(action_fields("command.run")[0].key, "command");
    assert!(action_fields("nonexistent.id").is_empty());
}

#[test]
fn describe_action_label_only() {
    // wiredos.launcher has no fields → bare label.
    let action = json!({ "id": "wiredos.launcher", "args": {} });
    assert_eq!(describe_action(&action), "Open Launcher");
}

#[test]
fn describe_action_appends_args() {
    let action = json!({ "id": "command.run", "args": { "command": "echo hi" } });
    assert_eq!(describe_action(&action), "Run Command · echo hi");
    // Empty args → label only.
    let action = json!({ "id": "command.run", "args": { "command": "" } });
    assert_eq!(describe_action(&action), "Run Command");
}

#[test]
fn describe_action_legacy() {
    let action = json!({
        "id": "legacy.dispatcher",
        "args": { "dispatcher": "exec", "argument": "foo", "flags": "" }
    });
    assert_eq!(describe_action(&action), "exec foo");
    let action = json!({
        "id": "legacy.dispatcher",
        "args": { "dispatcher": "exec", "argument": "", "flags": "" }
    });
    assert_eq!(describe_action(&action), "exec");
}

#[test]
fn action_from_legacy_killactive() {
    let action = action_from_legacy("killactive", "", "");
    assert_eq!(action["id"], json!("window.close"));
}

#[test]
fn action_from_legacy_workspace_variants() {
    assert_eq!(
        action_from_legacy("workspace", "e2", "")["id"],
        json!("workspace.switch-occupied")
    );
    assert_eq!(
        action_from_legacy("workspace", "+1", "")["id"],
        json!("workspace.switch-relative")
    );
    assert_eq!(
        action_from_legacy("workspace", "3", "")["id"],
        json!("workspace.switch")
    );
    assert_eq!(
        action_from_legacy("movetoworkspace", "special", "")["id"],
        json!("workspace.move-window-special")
    );
    assert_eq!(
        action_from_legacy("togglespecialworkspace", "", "")["id"],
        json!("workspace.toggle-special")
    );
}

#[test]
fn action_from_legacy_window_moves() {
    assert_eq!(
        action_from_legacy("movewindow", "l", "m")["id"],
        json!("window.drag")
    );
    assert_eq!(
        action_from_legacy("movewindow", "l", "")["id"],
        json!("window.move")
    );
    assert_eq!(
        action_from_legacy("movefocus", "r", "")["id"],
        json!("window.focus")
    );
    assert_eq!(
        action_from_legacy("togglefloating", "", "")["id"],
        json!("window.toggle-float")
    );
}

#[test]
fn action_from_legacy_exec_media() {
    assert_eq!(
        action_from_legacy("exec", "playerctl play-pause", "")["id"],
        json!("media.play-pause")
    );
    assert_eq!(
        action_from_legacy("exec", "playerctl play-pause", "l")["id"],
        json!("media.play-pause-locked")
    );
    assert_eq!(
        action_from_legacy("exec", "loginctl lock-session", "")["id"],
        json!("system.lock")
    );
}

#[test]
fn action_from_legacy_fallback() {
    let action = action_from_legacy("exec", "some custom thing", "");
    assert_eq!(action["id"], json!("command.run"));
    assert_eq!(action["args"]["command"], json!("some custom thing"));
    let unknown = action_from_legacy("totally_unknown", "x", "");
    assert_eq!(unknown["id"], json!("legacy.dispatcher"));
}

#[test]
fn ensure_action_fills_missing_args() {
    let fixed = ensure_action(&json!({ "id": "command.run" })).unwrap();
    assert_eq!(fixed["id"], json!("command.run"));
    assert!(fixed.get("args").is_some());
    // Legacy shape → actionFromLegacy.
    let fixed = ensure_action(&json!({ "dispatcher": "killactive" })).unwrap();
    assert_eq!(fixed["id"], json!("window.close"));
    // Garbage → None.
    assert!(ensure_action(&json!({ "foo": 1 })).is_none());
}

#[test]
fn normalize_converts_legacy_custom_bind() {
    let legacy = json!({
        "name": "Close",
        "modifiers": ["SUPER", "SHIFT"],
        "key": "Q",
        "dispatcher": "killactive",
        "argument": "",
        "flags": "",
        "enabled": true
    });
    let (changed, normalized) = normalize_custom_binds(&[legacy]);
    assert!(changed);
    assert_eq!(normalized.len(), 1);
    let b = &normalized[0];
    assert_eq!(b["name"], json!("Close"));
    assert_eq!(b["keys"][0]["key"], json!("Q"));
    assert_eq!(b["actions"][0]["id"], json!("window.close"));
    assert_eq!(b["enabled"], json!(true));
}

#[test]
fn normalize_preserves_new_format() {
    let modern = json!({
        "name": "Run",
        "keys": [{ "modifiers": ["SUPER"], "key": "R" }],
        "actions": [{ "id": "command.run", "args": { "command": "foot" }, "layouts": [] }],
        "enabled": true
    });
    let (changed, normalized) = normalize_custom_binds(std::slice::from_ref(&modern));
    assert!(!changed);
    assert_eq!(normalized[0], modern);
}

#[test]
fn normalize_maps_legacy_action_inside_new_format() {
    let bind = json!({
        "name": "Mixed",
        "keys": [{ "modifiers": [], "key": "F1" }],
        "actions": [{ "dispatcher": "killactive", "argument": "", "flags": "" }],
        "enabled": true
    });
    let (changed, normalized) = normalize_custom_binds(&[bind]);
    assert!(changed);
    assert_eq!(normalized[0]["actions"][0]["id"], json!("window.close"));
}

#[test]
fn default_custom_binds_count() {
    assert_eq!(default_custom_binds().len(), 99);
}

#[test]
fn wiredos_defaults_shape() {
    let defaults = wiredos_defaults();
    assert_eq!(defaults["launcher"]["key"], json!("Super_L"));
    assert_eq!(defaults["system"]["config"]["key"], json!("C"));
    assert_eq!(
        defaults["system"]["config"]["modifiers"],
        json!(["SUPER", "SHIFT"])
    );
}

#[test]
fn repair_nested_dashboard_to_flat() {
    let mut doc = json!({
        "wiredos": {
            "dashboard": {
                "widgets": { "modifiers": ["SUPER"], "key": "Q", "dispatcher": "exec", "argument": "wiredos run launcher", "flags": "" }
            }
        }
    });
    let changed = repair_binds_doc(&mut doc);
    assert!(changed);
    // `argument` + `action`; the nested `dashboard` container is deleted.
    let launcher = doc.pointer("/wiredos/launcher").unwrap();
    assert_eq!(launcher["key"], json!("Q"));
    assert_eq!(launcher["argument"], json!("wiredos run launcher"));
    assert!(launcher.get("action").is_some());
    // (:1289) deletes `wiredos.dashboard`, but the core-bind loop
    // (:1320-1324) then re-adds it from the adapter defaults → the default
    // clean bind (key "D"), NOT the user's nested child.
    let dashboard = doc.pointer("/wiredos/dashboard").unwrap();
    assert_eq!(dashboard["key"], json!("D"));
    assert_eq!(dashboard["action"]["id"], json!("wiredos.dashboard"));
    // system placeholder created and populated with defaults.
    assert!(doc.pointer("/wiredos/system/overview").is_some());
}

#[test]
fn repair_legacy_core_bind_gains_action() {
    let mut doc = json!({
        "wiredos": {
            "launcher": { "modifiers": ["SUPER"], "key": "Q", "dispatcher": "exec", "argument": "wiredos run launcher", "flags": "" }
        }
    });
    repair_binds_doc(&mut doc);
    let launcher = doc.pointer("/wiredos/launcher").unwrap();
    assert!(launcher.get("action").is_some());
    assert!(launcher.get("dispatcher").is_none());
    assert!(launcher.get("argument").is_none());
    assert!(launcher.get("flags").is_none());
}

#[test]
fn repair_adds_missing_core_binds() {
    let mut doc = json!({ "wiredos": {} });
    repair_binds_doc(&mut doc);
    // All 7 core + system present after repair.
    for key in [
        "launcher",
        "dashboard",
        "clipboard",
        "emoji",
        "notes",
        "tmux",
        "wallpapers",
    ] {
        assert!(
            doc.pointer(&format!("/wiredos/{key}")).is_some(),
            "missing core bind {key}"
        );
    }
    assert!(doc.pointer("/wiredos/system/overview").is_some());
}

#[test]
fn create_clean_bind_shape() {
    let bind = json!({ "modifiers": ["SUPER"], "key": "X", "dispatcher": "killactive" });
    let clean = create_clean_bind(&bind);
    assert_eq!(clean["modifiers"], json!(["SUPER"]));
    assert_eq!(clean["key"], json!("X"));
    assert_eq!(clean["action"]["id"], json!("window.close"));
}

#[test]
fn load_save_roundtrip() {
    let path = temp_path("roundtrip");
    let doc = json!({
        "wiredos": wiredos_defaults(),
        "custom": [],
        "defaultWiredOSBinds": { "wiredos": {} }
    });
    save_binds_doc_at(&path, &doc).unwrap();
    let loaded = load_binds_doc_at(&path);
    // Custom binds get bootstrapped/normalized on load, but the explicit
    // empty custom + wiredos defaults must survive.
    assert_eq!(loaded["wiredos"]["launcher"]["key"], json!("Super_L"));
    let _ = std::fs::remove_file(&path);
}

#[test]
fn load_missing_file_bootstraps_defaults() {
    let path = temp_path("missing");
    let _ = std::fs::remove_file(&path);
    let doc = load_binds_doc_at(&path);
    assert!(doc.get("wiredos").is_some());
    assert!(doc.get("custom").is_some());
    assert_eq!(doc["custom"].as_array().unwrap().len(), 99);
    let _ = std::fs::remove_file(&path);
}

#[test]
fn format_keybind_new_format() {
    let bind = json!({
        "keys": [
            { "modifiers": ["SUPER", "SHIFT"], "key": "Q" },
            { "modifiers": [], "key": "X" }
        ]
    });
    assert_eq!(format_keybind(&bind), "SUPER + SHIFT + Q, X");
}

#[test]
fn format_keybind_old_format() {
    let bind = json!({ "modifiers": ["SUPER"], "key": "D" });
    assert_eq!(format_keybind(&bind), "SUPER + D");
}

#[test]
fn preview_keys_text_variants() {
    assert_eq!(preview_keys_text(&[]), "?");
    let keys = vec![json!({ "modifiers": ["SUPER"], "key": "" })];
    assert_eq!(preview_keys_text(&keys), "SUPER + ?");
    let keys = vec![json!({ "modifiers": [], "key": "A" })];
    assert_eq!(preview_keys_text(&keys), "A");
}

#[test]
fn unique_layouts_dedupes_in_order() {
    let bind = json!({
        "actions": [
            { "layouts": ["dwindle", "master"] },
            { "layouts": ["master", "scrolling"] }
        ]
    });
    assert_eq!(
        unique_layouts(&bind),
        vec!["dwindle", "master", "scrolling"]
    );
}

#[test]
fn wiredos_bind_entries_order_and_names() {
    let doc = json!({
        "wiredos": {
            "launcher": { "modifiers": [], "key": "Q" },
            "system": { "overview": { "modifiers": [], "key": "T" } }
        }
    });
    let entries = wiredos_bind_entries(&doc);
    assert_eq!(entries.len(), 2);
    assert_eq!(entries[0].0, "Launcher");
    assert_eq!(entries[0].1, "wiredos.launcher");
    assert_eq!(entries[1].0, "Overview");
    assert_eq!(entries[1].1, "wiredos.system.overview");
}

#[test]
fn capitalize_first_char() {
    assert_eq!(capitalize("launcher"), "Launcher");
    assert_eq!(capitalize(""), "");
    assert_eq!(capitalize("overview"), "Overview");
}

#[test]
fn wiredos_default_for_returns_ensured_action() {
    let doc = json!({
        "defaultWiredOSBinds": {
            "wiredos": { "launcher": { "modifiers": ["SUPER"], "key": "Super_L", "action": { "id": "wiredos.launcher" } } }
        }
    });
    let default = wiredos_default_for(&doc, "wiredos", "launcher").unwrap();
    assert_eq!(default["key"], json!("Super_L"));
    assert_eq!(default["action"]["id"], json!("wiredos.launcher"));
    assert!(wiredos_default_for(&doc, "wiredos", "nonexistent").is_none());
}

#[test]
fn string_vec_handles_missing_and_null() {
    assert!(string_vec(None).is_empty());
    assert!(string_vec(Some(&json!(null))).is_empty());
    assert_eq!(string_vec(Some(&json!(["a", "b"]))), vec!["a", "b"]);
}

#[test]
fn binds_json_path_is_under_config() {
    let path = binds_json_path();
    assert!(path.ends_with("wiredos/binds.json"));
}
