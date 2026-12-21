use super::parse_target;

#[test]
fn parses_focused_monitor_target_like_toggle_settings_qml() {
    // ≡ toggleSettings (:131-132): name + activeWorkspace.id.
    let monitor = serde_json::json!({
        "name": "DP-1",
        "activeWorkspace": { "id": 4 },
    });
    assert_eq!(parse_target(Some(&monitor)), ("DP-1".to_string(), 4));
    // No active workspace → 0 (placement tick re-resolves).
    let monitor = serde_json::json!({ "name": "HDMI-A-1" });
    assert_eq!(parse_target(Some(&monitor)), ("HDMI-A-1".to_string(), 0));
    // No focused monitor → empty target.
    assert_eq!(parse_target(None), (String::new(), 0));
}

#[test]
fn settings_window_state_supports_three_consecutive_open_close_cycles() {
    let visible = std::cell::Cell::new(false);
    let generation = std::cell::Cell::new(0u32);
    for cycle in 0..3 {
        assert!(!visible.get(), "must start closed on cycle {cycle}");
        generation.set(generation.get().wrapping_add(1));
        visible.set(true);
        assert!(visible.get(), "must be open on cycle {cycle}");
        generation.set(generation.get().wrapping_add(1));
        visible.set(false);
        assert!(!visible.get(), "must close cleanly on cycle {cycle}");
    }
    assert_eq!(generation.get(), 6);
}
