//! Tests 1:1 del dock: posición efectiva, reglas de reveal, filtrado de
//! clientes, merge de items y toggle/lookup de pin.

use super::{DockItem, DockSurface, DockVisualConfig, RunningClient};

fn base_cfg() -> DockVisualConfig {
    DockVisualConfig {
        enabled: true,
        theme: "default".into(),
        user_position: "bottom".into(),
        bar_position: "top".into(),
        notch_position: "top".into(),
        position: "bottom".into(),
        height: 48,
        icon_size: 24,
        spacing: 4,
        margin: 4,
        gaps_out: 4,
        hover_region_height: 16,
        pinned_on_startup: false,
        hover_to_reveal: true,
        available_on_fullscreen: false,
        show_running_indicators: true,
        show_pin_button: true,
        show_overview_button: true,
        keep_hidden: false,
        ignored_app_regexes: vec!["quickshell.*".into(), "xdg-desktop-portal.*".into()],
        screen_list: Vec::new(),
        roundness: 16,
        frame_enabled: false,
        frame_thickness: 6,
        sr_bg_border_color: "#3c383e".into(),
        sr_bg_border_width: 0.0,
        sr_bg_opacity: 1.0,
    }
}

#[test]
fn effective_position_avoids_bar_and_notch_collisions_1_to_1() {
    assert_eq!(
        DockVisualConfig::effective_position("bottom", "top", "top"),
        "bottom"
    );
    assert_eq!(
        DockVisualConfig::effective_position("bottom", "top", "bottom"),
        "left"
    );
    assert_eq!(
        DockVisualConfig::effective_position("bottom", "left", "bottom"),
        "right"
    );
    assert_eq!(
        DockVisualConfig::effective_position("bottom", "bottom", "top"),
        "left"
    );
    assert_eq!(
        DockVisualConfig::effective_position("left", "left", "top"),
        "right"
    );
    assert_eq!(
        DockVisualConfig::effective_position("right", "right", "top"),
        "left"
    );
    assert_eq!(
        DockVisualConfig::effective_position("top", "top", "top"),
        "bottom"
    );
}

#[test]
fn compute_reveal_matches_qml_priority_rules() {
    let mut cfg = base_cfg();
    // Desktop mode (!hasWindows) reveals automatically unless keepHidden
    assert!(DockSurface::compute_reveal(
        &cfg, false, false, false, false
    ));
    assert!(DockSurface::should_show_on_screen(&cfg, Some("DP-1")));
    cfg.theme = "integrated".into();
    assert!(!DockSurface::should_show_on_screen(&cfg, Some("DP-1")));
    cfg.theme = "default".into();
    // With windows, only reveals if pinned or hovered (when hover_to_reveal)
    assert!(!DockSurface::compute_reveal(
        &cfg, false, false, true, false
    ));
    assert!(DockSurface::compute_reveal(&cfg, true, false, true, false));
    assert!(DockSurface::compute_reveal(&cfg, false, true, true, false));

    // keepHidden overrides pinned & !hasWindows
    cfg.keep_hidden = true;
    assert!(!DockSurface::compute_reveal(
        &cfg, true, false, false, false
    ));
    assert!(DockSurface::compute_reveal(&cfg, true, true, false, false));
    cfg.keep_hidden = false;

    // Fullscreen window suppresses dock unless availableOnFullscreen && hoverToReveal && hovered
    assert!(!DockSurface::compute_reveal(&cfg, true, true, true, true));
    cfg.available_on_fullscreen = true;
    assert!(DockSurface::compute_reveal(&cfg, false, true, true, true));
    cfg.hover_to_reveal = false;
    assert!(!DockSurface::compute_reveal(&cfg, false, true, true, true));
}

#[test]
fn screen_list_and_ignored_regexes_filter_accurately() {
    let mut cfg = base_cfg();
    assert!(DockSurface::should_show_on_screen(&cfg, Some("DP-1")));
    cfg.screen_list = vec!["HDMI-A-1".into()];
    assert!(!DockSurface::should_show_on_screen(&cfg, Some("DP-1")));
    assert!(DockSurface::should_show_on_screen(&cfg, Some("HDMI-A-1")));
    cfg.enabled = false;
    assert!(!DockSurface::should_show_on_screen(&cfg, Some("HDMI-A-1")));

    let clients = vec![
        RunningClient {
            class: "org.quickshell.bar".into(),
            initial_class: "quickshell".into(),
            title: "qs".into(),
            address: "0x1".into(),
            workspace_id: 1,
            monitor_id: 0,
            fullscreen: false,
        },
        RunningClient {
            class: "xdg-desktop-portal-gtk".into(),
            initial_class: "xdg-desktop-portal-gtk".into(),
            title: "Open".into(),
            address: "0x2".into(),
            workspace_id: 1,
            monitor_id: 0,
            fullscreen: false,
        },
        RunningClient {
            class: "firefox".into(),
            initial_class: "firefox".into(),
            title: "Docs".into(),
            address: "0x3".into(),
            workspace_id: 1,
            monitor_id: 0,
            fullscreen: false,
        },
    ];
    let filtered = DockSurface::filter_ignored_clients(clients, &cfg.ignored_app_regexes);
    assert_eq!(filtered.len(), 1);
    assert_eq!(filtered[0].class, "firefox");
}

