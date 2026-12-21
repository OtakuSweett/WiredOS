use super::{
    NOTIFICATION_LIST_VIEW_SPACING, NotificationAnimationConfig, NotificationAppIconSpec,
    NotificationImageSource, NotificationPopupItem, notification_action_buttons_height,
    notification_action_variant, notification_animation_sample,
    notification_animation_target_left_margin, notification_app_icon_fallback_glyph,
    notification_app_icon_glyph_fallback_applies, notification_app_icon_normalize_source,
    notification_app_icon_pulse_opacity, notification_delegate_is_valid,
    notification_delegate_layout_metrics, notification_delegate_sorted,
    notification_dismiss_button_variant, notification_group_by_summary,
    notification_group_drag_x_offset, notification_group_expand_button_caret,
    notification_group_expand_button_variant, notification_group_inner_spacing,
    notification_group_list_spacing, notification_group_toggle_expanded,
    notification_list_view_items, notification_popup_geometry, parse_notification_history_json,
    timeout_ms_for,
};
use std::path::PathBuf;

#[test]
fn popup_expiration_matches_qml_default_and_six_second_cap() {
    assert_eq!(timeout_ms_for(-1), 3000);
    assert_eq!(timeout_ms_for(0), 3000);
    assert_eq!(timeout_ms_for(2500), 2500);
    assert_eq!(timeout_ms_for(6000), 6000);
    assert_eq!(timeout_ms_for(60_000), 6000);
}

#[test]
fn action_buttons_height_matches_qml() {
    assert_eq!(notification_action_buttons_height(true, 2), 32);
    assert_eq!(notification_action_buttons_height(false, 2), 0);
    assert_eq!(notification_action_buttons_height(true, 0), 0);
}

#[test]
fn action_buttons_variant_matches_qml_states() {
    assert_eq!(notification_action_variant(2, true, true), "critical");
    assert_eq!(notification_action_variant(2, false, false), "critical");
    assert_eq!(notification_action_variant(1, true, true), "primary");
    assert_eq!(notification_action_variant(1, false, true), "focus");
    assert_eq!(notification_action_variant(1, false, false), "common");
}

#[test]
fn dismiss_button_variant_matches_qml_states() {
    assert_eq!(
        notification_dismiss_button_variant(2, true, true),
        "critical"
    );
    assert_eq!(
        notification_dismiss_button_variant(2, false, false),
        "critical"
    );
    assert_eq!(notification_dismiss_button_variant(1, true, true), "error");
    assert_eq!(notification_dismiss_button_variant(1, false, true), "focus");
    assert_eq!(
        notification_dismiss_button_variant(1, false, false),
        "common"
    );
}

#[test]
fn destroy_animation_matches_notification_animation_qml_1_to_1() {
    let cfg = NotificationAnimationConfig {
        parent_width: 320.0,
        ..NotificationAnimationConfig::default()
    };
    assert!(!cfg.is_discard_all);
    assert!(
        (notification_animation_target_left_margin(cfg.parent_width, cfg.dismiss_overshoot) - 60.0)
            .abs()
            < 1e-9
    );

    let start = notification_animation_sample(cfg, 0.0);
    assert!((start.left_margin - 0.0).abs() < 1e-9);
    assert!((start.scale - 1.0).abs() < 1e-9);
    assert!((start.opacity - 1.0).abs() < 1e-9);

    let mid = notification_animation_sample(cfg, 0.5);
    // OutBack(1.1) overshoots past target (60.0) around mid-curve
    assert!(mid.left_margin > 60.0);
    // OutQuad(0.5) = 0.75 -> scale = 0.85, opacity = 0.25
    assert!((mid.scale - 0.85).abs() < 1e-9);
    assert!((mid.opacity - 0.25).abs() < 1e-9);

    let end = notification_animation_sample(cfg, 1.0);
    assert!((end.left_margin - 60.0).abs() < 1e-9);
    assert!((end.scale - 0.8).abs() < 1e-9);
    assert!((end.opacity - 0.0).abs() < 1e-9);
}

