use super::*;

#[test]
fn mods_service_install_enable_order_settings_rebuild_and_rollback_match_qml_1_to_1() {
    let base = std::env::temp_dir().join(format!("wiredos-mods-{}", std::process::id()));
    let _ = fs::remove_dir_all(&base);
    let mod_dir = base.join("sample-mod");
    fs::create_dir_all(&mod_dir).unwrap();
    fs::write(
        mod_dir.join("manifest.json"),
        r#"{"id":"sample-mod","name":"Sample Mod","version":"1.2.3","settings":[{"key":"accent","type":"string"}]}"#,
    )
    .unwrap();

    let mut mgr = ModsManager::open_at(base.join("registry.json"), "/usr/share/wiredos".into());
    assert!(mgr.status().mods.is_empty());

    let st = mgr.install(&mod_dir.to_string_lossy()).unwrap();
    assert_eq!(st.mods.len(), 1);
    assert_eq!(st.mods[0].id, "sample-mod");
    assert!(!st.mods[0].enabled);

    mgr.install("https://example.invalid/alpha-mod.git")
        .unwrap();
    assert_eq!(mgr.status().mods.len(), 2);

    // Move second item up & rebuild / rollback
    let st_reordered = mgr.move_mod("alpha-mod", Some("up"), None).unwrap();
    assert_eq!(st_reordered.mods[0].id, "alpha-mod");

    let st_enabled = mgr.set_enabled("sample-mod", true).unwrap();
    assert!(st_enabled.restart_required);
    assert!(st_enabled.mods[1].enabled);

    let set_res = mgr
        .set_setting("sample-mod", "accent", serde_json::json!("#cba6f7"))
        .unwrap();
    assert_eq!(set_res["values"]["accent"], "#cba6f7");
    assert_eq!(set_res["restartRequired"], true);

    let st_gen1 = mgr.rebuild().unwrap();
    assert_eq!(st_gen1.active_generation, "gen-1");
    let st_gen2 = mgr.rebuild().unwrap();
    assert_eq!(st_gen2.active_generation, "gen-2");
    assert_eq!(st_gen2.previous_generation, "gen-1");
    let st_back = mgr.rollback().unwrap();
    assert_eq!(st_back.active_generation, "gen-1");

    let st_toggled = mgr.set_mods_enabled(false).unwrap();
    assert!(st_toggled.mods_disabled);
    assert!(!st_toggled.restart_required);

    let _ = fs::remove_dir_all(&base);
}
