// Tests

use super::*;
use serde_json::json;

fn mod_json(id: &str, name: &str, enabled: bool) -> Value {
    json!({ "id": id, "name": name, "enabled": enabled, "valid": true, "compatible": true })
}

#[test]
fn field_readers_default_like_js_undefined() {
    let m = json!({ "id": "x" });
    assert_eq!(mod_str(&m, "name"), "");
    assert!(!mod_bool(&m, "enabled"));
    assert!(mod_arr(&m, "commands").is_empty());
    // `??` keeps an empty string, unlike a missing field.
    let m2 = json!({ "name": "" });
    assert_eq!(m2.get("name").and_then(Value::as_str), Some(""));
}

#[test]
fn state_label_and_color_follow_qml_chain() {
    assert_eq!(state_label(None), "");
    assert_eq!(state_color(None), ThemePalette::load().error);

    let invalid = json!({ "valid": false });
    assert_eq!(state_label(Some(&invalid)), tr("mods.package_error"));
    assert_eq!(state_color(Some(&invalid)), ThemePalette::load().error);

    let incompatible = json!({ "valid": true, "compatible": false });
    assert_eq!(state_label(Some(&incompatible)), tr("mods.incompatible"));

    let on = mod_json("a", "A", true);
    assert_eq!(state_label(Some(&on)), tr("mods.enabled"));
    assert_eq!(state_color(Some(&on)), ThemePalette::load().green);

    let off = mod_json("b", "B", false);
    assert_eq!(state_label(Some(&off)), tr("mods.disabled"));
    assert_eq!(state_color(Some(&off)), ThemePalette::load().error);

    let untested = json!({
        "valid": true, "compatible": true, "enabled": true, "untested": true
    });
    assert_eq!(state_color(Some(&untested)), ThemePalette::load().yellow);
}

#[test]
fn dependencies_ready_requires_every_dep_enabled() {
    assert!(dependencies_ready(&json!({})));
    assert!(dependencies_ready(&json!({ "dependencyState": [] })));
    let ok = json!({ "dependencyState": [{ "enabled": true }, { "enabled": true }] });
    assert!(dependencies_ready(&ok));
    let bad = json!({ "dependencyState": [{ "enabled": true }, { "enabled": false }] });
    assert!(!dependencies_ready(&bad));
    let missing = json!({ "dependencyState": [{ "enabled": false }] });
    assert!(!dependencies_ready(&missing));
}

#[test]
fn filtered_mods_search_matches_name_id_description() {
    let mods = vec![
        mod_json("alpha", "Alpha Theme", true),
        mod_json("beta-mod", "Something", false),
        json!({ "id": "gamma", "name": "Other", "description": "Has Widget inside", "enabled": true }),
    ];
    let hit = filtered_mods(&mods, "alpha", "name");
    assert_eq!(hit.len(), 1);
    assert_eq!(hit[0].get("id").and_then(Value::as_str), Some("alpha"));
    let by_id = filtered_mods(&mods, "BETA", "name");
    assert_eq!(by_id.len(), 1);
    assert_eq!(by_id[0].get("id").and_then(Value::as_str), Some("beta-mod"));
    let by_desc = filtered_mods(&mods, "widget", "name");
    assert_eq!(by_desc.len(), 1);
    assert_eq!(by_desc[0].get("id").and_then(Value::as_str), Some("gamma"));
    assert!(filtered_mods(&mods, "  ", "name").len() == 3);
    assert!(filtered_mods(&mods, "zzz", "name").is_empty());
}

#[test]
fn filtered_mods_sort_modes() {
    let mods = vec![
        json!({ "id": "a", "name": "Zeta", "enabled": false, "order": 2 }),
        json!({ "id": "b", "name": "Alpha", "enabled": true, "order": 0 }),
        json!({ "id": "c", "name": "", "enabled": true, "order": 1 }),
    ];
    let by_order = filtered_mods(&mods, "", "loadOrder");
    let ids: Vec<&str> = by_order
        .iter()
        .map(|m| m.get("id").and_then(Value::as_str).unwrap())
        .collect();
    assert_eq!(ids, ["b", "c", "a"]);

    // state: enabled first, ties fall through to name — `??` keeps the
    // empty-string name, so "c" (name "") sorts before "Alpha".
    let by_state = filtered_mods(&mods, "", "state");
    let ids: Vec<&str> = by_state
        .iter()
        .map(|m| m.get("id").and_then(Value::as_str).unwrap())
        .collect();
    assert_eq!(ids, ["c", "b", "a"]);

    // name: missing name falls back to id.
    let mods2 = vec![
        json!({ "id": "zz", "enabled": true }),
        json!({ "id": "aa", "name": "Mid", "enabled": true }),
    ];
    let by_name = filtered_mods(&mods2, "", "name");
    let ids: Vec<&str> = by_name
        .iter()
        .map(|m| m.get("id").and_then(Value::as_str).unwrap())
        .collect();
    assert_eq!(ids, ["aa", "zz"]);
}

