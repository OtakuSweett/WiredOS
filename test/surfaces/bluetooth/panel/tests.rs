use super::*;

#[test]
fn device_icon_mapping_matches_bluetooth_device_item_qml() {
    assert_eq!(device_icon("audio-headset"), icons::HEADPHONES);
    assert_eq!(device_icon("headphone"), icons::HEADPHONES);
    assert_eq!(device_icon("input-keyboard"), icons::KEYBOARD);
    assert_eq!(device_icon("input-mouse"), icons::MOUSE);
    assert_eq!(device_icon("phone"), icons::PHONE);
    assert_eq!(device_icon("watch"), icons::WATCH);
    assert_eq!(device_icon("input-gaming"), icons::GAMEPAD);
    assert_eq!(device_icon("gamepad"), icons::GAMEPAD);
    assert_eq!(device_icon("printer"), icons::PRINTER);
    assert_eq!(device_icon("camera"), icons::CAMERA);
    assert_eq!(device_icon("audio-speakers"), icons::SPEAKER);
    assert_eq!(device_icon("speaker"), icons::SPEAKER);
    assert_eq!(device_icon("unknown-icon"), icons::BLUETOOTH);
    assert_eq!(device_icon(""), icons::BLUETOOTH);
}

#[test]
fn battery_thresholds_and_colors_match_qml() {
    assert_eq!(battery_icon(81), icons::BATTERY_FULL);
    assert_eq!(battery_icon(80), icons::BATTERY_HIGH);
    assert_eq!(battery_icon(61), icons::BATTERY_HIGH);
    assert_eq!(battery_icon(60), icons::BATTERY_MEDIUM);
    assert_eq!(battery_icon(41), icons::BATTERY_MEDIUM);
    assert_eq!(battery_icon(40), icons::BATTERY_LOW);
    assert_eq!(battery_icon(21), icons::BATTERY_LOW);
    assert_eq!(battery_icon(20), icons::BATTERY_EMPTY);
    assert_eq!(battery_icon(0), icons::BATTERY_EMPTY);
    assert_eq!(battery_color_key(61), "green");
    assert_eq!(battery_color_key(60), "yellow");
    assert_eq!(battery_color_key(41), "yellow");
    assert_eq!(battery_color_key(40), "red");
    assert_eq!(battery_color_key(21), "red");
    assert_eq!(battery_color_key(20), "error");
}

#[test]
fn status_and_empty_state_keys_match_panel_qml() {
    assert_eq!(status_text_key(true, true), "bluetooth.connected");
    assert_eq!(status_text_key(false, true), "bluetooth.paired");
    assert_eq!(status_text_key(false, false), "bluetooth.not_paired");
    assert_eq!(empty_state_key(true), "bluetooth.no_devices");
    assert_eq!(empty_state_key(false), "bluetooth.disabled");
}

#[test]
fn friendly_sort_puts_connected_then_paired_then_name() {
    let device = |name: &str, connected: bool, paired: bool| BtDevice {
        name: name.to_string(),
        connected,
        paired,
        ..Default::default()
    };
    let mut devices = vec![
        device("zebra", false, false),
        device("paired-b", false, true),
        device("alpha", false, false),
        device("connected-a", true, false),
        device("paired-a", false, true),
    ];
    sort_friendly(&mut devices);
    let order: Vec<&str> = devices.iter().map(|d| d.name.as_str()).collect();
    assert_eq!(
        order,
        vec!["connected-a", "paired-a", "paired-b", "alpha", "zebra"]
    );
}

#[test]
fn apply_state_maps_daemon_payload() {
    let mut ui = BtUi::default();
    apply_state(
        &mut ui,
        &serde_json::json!({
            "enabled": true,
            "discovering": false,
            "devices": [
                { "address": "AA", "name": "b", "icon": "audio-headset",
                  "paired": false, "connected": false, "trusted": false,
                  "battery": -1, "batteryAvailable": false },
                { "address": "BB", "name": "a", "icon": "phone",
                  "paired": true, "connected": true, "trusted": true,
                  "battery": 85, "batteryAvailable": true },
            ],
        }),
    );
    assert!(ui.enabled);
    assert!(!ui.discovering);
    assert_eq!(ui.devices.len(), 2);
    // Connected device sorts first.
    assert_eq!(ui.devices[0].address, "BB");
    assert_eq!(ui.devices[0].battery, 85);
    assert!(ui.devices[0].battery_available);
    assert_eq!(ui.devices[1].icon, "audio-headset");
    apply_state(&mut ui, &serde_json::json!({}));
    assert!(!ui.enabled);
    assert!(ui.devices.is_empty());
}

#[test]
fn ipc_device_parse_defaults_match_qml_optional_chaining() {
    let device = BtDevice::from_ipc_value(&serde_json::json!({}));
    assert_eq!(device.name, "");
    assert_eq!(device.icon, "bluetooth");
    assert_eq!(device.battery, 0);
    assert!(!device.battery_available);
    let device = BtDevice::from_ipc_value(&serde_json::json!({
        "name": null, "icon": 5, "battery": "x",
    }));
    assert_eq!(device.name, "");
    assert_eq!(device.icon, "bluetooth");
    assert_eq!(device.battery, 0);
}
