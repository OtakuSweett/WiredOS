use super::*;
use zbus::zvariant::{Array, Dict, StructureBuilder};

#[test]
fn build_entries_deduplicates_sni_and_running_apps() {
    let sni = vec![
        "org.kde.StatusNotifierItem-123-1".to_string(),
        "steam".to_string(),
    ];
    let running = vec!["steam".to_string(), "org.keepassxc.KeePassXC".to_string()];
    let entries = build_entries(&sni, &running);
    assert!(entries.iter().any(|e| e.tooltip == "Steam"));
    assert!(entries.iter().any(|e| e.tooltip == "KeePassXC"));
    assert_eq!(entries.iter().filter(|e| e.tooltip == "Steam").count(), 1);

    let dup_raw = vec![
        TrayEntry {
            id: "steam_1".into(),
            title: "Steam".into(),
            icon_name: "steam".into(),
            tooltip: "Steam".into(),
            ..TrayEntry::default()
        },
        TrayEntry {
            id: "steam_1".into(),
            title: "Steam".into(),
            icon_name: "steam".into(),
            tooltip: "Steam dup id".into(),
            ..TrayEntry::default()
        },
        TrayEntry {
            id: "steam_2".into(),
            title: "Steam".into(),
            icon_name: "steam".into(),
            tooltip: "Steam dup app".into(),
            ..TrayEntry::default()
        },
        TrayEntry {
            id: "nm".into(),
            title: "Network".into(),
            icon_name: "network".into(),
            tooltip: "Network".into(),
            ..TrayEntry::default()
        },
    ];
    let deduped = dedup_tray_entries(&dup_raw);
    assert_eq!(deduped.len(), 2);
    let (vis, ovf) = split_systray_items(&deduped, &["Network".into()]);
    assert_eq!(vis.len(), 1);
    assert_eq!(vis[0].id, "steam_1");
    assert_eq!(ovf.len(), 1);
    assert_eq!(ovf[0].id, "nm");
}

#[test]
fn sni_target_pixmap_tooltip_and_dbusmenu_match_systray_item_qml_1_to_1() {
    assert_eq!(
        parse_sni_target("/org/ayatana/NotificationItem/nm", Some(":1.42")),
        Some((":1.42".into(), "/org/ayatana/NotificationItem/nm".into()))
    );
    assert_eq!(
        parse_sni_target("org.kde.StatusNotifierItem-9-1/StatusNotifierItem", None),
        Some((
            "org.kde.StatusNotifierItem-9-1".into(),
            "/StatusNotifierItem".into()
        ))
    );
    assert_eq!(
        parse_sni_target("org.kde.StatusNotifierItem-9-1", None),
        Some((
            "org.kde.StatusNotifierItem-9-1".into(),
            "/StatusNotifierItem".into()
        ))
    );

    assert_eq!(
        resolve_tray_icon_name("/tmp/spotify-tray.png"),
        "spotify-client"
    );
    assert_eq!(resolve_tray_icon_name("nm-signal-75"), "nm-signal-75");

    assert_eq!(
        format_tray_tooltip("Wi-Fi", "nm", "Connected to Wired"),
        "Wi-Fi\nConnected to Wired"
    );
    assert_eq!(format_tray_tooltip("", "Steam", ""), "Steam");

    let pix = decode_largest_argb32_pixmap(&[
        (1, 1, vec![0x80, 0x10, 0x20, 0x30]),
        (2, 1, vec![0xff, 0xaa, 0xbb, 0xcc, 0x7f, 0x11, 0x22, 0x33]),
    ])
    .expect("largest valid pixmap");
    assert_eq!(pix.width, 2);
    assert_eq!(pix.height, 1);
    assert_eq!(
        pix.rgba,
        vec![0xaa, 0xbb, 0xcc, 0xff, 0x11, 0x22, 0x33, 0x7f]
    );

    let sig = zbus::zvariant::Signature::try_from("(ia{sv}av)").unwrap();
    let mut child_props = Dict::new(
        &zbus::zvariant::Signature::Str,
        &zbus::zvariant::Signature::Variant,
    );
    child_props
        .append(
            Value::from("label"),
            Value::Value(Box::new(Value::from("Open"))),
        )
        .unwrap();
    child_props
        .append(
            Value::from("toggle-type"),
            Value::Value(Box::new(Value::from("checkmark"))),
        )
        .unwrap();
    child_props
        .append(
            Value::from("toggle-state"),
            Value::Value(Box::new(Value::from(1i32))),
        )
        .unwrap();
    let child_node = StructureBuilder::new()
        .add_field(Value::I32(42))
        .add_field(Value::Dict(child_props))
        .add_field(Value::Array(Array::new(&sig)))
        .build()
        .unwrap();
    let child_val = Value::Structure(child_node);
    let parsed = parse_dbusmenu_node(&child_val).expect("parse node");
    assert_eq!(parsed.id, 42);
    assert_eq!(parsed.label, "Open");
    assert_eq!(parsed.button_type, 1);
    assert_eq!(parsed.check_state, 2);
    assert!(parsed.enabled);
    assert!(parsed.visible);

    assert_eq!(
        clean_systray_menu_text(":///   _Preferences  "),
        "Preferences"
    );
    assert!(systray_menu_is_image_icon("/usr/share/pixmaps/app.png"));
    assert!(!systray_menu_is_image_icon("preferences-system"));
    assert_eq!(systray_menu_chevron(false), "\u{25B8}");
    assert_eq!(systray_menu_chevron(true), "\u{25BE}");

    let root_children =
        parse_dbusmenu_root_children(vec![OwnedValue::try_from(child_val).unwrap()]);
    assert_eq!(root_children.len(), 1);
    assert_eq!(root_children[0].id, 42);
    assert_eq!(root_children[0].label, "Open");
}

