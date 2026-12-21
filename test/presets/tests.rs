use super::*;
#[test]
fn name_guard_blocks_paths_and_shell_syntax() {
    assert!(PresetService::valid_name("Warm Light"));
    assert!(!PresetService::valid_name("../oops"));
    assert!(!PresetService::valid_name("name;touch"));
}

#[test]
fn preset_file_workflow_keeps_selection_and_active_name_consistent() {
    let root = std::env::temp_dir().join(format!(
        "wiredos-presets-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let config = root.join("config");
    let user = root.join("presets");
    let assets = root.join("assets");
    fs::create_dir_all(&config).unwrap();
    fs::create_dir_all(assets.join("Base")).unwrap();
    fs::write(config.join("bar.json"), "current-bar").unwrap();
    fs::write(config.join("dock.json"), "current-dock").unwrap();
    fs::write(config.join("system.json"), "excluded").unwrap();
    fs::write(assets.join("Base/bar.json"), "official-bar").unwrap();
    fs::write(assets.join("Base/info.json"), r#"{"author":"WiredOS"}"#).unwrap();
    let service = PresetService {
        config,
        user: user.clone(),
        assets,
    };

    assert_eq!(service.list()[0].name, "Base");
    assert!(service.is_official_name("Base"));
    assert!(!service.is_official_name("Mine"));
    service.ensure_presets_dir().unwrap();
    assert!(user.is_dir());

    service
        .save("Mine", &["dock.js".to_string(), "system.js".to_string()])
        .unwrap();
    assert!(user.join("Mine/dock.json").exists());
    assert!(!user.join("Mine/bar.json").exists());
    assert!(!user.join("Mine/system.json").exists());

    service.update("Mine", &["bar.js".to_string()]).unwrap();
    assert_eq!(
        fs::read_to_string(user.join("Mine/bar.json")).unwrap(),
        "current-bar"
    );
    service.apply("Base").unwrap();
    assert_eq!(service.active(), "Base");
    assert_eq!(
        fs::read_to_string(service.config.join("bar.json")).unwrap(),
        "official-bar"
    );

    service.rename("Mine", "Renamed").unwrap();
    service.apply("Renamed").unwrap();
    assert_eq!(service.active(), "Renamed");
    service.delete("Renamed").unwrap();
    assert!(service.active().is_empty());
    assert_eq!(
        service.list_payload()["presets"].as_array().unwrap().len(),
        1
    );
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn preset_command_load_payload_requires_non_empty_string_name() {
    assert_eq!(
        parse_preset_load_name(&serde_json::json!({ "name": "Warm Light" })),
        Some("Warm Light".to_string())
    );
    assert_eq!(
        parse_preset_load_name(&serde_json::json!({ "name": "" })),
        None
    );
    assert_eq!(
        parse_preset_load_name(&serde_json::json!({ "name": 42 })),
        None
    );
    assert_eq!(parse_preset_load_name(&serde_json::json!({})), None);
}

#[test]
fn catalog_excludes_lain_and_pins_wiredos_default_first() {
    let service = PresetService::new();
    let presets = service.list();
    assert!(!presets.is_empty());
    assert_eq!(presets[0].name, "WiredOS Default");
    assert!(presets[0].official);
    assert!(
        !presets.iter().any(|p| p.name == "Serial Experiments Lain"),
        "Serial Experiments Lain must be removed from built-in presets"
    );
}

#[test]
fn frutiger_aqua_and_caelestiax_presets_have_expected_properties() {
    let service = PresetService::new();
    let frutiger = service
        .find("Frutiger Aqua")
        .expect("Frutiger Aqua preset must exist");
    let f_bar: serde_json::Value =
        serde_json::from_slice(&fs::read(frutiger.path.join("bar.json")).unwrap()).unwrap();
    let f_dock: serde_json::Value =
        serde_json::from_slice(&fs::read(frutiger.path.join("dock.json")).unwrap()).unwrap();
    let f_notch: serde_json::Value =
        serde_json::from_slice(&fs::read(frutiger.path.join("notch.json")).unwrap()).unwrap();
    let f_ws: serde_json::Value =
        serde_json::from_slice(&fs::read(frutiger.path.join("workspaces.json")).unwrap()).unwrap();
    let f_theme: serde_json::Value =
        serde_json::from_slice(&fs::read(frutiger.path.join("theme.json")).unwrap()).unwrap();

    assert_eq!(f_bar["position"], "bottom");
    assert_eq!(f_dock["theme"], "integrated");
    assert_eq!(f_notch["theme"], "island");
    assert_eq!(f_notch["keepHidden"], false);
    assert_eq!(f_ws["showNumbers"], false);
    assert_eq!(f_ws["alwaysShowNumbers"], false);
    assert!(f_theme["srBarBg"]["gradient"].as_array().unwrap().len() >= 2);
    assert!(f_theme["srPrimary"]["gradient"].as_array().unwrap().len() >= 2);

    let cael = service
        .find("Caelestiax")
        .expect("Caelestiax preset must exist");
    let c_bar: serde_json::Value =
        serde_json::from_slice(&fs::read(cael.path.join("bar.json")).unwrap()).unwrap();
    let c_notch: serde_json::Value =
        serde_json::from_slice(&fs::read(cael.path.join("notch.json")).unwrap()).unwrap();
    let c_ws: serde_json::Value =
        serde_json::from_slice(&fs::read(cael.path.join("workspaces.json")).unwrap()).unwrap();

    assert_eq!(c_bar["position"], "left");
    assert_eq!(c_bar["pillStyle"], "squished");
    assert_eq!(c_notch["theme"], "default");
    assert_eq!(c_notch["keepHidden"], false);
    assert_eq!(c_ws["showNumbers"], false);
    assert_eq!(c_ws["alwaysShowNumbers"], false);
}

#[test]
fn all_repo_presets_have_valid_json_no_legacy_ui_paths_and_resolvable_launcher_icon() {
    let service = PresetService::new();
    let presets = service.list();
    assert!(!presets.is_empty());
    for preset in &presets {
        for file in &preset.files {
            let raw = fs::read_to_string(preset.path.join(file)).unwrap();
            let val: serde_json::Value = serde_json::from_str(&raw)
                .unwrap_or_else(|e| panic!("{}/{file}: invalid JSON: {e}", preset.name));
            assert!(
                val.is_object(),
                "{}/{file}: root must be JSON object",
                preset.name
            );
            assert!(
                !raw.contains("\"ui/assets/"),
                "{}/{file}: contains legacy ui/assets/ path",
                preset.name
            );
            if file == "bar.json" {
                let icon = val["launcherIcon"].as_str().unwrap_or("");
                if !icon.trim().is_empty() && icon.contains('/') {
                    let clean = icon.trim_start_matches('/').trim_start_matches("ui/");
                    let resolved = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                        .join("resources")
                        .join(clean);
                    assert!(
                        resolved.is_file(),
                        "{}: launcherIcon path does not exist: {icon}",
                        preset.name
                    );
                }
            }
        }
    }
}

#[test]
fn applying_preset_resets_missing_keys_from_wiredos_default_without_contamination() {
    let root = std::env::temp_dir().join(format!(
        "wiredos-presets-reset-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let config = root.join("config");
    let user = root.join("presets");
    let assets = root.join("assets");
    fs::create_dir_all(assets.join("WiredOS Default")).unwrap();
    fs::create_dir_all(assets.join("PresetA")).unwrap();
    fs::create_dir_all(assets.join("PresetB")).unwrap();

    fs::write(
        assets.join("WiredOS Default/bar.json"),
        r#"{"position":"top","pillStyle":"default","launcherIcon":""}"#,
    )
    .unwrap();
    fs::write(
        assets.join("PresetA/bar.json"),
        r#"{"position":"left","pillStyle":"squished","launcherIcon":"X"}"#,
    )
    .unwrap();
    fs::write(
        assets.join("PresetB/bar.json"),
        r#"{"position":"bottom"}"#, // intentionally omits pillStyle and launcherIcon
    )
    .unwrap();

    let service = PresetService {
        config: config.clone(),
        user,
        assets,
    };

    service.apply("PresetA").unwrap();
    let after_a: serde_json::Value =
        serde_json::from_slice(&fs::read(config.join("bar.json")).unwrap()).unwrap();
    assert_eq!(after_a["position"], "left");
    assert_eq!(after_a["pillStyle"], "squished");
    assert_eq!(after_a["launcherIcon"], "X");

    // Switching to PresetB must NOT retain PresetA's pillStyle or launcherIcon
    service.apply("PresetB").unwrap();
    let after_b: serde_json::Value =
        serde_json::from_slice(&fs::read(config.join("bar.json")).unwrap()).unwrap();
    assert_eq!(after_b["position"], "bottom");
    assert_eq!(after_b["pillStyle"], "default");
    assert_eq!(after_b["launcherIcon"], "");

    // Switching back to WiredOS Default restores exact defaults
    service.apply("WiredOS Default").unwrap();
    let after_def: serde_json::Value =
        serde_json::from_slice(&fs::read(config.join("bar.json")).unwrap()).unwrap();
    assert_eq!(after_def["position"], "top");
    assert_eq!(after_def["pillStyle"], "default");
    assert_eq!(after_def["launcherIcon"], "");

    let _ = fs::remove_dir_all(root);
}
