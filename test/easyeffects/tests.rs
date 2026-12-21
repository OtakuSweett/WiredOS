use super::*;

#[test]
fn parses_easyeffectsrc_and_updates_ini_keys_1_to_1() {
    let sample = "\
[EffectsPipelines]
bypass=true

[Presets]
lastLoadedOutputPreset=Laptop

[StreamOutputs]
mostUsedPresets=Bass Boosted,Speaker Sync
usedPresets=Bass Boosted:2,Laptop:1
";
    let parsed = parse_easyeffectsrc(sample);
    assert_eq!(parsed.bypassed, Some(true));
    assert_eq!(parsed.active_output_preset.as_deref(), Some("Laptop"));
    assert_eq!(
        parsed.used_output_presets,
        vec!["Bass Boosted", "Laptop", "Speaker Sync"]
    );

    let updated = set_ini_key(sample, "EffectsPipelines", "bypass", "false");
    assert_eq!(parse_easyeffectsrc(&updated).bypassed, Some(false));
    let with_input = set_ini_key(&updated, "Presets", "lastLoadedInputPreset", "MicClean");
    assert_eq!(
        parse_easyeffectsrc(&with_input)
            .active_input_preset
            .as_deref(),
        Some("MicClean")
    );
}

#[test]
fn collects_output_and_input_preset_stems_sorted_and_deduplicated() {
    let base = std::env::temp_dir().join(format!(
        "wiredos-easyeffects-presets-{}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&base);
    let root1 = base.join("user");
    let root2 = base.join("sys");
    fs::create_dir_all(root1.join("output")).unwrap();
    fs::create_dir_all(root2.join("output")).unwrap();
    fs::create_dir_all(root1.join("input")).unwrap();
    fs::write(root1.join("output/Warm.json"), b"{}").unwrap();
    fs::write(root2.join("output/Flat.json"), b"{}").unwrap();
    fs::write(root2.join("output/Warm.json"), b"{}").unwrap();
    fs::write(root2.join("output/ignore.txt"), b"x").unwrap();
    fs::write(root1.join("input/Voice.json"), b"{}").unwrap();

    let outputs = collect_presets_in_dirs(&[root1.clone(), root2], "output");
    assert_eq!(outputs, vec!["Flat", "Warm"]);
    let inputs = collect_presets_in_dirs(&[root1], "input");
    assert_eq!(inputs, vec!["Voice"]);

    let _ = fs::remove_dir_all(&base);
}
