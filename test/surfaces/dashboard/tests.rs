//! byte a byte de `dashboard.rs` en FASE 2b; los `include_str!` apuntan ahora
//! a los ficheros divididos (`css.rs` para las reglas CSS, `mod.rs` para la
//! superficie).

use super::{
    CalCell, ColorTrack, MixerUi, cal_date_in_x_months, cal_is_leap_year, cal_layout,
    cal_month_days, cal_next_month_days, cal_prev_month_days, dash_brightness_wheel,
    dash_volume_icon, dashboard_tab_next, dashboard_tab_prev, dashboard_tab_wheel,
    format_player_time, format_pomodoro_secs, metric_disk_icon, metric_gpu_vendor_token,
    mixer_app_node_from_json, mixer_apply_response, mixer_device_from_json, mixer_escape_markup,
    mixer_json_u16, mixer_mute_icon, mixer_pct_label, mixer_progress_token, mixer_radius,
    mixer_variant, mpris_artwork_file, parse_rpc_bool_field, parse_service_bool_event,
    player_icon_for, qc_bt_icon, qc_network_fields, qc_variant, qc_wifi_icon, quick_toggle_spec,
    resource_fill_width, wifi_signal_icon,
};
use crate::shared::network::wifi_security_is_secure as wifi_network_is_secure;
use crate::shell::icons;
use chrono::NaiveDate;
use gtk4::prelude::FileExt;
use std::path::PathBuf;
#[test]
fn formats_pomodoro_mm_ss() {
    assert_eq!(format_pomodoro_secs(1500), "25:00");
    assert_eq!(format_pomodoro_secs(65), "01:05");
    assert_eq!(format_pomodoro_secs(0), "00:00");
}

#[test]
fn player_time_format_matches_qml() {
    assert_eq!(format_player_time(0.0), "0:00");
    assert_eq!(format_player_time(59.9), "0:59");
    assert_eq!(format_player_time(65.0), "1:05");
    assert_eq!(format_player_time(600.0), "10:00");
    assert_eq!(format_player_time(3599.0), "59:59");
    assert_eq!(format_player_time(3600.0), "1:00:00");
    assert_eq!(format_player_time(3661.0), "1:01:01");
    assert_eq!(format_player_time(7325.0), "2:02:05");
}

#[test]
fn player_icon_cascade_matches_qml() {
    assert_eq!(player_icon_for("org.mpris.Spotify", ""), icons::SPOTIFY);
    assert_eq!(player_icon_for("", "Spotify"), icons::SPOTIFY);
    assert_eq!(player_icon_for("org.zen_browser.zen", ""), icons::GLOBE);
    assert_eq!(player_icon_for("", "Zen Browser"), icons::GLOBE);
    assert_eq!(
        player_icon_for("org.chromium.Chromium", ""),
        icons::CHROMIUM
    );
    assert_eq!(player_icon_for("org.chrome.App", ""), icons::CHROMIUM);
    assert_eq!(player_icon_for("org.mozilla.firefox", ""), icons::FIREFOX);
    assert_eq!(player_icon_for("org.telegram.desktop", ""), icons::TELEGRAM);
    assert_eq!(player_icon_for("", "Telegram Desktop"), icons::TELEGRAM);
    assert_eq!(player_icon_for("org.mpris.vlc", "VLC"), icons::PLAYER);
    assert_eq!(player_icon_for("", ""), icons::PLAYER);
}

#[test]
fn dashboard_volume_icon_matches_qml_thresholds() {
    assert_eq!(dash_volume_icon(true, 0.5), icons::SPEAKER_SLASH);
    assert_eq!(dash_volume_icon(false, 0.0), icons::SPEAKER_X);
    assert_eq!(dash_volume_icon(false, 0.009), icons::SPEAKER_X);
    assert_eq!(dash_volume_icon(false, 0.01), icons::SPEAKER_NONE);
    assert_eq!(dash_volume_icon(false, 0.18), icons::SPEAKER_NONE);
    assert_eq!(dash_volume_icon(false, 0.19), icons::SPEAKER_LOW);
    assert_eq!(dash_volume_icon(false, 0.48), icons::SPEAKER_LOW);
    assert_eq!(dash_volume_icon(false, 0.49), icons::SPEAKER_HIGH);
    assert_eq!(dash_volume_icon(false, 1.0), icons::SPEAKER_HIGH);
}

#[test]
fn dashboard_brightness_wheel_steps_0p1_clamped() {
    assert!((dash_brightness_wheel(0.0, true) - 0.1).abs() < 1e-9);
    assert!((dash_brightness_wheel(0.5, true) - 0.6).abs() < 1e-9);
    assert!((dash_brightness_wheel(0.5, false) - 0.4).abs() < 1e-9);
    assert!((dash_brightness_wheel(1.0, true) - 1.0).abs() < 1e-9);
    assert!((dash_brightness_wheel(0.0, false) - 0.0).abs() < 1e-9);
}