#[test]
fn app_icon_sizing_fallback_glyph_sources_and_pulse_match_qml_1_to_1() {
    let default_spec = NotificationAppIconSpec::default();
    assert_eq!(default_spec.size_px(), 48);
    assert_eq!(default_spec.small_app_icon_size_px(), 19);
    assert_eq!(default_spec.glyph_pixel_size(), 24);

    let compact_spec = NotificationAppIconSpec {
        scale: 32.0 / 48.0,
        ..Default::default()
    };
    assert_eq!(compact_spec.size_px(), 32);
    assert_eq!(compact_spec.small_app_icon_size_px(), 13);
    assert_eq!(compact_spec.glyph_pixel_size(), 16);

    assert_eq!(
        notification_app_icon_fallback_glyph(2, "Pomodoro"),
        crate::shell::icons::ALERT
    );
    assert_eq!(
        notification_app_icon_fallback_glyph(1, "Pomodoro"),
        crate::shell::icons::TIMER
    );
    assert_eq!(
        notification_app_icon_fallback_glyph(1, "Firefox"),
        crate::shell::icons::BELL
    );

    assert_eq!(notification_app_icon_normalize_source(""), None);
    assert_eq!(
        notification_app_icon_normalize_source("/tmp/notif.png"),
        Some(NotificationImageSource::FilePath(PathBuf::from(
            "/tmp/notif.png"
        )))
    );
    assert_eq!(
        notification_app_icon_normalize_source("file:///tmp/a.png"),
        Some(NotificationImageSource::FilePath(PathBuf::from(
            "/tmp/a.png"
        )))
    );
    assert_eq!(
        notification_app_icon_normalize_source("file:///tmp/a%20b.png"),
        Some(NotificationImageSource::FilePath(PathBuf::from(
            "/tmp/a b.png"
        )))
    );
    assert_eq!(
        notification_app_icon_normalize_source("image://icon/firefox"),
        Some(NotificationImageSource::IconName("firefox".to_string()))
    );
    assert_eq!(
        notification_app_icon_normalize_source("org.gnome.Nautilus"),
        Some(NotificationImageSource::IconName(
            "org.gnome.Nautilus".to_string()
        ))
    );

    assert!((notification_app_icon_pulse_opacity(0.0) - 1.0).abs() < 1e-9);
    assert!((notification_app_icon_pulse_opacity(400.0) - 0.75).abs() < 1e-9);
    assert!((notification_app_icon_pulse_opacity(800.0) - 0.5).abs() < 1e-9);
    assert!((notification_app_icon_pulse_opacity(1200.0) - 0.75).abs() < 1e-9);
    assert!((notification_app_icon_pulse_opacity(1600.0) - 1.0).abs() < 1e-9);

    // que falla la carga el área queda en blanco.
    assert!(notification_app_icon_glyph_fallback_applies(""));
    assert!(!notification_app_icon_glyph_fallback_applies(
        "/tmp/notif.png"
    ));
    assert!(!notification_app_icon_glyph_fallback_applies(
        "image://icon/firefox"
    ));
}

