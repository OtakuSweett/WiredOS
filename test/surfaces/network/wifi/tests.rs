use super::*;

#[test]
fn signal_icon_thresholds_match_wifi_network_item_qml() {
    assert_eq!(item_signal_icon(81), icons::WIFI_HIGH);
    assert_eq!(item_signal_icon(80), icons::WIFI_MEDIUM);
    assert_eq!(item_signal_icon(56), icons::WIFI_MEDIUM);
    assert_eq!(item_signal_icon(55), icons::WIFI_LOW);
    assert_eq!(item_signal_icon(31), icons::WIFI_LOW);
    assert_eq!(item_signal_icon(30), icons::WIFI_NONE);
    assert_eq!(item_signal_icon(0), icons::WIFI_NONE);
}

#[test]
fn friendly_sort_puts_active_first_then_strength_desc() {
    let mut nets = vec![
        WifiAccessPoint {
            ssid: "weak".into(),
            strength: 20,
            ..Default::default()
        },
        WifiAccessPoint {
            ssid: "active".into(),
            strength: 10,
            active: true,
            ..Default::default()
        },
        WifiAccessPoint {
            ssid: "strong".into(),
            strength: 90,
            ..Default::default()
        },
    ];
    sort_friendly(&mut nets);
    let order: Vec<&str> = nets.iter().map(|n| n.ssid.as_str()).collect();
    assert_eq!(order, vec!["active", "strong", "weak"]);
}

#[test]
fn status_and_empty_state_keys_match_wifi_panel_qml() {
    assert_eq!(status_text_key(true, "connecting"), "wifi.connecting");
    assert_eq!(status_text_key(false, "limited"), "wifi.limited");
    assert_eq!(status_text_key(false, "connected"), "");
    assert_eq!(empty_state_key(true), "wifi.no_networks");
    assert_eq!(empty_state_key(false), "wifi.disabled");
    assert_eq!(network_subtitle_key(true, true), "wifi.connected");
    assert_eq!(network_subtitle_key(false, true), "wifi.secured");
    assert_eq!(network_subtitle_key(false, false), "wifi.open");
}

#[test]
fn apply_state_maps_daemon_status_payload() {
    let mut ui = WifiUi::default();
    apply_state(
        &mut ui,
        &serde_json::json!({ "wifi_enabled": true, "wifi_status": "connected" }),
    );
    assert!(ui.enabled);
    assert_eq!(ui.status, "connected");
    apply_state(&mut ui, &serde_json::json!({}));
    assert!(!ui.enabled);
    assert_eq!(ui.status, "disconnected");
}