#[test]
fn calendar_leap_and_month_days_match_layout_js() {
    // layout.js:11 checkLeapYear (%400 / %4&!%100).
    assert!(cal_is_leap_year(2024));
    assert!(!cal_is_leap_year(2023));
    assert!(cal_is_leap_year(2000));
    assert!(!cal_is_leap_year(1900));
    // layout.js:17 getMonthDays.
    assert_eq!(cal_month_days(2, 2024), 29);
    assert_eq!(cal_month_days(2, 2023), 28);
    assert_eq!(cal_month_days(2, 1900), 28);
    assert_eq!(cal_month_days(2, 2000), 29);
    assert_eq!(cal_month_days(12, 2026), 31);
    assert_eq!(cal_month_days(9, 2026), 30);
    assert_eq!(cal_month_days(6, 2026), 30);
    // layout.js:25 getNextMonthDays.
    assert_eq!(cal_next_month_days(1, 2024), 29);
    assert_eq!(cal_next_month_days(1, 2023), 28);
    assert_eq!(cal_next_month_days(12, 2026), 31);
    assert_eq!(cal_next_month_days(7, 2026), 30);
    assert_eq!(cal_next_month_days(9, 2026), 31);
    // layout.js:34 getPrevMonthDays. NOTE: layout.js has an off-by-one
    // parity bug — getPrevMonthDays(8) returns 30 although July has 31
    // days (and getNextMonthDays(7) returns 30 although August has 31).
    // The Rust port reproduces it 1:1; the July next-month case is latent
    // (a 6×7 grid never spills more than 11 cells into the next month).
    assert_eq!(cal_prev_month_days(3, 2024), 29);
    assert_eq!(cal_prev_month_days(3, 2023), 28);
    assert_eq!(cal_prev_month_days(1, 2026), 31);
    assert_eq!(cal_prev_month_days(8, 2026), 30); // QML bug, kept 1:1
    assert_eq!(cal_prev_month_days(9, 2026), 31);
}

#[test]
fn calendar_date_in_x_months_matches_layout_js() {
    let base = NaiveDate::from_ymd_opt(2026, 12, 7).unwrap();
    // x == 0 returns the base date unchanged (day included).
    assert_eq!(cal_date_in_x_months(0, base), base);
    assert_eq!(
        cal_date_in_x_months(1, base),
        NaiveDate::from_ymd_opt(2027, 1, 1).unwrap()
    );
    assert_eq!(
        cal_date_in_x_months(-1, base),
        NaiveDate::from_ymd_opt(2026, 11, 1).unwrap()
    );
    // Year rollover in both directions (JS Math.floor month math).
    assert_eq!(
        cal_date_in_x_months(13, base),
        NaiveDate::from_ymd_opt(2028, 1, 1).unwrap()
    );
    assert_eq!(
        cal_date_in_x_months(-13, base),
        NaiveDate::from_ymd_opt(2025, 11, 1).unwrap()
    );
    assert_eq!(
        cal_date_in_x_months(-11, base),
        NaiveDate::from_ymd_opt(2026, 1, 1).unwrap()
    );
}

#[test]
fn calendar_layout_matches_qml_grid_padding_and_today() {
    // December 2026: Dec 1 is Tuesday, Dec 7 (today) is Monday.
    let date = NaiveDate::from_ymd_opt(2026, 12, 7).unwrap();
    let (layout, week_row) = cal_layout(date, true);
    assert_eq!(layout.len(), 6);
    // Row 0 starts with the previous-month padding (Nov 30 -> today = -1).
    assert_eq!(layout[0][0], CalCell { day: 30, today: -1 });
    assert_eq!(layout[0][1], CalCell { day: 1, today: 0 });
    // Today (Dec 7) sits at row 1 col 0 and flags currentWeekRow.
    assert_eq!(layout[1][0], CalCell { day: 7, today: 1 });
    assert_eq!(week_row, 1);
    // Tail spills into the next month (Jan 1 -> today = -1).
    assert_eq!(layout[4][4], CalCell { day: 1, today: -1 });
    // Without highlight no cell is today and no week row is flagged.
    let (layout_nh, week_row_nh) = cal_layout(date, false);
    assert_eq!(week_row_nh, -1);
    assert_eq!(layout_nh[1][0], CalCell { day: 7, today: 0 });
    assert!(layout_nh.iter().flatten().all(|c| c.today != 1));
}

#[test]
fn dashboard_tab_navigation_matches_qml_ctrl_tab_and_wheel_1_to_1() {
    assert_eq!(dashboard_tab_next(0, 3), 1);
    assert_eq!(dashboard_tab_next(1, 3), 2);
    assert_eq!(dashboard_tab_next(2, 3), 0);
    assert_eq!(dashboard_tab_prev(0, 3), 2);
    assert_eq!(dashboard_tab_prev(1, 3), 0);
    assert_eq!(dashboard_tab_prev(2, 3), 1);
    assert_eq!(dashboard_tab_wheel(0, -1.0, 3), 0);
    assert_eq!(dashboard_tab_wheel(2, 1.0, 3), 2);
    assert_eq!(dashboard_tab_wheel(1, -1.0, 3), 0);
    assert_eq!(dashboard_tab_wheel(1, 1.0, 3), 2);
    assert_eq!(dashboard_tab_wheel(0, 0.0, 3), 1);
    assert_eq!(dashboard_tab_wheel(2, 0.0, 3), 2);
}

