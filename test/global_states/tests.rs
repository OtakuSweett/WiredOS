use super::*;
use serde_json::json;

#[test]
fn layout_payload_apply_cycle_and_visibility_match_global_states_qml_1_to_1() {
    let hypr_payload = build_layout_list_payload("master", false);
    assert_eq!(hypr_payload.compositor, "hyprland");
    assert_eq!(hypr_payload.active, "master");
    assert_eq!(hypr_payload.items.len(), 4);
    assert!(hypr_payload.items[1].current);

    let niri_payload = build_layout_list_payload("dwindle", true);
    assert_eq!(niri_payload.compositor, "niri");
    assert_eq!(niri_payload.active, "scrolling");
    assert_eq!(niri_payload.items.len(), 1);

    let mut gs = GlobalStates::default();
    gs.apply_layout_list(&hypr_payload);
    assert!(gs.compositor_layout_ready);
    assert_eq!(gs.compositor_layout, "master");
    assert!(!gs.set_compositor_layout("nonexistent", None));

    // Cycles master -> scrolling -> monocle -> dwindle
    assert_eq!(
        gs.cycle_compositor_layout(None).as_deref(),
        Some("scrolling")
    );
    assert_eq!(gs.cycle_compositor_layout(None).as_deref(), Some("monocle"));
    assert_eq!(gs.cycle_compositor_layout(None).as_deref(), Some("dwindle"));

    gs.active_screen = "DP-1".to_owned();
    gs.visibilities_by_screen.insert(
        "DP-1".to_owned(),
        ScreenVisibility {
            presets: true,
            ..ScreenVisibility::default()
        },
    );
    assert!(gs.get_notch_open("DP-1"));
    assert!(gs.get_active_presets());
    assert!(!gs.get_active_notch_open()); // presets alone does not flip legacy `notchOpen`
}

