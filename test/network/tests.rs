use super::{WifiAccessPoint, security_name, should_rescan_wifi, wifi_security_is_secure};

#[test]
fn maps_network_security_for_existing_ui_contract() {
    assert_eq!(security_name(false, false), "Open");
    assert_eq!(security_name(true, false), "WPA-PSK");
    assert_eq!(security_name(true, true), "WPA-EAP");
    assert!(should_rescan_wifi(None));
    assert!(!should_rescan_wifi(Some(9_999)));
    assert!(should_rescan_wifi(Some(10_000)));
}

#[test]
fn wifi_access_point_matches_qml_defaults_is_secure_and_5ghz_threshold() {
    let empty = WifiAccessPoint::from_ipc_value(&serde_json::json!({}));
    assert!(!empty.active);
    assert_eq!(empty.strength, 0);
    assert_eq!(empty.frequency, 0);
    assert!(empty.ssid.is_empty());
    assert!(empty.bssid.is_empty());
    assert!(empty.security.is_empty());
    assert!(!empty.asking_password);
    assert!(!empty.is_secure());
    assert!(!empty.is_5ghz());

    assert!(!wifi_security_is_secure("--"));
    let band_boundary = WifiAccessPoint::from_ipc_value(&serde_json::json!({
        "ssid": "Lab5G",
        "bssid": "AA:BB:CC:DD:EE:FF",
        "frequency": 4915,
        "strength": 85,
        "security": "WPA2"
    }));
    assert!(band_boundary.is_secure());
    assert!(band_boundary.is_5ghz());

    let exact_4900 = WifiAccessPoint::from_ipc_value(&serde_json::json!({ "frequency": 4900 }));
    assert!(!exact_4900.is_5ghz());
}

#[test]
fn parses_static_cidr_routes_and_reads_kernel_rtnetlink() {
    let v4 = super::parse_cidr_list_v4("192.168.1.50/24, 10.0.0.2/8, bad/99");
    assert_eq!(v4.len(), 2);
    assert_eq!(v4[0].1, 24);
    assert_eq!(v4[1].1, 8);

    let v6 = super::parse_cidr_list_v6("fd00::10/64, ::1/128, bad/200");
    assert_eq!(v6.len(), 2);
    assert_eq!(v6[0].1, 64);

    let routes = super::parse_route_list_v4("10.0.0.0/8 via 192.168.1.254 metric 50");
    assert_eq!(
        routes,
        vec![("10.0.0.0".to_string(), 8, "192.168.1.254".to_string(), 50)]
    );

    let addrs = super::rtnetlink_interface_addrs();
    assert!(
        addrs
            .iter()
            .any(|a| a.if_name == "lo" && a.address == "127.0.0.1")
    );
}