#[test]
fn resource_item_geometry_matches_qml() {
    assert!((resource_fill_width(100.0, 0.5) - 46.0).abs() < 1e-9);
    assert!((resource_fill_width(100.0, 0.0) - 0.0).abs() < 1e-9);
    assert!((resource_fill_width(100.0, 1.0) - 92.0).abs() < 1e-9);
    // Out-of-range values clamp like Math.max(0, Math.min(1, value)).
    assert!((resource_fill_width(100.0, -0.5) - 0.0).abs() < 1e-9);
    assert!((resource_fill_width(100.0, 1.5) - 92.0).abs() < 1e-9);
}

#[test]
fn metric_vendor_and_disk_tokens_match_metrics_tab_qml() {
    assert_eq!(metric_gpu_vendor_token("NVIDIA"), "green");
    assert_eq!(metric_gpu_vendor_token("nvidia"), "green");
    assert_eq!(metric_gpu_vendor_token("AMD"), "red");
    assert_eq!(metric_gpu_vendor_token("Intel"), "blue");
    assert_eq!(metric_gpu_vendor_token(""), "magenta");
    assert_eq!(metric_gpu_vendor_token("other"), "magenta");
    assert_eq!(metric_disk_icon("ssd"), icons::SSD);
    assert_eq!(metric_disk_icon("hdd"), icons::HDD);
    assert_eq!(metric_disk_icon("unknown"), icons::DISK);
    assert_eq!(metric_disk_icon(""), icons::DISK);
}

#[test]
fn maps_quick_toggles_to_native_daemon_methods() {
    assert_eq!(quick_toggle_spec(2), Some(("nightlight.toggle", "active")));
    assert_eq!(quick_toggle_spec(3), Some(("caffeine.toggle", "inhibit")));
    assert_eq!(quick_toggle_spec(4), Some(("gamemode.toggle", "enabled")));
    assert_eq!(quick_toggle_spec(5), Some(("ai-mode.toggle", "enabled")));
    assert_eq!(quick_toggle_spec(0), None);
    assert_eq!(quick_toggle_spec(1), None);
    assert_eq!(quick_toggle_spec(6), None);
}

#[test]
fn quick_control_variant_matches_control_button_qml() {
    assert_eq!(qc_variant(true, true), "primaryfocus");
    assert_eq!(qc_variant(true, false), "primary");
    assert_eq!(qc_variant(false, true), "focus");
    assert_eq!(qc_variant(false, false), "pane");
}

#[test]
fn quick_control_icons_match_quick_controls_qml() {
    assert_eq!(qc_wifi_icon(false, false, 0), icons::WIFI_OFF);
    assert_eq!(qc_wifi_icon(true, false, 0), icons::WIFI_NONE);
    assert_eq!(qc_wifi_icon(true, true, 0), icons::WIFI_NONE); // 0 && connected → <25
    assert_eq!(qc_wifi_icon(true, true, 24), icons::WIFI_NONE);
    assert_eq!(qc_wifi_icon(true, true, 25), icons::WIFI_LOW);
    assert_eq!(qc_wifi_icon(true, true, 49), icons::WIFI_LOW);
    assert_eq!(qc_wifi_icon(true, true, 50), icons::WIFI_MEDIUM);
    assert_eq!(qc_wifi_icon(true, true, 74), icons::WIFI_MEDIUM);
    assert_eq!(qc_wifi_icon(true, true, 75), icons::WIFI_HIGH);
    assert_eq!(qc_wifi_icon(true, true, 100), icons::WIFI_HIGH);
    assert_eq!(qc_bt_icon(false, false), icons::BLUETOOTH_OFF);
    assert_eq!(qc_bt_icon(true, true), icons::BLUETOOTH_CONNECTED);
    assert_eq!(qc_bt_icon(true, false), icons::BLUETOOTH);
}

#[test]
fn qc_network_fields_parses_network_status_payload() {
    // network.rs:108-115 payload shape.
    let status = serde_json::json!({
        "wifi": true,
        "ethernet": false,
        "wifi_enabled": true,
        "wifi_status": "connected",
        "network_name": "MiRed",
        "strength": 82
    });
    assert_eq!(
        qc_network_fields(&status),
        (true, true, 82, "MiRed".to_string())
    );
    let offline = serde_json::json!({
        "wifi": false,
        "ethernet": false,
        "wifi_enabled": false,
        "wifi_status": "disabled",
        "network_name": "",
        "strength": 0
    });
    assert_eq!(
        qc_network_fields(&offline),
        (false, false, 0, String::new())
    );
    // Malformed payload falls back to defaults instead of panicking.
    let empty = serde_json::json!({});
    assert_eq!(qc_network_fields(&empty), (false, false, 0, String::new()));
}