#[test]
fn delegate_sorting_validity_and_layout_metrics_match_qml_1_to_1() {
    let mut n1 = NotificationPopupItem {
        id: 1,
        app_name: "Chat".to_string(),
        app_icon: String::new(),
        image: String::new(),
        summary: "Older".to_string(),
        body: "first".to_string(),
        actions: vec![("open".to_string(), "Open".to_string())],
        urgency: 1,
        history_priority: 0,
        timestamp_ms: 100,
        expire_timeout: -1,
        is_cached: false,
    };
    let mut n2 = n1.clone();
    n2.id = 2;
    n2.summary = "Newer".to_string();
    n2.timestamp_ms = 200;
    n2.urgency = 2;

    let sorted = notification_delegate_sorted(&[n2.clone(), n1.clone()]);
    assert_eq!(sorted[0].id, 1);
    assert_eq!(sorted[1].id, 2);
    assert!(notification_delegate_is_valid(sorted.last()));

    n1.summary.clear();
    n1.body.clear();
    assert!(!notification_delegate_is_valid(Some(&n1)));

    let collapsed = notification_delegate_layout_metrics(false, false, Some(&n2));
    assert_eq!(collapsed.padding, 0);
    assert_eq!(collapsed.column_spacing, 0);
    assert_eq!(collapsed.critical_margin_tb, 0);
    assert_eq!(collapsed.critical_margin_lr, 0);
    assert_eq!(collapsed.icon_size, 32);
    assert_eq!(collapsed.actions_height, 0);

    let expanded_crit = notification_delegate_layout_metrics(false, true, Some(&n2));
    assert_eq!(expanded_crit.padding, 8);
    assert_eq!(expanded_crit.column_spacing, 8);
    assert_eq!(expanded_crit.critical_margin_tb, 16);
    assert_eq!(expanded_crit.critical_margin_lr, 8);
    assert_eq!(expanded_crit.icon_size, 48);
    assert_eq!(expanded_crit.actions_height, 32);

    let only_cached = NotificationPopupItem {
        is_cached: true,
        ..n2
    };
    let only_m = notification_delegate_layout_metrics(true, false, Some(&only_cached));
    assert_eq!(only_m.actions_height, 0);
}

#[test]
fn group_by_summary_caps_at_five_and_drag_spacing_toggle_match_qml_1_to_1() {
    let make_item = |id: u32, summary: &str, ts: i64| NotificationPopupItem {
        id,
        app_name: "Chat".to_string(),
        app_icon: String::new(),
        image: String::new(),
        summary: summary.to_string(),
        body: format!("msg {id}"),
        actions: vec![],
        urgency: 1,
        history_priority: 0,
        timestamp_ms: ts,
        expire_timeout: -1,
        is_cached: false,
    };
    let items = vec![
        make_item(1, "Alpha", 10),
        make_item(2, "Alpha", 20),
        make_item(3, "Beta", 25),
        make_item(4, "Alpha", 30),
        make_item(5, "Alpha", 40),
        make_item(6, "Alpha", 50),
        make_item(7, "Alpha", 60),
    ];
    let grouped = notification_group_by_summary(&items);
    // Most recent timestamp is 60 ("Alpha"), followed by 25 ("Beta")
    assert_eq!(grouped.len(), 2);
    assert_eq!(grouped[0].summary, "Alpha");
    assert_eq!(grouped[0].notifications.len(), 5);
    assert_eq!(grouped[0].notifications[0].id, 7);
    assert_eq!(grouped[0].notifications[4].id, 2);
    assert_eq!(grouped[1].summary, "Beta");
    assert_eq!(grouped[1].notifications.len(), 1);

    assert!(!notification_group_toggle_expanded(false, false));
    assert!(notification_group_toggle_expanded(true, false));
    assert!(!notification_group_toggle_expanded(true, true));

    assert_eq!(notification_group_inner_spacing(1, false), 0);
    assert_eq!(notification_group_inner_spacing(3, false), 4);
    assert_eq!(notification_group_inner_spacing(3, true), 8);
    assert_eq!(notification_group_list_spacing(false), 0);
    assert_eq!(notification_group_list_spacing(true), 16);

    assert!((notification_group_drag_x_offset(2, 2, 50.0, 70.0) - 50.0).abs() < 1e-9);
    assert!((notification_group_drag_x_offset(2, 1, 50.0, 70.0) - 15.0).abs() < 1e-9);
    assert!((notification_group_drag_x_offset(2, 0, 50.0, 70.0) - 5.0).abs() < 1e-9);
    assert!((notification_group_drag_x_offset(2, 3, 80.0, 70.0) - 0.0).abs() < 1e-9);
}

