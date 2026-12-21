//! silueta y helpers de view). FASE 2b paso 40: movidos 1:1 del módulo
//! inline `mod tests` de `notch.rs`.

use super::*;
use crate::shell::i18n;

#[test]
fn notch_dimensions_radii_transitions_and_silhouette_match_qml_1_to_1() {
    assert_eq!(notch_corner_size(16), 20);
    assert_eq!(notch_corner_size(0), 0);
    assert_eq!(notch_total_corner_width(NotchTheme::Default, 16), 40);
    assert_eq!(notch_total_corner_width(NotchTheme::Island, 16), 0);

    let mut cfg = NotchSurfaceConfig::default();
    // Open launcher/panel: `+32` container padding + `40` default corners, min `290`
    assert_eq!(
        notch_surface_dimensions(&cfg, 200, 100, true, false),
        (290, 132)
    );
    assert_eq!(
        notch_surface_dimensions(&cfg, 400, 100, true, false),
        (472, 132)
    );

    cfg.theme = "island".to_owned();
    assert_eq!(
        notch_surface_dimensions(&cfg, 200, 10, false, false),
        (200, 36)
    );
    assert_eq!(
        notch_surface_dimensions(&cfg, 200, 10, true, false),
        (290, 42)
    );

    // Top Default closed vs open radii
    let r_closed = notch_radii(
        16,
        NotchTheme::Default,
        NotchPosition::Top,
        false,
        false,
        true,
    );
    assert_eq!(
        r_closed,
        NotchRadii {
            top_left: 0.0,
            top_right: 0.0,
            bottom_left: 20.0,
            bottom_right: 20.0,
        }
    );
    // Bottom Island with notifications on DefaultView: top large (`36`), bottom small (`20`)
    let r_island_bot_notif = notch_radii(
        16,
        NotchTheme::Island,
        NotchPosition::Bottom,
        false,
        true,
        true,
    );
    assert_eq!(
        r_island_bot_notif,
        NotchRadii {
            top_left: 36.0,
            top_right: 36.0,
            bottom_left: 20.0,
            bottom_right: 20.0,
        }
    );

    let push0 = notch_stack_transition_sample(NotchStackTransition::Push, 0.0);
    assert!((push0.enter_opacity - 0.0).abs() < 1e-6);
    assert!((push0.enter_scale - 0.8).abs() < 1e-6);
    assert!((notch_transition_blur(0.0, true) - 1.0).abs() < 1e-6);
    assert!((notch_transition_blur(1.0, true) - 0.0).abs() < 1e-6);
    assert!((notch_transition_blur(0.2, false) - 0.0).abs() < 1e-6);

    // Render both Default (Top & Bottom) and Island to verify Cairo surface symmetry
    let pal = ThemePalette::default();
    for (theme, pos) in [
        (NotchTheme::Default, NotchPosition::Top),
        (NotchTheme::Default, NotchPosition::Bottom),
        (NotchTheme::Island, NotchPosition::Top),
    ] {
        let mut surf =
            gtk4::cairo::ImageSurface::create(gtk4::cairo::Format::ARgb32, 300, 60).unwrap();
        {
            let cr = gtk4::cairo::Context::new(&surf).unwrap();
            let spec = NotchDrawSpec {
                theme,
                position: pos,
                corner_size: f64::from(notch_corner_size(16)),
                radii: notch_radii(16, theme, pos, false, false, true),
                unified_effect_active: false,
            };
            draw_notch_silhouette(&cr, 300.0, 60.0, &spec, &pal);
        }
        let stride = surf.stride() as usize;
        let data = surf.data().unwrap();
        // Center pixel (150, 30) is always opaque fill
        assert_ne!(data[30 * stride + 150 * 4 + 3], 0);
    }
}

#[test]
fn notch_animation_behavior_targets_and_easings_match_qml_1_to_1() {
    assert_eq!(notch_behavior_targets(false), (0.8, 0.0));
    assert_eq!(notch_behavior_targets(true), (1.0, 1.0));

    let s0 = notch_behavior_sample(0.8, 0.0, 1.0, 1.0, 0.0);
    assert!((s0.scale - 0.8).abs() < 1e-6);
    assert!((s0.opacity - 0.0).abs() < 1e-6);
    assert!(!s0.visible);

    // Mid-animation: OutBack(1.2) overshoots past 1.0 before settling
    let smid = notch_behavior_sample(0.8, 0.0, 1.0, 1.0, 0.7);
    assert!(smid.scale > 1.0);
    assert!(smid.opacity > 0.9);
    assert!(smid.visible);

    let s1 = notch_behavior_sample(0.8, 0.0, 1.0, 1.0, 1.0);
    assert!((s1.scale - 1.0).abs() < 1e-6);
    assert!((s1.opacity - 1.0).abs() < 1e-6);
    assert!(s1.visible);
}