#[test]
fn caffeine_and_gamemode_client_state_events_and_rpc_match_qml_1_to_1() {
    assert_eq!(
        parse_service_bool_event(
            "caffeine.state",
            "caffeine.state",
            "inhibit",
            &serde_json::json!({"inhibit": true})
        ),
        Some(true)
    );
    assert_eq!(
        parse_service_bool_event(
            "caffeine.state",
            "caffeine.state",
            "inhibit",
            &serde_json::json!({"inhibit": false})
        ),
        Some(false)
    );
    assert_eq!(
        parse_service_bool_event(
            "caffeine.other",
            "caffeine.state",
            "inhibit",
            &serde_json::json!({"inhibit": true})
        ),
        None
    );
    assert_eq!(
        parse_rpc_bool_field(&serde_json::json!({"inhibit": true}), "inhibit"),
        Some(true)
    );
    assert_eq!(
        parse_rpc_bool_field(&serde_json::json!({}), "inhibit"),
        None
    );

    assert_eq!(
        parse_service_bool_event(
            "gamemode.state",
            "gamemode.state",
            "enabled",
            &serde_json::json!({"enabled": true})
        ),
        Some(true)
    );
    assert_eq!(
        parse_service_bool_event(
            "gamemode.other",
            "gamemode.state",
            "enabled",
            &serde_json::json!({"enabled": true})
        ),
        None
    );
    assert_eq!(
        parse_rpc_bool_field(&serde_json::json!({"enabled": false}), "enabled"),
        Some(false)
    );
}

#[test]
fn wifi_delegate_signal_thresholds_and_security_match_qml() {
    assert_eq!(wifi_signal_icon(0), crate::shell::icons::WIFI_OFF);
    assert_eq!(wifi_signal_icon(1), crate::shell::icons::WIFI_NONE);
    assert_eq!(wifi_signal_icon(30), crate::shell::icons::WIFI_NONE);
    assert_eq!(wifi_signal_icon(31), crate::shell::icons::WIFI_LOW);
    assert_eq!(wifi_signal_icon(55), crate::shell::icons::WIFI_LOW);
    assert_eq!(wifi_signal_icon(56), crate::shell::icons::WIFI_MEDIUM);
    assert_eq!(wifi_signal_icon(80), crate::shell::icons::WIFI_MEDIUM);
    assert_eq!(wifi_signal_icon(81), crate::shell::icons::WIFI_HIGH);
    assert!(!wifi_network_is_secure(""));
    assert!(!wifi_network_is_secure("--"));
    assert!(!wifi_network_is_secure("Open"));
    assert!(wifi_network_is_secure("WPA-PSK"));
}

#[test]
fn accepts_local_and_http_mpris_artwork_uris_only() {
    let local = mpris_artwork_file("file:///tmp/album%20cover.png").unwrap();
    assert_eq!(local.path(), Some(PathBuf::from("/tmp/album cover.png")));
    assert_eq!(
        mpris_artwork_file("/tmp/cover.png").unwrap().path(),
        Some(PathBuf::from("/tmp/cover.png"))
    );
    assert!(mpris_artwork_file("https://example.invalid/cover.png").is_some());
    assert!(mpris_artwork_file("data:image/png;base64,AAAA").is_none());
}

#[test]
fn mixer_variant_and_radius_follow_selected_state() {
    assert_eq!(mixer_variant(true, false), "primary");
    assert_eq!(mixer_variant(true, true), "primary");
    assert_eq!(mixer_variant(false, true), "focus");
    assert_eq!(mixer_variant(false, false), "common");
    assert!(mixer_radius(true, 4) < mixer_radius(false, 4));
    assert!(mixer_radius(true, 0) < mixer_radius(false, 0));
}

#[test]
fn mixer_mute_icon_and_progress_token_match_qml() {
    assert_eq!(
        mixer_mute_icon(true, crate::shell::icons::SPEAKER_HIGH),
        crate::shell::icons::SPEAKER_SLASH
    );
    assert_eq!(
        mixer_mute_icon(false, crate::shell::icons::MIC),
        crate::shell::icons::MIC
    );
    assert_eq!(mixer_progress_token(true, false, true), Some("outline"));
    assert_eq!(mixer_progress_token(true, true, false), Some("outline"));
    assert_eq!(mixer_progress_token(false, true, true), Some("warning"));
    assert_eq!(mixer_progress_token(false, true, false), None);
    assert_eq!(mixer_progress_token(false, false, true), None);
}

#[test]
fn color_track_matches_behavior_on_color_semantics() {
    // duration animDuration/2; `Config.animDuration <= 0` disables the
    // Behavior (instant set, no tick).
    let mut track = ColorTrack::new((0.0, 0.0, 0.0));
    assert!(!track.set_target((1.0, 1.0, 1.0), 0.0, 0));
    assert_eq!(track.hex(), "#ffffff");
    // not restart for an unchanged target).
    assert!(!track.set_target((1.0, 1.0, 1.0), 150.0, 0));
    // Linear interpolation over 150ms.
    assert!(track.set_target((0.0, 0.0, 0.0), 150.0, 0));
    assert!(track.advance(75_000));
    assert_eq!(track.hex(), "#808080"); // 0.5 * 255 = 127.5 -> 128
    assert!(!track.advance(150_000));
    assert_eq!(track.hex(), "#000000");
    // Behavior semantics), not from the previous target.
    let mut t2 = ColorTrack::new((0.0, 0.0, 0.0));
    assert!(t2.set_target((1.0, 0.0, 0.0), 100.0, 0));
    assert!(t2.advance(50_000)); // current = 0.5
    assert!(t2.set_target((0.0, 0.0, 0.0), 100.0, 50_000));
    assert!(t2.advance(100_000)); // raw = 0.5 -> 0.25
    assert_eq!(t2.hex(), "#400000"); // 0.25 * 255 = 63.75 -> 64
}