#[test]
fn reorder_moves_dragged_before_target_and_rejects_noops() {
    let mut order = vec![
        "a".to_string(),
        "b".to_string(),
        "c".to_string(),
        "d".to_string(),
    ];
    assert!(reorder_systray_ids(&mut order, "d", "b"));
    assert_eq!(order, vec!["a", "d", "b", "c"]);
    // Same id and unknown dragged id are no-ops.
    assert!(!reorder_systray_ids(&mut order, "a", "a"));
    assert!(!reorder_systray_ids(&mut order, "zz", "b"));
    assert_eq!(order, vec!["a", "d", "b", "c"]);
    // Unknown target appends at the end.
    assert!(reorder_systray_ids(&mut order, "d", "never-seen"));
    assert_eq!(order, vec!["a", "b", "c", "d"]);
}

#[test]
fn reorder_rightward_drag_takes_target_slot() {
    // Rightward drag (dragged sits before target): the dragged item must
    // land in the target's original slot instead of snapping back to a
    // no-op. Regression for "reorder only worked towards the left".
    let mut two = vec!["a".to_string(), "b".to_string()];
    assert!(reorder_systray_ids(&mut two, "a", "b"));
    assert_eq!(two, vec!["b", "a"]);
    let mut four = vec![
        "a".to_string(),
        "b".to_string(),
        "c".to_string(),
        "d".to_string(),
    ];
    assert!(reorder_systray_ids(&mut four, "a", "c"));
    assert_eq!(four, vec!["b", "c", "a", "d"]);
}

#[test]
fn order_systray_overflow_keeps_unknown_ids_stable_at_the_end() {
    let ids = vec!["a", "b", "c", "d"];
    let order = vec!["c".to_string(), "a".to_string()];
    let sorted = order_systray_overflow(ids.clone(), &order, |s| s);
    assert_eq!(sorted, vec!["c", "a", "b", "d"]);
    // Empty order keeps the original sequence.
    let sorted = order_systray_overflow(ids.clone(), &[], |s| s);
    assert_eq!(sorted, ids);
}
