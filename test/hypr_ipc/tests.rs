use super::{
    build_ai_mode_lua, build_compositor_config_lua, build_dispatch_lua, build_gamemode_lua,
    format_border_color_for_lua, format_color_for_compositor, lua_literal, send_shortcut_lua,
};

#[test]
fn builds_native_send_shortcut_and_rejects_lua_injection() {
    assert_eq!(
        send_shortcut_lua("CTRL V").unwrap(),
        "return hl.dispatch(hl.dsp.send_shortcut({ mods = \"CTRL\", key = \"V\" }))"
    );
    assert!(send_shortcut_lua("CTRL\"})); os.execute('x') -- v").is_err());
}

#[test]
fn dispatch_escapes_dynamic_selectors_and_uses_current_window_fields() {
    assert_eq!(
        build_dispatch_lua("focuswindow address:0xabc").unwrap(),
        "return hl.dispatch(hl.dsp.focus({ window = \"address:0xabc\" }))"
    );
    assert_eq!(
        build_dispatch_lua("resizewindowpixel exact 880 760,address:0xabc").unwrap(),
        "return hl.dispatch(hl.dsp.window.resize({window = \"address:0xabc\", x = 880, y = 760, relative = false}))"
    );

    let escaped = build_dispatch_lua("focuswindow class:x\")); os.execute('bad') --").unwrap();
    assert!(escaped.contains("class:x\\\")); os.execute('bad') --"));
    assert!(build_dispatch_lua("return os.execute('bad')").is_err());
    assert!(build_dispatch_lua("resizewindowpixel exact 10; os.execute('bad') 20").is_err());
}