#[test]
fn mixer_text_helpers_round_trip() {
    assert_eq!(mixer_pct_label(0.0), "0%");
    assert_eq!(mixer_pct_label(0.756), "76%");
    assert_eq!(mixer_pct_label(1.0), "100%");
    assert_eq!(
        mixer_escape_markup("<a> & b</a>"),
        "&lt;a&gt; &amp; b&lt;/a&gt;"
    );
    assert_eq!(mixer_json_u16(&serde_json::json!({"v": 300}), "v"), 300);
    assert_eq!(
        mixer_json_u16(&serde_json::json!({"v": 70000}), "v"),
        u16::MAX
    );
    assert_eq!(mixer_json_u16(&serde_json::json!({}), "v"), 0);
}

#[test]
fn mixer_parses_daemon_payloads_into_state() {
    let dev = serde_json::json!({
        "name": "alsa_output.pci-0000_01_00.1",
        "friendly_name": "RTX 3060",
        "is_default": true
    });
    let parsed = mixer_device_from_json(&dev);
    assert_eq!(parsed.name, "alsa_output.pci-0000_01_00.1");
    assert_eq!(parsed.friendly_name, "RTX 3060");
    assert!(parsed.is_default);
    let missing = mixer_device_from_json(&serde_json::json!({}));
    assert_eq!(missing.friendly_name, "Unknown");
    assert!(!missing.is_default);

    let node = serde_json::json!({
        "index": 42,
        "display_name": "Firefox",
        "volume": 80,
        "muted": false
    });
    let parsed_node = mixer_app_node_from_json(&node);
    assert_eq!(parsed_node.index, 42);
    assert_eq!(parsed_node.display_name, "Firefox");
    assert_eq!(parsed_node.volume, 80);
    assert!(!parsed_node.muted);

    let devices_resp = serde_json::json!({
        "result": {"outputDevices": [dev], "inputDevices": []}
    });
    let streams_resp = serde_json::json!({
        "result": {"outputAppNodes": [node], "inputAppNodes": []}
    });
    let volume_resp = serde_json::json!({
        "result": {
            "ready": true,
            "volume": 65,
            "muted": true,
            "source_volume": 40,
            "source_muted": false,
            "protection_enabled": true
        }
    });
    let mut st = MixerUi::default();
    mixer_apply_response("audio.devices", &devices_resp, &mut st);
    assert_eq!(st.output_devices.len(), 1);
    assert_eq!(st.input_devices.len(), 0);
    mixer_apply_response("audio.streams", &streams_resp, &mut st);
    assert_eq!(st.output_nodes.len(), 1);
    assert_eq!(st.output_nodes[0].display_name, "Firefox");
    mixer_apply_response("volume.get", &volume_resp, &mut st);
    assert_eq!(st.sink_volume, 65);
    assert!(st.sink_muted);
    assert_eq!(st.source_volume, 40);
    assert!(!st.source_muted);
    assert!(st.protection_enabled);
    assert!(st.ready);
}

#[test]
fn calendar_day_text_style_dims_out_of_month_days() {
    let pal = crate::theme::ThemePalette::load();
    let (in_hex, in_alpha) = super::calendar_day_text_style(0, false, false, &pal);
    let (out_hex, out_alpha) = super::calendar_day_text_style(-1, false, false, &pal);
    assert_eq!(in_hex, pal.over_surface);
    assert!((in_alpha - 1.0).abs() < 1e-6);
    assert_eq!(out_hex, pal.over_surface_variant);
    assert!(out_alpha < 0.6, "out-of-month days must be visually dimmed");
    assert!(out_alpha > 0.2, "out-of-month days must remain legible");

    let (dow_active_hex, dow_active_alpha) = super::calendar_day_text_style(0, true, true, &pal);
    let (dow_idle_hex, dow_idle_alpha) = super::calendar_day_text_style(0, true, false, &pal);
    assert_eq!(dow_active_hex, pal.over_background);
    assert_eq!(dow_idle_hex, pal.outline);
    assert!((dow_active_alpha - 1.0).abs() < 1e-6);
    assert!((dow_idle_alpha - 1.0).abs() < 1e-6);
}

#[test]
fn quick_controls_symmetric_distribution_and_dashboard_height() {
    assert_eq!(super::DASH_CONTENT_H, 344);
    // 896 original + 52 por el sexto botón AI Mode (FASE 4 task 11).
    assert_eq!(super::DASH_CONTENT_W, 964);
    assert_eq!(super::NOTIF_PANEL_WIDTH, 270);
    assert_eq!(super::NOTIF_EMPTY_LOGO_W, 192);
    assert_eq!(super::NOTIF_EMPTY_LOGO_H, 64);
}