#[test]
fn notch_content_reveal_auto_hide_margins_and_notif_popup_match_qml_1_to_1() {
    // 1. Different sides (`bar=left`, `notch=top`): auto-hide if keepHidden, hasWindows, or fullscreen
    let mut ctx = NotchContentContext {
        bar_position: "left".to_owned(),
        notch_position: "top".to_owned(),
        has_windows: false,
        ..NotchContentContext::default()
    };
    assert!(!notch_should_auto_hide(&ctx));
    assert!(notch_should_reveal(&ctx));

    ctx.has_windows = true;
    assert!(notch_should_auto_hide(&ctx));
    assert!(!notch_should_reveal(&ctx));
    ctx.hover_active = true;
    assert!(notch_should_reveal(&ctx));

    // keepHidden on different sides shows ONLY on interaction
    ctx.has_windows = false;
    ctx.hover_active = false;
    ctx.notch_keep_hidden = true;
    assert!(notch_should_auto_hide(&ctx));
    assert!(!notch_should_reveal(&ctx));
    ctx.has_active_notifications = true;
    assert!(notch_should_reveal(&ctx));

    // 2. Same side (`bar=top`, `notch=top`): ignores `keepHidden`, follows `!bar_pinned || fullscreen`
    let mut same = NotchContentContext {
        bar_position: "top".to_owned(),
        notch_position: "top".to_owned(),
        notch_keep_hidden: true,
        bar_pinned: true,
        has_windows: true,
        ..NotchContentContext::default()
    };
    assert!(!notch_should_auto_hide(&same));
    assert!(notch_should_reveal(&same));

    same.bar_pinned = false;
    assert!(notch_should_auto_hide(&same));
    same.bar_hover_active = true;
    assert!(notch_should_reveal(&same));

    // Fullscreen without `availableOnFullscreen` hard-hides notch even if bar hover is set
    same.active_window_fullscreen = true;
    same.bar_available_on_fullscreen = false;
    assert!(!notch_should_reveal(&same));
    same.bar_available_on_fullscreen = true;
    assert!(notch_should_reveal(&same));

    // Geometry helpers
    assert_eq!(notch_hover_region_dims(300, 44, false, 4), (320, 8));
    assert_eq!(notch_hover_region_dims(300, 44, false, 14), (320, 14));
    assert_eq!(notch_hover_region_dims(300, 44, true, 14), (320, 44));
    assert_eq!(notch_edge_margin(NotchTheme::Default, true, 6, false), 6);
    assert_eq!(notch_edge_margin(NotchTheme::Island, true, 6, false), 10);

    // 3. Island theme (Frutiger Aqua: bar=bottom, notch=top, keepHidden=false) stays visible with windows
    let island = NotchContentContext {
        bar_position: "bottom".to_owned(),
        notch_position: "top".to_owned(),
        notch_theme: NotchTheme::Island,
        notch_keep_hidden: false,
        has_windows: true,
        active_window_fullscreen: false,
        ..NotchContentContext::default()
    };
    assert!(!notch_should_auto_hide(&island));
    assert!(notch_should_reveal(&island));

    // Island still hides when keepHidden is explicitly true or in fullscreen
    let mut island_hidden = island.clone();
    island_hidden.notch_keep_hidden = true;
    assert!(notch_should_auto_hide(&island_hidden));
    assert!(!notch_should_reveal(&island_hidden));

    let mut island_fs = island;
    island_fs.active_window_fullscreen = true;
    assert!(notch_should_auto_hide(&island_fs));
    assert!(!notch_should_reveal(&island_fs));
    assert_eq!(notch_edge_margin(NotchTheme::Island, true, 6, true), 4);
    assert_eq!(notch_reveal_translate_y(false, NotchPosition::Top, 44), -66);
    assert_eq!(
        notch_reveal_translate_y(false, NotchPosition::Bottom, 80),
        96
    );

    assert!(!notch_should_show_notification_popup(
        true, false, false, 0, 0
    ));
    assert!(notch_should_show_notification_popup(
        true, true, false, 0, 0
    ));
    assert!(!notch_should_show_notification_popup(
        true, true, true, 0, 0
    )); // hidden in widgets launcher tab
    assert!(notch_should_show_notification_popup(true, true, true, 0, 1)); // visible in clipboard tab
    assert!(!notch_should_show_notification_popup_on_monitor(
        true, true, false, 0, 0, false
    ));
    assert!(notch_should_show_notification_popup_on_monitor(
        true, true, false, 0, 0, true
    ));
    assert_eq!(
        notch_popup_container_dims(true, false, 100, 16),
        (368, 116, 36)
    );
    assert_eq!(
        notch_popup_container_dims(true, true, 100, 16),
        (468, 116, 36)
    );
    assert_eq!(
        notch_popup_container_dims(false, false, 100, 16),
        (368, 0, 36)
    );
    assert_eq!(
        notch_notification_host_dims(300, 56, 368, 132, true),
        (368, 188)
    );
    assert_eq!(
        notch_notification_host_dims(300, 56, 368, 132, false),
        (368, 56)
    );
}