#[test]
fn group_expand_button_variants_and_carets_match_qml_1_to_1() {
    assert_eq!(
        notification_group_expand_button_variant(false, false),
        "common"
    );
    assert_eq!(
        notification_group_expand_button_variant(false, true),
        "focus"
    );
    assert_eq!(
        notification_group_expand_button_variant(true, false),
        "primary"
    );
    assert_eq!(
        notification_group_expand_button_variant(true, true),
        "primaryfocus"
    );
    assert_eq!(
        notification_group_expand_button_caret(false),
        crate::shell::icons::CARET_DOWN
    );
    assert_eq!(
        notification_group_expand_button_caret(true),
        crate::shell::icons::CARET_UP
    );
}

#[test]
fn list_view_spacing_model_selection_and_history_json_match_qml_1_to_1() {
    assert_eq!(NOTIFICATION_LIST_VIEW_SPACING, 8);
    let mk = |id: u32, cached: bool| NotificationPopupItem {
        id,
        app_name: "App".to_string(),
        app_icon: String::new(),
        image: String::new(),
        summary: format!("Sum {id}"),
        body: format!("Body {id}"),
        actions: vec![],
        urgency: 1,
        history_priority: 0,
        timestamp_ms: 1000,
        expire_timeout: -1,
        is_cached: cached,
    };
    let popups = vec![mk(1, false)];
    let history = vec![mk(1, false), mk(2, true)];
    assert_eq!(
        notification_list_view_items(true, &popups, &history)
            .iter()
            .map(|i| i.id)
            .collect::<Vec<_>>(),
        vec![1]
    );
    assert_eq!(
        notification_list_view_items(false, &popups, &history)
            .iter()
            .map(|i| i.id)
            .collect::<Vec<_>>(),
        vec![1, 2]
    );

    let parsed = parse_notification_history_json(
        r#"[
                {"app_name": "Sistema", "summary": "Legacy", "body": "Entry"},
                {"id": 42, "app_name": "Chat", "app_icon": "chat", "image": "/tmp/a.png", "summary": "Hi", "body": "There", "urgency": 2, "timestamp_ms": 555}
            ]"#,
    );
    assert_eq!(parsed.len(), 2);
    assert_eq!(parsed[0].summary, "Legacy");
    assert!(parsed[0].is_cached);
    assert_eq!(parsed[0].history_priority, 0);
    assert_eq!(parsed[1].id, 42);
    assert_eq!(parsed[1].urgency, 2);
    assert_eq!(parsed[1].timestamp_ms, 555);
}

#[test]
fn popup_window_geometry_matches_qml_1_to_1() {
    assert_eq!(notification_popup_geometry(), (350, 342, 8, 8));
}