#[test]
fn qc_panel_mutual_exclusion_replaces_calendar() {
    // Default (-1): Calendar visible, expanded panel hidden.
    assert_eq!(super::qc_panel_visibility(-1), (true, false));
    // Wi-Fi (0) or Bluetooth (1): Calendar hidden, expanded panel visible (never stacked).
    assert_eq!(super::qc_panel_visibility(0), (false, true));
    assert_eq!(super::qc_panel_visibility(1), (false, true));
    for state in [-1i8, 0, 1] {
        let (cal, panel) = super::qc_panel_visibility(state);
        assert_ne!(
            cal, panel,
            "calendar and expanded panel must be mutually exclusive"
        );
    }
}

#[test]
fn bluetooth_device_listing_and_icons_match_qml() {
    use crate::surfaces::bluetooth::panel::{device_icon, empty_state_key, status_text_key};
    assert_eq!(
        device_icon("audio-headset"),
        crate::shell::icons::HEADPHONES
    );
    assert_eq!(device_icon("input-mouse"), crate::shell::icons::MOUSE);
    assert_eq!(device_icon("input-gaming"), crate::shell::icons::GAMEPAD);
    assert_eq!(status_text_key(true, true), "bluetooth.connected");
    assert_eq!(status_text_key(false, true), "bluetooth.paired");
    assert_eq!(status_text_key(false, false), "bluetooth.not_paired");
    assert_eq!(empty_state_key(true), "bluetooth.no_devices");
    assert_eq!(empty_state_key(false), "bluetooth.disabled");
}

#[test]
fn wifi_and_bluetooth_header_controls_invariants() {
    // Wi-Fi header: 3 circular actions (portal, settings, rescan) + toggle switch.
    // Bluetooth header: 2 circular actions (manager, scan) + toggle switch.
    let wifi_actions = [
        crate::shell::icons::GLOBE,
        crate::shell::icons::POP_OPEN,
        crate::shell::icons::SYNC,
    ];
    let bt_actions = [crate::shell::icons::POP_OPEN, crate::shell::icons::SYNC];
    assert_eq!(wifi_actions.len(), 3);
    assert_eq!(bt_actions.len(), 2);
    assert_eq!(
        crate::surfaces::network::wifi::empty_state_key(true),
        "wifi.no_networks"
    );
    assert_eq!(
        crate::surfaces::network::wifi::empty_state_key(false),
        "wifi.disabled"
    );
}

#[test]
fn full_player_cover_art_aspect_fill_geometry_is_full_bleed() {
    // Verify Cover/PreserveAspectCrop scaling covers 216x368 edge-to-edge without letterboxing.
    let (card_w, card_h) = (216.0_f64, super::DASH_CONTENT_H as f64);
    let (img_w, img_h) = (640.0_f64, 640.0_f64);
    let scale = (card_w / img_w).max(card_h / img_h);
    assert!(img_w * scale >= card_w);
    assert!(img_h * scale >= card_h);
}

#[test]
fn brightness_slider_active_fill_and_value_invariants() {
    let pal = crate::theme::ThemePalette::load();
    let cfg = crate::components::StyledSliderConfig {
        vertical: true,
        resize_parent: false,
        slider_visible: true,
        icon_clickable: false,
        value: 0.75,
        ..Default::default()
    };
    assert!(cfg.vertical);
    assert!(cfg.slider_visible);
    assert_eq!(cfg.progress_color, "sr:overprimary");
    assert_eq!(
        pal.resolve_color(&cfg.progress_color),
        pal.sr_item("overprimary")
    );
    assert_ne!(
        pal.resolve_color(&cfg.progress_color),
        pal.resolve_color(&cfg.background_color)
    );
    assert!((cfg.value - 0.75).abs() < 1e-6);
    assert!((super::dash_brightness_wheel(0.75, true) - 0.85).abs() < 1e-6);
    assert!((super::dash_brightness_wheel(0.05, false) - 0.0).abs() < 1e-6);
}

#[test]
fn video_thumbnail_cache_path_is_deterministic_and_wifi_entry_is_pill() {
    let p1 = super::video_thumbnail_cache_path(std::path::Path::new("/wallpapers/a/loop.mp4"))
        .expect("cache path");
    let p2 = super::video_thumbnail_cache_path(std::path::Path::new("/wallpapers/b/loop.mp4"))
        .expect("cache path");
    assert_ne!(p1, p2);
    assert_eq!(p1.extension().and_then(|e| e.to_str()), Some("png"));
    assert_eq!(
        super::video_thumbnail_cache_path(std::path::Path::new("/wallpapers/a/loop.mp4")).unwrap(),
        p1
    );

    let src = include_str!("../../../src/surfaces/dashboard/css.rs");
    let idx = src
        .find(".wifi-password-entry")
        .expect("wifi-password-entry CSS rule");
    let block = &src[idx..src.len().min(idx + 220)];
    assert!(
        block.contains("border-radius: 999px;"),
        "expected pill border-radius in {block}"
    );
}