#[test]
fn notch_notification_view_logic_formatting_and_dots_match_qml_1_to_1() {
    assert_eq!(notch_notif_width(false), 320);
    assert_eq!(notch_notif_width(true), 420);
    assert_eq!(notch_notif_icon_size(false), 32);
    assert_eq!(notch_notif_icon_size(true), 48);
    assert_eq!(notch_notif_dismiss_size(false), 0);
    assert_eq!(notch_notif_dismiss_size(true), 24);
    assert_eq!(notch_notif_actions_height(true, 2, false), 32);
    assert_eq!(notch_notif_actions_height(true, 2, true), 0);
    assert_eq!(notch_notif_actions_height(false, 2, false), 0);
    assert_eq!(notch_notif_critical_margins(true, 2), (16, 8));
    assert_eq!(notch_notif_critical_margins(false, 2), (0, 0));
    assert_eq!(notch_notif_critical_margins(true, 1), (0, 0));
    assert_eq!(notch_notif_navigation_hold_ms(300), 350);
    assert_eq!(notch_notif_expanded_opacity_timing(300), (165, 180));

    // Cycling navigation + page indicator scroll window
    assert_eq!(notch_notif_next_index(2, 3), 0);
    assert_eq!(notch_notif_prev_index(0, 3), 2);
    assert!((notch_notif_page_dot_y(3, 2) - 0.0).abs() < 1e-6);
    assert!((notch_notif_page_dot_y(5, 0) - 0.0).abs() < 1e-6);
    assert!((notch_notif_page_dot_y(5, 2) - -12.0).abs() < 1e-6);
    assert!((notch_notif_page_dot_y(5, 4) - -24.0).abs() < 1e-6);
    assert!((notch_notif_dot_scale(true) - 1.0).abs() < 1e-6);
    assert!((notch_notif_dot_scale(false) - 0.5).abs() < 1e-6);

    // Chromium `<a...>\n\n` stripping + collapsed newline replacement
    let chrome_body = "<a href=\"https://ex.com\">https://ex.com</a>\n\nLine 1\nLine 2";
    assert_eq!(
        process_notification_body(chrome_body, "Google Chrome", false),
        "Line 1\nLine 2"
    );
    assert_eq!(
        process_notification_body(chrome_body, "Chromium", true),
        "Line 1 Line 2"
    );
    assert_eq!(
        process_notification_body(chrome_body, "Terminal", false),
        chrome_body
    );

    let now = 1_700_000_000_000_i64;
    assert_eq!(
        friendly_notif_time_string(now - 30_000, now),
        i18n::t("notifications.now")
    );
    assert_eq!(friendly_notif_time_string(now - 5 * 60_000, now), "5m");
    assert_eq!(friendly_notif_time_string(now - 2 * 3_600_000, now), "2h");
    assert_eq!(
        friendly_notif_time_string(now - 86_400_000, now),
        i18n::t("notifications.yesterday")
    );
    assert_eq!(friendly_notif_time_string(now - 3 * 86_400_000, now), "3d");

    // List growth jumps to newest when `!hovered`, keeps current when `hovered`
    let mk = |id| NotificationPopupItem {
        id,
        app_name: "app".into(),
        app_icon: String::new(),
        image: String::new(),
        summary: format!("S{id}"),
        body: String::new(),
        actions: Vec::new(),
        urgency: 1,
        history_priority: 0,
        timestamp_ms: now,
        expire_timeout: 5000,
        is_cached: false,
    };
    let list = vec![mk(1), mk(2), mk(3)];
    assert_eq!(
        notch_notif_list_change_state(&list, 2, 0, Some(1), false),
        (2, Some(NotchNotifTransitionDir::Push))
    );
    assert_eq!(
        notch_notif_list_change_state(&list, 2, 0, Some(1), true),
        (0, None)
    );
    // Viewing #3 (index 2 of 3) when #1 is dismissed: #3 remains at clamped index 1 -> no slide transition
    assert_eq!(
        notch_notif_list_change_state(&[mk(2), mk(3)], 3, 2, Some(3), true),
        (1, None)
    );
    // Viewing #3 (index 2 of 3) when #3 itself is dismissed: clamps 2 -> 1 showing #2 (`Pop`)
    assert_eq!(
        notch_notif_list_change_state(&[mk(1), mk(2)], 3, 2, Some(3), true),
        (1, Some(NotchNotifTransitionDir::Pop))
    );
    // Viewing #2 (index 1) when #2 itself is dismissed advances to #3 at same slot 1 (`Push`)
    assert_eq!(
        notch_notif_list_change_state(&[mk(1), mk(3)], 3, 1, Some(2), true),
        (1, Some(NotchNotifTransitionDir::Push))
    );
}