#[test]
fn notification_group_drag_context_updates_and_resets_neighbors_cleanly() {
    let ctx = super::NotificationGroupDragContext::new();
    assert_eq!(ctx.drag_index(), -1);
    assert_eq!(ctx.drag_distance(), 0.0);

    let hits = std::rc::Rc::new(std::cell::Cell::new(0));
    let hits_w = std::rc::Rc::downgrade(&hits);
    let cb: std::rc::Rc<dyn Fn()> = std::rc::Rc::new(move || {
        if let Some(h) = hits_w.upgrade() {
            h.set(h.get() + 1);
        }
    });
    ctx.subscribe(&cb);

    ctx.set_drag(1, 50.0);
    assert_eq!(hits.get(), 1);
    assert_eq!(
        notification_group_drag_x_offset(ctx.drag_index(), 0, ctx.drag_distance(), 70.0),
        15.0
    );
    assert_eq!(
        notification_group_drag_x_offset(ctx.drag_index(), 1, ctx.drag_distance(), 70.0),
        50.0
    );
    ctx.reset_drag();
    assert_eq!(hits.get(), 2);
    assert_eq!(ctx.drag_index(), -1);
    assert_eq!(ctx.drag_distance(), 0.0);

    let a1 = NotificationPopupItem {
        id: 1,
        app_name: "Firefox".into(),
        app_icon: "firefox".into(),
        image: String::new(),
        summary: "Older".into(),
        body: "B1".into(),
        actions: vec![],
        urgency: 1,
        history_priority: 0,
        timestamp_ms: 100,
        expire_timeout: -1,
        is_cached: false,
    };
    let mut a2 = a1.clone();
    a2.id = 2;
    a2.summary = "Newer".into();
    a2.timestamp_ms = 500;
    let b1 = NotificationPopupItem {
        id: 3,
        app_name: String::new(),
        app_icon: String::new(),
        image: String::new(),
        summary: "Sys".into(),
        body: "B3".into(),
        actions: vec![],
        urgency: 1,
        history_priority: 0,
        timestamp_ms: 300,
        expire_timeout: -1,
        is_cached: false,
    };
    let groups = super::notification_history_groups(&[a1, b1, a2]);
    assert_eq!(groups.len(), 2);
    assert_eq!(groups[0].app_name, "Firefox");
    assert_eq!(groups[0].notifications.len(), 2);
    assert_eq!(groups[0].time_ms, 500);
    assert_eq!(groups[1].app_name, "Sistema");
    assert_eq!(groups[1].notifications.len(), 1);

    let many: Vec<NotificationPopupItem> = (1..=7)
        .map(|i| NotificationPopupItem {
            id: i,
            app_name: "Chat".into(),
            app_icon: String::new(),
            image: String::new(),
            summary: "Ping".into(),
            body: format!("m{i}"),
            actions: vec![],
            urgency: 1,
            history_priority: 0,
            timestamp_ms: i64::from(i) * 10,
            expire_timeout: -1,
            is_cached: false,
        })
        .collect();
    let capped = super::limit_notifications_per_summary(&many);
    assert_eq!(capped.len(), 5);
    assert_eq!(capped[0].id, 7);
    assert_eq!(capped[4].id, 3);
}

#[test]
fn history_priority_orders_groups_before_time_and_persists_match_qml_1_to_1() {
    let mk = |id: u32, app: &str, prio: i32, ts: i64| NotificationPopupItem {
        id,
        app_name: app.to_string(),
        app_icon: String::new(),
        image: String::new(),
        summary: format!("S{id}"),
        body: String::new(),
        actions: vec![],
        urgency: 1,
        history_priority: prio,
        timestamp_ms: ts,
        expire_timeout: -1,
        is_cached: false,
    };
    let items = vec![
        mk(1, "Chat", 0, 500),
        mk(2, "Battery", 100, 100),
        mk(3, "Chat", 50, 200),
    ];
    let groups = super::notification_history_groups(&items);
    assert_eq!(groups.len(), 2);
    assert_eq!(groups[0].app_name, "Battery");
    assert_eq!(groups[0].history_priority, 100);
    assert_eq!(groups[1].app_name, "Chat");
    assert_eq!(groups[1].history_priority, 50);
    assert_eq!(groups[1].time_ms, 500);

    let parsed = super::parse_notification_history_json(
        r#"[{"app_name": "Battery", "summary": "Low battery", "body": "10%", "history_priority": 100}]"#,
    );
    assert_eq!(parsed.len(), 1);
    assert_eq!(parsed[0].history_priority, 100);
}

#[test]
fn clear_notifications_empties_history_and_groups() {
    let mut items = vec![NotificationPopupItem {
        id: 42,
        app_name: "TestApp".to_string(),
        app_icon: String::new(),
        image: String::new(),
        summary: "Alert".to_string(),
        body: "Body".to_string(),
        actions: vec![],
        urgency: 2,
        history_priority: 0,
        timestamp_ms: 1000,
        expire_timeout: -1,
        is_cached: false,
    }];
    assert_eq!(super::notification_history_groups(&items).len(), 1);
    items.clear();
    assert!(super::notification_history_groups(&items).is_empty());
}