#[test]
fn compositor_data_merges_workspaces_and_clients_and_scopes_fullscreen_1_to_1() {
    use super::{CompositorData, is_compositor_sync_event};

    let monitors = vec![
        serde_json::json!({"id": 0, "name": "DP-2", "width": 1920, "height": 1080, "transform": 0, "focused": true, "activeWorkspace": {"id": 2, "name": "2"}}),
        serde_json::json!({"id": 1, "name": "HDMI-A-2", "width": 1920, "height": 1080, "transform": 3, "focused": false, "activeWorkspace": {"id": 5, "name": "5"}}),
    ];
    // Workspace 4 reported authoritative windows=2 even without client list entry; ws 5 has client
    let workspaces = vec![
        serde_json::json!({"id": 4, "name": "4", "monitor": "DP-2", "monitorID": 0, "windows": 2}),
        serde_json::json!({"id": 5, "name": "5", "monitor": "HDMI-A-2", "monitorID": 1, "windows": 0}),
        serde_json::json!({"id": -99, "name": "special:magic", "monitor": "DP-2", "monitorID": 0, "windows": 1}),
    ];
    let clients = vec![
        serde_json::json!({"address": "0x1", "class": "kitty", "title": "sh", "monitor": 0, "fullscreen": true, "workspace": {"id": 1, "name": "1"}}),
        serde_json::json!({"address": "0x2", "class": "zen", "title": "web", "monitor": 1, "fullscreen": true, "workspace": {"id": 5, "name": "5"}}),
    ];

    let cd = CompositorData::from_json(&monitors, &workspaces, &clients);
    assert!(cd.workspace_occupation.contains(&4));
    assert!(cd.workspace_occupation.contains(&1));
    assert!(cd.workspace_occupation.contains(&5));
    assert!(!cd.workspace_occupation.contains(&-99));
    assert_eq!(cd.addresses, vec!["0x1", "0x2"]);
    assert_eq!(cd.window_by_address["0x2"].class, "zen");
    assert_eq!(cd.workspace_windows[&5].len(), 1);

    // DP-2 active ws is 2 -> client on ws 1 fullscreen must NOT mark DP-2 fullscreen!
    assert!(!cd.monitor_has_fullscreen("DP-2"));
    // HDMI-A-2 active ws is 5 -> fullscreen client on (monitor 1, ws 5) DOES mark HDMI-A-2 fullscreen!
    assert!(cd.monitor_has_fullscreen("HDMI-A-2"));
    assert_eq!((cd.monitors[0].width, cd.monitors[0].height), (1920, 1080));
    assert_eq!((cd.monitors[1].width, cd.monitors[1].height), (1080, 1920));
    assert!(is_compositor_sync_event("focusedmonv2>>DP-2,3,3"));
    assert!(is_compositor_sync_event("createworkspacev2>>4,work"));

    use super::HyprIpc;
    assert_eq!(
        HyprIpc::parse_cursor_pos(r#"{"x": 420, "y": 195}"#),
        Some((420, 195))
    );
    assert_eq!(HyprIpc::parse_cursor_pos("880, 512"), Some((880, 512)));
    assert_eq!(HyprIpc::parse_cursor_pos("invalid"), None);
}

#[test]
fn compositor_config_lua_colors_gamemode_and_layout_match_qml_1_to_1() {
    let mut palette = serde_json::Map::new();
    palette.insert("primary".into(), serde_json::json!("#cba6f7"));
    palette.insert("surface".into(), serde_json::json!("#1e1e2e"));
    palette.insert("shadow".into(), serde_json::json!("#000000"));
    palette.insert("surface_bright".into(), serde_json::json!("#45475a"));

    assert_eq!(
        format_color_for_compositor("primary", &palette, None),
        "rgb(cba6f7)"
    );
    assert_eq!(
        format_color_for_compositor("shadow", &palette, Some(0.5)),
        "rgba(00000080)"
    );

    let grad = vec!["primary".to_string(), "surface".to_string()];
    assert_eq!(
        format_border_color_for_lua(Some(&grad), 45, "surfaceBright", &palette),
        serde_json::json!({"colors": ["rgb(cba6f7)", "rgb(1e1e2e)"], "angle": 45})
    );
    assert_eq!(
        format_border_color_for_lua(None, 45, "surfaceBright", &palette),
        serde_json::json!("rgb(45475a)")
    );

    let obj = serde_json::json!({
        "good_key": "hi",
        "bad-key": 123,
        "flag": true,
        "empty": null,
    });
    assert_eq!(
        lua_literal(&obj),
        "{empty = nil, flag = true, good_key = \"hi\"}"
    );

    let mut comp = serde_json::Map::new();
    comp.insert("syncRoundness".into(), serde_json::json!(true));
    comp.insert("gapsIn".into(), serde_json::json!(4));
    let mut theme = serde_json::Map::new();
    theme.insert("roundness".into(), serde_json::json!(20));

    let lua = build_compositor_config_lua(&comp, &theme, &palette, Some("master"));
    assert!(lua.starts_with("hl.config("));
    assert!(lua.contains("rounding = 20"));
    assert!(lua.contains("gaps_in = 4"));
    assert!(lua.contains("layout = \"master\""));
    assert!(lua.contains("color = \"rgba(00000080)\""));
    assert!(!lua.contains("ignore_window"));

    let gm = build_gamemode_lua();
    assert!(gm.contains("animations = {enabled = false}"));
    assert!(gm.contains("fullscreen_opacity = 1.0"));
    assert!(gm.contains("rounding = 0"));
    assert!(gm.contains("border_size = 1"));
}

#[test]
fn ai_mode_lua_disables_effects_without_touching_layout() {
    // B4.3 (task 20): el modo IA apaga animaciones/sombras/blur pero
    // no toca gaps, bordes, rounding ni opacidad (a diferencia de
    // gamemode, que los fuerza).
    let ai = build_ai_mode_lua();
    assert!(ai.starts_with("hl.config("));
    assert!(ai.contains("animations = {enabled = false}"));
    assert!(ai.contains("shadow = {enabled = false}"));
    assert!(ai.contains("blur = {enabled = false}"));
    assert!(!ai.contains("gaps_in"));
    assert!(!ai.contains("gaps_out"));
    assert!(!ai.contains("rounding"));
    assert!(!ai.contains("opacity"));
    assert!(!ai.contains("border_size"));
}

#[test]
fn resolves_active_window_title_independently_per_monitor() {
    let mut data = super::CompositorData::default();
    data.monitors.push(super::CompositorMonitor {
        id: 0,
        name: "HDMI-A-1".into(),
        active_workspace_id: 1,
        focused: true,
        ..Default::default()
    });
    data.monitors.push(super::CompositorMonitor {
        id: 1,
        name: "eDP-1".into(),
        active_workspace_id: 2,
        focused: false,
        ..Default::default()
    });
    data.window_list.push(super::CompositorClient {
        address: "0x1".into(),
        title: "Kitty Terminal".into(),
        workspace_id: 1,
        focus_history_id: 0,
        ..Default::default()
    });
    data.window_list.push(super::CompositorClient {
        address: "0x2".into(),
        title: "Firefox Browser".into(),
        workspace_id: 2,
        focus_history_id: 1,
        ..Default::default()
    });
    assert_eq!(
        data.active_window_title_for_monitor("HDMI-A-1", Some("0x1")),
        "Kitty Terminal"
    );
    assert_eq!(
        data.active_window_title_for_monitor("eDP-1", Some("0x1")),
        "Firefox Browser"
    );
}

#[test]
fn discovers_newest_hypr_session_socket() {
    use std::fs;
    use std::time::{Duration, SystemTime};

    let base = std::env::temp_dir().join(format!(
        "wiredos-hypr-disc-{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::create_dir_all(&base).unwrap();
    let set_mtime = |path: &std::path::Path, secs: u64| {
        // Apertura read-only: válida también para directorios (el
        // descubrimiento compara el mtime del DIRECTORIO de sesión).
        let file = fs::File::open(path).unwrap();
        let times =
            fs::FileTimes::new().set_modified(SystemTime::UNIX_EPOCH + Duration::from_secs(secs));
        file.set_times(times).unwrap();
    };

    // Sesión vieja con socket + sesión nueva con socket + dir sin socket.
    let old = base.join("aaaa-old");
    fs::create_dir(&old).unwrap();
    fs::write(old.join(".socket.sock"), b"").unwrap();
    set_mtime(&old, 1);
    let new = base.join("zzzz-new");
    fs::create_dir(&new).unwrap();
    fs::write(new.join(".socket.sock"), b"").unwrap();
    set_mtime(&new, 100);
    fs::create_dir(base.join("no-socket")).unwrap();

    let found = super::discover_session_socket(&base).unwrap();
    assert_eq!(found, new.join(".socket.sock"));
    assert_eq!(
        found.with_file_name(".socket2.sock"),
        new.join(".socket2.sock")
    );

    // Root vacío → None.
    let empty = base.join("empty");
    fs::create_dir(&empty).unwrap();
    assert_eq!(super::discover_session_socket(&empty), None);

    fs::remove_dir_all(&base).unwrap();
}

#[test]
fn fullscreen_flag_treats_only_mode_2_as_covering() {
    use serde_json::json;
    assert!(!super::parse_fullscreen_flag(&json!(0)));
    // maximize (mode 1) must NOT be conflated with true fullscreen
    assert!(!super::parse_fullscreen_flag(&json!(1)));
    assert!(super::parse_fullscreen_flag(&json!(2)));
    // boolean sources (niri) pass through
    assert!(super::parse_fullscreen_flag(&json!(true)));
    assert!(!super::parse_fullscreen_flag(&json!(false)));
    assert!(!super::parse_fullscreen_flag(&serde_json::Value::Null));
}

#[test]
fn fullscreen_modes_are_per_monitor_and_survive_bursts() {
    let monitors = vec![
        serde_json::json!({"id": 0, "name": "DP-1", "width": 1920, "height": 1080, "transform": 0, "focused": true, "activeWorkspace": {"id": 1, "name": "1"}}),
        serde_json::json!({"id": 1, "name": "HDMI-A-1", "width": 1920, "height": 1080, "transform": 0, "focused": false, "activeWorkspace": {"id": 11, "name": "11"}}),
    ];
    let workspaces: Vec<serde_json::Value> = Vec::new();
    let client = |monitor: i64, ws: i32, mode: i64| serde_json::json!({"address": "0x1", "class": "foot", "title": "t", "monitor": monitor, "fullscreen": mode, "workspace": {"id": ws, "name": ws.to_string()}});

    // mode 2 on DP-1 covers only DP-1, even while HDMI-A-1 has a maximized client
    let cd = super::CompositorData::from_json(
        &monitors,
        &workspaces,
        &[client(0, 1, 2), client(1, 11, 1)],
    );
    assert!(cd.monitor_has_fullscreen("DP-1"));
    assert!(!cd.monitor_has_fullscreen("HDMI-A-1"));
    assert_eq!(
        cd.fullscreen_monitors(),
        vec!["DP-1".to_string()].into_iter().collect()
    );

    // burst downgrade: the same window goes fullscreen(2) -> maximize(1) -> none(0);
    // coverage must flip off on the first non-2 mode and stay off
    for mode in [1, 0] {
        let cd = super::CompositorData::from_json(&monitors, &workspaces, &[client(0, 1, mode)]);
        assert!(!cd.monitor_has_fullscreen("DP-1"));
        assert!(cd.fullscreen_monitors().is_empty());
    }

    // out-of-order workspace switch: a mode-2 client parked on an inactive
    // workspace of the monitor must not cover it
    let cd = super::CompositorData::from_json(&monitors, &workspaces, &[client(0, 2, 2)]);
    assert!(!cd.monitor_has_fullscreen("DP-1"));
}

#[test]
fn workspace_transition_matrix_covers_only_mode_2() {
    // User repro: WS normal (0) <-> WS maximized (1) <-> WS fullscreen (2)
    // <-> empty WS. Coverage (chrome hiding / zone drops) must flip on at
    // mode 2 ONLY, and off again whenever the mode-2 client is not on the
    // monitor's active workspace.
    let monitors = vec![serde_json::json!({
        "id": 0, "name": "DP-1", "width": 1920, "height": 1080, "transform": 0,
        "focused": true, "activeWorkspace": {"id": 1, "name": "1"},
    })];
    let workspaces: Vec<serde_json::Value> = Vec::new();
    let cases: [(i64, i32, bool); 5] = [
        (-1, 1, false), // empty workspace
        (0, 1, false),  // normal tiled app
        (1, 1, false),  // maximized (mode 1): chrome and zones stay intact
        (2, 1, true),   // true fullscreen (mode 2)
        (2, 2, false),  // mode-2 client parked on an inactive workspace
    ];
    for (mode, ws, covered) in cases {
        let clients: Vec<serde_json::Value> = if mode < 0 {
            Vec::new()
        } else {
            vec![serde_json::json!({
                "address": "0x9", "class": "foot", "title": "t", "monitor": 0,
                "fullscreen": mode, "workspace": {"id": ws, "name": ws.to_string()},
            })]
        };
        let cd = super::CompositorData::from_json(&monitors, &workspaces, &clients);
        assert_eq!(
            cd.fullscreen_monitors().len(),
            usize::from(covered),
            "mode={mode} ws={ws}",
        );
        assert_eq!(cd.monitor_has_fullscreen("DP-1"), covered, "mode={mode}");
    }
}