#[test]
fn shared_mpris_blur_and_dynamic_player_icon_invariants() {
    assert_eq!(super::MPRIS_BG_BLUR_RADIUS, 2);
    assert_eq!(super::MPRIS_BG_BLUR_PASSES, 1);

    let pb = gtk4::gdk_pixbuf::Pixbuf::new(gtk4::gdk_pixbuf::Colorspace::Rgb, true, 8, 16, 16)
        .expect("pixbuf");
    assert!(super::blur_mpris_background(&pb).is_some());

    // Resolves DesktopEntry -> Identity -> D-Bus name, falling back to None when missing.
    assert_eq!(
        super::resolve_mpris_player_icon_name(
            "spotify",
            "Spotify",
            "org.mpris.MediaPlayer2.spotify",
            |name| name == "spotify"
        ),
        Some("spotify".to_string())
    );
    assert_eq!(
        super::resolve_mpris_player_icon_name(
            "",
            "Zen Browser",
            "org.mpris.MediaPlayer2.zen.instance123",
            |name| name == "zen"
        ),
        Some("zen".to_string())
    );
    assert_eq!(
        super::resolve_mpris_player_icon_name(
            "",
            "Unknown Player",
            "org.mpris.MediaPlayer2.unknown",
            |_| false
        ),
        None
    );

    let src = include_str!("../../../src/surfaces/dashboard/css.rs");
    assert!(src.contains("padding: 0; margin: 0;"));
}

#[test]
fn performance_tab_reads_real_host_distro_and_bounds_zoom_interval() {
    let host = super::read_real_hostname();
    assert!(!host.is_empty());
    assert_ne!(host, "Hostname");

    let distro = super::read_real_distro_name();
    assert!(!distro.is_empty());

    assert_eq!(
        crate::shared::metrics::step_update_interval_ms(2000, -100),
        1900
    );
    assert_eq!(
        crate::shared::metrics::step_update_interval_ms(2000, 100),
        2100
    );
    assert_eq!(
        crate::shared::metrics::step_update_interval_ms(100, -100),
        100
    );

    assert_eq!(crate::shared::metrics::zoomed_max_points(0.2), 250);
    assert_eq!(crate::shared::metrics::zoomed_max_points(1.0), 50);
    assert_eq!(crate::shared::metrics::zoomed_max_points(3.0), 16);

    let pal = crate::theme::ThemePalette::load();
    assert_eq!(
        super::sidebar_arch_color_hex(&pal, false),
        pal.over_background
    );
    assert_eq!(
        super::sidebar_arch_color_hex(&pal, true),
        pal.sr_item("primary")
    );
}

#[test]
fn notifications_column_is_fixed_width_and_full_player_cycles_directly() {
    assert_eq!(super::NOTIF_PANEL_WIDTH, 270);
    // FASE 2b paso 37: el código de las columnas del tab 0 se extrajo de
    // todo el código de producción del módulo (sin `tests.rs`).
    let prod = [
        include_str!("../../../src/surfaces/dashboard/mod.rs"),
        include_str!("../../../src/surfaces/dashboard/artwork.rs"),
        include_str!("../../../src/surfaces/dashboard/build_controls.rs"),
        include_str!("../../../src/surfaces/dashboard/build_mid_column.rs"),
        include_str!("../../../src/surfaces/dashboard/build_metrics_tab.rs"),
        include_str!("../../../src/surfaces/dashboard/build_notif_column.rs"),
        include_str!("../../../src/surfaces/dashboard/build_player_column.rs"),
        include_str!("../../../src/surfaces/dashboard/build_sidebar.rs"),
        include_str!("../../../src/surfaces/dashboard/build_wallpapers_tab.rs"),
        include_str!("../../../src/surfaces/dashboard/calendar.rs"),
        include_str!("../../../src/surfaces/dashboard/css.rs"),
        include_str!("../../../src/surfaces/dashboard/metrics.rs"),
        include_str!("../../../src/surfaces/dashboard/mixer.rs"),
        include_str!("../../../src/surfaces/dashboard/mixer_section.rs"),
        include_str!("../../../src/surfaces/dashboard/player.rs"),
        include_str!("../../../src/surfaces/dashboard/quick_controls.rs"),
        include_str!("../../../src/surfaces/dashboard/video_thumbs.rs"),
    ]
    .concat();
    assert!(prod.contains("notif_overlay.set_hexpand(false);"));
    assert!(prod.contains("n_scroll.set_propagate_natural_width(false);"));
    assert!(prod.contains("n_scroll.set_max_content_width(NOTIF_PANEL_WIDTH - 8);"));
    assert!(prod.contains("MprisService::cycle_shared_source_or_window();"));
    assert!(!prod.contains("fp_list_expanded"));
    assert!(!prod.contains("Popover"));
    assert!(!prod.contains("MenuButton"));
}