#[test]
fn dismiss_animation_state_machine_slides_fades_and_shrinks_to_zero() {
    let cfg = super::NotificationAnimationConfig {
        parent_width: 270.0,
        dismiss_overshoot: 20.0,
        is_discard_all: true,
        initial_left_margin: 0.0,
    };
    let s0 = super::notification_animation_sample(cfg, 0.0);
    let s_mid = super::notification_animation_sample(cfg, 0.5);
    let s1 = super::notification_animation_sample(cfg, 1.0);
    assert!((s0.opacity - 1.0).abs() < 1e-6);
    assert!((s0.left_margin - 0.0).abs() < 1e-6);
    assert!(s_mid.opacity > 0.0 && s_mid.opacity < 1.0);
    assert!(s_mid.left_margin > 0.0);
    assert!((s1.opacity - 0.0).abs() < 1e-6);
    assert!((s1.scale - 0.8).abs() < 1e-6);
    assert!((s1.left_margin - (270.0 / 8.0 + 20.0)).abs() < 1e-6);
}

#[test]
fn decodes_dbus_image_data_and_releases_memory_on_dismiss() {
    let data = vec![255u8; 4 * 4 * 4];
    let key = super::decode_dbus_image_data_hint(4, 4, 16, true, 8, 4, &data, 9999)
        .expect("valid RGBA image-data should decode");
    assert_eq!(key, "notif-mem://9999");
    assert_eq!(
        super::notification_app_icon_normalize_source(&key),
        Some(super::NotificationImageSource::MemoryKey(key.clone()))
    );
    super::release_mem_avatar(9999);
    assert!(super::mem_avatars().lock().unwrap().get(&key).is_none());
}

#[test]
fn notification_avatar_css_uses_circular_border_radius() {
    let css = crate::theme::generate_css();
    let idx = css.find(".notif-app-icon {").expect("notif-app-icon rule");
    let block = &css[idx..css.len().min(idx + 120)];
    assert!(
        block.contains("border-radius: 9999px;"),
        "expected circular 9999px border-radius in {block}"
    );
}

#[test]
fn dismiss_button_retains_callback_and_fires_when_clicked() {
    let src = include_str!("../../../src/surfaces/notifications/delegate.rs");
    assert!(
        src.contains("root.connect_destroy(move |_| {\n        let _ = &on_dismiss_rc;\n    });"),
        "build_notification_delegate must retain on_dismiss_rc on root"
    );
    if gtk4::init().is_ok() {
        let fired = std::rc::Rc::new(std::cell::Cell::new(false));
        let f2 = std::rc::Rc::clone(&fired);
        let btn = super::build_notification_dismiss_button(true, 1, move || f2.set(true));
        gtk4::prelude::ButtonExt::emit_clicked(&btn);
        assert!(fired.get(), "dismiss button click must fire callback");
    }
}

#[test]
fn notification_cards_clamp_width_and_wire_animated_sub_dismiss() {
    let src = format!(
        "{}\n{}",
        include_str!("../../../src/surfaces/notifications/delegate.rs"),
        include_str!("../../../src/surfaces/notifications/group_widget.rs"),
    );
    let prod = src.split("#[cfg(test)]").next().unwrap_or(&src);
    assert!(prod.contains("set_wrap_mode(pango::WrapMode::WordChar)"));
    assert!(prod.contains("sub_rev.set_transition_type(gtk4::RevealerTransitionType::SlideUp)"));
    assert!(prod.contains("s_done.discard_notifications(&ids_done)"));
    // FASE 2b paso 37: la columna de notificaciones vive ahora en el
    // builder hijo `dashboard/build_notif_column.rs`.
    let dash = include_str!("../../../src/surfaces/dashboard/build_notif_column.rs");
    assert!(dash.contains("n_scroll.set_hscrollbar_policy(gtk4::PolicyType::Never)"));
    assert!(dash.contains("n_scroll.set_propagate_natural_width(false)"));
}