#[test]
fn selected_mod_matches_then_falls_back() {
    let mods = vec![mod_json("a", "A", true), mod_json("b", "B", false)];
    assert_eq!(
        selected_mod(&mods, "b").and_then(|m| m.get("id").map(|v| v.to_string())),
        Some("\"b\"".to_string())
    );
    let first = selected_mod(&mods, "").expect("fallback");
    assert_eq!(first.get("id").and_then(Value::as_str), Some("a"));
    assert!(selected_mod(&[], "x").is_none());
}

#[test]
fn tr_falls_back_to_panel_map_for_missing_keys() {
    // `mods.bypass_title` lives only in the panel fallback map.
    assert_eq!(
        fallback_text("mods.bypass_title"),
        "Bypass WiredOS version check"
    );
    assert_eq!(tr("mods.bypass_title"), "Bypass WiredOS version check");
    assert_eq!(tr("mods.unknown_key_xyz"), "mods.unknown_key_xyz");
    // `mods.show_files` = "Show %1" (en.json); tr_arg substitutes %1.
    assert_eq!(tr_arg("mods.show_files", "3"), "Show 3");
}

#[test]
fn js_numeric_parsing_matches_int_parse_float() {
    assert_eq!(js_parse_int("12abc"), Some(12));
    assert_eq!(js_parse_int("-7"), Some(-7));
    assert_eq!(js_parse_int("+7"), Some(7));
    assert_eq!(js_parse_int(""), None);
    assert_eq!(js_parse_int("abc"), None);
    assert_eq!(js_parse_float("3.5"), Some(3.5));
    assert_eq!(js_parse_float(".5"), Some(0.5));
    assert_eq!(js_parse_float("1e3"), Some(1000.0));
    assert_eq!(js_parse_float("2abc"), Some(2.0));
    assert_eq!(js_parse_float(""), None);
    assert_eq!(js_parse_float("abc"), None);
}

#[test]
fn js_truthy_matches_qml_value_coercion() {
    assert!(!js_truthy(&Value::Null));
    assert!(!js_truthy(&json!(false)));
    assert!(!js_truthy(&json!(0)));
    assert!(!js_truthy(&json!("")));
    assert!(js_truthy(&json!(true)));
    assert!(js_truthy(&json!(1)));
    assert!(js_truthy(&json!("x")));
}

#[test]
fn apply_status_defaults_mirror_mods_service() {
    let ui = ModsUi::new();
    // Minimal payload: generationCurrent defaults true, modsEnabled
    // defaults true (modsDisabled absent), restartRequired false.
    apply_status(&ui, &json!({ "mods": [] }));
    assert!(ui.generation_current.get());
    assert!(ui.mods_enabled.get());
    assert!(!ui.restart_required.get());
    assert!(ui.loaded.get());
    assert!(ui.mods.borrow().is_empty());

    apply_status(
        &ui,
        &json!({
            "mods": [{ "id": "x" }],
            "modsDisabled": true,
            "restartRequired": true,
            "generationCurrent": false,
            "generationError": "boom",
            "bypassVersionCheck": true,
            "baseVersion": "1.2.3",
        }),
    );
    assert!(!ui.mods_enabled.get());
    assert!(ui.restart_required.get());
    assert!(!ui.generation_current.get());
    assert_eq!(&*ui.generation_error.borrow(), "boom");
    assert!(ui.bypass_version_check.get());
    assert_eq!(&*ui.base_version.borrow(), "1.2.3");
    assert_eq!(ui.mods.borrow().len(), 1);
}

#[test]
fn banner_text_priority_matches_qml() {
    let ui = ModsUi::new();
    ui.loaded.set(true);
    assert_eq!(banner_text(&ui), "");

    *ui.status_message_key.borrow_mut() = "mods.status_enabled".to_string();
    assert_eq!(banner_text(&ui), tr("mods.status_enabled"));

    ui.restart_required.set(true);
    assert_eq!(banner_text(&ui), tr("mods.restart_required"));
    ui.mods_enabled.set(false);
    assert_eq!(banner_text(&ui), tr("mods.restart_base_required"));

    ui.generation_current.set(false);
    *ui.generation_error.borrow_mut() = "broken gen".to_string();
    assert_eq!(
        banner_text(&ui),
        tr_arg("mods.rebuild_required", "broken gen")
    );

    *ui.error_message.borrow_mut() = "real error".to_string();
    assert_eq!(banner_text(&ui), "real error");
}