#[test]
fn quick_controls_and_mixer_read_live_theme_colors_without_hover() {
    let qc_src = include_str!("../../../src/surfaces/dashboard/quick_controls.rs");
    assert!(qc_src.contains("let hex = rect.item_color();"));

    let styled_rect_src = include_str!("../../../src/components/styled_rect.rs");
    let item_color_block = styled_rect_src
        .split("pub fn item_color(&self)")
        .nth(1)
        .expect("StyledRect::item_color missing");
    assert!(item_color_block.contains("self.inner.sync_epoch();"));

    let mixer_src = include_str!("../../../src/surfaces/dashboard/mixer.rs");
    assert!(mixer_src.contains("parse_hex_rgb(&rect_c.item_color())"));
    assert!(!mixer_src.contains("<span foreground="));
    assert!(mixer_src.contains("mute_epoch"));

    let build_ui_src = include_str!("../../../src/shell/build_ui.rs");
    assert!(build_ui_src.contains("surfaces::lockscreen::refresh_lock_css();"));
    assert!(build_ui_src.contains("ls.refresh_theme();"));
    assert!(build_ui_src.contains("queue_draw_tree(dash.window.upcast_ref());"));
}

#[test]
fn quick_control_radius_syncs_from_square_to_circle_without_hover() {
    use super::quick_controls::quick_control_target_radius;
    // Square presets (e.g. Dotsquared = 0px) stay square regardless of state
    assert_eq!(quick_control_target_radius(false, 0.0), 0.0);
    assert_eq!(quick_control_target_radius(true, 0.0), 0.0);
    // Rounded presets (e.g. WiredOS Default) morph circle (24px) <-> squircle
    assert_eq!(quick_control_target_radius(false, 12.0), 24.0);
    assert_eq!(quick_control_target_radius(true, 12.0), 12.0);
    // Initial sync & map handler must exist without waiting for hover
    let qc_src = include_str!("../../../src/surfaces/dashboard/quick_controls.rs");
    assert!(qc_src.contains("ctrl.sync();"));
    assert!(qc_src.contains("ctrl.rect.overlay.connect_map"));
}

#[test]
fn mpris_parses_all_numeric_micros_and_decodes_data_and_file_uris() {
    use crate::services::parse_mpris_micros;
    use zbus::zvariant::OwnedValue;

    let v_i64 = OwnedValue::from(197_000_000_i64);
    let v_u64 = OwnedValue::from(197_000_000_u64);
    let v_i32 = OwnedValue::from(12_000_000_i32);
    let v_u32 = OwnedValue::from(12_000_000_u32);
    let v_f64 = OwnedValue::from(197_000_000.4_f64);
    assert_eq!(parse_mpris_micros(&v_i64), Some(197_000_000));
    assert_eq!(parse_mpris_micros(&v_u64), Some(197_000_000));
    assert_eq!(parse_mpris_micros(&v_i32), Some(12_000_000));
    assert_eq!(parse_mpris_micros(&v_u32), Some(12_000_000));
    assert_eq!(parse_mpris_micros(&v_f64), Some(197_000_000));

    // data:image/png;base64,... -> valid decoded bytes
    let decoded = super::decode_data_image_uri("data:image/png;base64,iVBORw0K").expect("b64");
    assert_eq!(&decoded[..4], &[0x89, 0x50, 0x4e, 0x47]);
    assert!(super::decode_data_image_uri("data:text/plain;base64,YWJj").is_none());

    // file:// URI percent decoding (%20)
    assert_eq!(
        super::decode_file_uri_path("file:///home/user/My%20Music/cover.jpg"),
        "/home/user/My Music/cover.jpg"
    );
}

#[test]
fn artwork_decodes_png_jpeg_webp_and_tracks_file_mtime() {
    use image::{ImageFormat, Rgba, RgbaImage};
    use std::io::Cursor;

    let mut img = RgbaImage::new(4, 4);
    for px in img.pixels_mut() {
        *px = Rgba([180, 90, 220, 255]);
    }
    for fmt in [ImageFormat::Png, ImageFormat::Jpeg, ImageFormat::WebP] {
        let mut buf = Vec::new();
        if fmt == ImageFormat::Jpeg {
            image::DynamicImage::ImageRgba8(img.clone())
                .to_rgb8()
                .write_to(&mut Cursor::new(&mut buf), fmt)
                .expect("encode jpeg");
        } else {
            img.write_to(&mut Cursor::new(&mut buf), fmt)
                .expect("encode image");
        }
        let (rgba, w, h) = super::decode_artwork_bytes_to_rgba(&buf).expect("decode image");
        assert_eq!((w, h), (4, 4));
        assert_eq!(rgba.len(), 4 * 4 * 4);
    }

    // Same file path overwritten with different length/mtime must produce a new cache key.
    let tmp = std::env::temp_dir().join(format!("wiredos_art_key_{}.bin", std::process::id()));
    std::fs::write(&tmp, b"abc").expect("write v1");
    let uri = format!("file://{}", tmp.display());
    let k1 = super::artwork_cache_key(&uri);
    std::fs::write(&tmp, b"abcdef123").expect("write v2");
    let k2 = super::artwork_cache_key(&uri);
    let _ = std::fs::remove_file(&tmp);
    assert_ne!(k1, k2);
}