#[test]
fn merge_items_tracks_pinned_and_multi_instance_unpinned_running_apps() {
    let pinned = vec![
        DockItem {
            id: "kitty.desktop".into(),
            name: "Terminal".into(),
            icon_name: "kitty".into(),
            exec_cmd: "kitty".into(),
            class_match: "kitty".into(),
            is_pinned: true,
            is_running: false,
            is_focused: false,
            window_addresses: Vec::new(),
        },
        DockItem {
            id: "SEPARATOR".into(),
            name: String::new(),
            icon_name: String::new(),
            exec_cmd: String::new(),
            class_match: "separator".into(),
            is_pinned: true,
            is_running: false,
            is_focused: false,
            window_addresses: Vec::new(),
        },
    ];

    let clients = vec![
        RunningClient {
            class: "kitty".into(),
            initial_class: "kitty".into(),
            title: "zsh".into(),
            address: "0x1".into(),
            workspace_id: 1,
            monitor_id: 0,
            fullscreen: false,
        },
        RunningClient {
            class: "spotify".into(),
            initial_class: "Spotify".into(),
            title: "Music".into(),
            address: "0x2".into(),
            workspace_id: 1,
            monitor_id: 0,
            fullscreen: false,
        },
        RunningClient {
            class: "spotify".into(),
            initial_class: "Spotify".into(),
            title: "Second".into(),
            address: "0x3".into(),
            workspace_id: 1,
            monitor_id: 0,
            fullscreen: false,
        },
    ];

    let merged = DockSurface::merge_items(&pinned, &[], &clients, Some("0x3"));
    assert_eq!(merged.len(), 3);
    assert!(merged[0].is_pinned && merged[0].is_running && !merged[0].is_focused);
    assert_eq!(merged[0].window_addresses, vec!["0x1".to_string()]);
    assert_eq!(merged[1].id, "SEPARATOR");
    assert!(!merged[2].is_pinned && merged[2].is_running && merged[2].is_focused);
    assert_eq!(
        merged[2].window_addresses,
        vec!["0x2".to_string(), "0x3".to_string()]
    );
}

#[test]
fn taskbar_apps_dynamic_separator_case_insensitive_pin_toggle_and_lookup_match_qml_1_to_1() {
    use crate::shared::app_search::DesktopApp;
    use crate::shell::config::WiredConfig;

    let pinned_ids = vec!["Kitty.desktop".to_string(), "Firefox".to_string()];
    assert!(WiredConfig::is_app_pinned(&pinned_ids, "firefox"));
    assert!(!WiredConfig::is_app_pinned(&pinned_ids, "spotify"));
    assert_eq!(
        WiredConfig::toggle_pinned_app_id(&pinned_ids, "FIREFOX"),
        vec!["Kitty.desktop".to_string()]
    );
    assert_eq!(
        WiredConfig::toggle_pinned_app_id(&pinned_ids, "spotify"),
        vec![
            "Kitty.desktop".to_string(),
            "Firefox".to_string(),
            "spotify".to_string()
        ]
    );

    let apps = vec![DesktopApp {
        id: "org.example.Kitty.desktop".into(),
        name: "Kitty Terminal".into(),
        icon: "kitty".into(),
        comment: String::new(),
        generic_name: String::new(),
        exec_string: "/usr/bin/kitty --single-instance".into(),
        categories: Vec::new(),
        keywords: Vec::new(),
        run_in_terminal: false,
        usage_score: 0,
        score: None,
    }];
    let looked = DockSurface::heuristic_lookup_desktop_app(&apps, "kitty").unwrap();
    assert_eq!(looked.id, "org.example.Kitty.desktop");

    let built = DockSurface::build_pinned_items_from_ids(
        &["kitty".into(), "KITTY".into(), "SEPARATOR".into()],
        &apps,
    );
    assert_eq!(built.len(), 1);
    assert_eq!(built[0].class_match, "kitty");

    // Dynamic SEPARATOR appears ONLY when both pinned and unpinned running apps exist.
    let only_pinned = DockSurface::merge_items(&built, &apps, &[], None);
    assert_eq!(only_pinned.len(), 1);

    let clients = vec![RunningClient {
        class: "spotify".into(),
        initial_class: "Spotify".into(),
        title: "Track".into(),
        address: "0x9".into(),
        workspace_id: 1,
        monitor_id: 0,
        fullscreen: false,
    }];
    let with_unpinned = DockSurface::merge_items(&built, &apps, &clients, Some("0x9"));
    assert_eq!(with_unpinned.len(), 3);
    assert_eq!(with_unpinned[0].class_match, "kitty");
    assert_eq!(with_unpinned[1].id, "SEPARATOR");
    assert!(!with_unpinned[1].is_pinned);
    assert_eq!(with_unpinned[2].class_match, "spotify");
}
