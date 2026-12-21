use super::{
    Volume, VolumeProtectionOutcome, adaptive_volume_step, app_node_display_name,
    brightness_target, build_ddc_get_vcp, build_ddc_set_vcp, clamp_normalized_brightness,
    friendly_device_name, is_internal_screen, parse_ddc_vcp_reply, parse_edid_model,
    protected_volume_target, pulse_percent, should_echo_skip_brightness,
};

#[test]
fn converts_pulse_volume_to_ui_percentage() {
    assert_eq!(pulse_percent(0), 0);
    assert_eq!(pulse_percent(Volume::NORMAL.0 / 2), 50);
    assert_eq!(pulse_percent(Volume::NORMAL.0), 100);
    assert_eq!(pulse_percent(Volume::NORMAL.0 * 3 / 2), 150);
    assert_eq!(pulse_percent(Volume::NORMAL.0 * 2), 200);
}

#[test]
fn volume_targets_match_qml_two_hundred_percent_limit() {
    use super::volume_target;
    assert_eq!(volume_target(195, "up", 10).unwrap(), 200);
    assert_eq!(volume_target(5, "down", 10).unwrap(), 0);
    assert_eq!(volume_target(40, "125%", 5).unwrap(), 125);
    assert_eq!(volume_target(40, "250", 5).unwrap(), 200);
    assert!(volume_target(40, "loud", 5).is_err());
}

#[test]
fn adaptive_step_protection_and_friendly_names_match_audio_qml_1_to_1() {
    assert_eq!(adaptive_volume_step(4, true), 5);
    assert_eq!(adaptive_volume_step(10, true), 12);
    assert_eq!(adaptive_volume_step(99, true), 100);
    assert_eq!(adaptive_volume_step(8, false), 7);
    assert_eq!(adaptive_volume_step(15, false), 13);

    assert_eq!(
        protected_volume_target(20, 80, true),
        VolumeProtectionOutcome {
            target_pct: 35,
            triggered: true,
            reason: Some("Volume jump limited"),
        }
    );
    assert_eq!(
        protected_volume_target(80, 10, true),
        VolumeProtectionOutcome {
            target_pct: 10,
            triggered: false,
            reason: None,
        }
    );
    assert_eq!(
        protected_volume_target(20, 250, false),
        VolumeProtectionOutcome {
            target_pct: 200,
            triggered: false,
            reason: None,
        }
    );

    assert_eq!(friendly_device_name("Headset", "Desc"), "Headset");
    assert_eq!(friendly_device_name("", "USB Audio"), "USB Audio");
    assert_eq!(friendly_device_name("", ""), "Unknown");

    assert_eq!(app_node_display_name("Firefox", "Audio", "s1"), "Firefox");
    assert_eq!(app_node_display_name("", "Playback", "s1"), "Playback");
    assert_eq!(app_node_display_name("", "", "stream-1"), "stream-1");
    assert_eq!(app_node_display_name("", "", ""), "Unknown");
}

#[test]
fn brightness_targets_clamp_and_reject_invalid_inputs() {
    assert_eq!(brightness_target(50, 100, "+15").unwrap(), 65);
    assert_eq!(brightness_target(50, 100, "-20%").unwrap(), 30);
    assert_eq!(brightness_target(50, 100, "150").unwrap(), 100);
    assert!(brightness_target(50, 0, "50").is_err());
    assert!(brightness_target(50, 100, "NaN").is_err());
}

#[test]
fn brightness_service_ddc_edid_echo_skip_and_internal_screen_match_qml_1_to_1() {
    assert!(is_internal_screen("eDP-1"));
    assert!(is_internal_screen("LVDS-1"));
    assert!(is_internal_screen("DSI-1"));
    assert!(!is_internal_screen("DP-1"));
    assert!(!is_internal_screen("HDMI-A-1"));

    assert_eq!(clamp_normalized_brightness(-0.2), 0.01);
    assert_eq!(clamp_normalized_brightness(1.4), 1.0);
    assert_eq!(clamp_normalized_brightness(f64::NAN), 0.01);
    assert!((clamp_normalized_brightness(0.45) - 0.45).abs() < 1e-9);

    assert!(should_echo_skip_brightness(500, 0.52, Some(0.50)));
    assert!(!should_echo_skip_brightness(1500, 0.52, Some(0.50)));
    assert!(!should_echo_skip_brightness(500, 0.60, Some(0.50)));
    assert!(!should_echo_skip_brightness(500, 0.52, None));

    assert_eq!(build_ddc_get_vcp(0x10), [0x51, 0x82, 0x01, 0x10, 0xAC]);
    assert_eq!(
        build_ddc_set_vcp(0x10, 75),
        [
            0x51,
            0x84,
            0x03,
            0x10,
            0x00,
            75,
            0x6E ^ 0x51 ^ 0x84 ^ 0x03 ^ 0x10 ^ 75
        ]
    );
    let reply = [
        0x6E, 0x88, 0x02, 0x00, 0x10, 0x00, 0x00, 100, 0x00, 65, 0x00,
    ];
    assert_eq!(parse_ddc_vcp_reply(&reply, 0x10), Some((65, 100)));
    assert_eq!(parse_ddc_vcp_reply(&reply, 0x12), None);

    let mut edid = [0u8; 128];
    edid[0..8].copy_from_slice(&[0x00, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0x00]);
    edid[54..58].copy_from_slice(&[0x00, 0x00, 0x00, 0xFC]);
    edid[59..68].copy_from_slice(b"DELL U272");
    edid[68] = b'\n';
    assert_eq!(parse_edid_model(&edid).as_deref(), Some("DELL U272"));
}
