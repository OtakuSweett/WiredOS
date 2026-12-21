use super::*;

#[test]
fn keybind_actions_resolve_offsets_directions_and_custom_variants_match_js() {
    assert_eq!(format_offset(Some("2")), "+2");
    assert_eq!(format_offset(Some("-1")), "-1");
    assert_eq!(format_offset(Some("")), "0");
    assert_eq!(direction_to_letter(Some("Right")), "r");

    let rel = resolve_action(&serde_json::json!({
        "id": "workspace.switch-occupied",
        "args": { "offset": "1" }
    }))
    .unwrap();
    assert_eq!(rel.dispatcher, "workspace");
    assert_eq!(rel.argument, "e+1");

    let vol = resolve_action(&serde_json::json!({ "id": "audio.volume-up" })).unwrap();
    assert_eq!(vol.dispatcher, "exec");
    assert_eq!(vol.flags, "le");

    let monocle = resolve_action(&serde_json::json!({
        "id": "monocle.focus",
        "args": { "direction": "l" }
    }))
    .unwrap();
    assert_eq!(monocle.dispatcher, "cyclenext");
    assert_eq!(monocle.argument, "cycleprev");
}

#[test]
fn compositor_keybinds_batch_filters_layout_unbinds_previous_and_emits_safe_lua() {
    let cfg = serde_json::json!({
        "wiredos": {
            "launcher": {
                "modifiers": ["SUPER"],
                "key": "Space",
                "action": { "id": "wiredos.launcher" }
            },
            "system": {
                "lockscreen": {
                    "modifiers": ["SUPER"],
                    "key": "L",
                    "action": { "id": "wiredos.lockscreen" }
                },
                "reload": null
            }
        },
        "custom": [
            {
                "enabled": true,
                "keys": [{ "modifiers": ["SUPER"], "key": "H" }],
                "actions": [
                    { "id": "scrolling.promote", "layouts": ["scrolling"] },
                    { "id": "window.focus", "args": { "direction": "left" }, "layouts": ["dwindle"] }
                ]
            },
            {
                "enabled": false,
                "keys": [{ "modifiers": ["SUPER"], "key": "X" }],
                "actions": [{ "id": "window.close", "layouts": [] }]
            }
        ]
    });

    let prev = PreviousKeybindsSnapshot {
        combos: vec![KeyCombo {
            modifiers: vec!["SUPER".into()],
            key: "Z".into(),
        }],
    };

    let (batch, next_snap) = build_keybinds_batch(&cfg, "dwindle", Some(&prev));
    // 1 previous (SUPER+Z) + 4 current (Space, L, H, X)
    assert_eq!(batch.unbinds.len(), 5);
    assert_eq!(batch.unbinds[0].key, "Z");
    // Disabled SUPER+X produces no bind, scrolling.promote skipped for dwindle
    assert_eq!(batch.binds.len(), 2);
    assert_eq!(batch.binds[0].key, "Space");
    assert_eq!(batch.binds[0].flags, "r");
    assert_eq!(batch.binds[1].dispatcher, "movefocus");
    assert_eq!(batch.binds[1].argument, "l");
    assert_eq!(next_snap.combos.len(), 4);

    let lua = build_keybinds_lua_statements(&batch);
    assert!(lua.iter().any(|s| s.contains("hl.unbind(\"SUPER + Z\")")));
    assert!(lua.iter().any(|s| {
        s.contains("hl.bind(\"SUPER + Space\", hl.dsp.exec_cmd(\"wiredos run launcher\"), { release = true })")
    }));
    assert!(
        lua.iter()
            .any(|s| { s.contains("hl.bind(\"SUPER + H\", hl.dsp.focus({ direction = \"l\" }))") })
    );
}
