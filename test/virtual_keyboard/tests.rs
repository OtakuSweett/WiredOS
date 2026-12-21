use super::{
    RegistryState, build_ctrl_v_keymap, build_text_keymap, char_keysym, encode_msg, encode_str,
    process_events,
};

#[test]
fn encodes_unicode_and_control_keysyms() {
    assert_eq!(char_keysym('a'), "0x0061");
    assert_eq!(char_keysym('\t'), "Tab");
    assert_eq!(char_keysym('\n'), "Return");
    assert_eq!(char_keysym('😀'), "0x0101f600");
}

#[test]
fn builds_deduplicated_keymap_and_evdev_sequence() {
    let (keymap, seq) = build_text_keymap("😀a😀").unwrap();
    assert_eq!(seq, vec![1, 2, 1]);
    assert!(keymap.contains("<K9> = 9;"));
    assert!(keymap.contains("<K10> = 10;"));
    assert!(!keymap.contains("<K11>"));
    assert!(keymap.contains("0x0101f600"));
    assert!(build_ctrl_v_keymap().contains("Control_L"));
}

#[test]
fn parses_registry_globals_and_sync_done() {
    let mut payload = Vec::new();
    payload.extend_from_slice(&1u32.to_ne_bytes());
    payload.extend_from_slice(&encode_str("wl_seat"));
    payload.extend_from_slice(&9u32.to_ne_bytes());
    let mut stream = encode_msg(2, 0, &payload);

    let mut payload2 = Vec::new();
    payload2.extend_from_slice(&29u32.to_ne_bytes());
    payload2.extend_from_slice(&encode_str("zwp_virtual_keyboard_manager_v1"));
    payload2.extend_from_slice(&1u32.to_ne_bytes());
    stream.extend_from_slice(&encode_msg(2, 0, &payload2));
    stream.extend_from_slice(&encode_msg(3, 0, &0u32.to_ne_bytes()));

    let mut state = RegistryState::default();
    process_events(&mut stream, 3, &mut state);
    assert!(stream.is_empty());
    assert!(state.sync_done);
    assert_eq!(state.seat.unwrap().name, 1);
    assert_eq!(state.virtual_keyboard_manager.unwrap().name, 29);
}
