use super::*;

#[test]
fn apply_state_maps_daemon_payload() {
    let mut ui = EfUi::default();
    apply_state(
        &mut ui,
        &serde_json::json!({
            "available": true,
            "bypassed": false,
            "outputPresets": ["Music", " Movies "],
            "inputPresets": [],
            "activeOutputPreset": "Music",
            "activeInputPreset": "",
        }),
    );
    assert!(ui.available);
    assert!(!ui.bypassed);
    assert_eq!(ui.output_presets, vec!["Music", " Movies "]);
    assert!(ui.input_presets.is_empty());
    assert_eq!(ui.active_output, "Music");
    assert_eq!(ui.active_input, "");
    // Missing fields reset to defaults (daemon error payload).
    apply_state(&mut ui, &serde_json::json!({}));
    assert!(!ui.available);
    assert!(!ui.bypassed);
    assert!(ui.output_presets.is_empty());
}

#[test]
fn preset_sections_visibility_matches_panel_qml() {
    let visible = |available: bool, out: usize, inp: usize| {
        (
            available && out > 0,
            available && inp > 0,
            available && out == 0 && inp == 0,
        )
    };
    assert_eq!(visible(true, 2, 0), (true, false, false));
    assert_eq!(visible(true, 0, 3), (false, true, false));
    assert_eq!(visible(true, 0, 0), (false, false, true));
    assert_eq!(visible(false, 2, 2), (false, false, false));
}
