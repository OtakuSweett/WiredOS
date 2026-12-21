use super::*;

#[test]
fn encodes_rfkill_v1_change_all_events_1_to_1() {
    assert_eq!(
        encode_change_all_event(RFKILL_TYPE_WLAN, false),
        [0, 0, 0, 0, 1, 3, 0, 0]
    );
    assert_eq!(
        encode_change_all_event(RFKILL_TYPE_WLAN, true),
        [0, 0, 0, 0, 1, 3, 1, 0]
    );
    assert_eq!(
        encode_change_all_event(RFKILL_TYPE_BLUETOOTH, false),
        [0, 0, 0, 0, 2, 3, 0, 0]
    );
    assert_eq!(
        encode_change_all_event(RFKILL_TYPE_BLUETOOTH, true),
        [0, 0, 0, 0, 2, 3, 1, 0]
    );
}

#[test]
fn writes_event_bytes_and_reads_sysfs_state() {
    let dir = std::env::temp_dir().join(format!(
        "wiredos_rfkill_test_{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    ));
    let dev = dir.join("dev_rfkill");
    let sys = dir.join("rfkill0");
    fs::create_dir_all(&sys).unwrap();
    fs::write(&dev, b"").unwrap();
    set_type_blocked_at(&dev, RFKILL_TYPE_BLUETOOTH, true).unwrap();
    assert_eq!(fs::read(&dev).unwrap(), [0, 0, 0, 0, 2, 3, 1, 0]);

    fs::write(sys.join("type"), "bluetooth\n").unwrap();
    fs::write(sys.join("state"), "0\n").unwrap();
    assert_eq!(is_type_unblocked_in(&dir, "bluetooth"), Some(false));
    assert_eq!(is_type_unblocked_in(&dir, "wlan"), None);

    fs::write(sys.join("state"), "1\n").unwrap();
    assert_eq!(is_type_unblocked_in(&dir, "bluetooth"), Some(true));
    let _ = fs::remove_dir_all(&dir);
}