#[test]
fn theme_shell_and_compositor_snapshots_apply_and_discard_atomically() {
    let dir =
        std::env::temp_dir().join(format!("wiredos-global-states-snap-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();

    WiredConfig::write_qml_module_object_at(
        &dir,
        "theme",
        serde_json::json!({
            "roundness": 16,
            "font": "Inter",
            "srBg": { "opacity": 0.9, "gradient": [["background", 0.0]], "border": [] }
        })
        .as_object()
        .unwrap(),
    )
    .unwrap();
    WiredConfig::write_qml_module_object_at(
        &dir,
        "system",
        serde_json::json!({
            "idle": { "general": { "lock_cmd": "loginctl lock-session" }, "listeners": [] },
            "ocr": { "lang": "eng" }
        })
        .as_object()
        .unwrap(),
    )
    .unwrap();
    WiredConfig::write_qml_module_object_at(
        &dir,
        "compositor",
        serde_json::json!({ "gapsIn": 4, "gapsOut": 8, "shadowOffset": [0, 2] })
            .as_object()
            .unwrap(),
    )
    .unwrap();

    let mut gs = GlobalStates::default();
    gs.mark_theme_changed_at(&dir);
    gs.mark_shell_changed_at(&dir);
    gs.mark_compositor_changed_at(&dir);
    assert!(gs.pause_auto_save);

    // Mutate disk values to simulate live preview edits, then discard
    let mut mutated_theme = WiredConfig::read_qml_module_object_at(&dir, "theme");
    mutated_theme.insert("roundness".into(), json!(4));
    mutated_theme.insert(
        "srBg".into(),
        json!({ "opacity": 0.1, "gradient": [], "border": [["primary", 1.0]] }),
    );
    WiredConfig::write_qml_module_object_at(&dir, "theme", &mutated_theme).unwrap();

    let mut mutated_sys = WiredConfig::read_qml_module_object_at(&dir, "system");
    mutated_sys.insert(
        "idle".into(),
        json!({ "general": { "lock_cmd": "changed" }, "listeners": [{"timeout": 10}] }),
    );
    WiredConfig::write_qml_module_object_at(&dir, "system", &mutated_sys).unwrap();

    let mut mutated_comp = WiredConfig::read_qml_module_object_at(&dir, "compositor");
    mutated_comp.insert("gapsIn".into(), json!(24));
    WiredConfig::write_qml_module_object_at(&dir, "compositor", &mutated_comp).unwrap();

    gs.discard_theme_changes_at(&dir).unwrap();
    gs.discard_shell_changes_at(&dir).unwrap();
    gs.discard_compositor_changes_at(&dir).unwrap();

    assert!(!gs.pause_auto_save);
    assert!(!gs.theme_has_changes && !gs.shell_has_changes && !gs.compositor_has_changes);
    assert_eq!(
        WiredConfig::read_qml_module_object_at(&dir, "theme")["roundness"],
        16
    );
    assert_eq!(
        WiredConfig::read_qml_module_object_at(&dir, "theme")["srBg"]["opacity"],
        0.9
    );
    assert_eq!(
        WiredConfig::read_qml_module_object_at(&dir, "system")["idle"]["general"]["lock_cmd"],
        "loginctl lock-session"
    );
    assert_eq!(
        WiredConfig::read_qml_module_object_at(&dir, "compositor")["gapsIn"],
        4
    );

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn visibilities_screen_registry_active_module_prune_and_focus_close_match_qml_1_to_1() {
    use super::{GlobalStates, GlobalStatesCoordinator, VISIBILITY_MODULE_NAMES};
    use std::cell::Cell;

    assert_eq!(
        VISIBILITY_MODULE_NAMES,
        &[
            "launcher",
            "dashboard",
            "overview",
            "powermenu",
            "tools",
            "presets"
        ]
    );

    let mut gs = GlobalStates::default();
    let connected = vec!["DP-1".to_owned(), "HDMI-A-1".to_owned()];

    assert_eq!(
        gs.active_screen_name(None, &connected).as_deref(),
        Some("DP-1")
    );

    // setActiveModule enables on target screen and clears across all other modules/screens.
    gs.set_active_module("tools", Some("DP-1"), Some("DP-1"), &connected, None);
    assert_eq!(gs.current_active_module, "tools");
    assert!(gs.visibilities_by_screen["DP-1"].tools);

    gs.set_active_module(
        "powermenu",
        Some("HDMI-A-1"),
        Some("HDMI-A-1"),
        &connected,
        None,
    );
    assert_eq!(gs.current_active_module, "powermenu");
    assert!(!gs.visibilities_by_screen["DP-1"].tools);
    assert!(gs.visibilities_by_screen["HDMI-A-1"].powermenu);

    assert!(gs.on_focused_monitor_changed("DP-1"));
    assert!(gs.current_active_module.is_empty());
    assert!(!gs.visibilities_by_screen["HDMI-A-1"].powermenu);

    assert!(gs.prune_disconnected_screens(&["DP-1".to_owned()]));
    assert!(!gs.visibilities_by_screen.contains_key("HDMI-A-1"));

    let coord = GlobalStatesCoordinator::shared();
    let v1 = Rc::new(Cell::new(true));
    let v2 = Rc::new(Cell::new(true));
    let is1: Rc<dyn Fn() -> bool> = {
        let v1 = Rc::clone(&v1);
        Rc::new(move || v1.get())
    };
    let cl1: Rc<dyn Fn()> = {
        let v1 = Rc::clone(&v1);
        Rc::new(move || v1.set(false))
    };
    let is2: Rc<dyn Fn() -> bool> = {
        let v2 = Rc::clone(&v2);
        Rc::new(move || v2.get())
    };
    let cl2: Rc<dyn Fn()> = {
        let v2 = Rc::clone(&v2);
        Rc::new(move || v2.set(false))
    };
    let id1 = coord.register_bar_popup("tray", &is1, &cl1);
    let id2 = coord.register_bar_popup("tray", &is2, &cl2);
    assert!(!v1.get());
    assert!(v2.get());
    coord.unregister_bar_popup("tray", id1);
    coord.unregister_bar_popup("tray", id2);
}