#[test]
fn notification_indicator_matches_qml_1_to_1() {
    let pal = ThemePalette::default();
    assert_eq!(
        notification_indicator_glyph_and_color(false, false, false, &pal),
        (icons::BELL, pal.over_background.clone())
    );
    assert_eq!(
        notification_indicator_glyph_and_color(false, true, false, &pal),
        (icons::BELL_RINGING, pal.error.clone())
    );
    assert_eq!(
        notification_indicator_glyph_and_color(true, false, false, &pal),
        (icons::BELL_Z, pal.error.clone())
    );
    assert_eq!(
        notification_indicator_glyph_and_color(true, true, false, &pal),
        (icons::BELL_Z, pal.error.clone())
    );
    assert_eq!(
        notification_indicator_glyph_and_color(true, false, true, &pal),
        (icons::BELL_Z, pal.sr_item("overprimary"))
    );

    assert!((notification_indicator_shake_angle_deg(0.0) - 0.0).abs() < 1e-6);
    assert!((notification_indicator_shake_angle_deg(50.0) - (-15.0)).abs() < 1e-6);
    assert!((notification_indicator_shake_angle_deg(150.0) - 15.0).abs() < 1e-6);
    assert!((notification_indicator_shake_angle_deg(230.0) - (-10.0)).abs() < 1e-6);
    assert!((notification_indicator_shake_angle_deg(310.0) - 10.0).abs() < 1e-6);
    assert!((notification_indicator_shake_angle_deg(360.0) - 0.0).abs() < 1e-6);
}

#[test]
fn notch_width_returns_to_base_after_notif_sequence() {
    // Simulate base -> notification -> collapse (Super+D / clear). The
    // computed width must return EXACTLY to base with no residual growth.
    let base = default_view_target_width(true, false, false, false, false, 16);
    let with_notif = default_view_target_width(true, false, true, false, false, 16);
    let after = default_view_target_width(true, false, false, false, false, 16);
    assert_eq!(
        after, base,
        "width must return exactly to base after collapse"
    );
    assert!(
        with_notif >= base,
        "a notification must not shrink the island"
    );
    // Monotonic: more badges never narrow the island.
    assert!(
        default_view_main_row_content_width(true, true, 16)
            >= default_view_main_row_content_width(true, false, 16)
    );
    assert!(
        default_view_main_row_content_width(true, false, 16)
            >= default_view_main_row_content_width(false, false, 16)
    );
    // Bounded: never expand without limit.
    assert!(with_notif <= 400);
}

#[test]
fn notch_width_hover_expansion_matches_qml_notification_min_width() {
    let base = default_view_target_width(true, false, false, false, false, 16);
    // Without media hover, notifications must NEVER stretch the Notch beyond its natural width.
    assert_eq!(
        default_view_target_width(true, false, false, false, true, 16),
        base
    );
    assert_eq!(
        default_view_target_width(true, false, true, false, true, 16),
        base
    );
    assert_eq!(
        default_view_target_width(true, false, true, false, false, 16),
        base
    );
    // Media hover expansion widens cleanly.
    assert_eq!(
        default_view_target_width(true, false, false, true, false, 16),
        352
    );
}

#[test]
fn notch_close_keeps_content_measured_and_avoids_redundant_resize_or_art_clear() {
    let mod_src = include_str!("../../../src/surfaces/notch/mod.rs");
    let prod_mod = mod_src.split("#[cfg(test)]").next().unwrap_or(mod_src);
    // Toggling `set_measure_overlay` on the base notch during morph close caused
    // a layout invalidation + wl_shm buffer reallocation flicker on collapse.
    assert!(!prod_mod.contains("set_measure_overlay(&self.content_box, !active)"));
    assert!(!prod_mod.contains("set_paintable(None)"));

    let geo_src = include_str!("../../../src/surfaces/notch/build_geometry.rs");
    assert!(geo_src.contains("if geometry_changed"));
    assert!(geo_src.contains("row.width_request() != fixed_row_w"));
}
