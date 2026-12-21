use super::*;

#[test]
fn extract_devices_sorts_connected_first() {
    let mut objects: ManagedObjects = HashMap::new();
    let mut dev1 = HashMap::new();
    dev1.insert(
        "Address".into(),
        OwnedValue::from(zbus::zvariant::Str::from_static("AA:BB:CC:DD:EE:01")),
    );
    dev1.insert(
        "Alias".into(),
        OwnedValue::from(zbus::zvariant::Str::from_static("Mouse")),
    );
    dev1.insert("Connected".into(), OwnedValue::from(false));
    let mut ifaces1 = HashMap::new();
    ifaces1.insert("org.bluez.Device1".into(), dev1);
    objects.insert(
        OwnedObjectPath::try_from("/org/bluez/hci0/dev_1").unwrap(),
        ifaces1,
    );

    let mut dev2 = HashMap::new();
    dev2.insert(
        "Address".into(),
        OwnedValue::from(zbus::zvariant::Str::from_static("AA:BB:CC:DD:EE:02")),
    );
    dev2.insert(
        "Alias".into(),
        OwnedValue::from(zbus::zvariant::Str::from_static("Headset")),
    );
    dev2.insert(
        "Icon".into(),
        OwnedValue::from(zbus::zvariant::Str::from_static("audio-headset")),
    );
    dev2.insert("Paired".into(), OwnedValue::from(true));
    dev2.insert("Trusted".into(), OwnedValue::from(true));
    dev2.insert("Connected".into(), OwnedValue::from(true));
    let mut bat2 = HashMap::new();
    bat2.insert("Percentage".into(), OwnedValue::from(85u8));
    let mut ifaces2 = HashMap::new();
    ifaces2.insert("org.bluez.Device1".into(), dev2);
    ifaces2.insert("org.bluez.Battery1".into(), bat2);
    objects.insert(
        OwnedObjectPath::try_from("/org/bluez/hci0/dev_2").unwrap(),
        ifaces2,
    );

    let list = extract_devices(&objects);
    assert_eq!(list.len(), 2);
    assert!(list[0].connected);
    assert_eq!(list[0].name, "Headset");
    assert_eq!(list[0].icon, "audio-headset");
    assert!(list[0].paired);
    assert!(list[0].trusted);
    assert_eq!(list[0].battery, 85);
    assert!(list[0].battery_available);
    assert!(!list[1].connected);
    assert_eq!(list[1].icon, "bluetooth");
    assert_eq!(list[1].battery, -1);
    assert!(!list[1].battery_available);
    assert_eq!(BtDevice::default().name, "Unknown");

    // Verify paired devices sort before unpaired (while connected comes first overall)
    let mut dev3 = HashMap::new();
    dev3.insert(
        "Address".into(),
        OwnedValue::from(zbus::zvariant::Str::from_static("AA:BB:CC:DD:EE:03")),
    );
    dev3.insert(
        "Alias".into(),
        OwnedValue::from(zbus::zvariant::Str::from_static("Zebra Paired")),
    );
    dev3.insert("Paired".into(), OwnedValue::from(true));
    dev3.insert("Connected".into(), OwnedValue::from(false));
    let mut ifaces3 = HashMap::new();
    ifaces3.insert("org.bluez.Device1".into(), dev3);
    objects.insert(
        OwnedObjectPath::try_from("/org/bluez/hci0/dev_3").unwrap(),
        ifaces3,
    );
    let sorted = extract_devices(&objects);
    assert_eq!(sorted.len(), 3);
    assert_eq!(sorted[0].name, "Headset"); // connected + paired
    assert_eq!(sorted[1].name, "Zebra Paired"); // paired
    assert_eq!(sorted[2].name, "Mouse"); // unpaired
    assert_eq!(
        find_device_path(&objects, "aa:bb:cc:dd:ee:02")
            .unwrap()
            .as_str(),
        "/org/bluez/hci0/dev_2"
    );
    assert!(find_device_path(&objects, "AA:BB:CC:DD:EE:99").is_none());
}

#[test]
fn maps_pipewire_bluetooth_audio_codec_profile_names() {
    assert_eq!(codec_label_from_profile_name("a2dp-sink-ldac"), "LDAC");
    assert_eq!(
        codec_label_from_profile_name("a2dp-sink-aptx_hd"),
        "aptX HD"
    );
    assert_eq!(codec_label_from_profile_name("a2dp-sink-aptx"), "aptX");
    assert_eq!(codec_label_from_profile_name("a2dp-sink-aac"), "AAC");
    assert_eq!(codec_label_from_profile_name("a2dp-sink-sbc_xq"), "SBC-XQ");
    assert_eq!(codec_label_from_profile_name("a2dp-sink-sbc"), "SBC (A2DP)");
    assert_eq!(
        codec_label_from_profile_name("headset-head-unit"),
        "HFP/HSP (Call)"
    );
    assert_eq!(codec_label_from_profile_name("off"), "Off");
}

#[test]
fn bluetooth_powered_state_respects_rfkill_and_bluez_powered() {
    assert!(!resolve_powered_state(Some(false), Some(true)));
    assert!(!resolve_powered_state(Some(false), None));
    assert!(resolve_powered_state(Some(true), Some(true)));
    assert!(!resolve_powered_state(Some(true), Some(false)));
    assert!(resolve_powered_state(None, Some(true)));
    assert!(resolve_powered_state(Some(true), None));
    assert!(!resolve_powered_state(None, None));
}
