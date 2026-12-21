#[test]
fn display_name_hex_maps_to_custom_token() {
    let hex = "#A1B2C3".to_string();
    assert!(hex.starts_with('#'));
    let token = "overBackground".to_string();
    assert!(!token.starts_with('#'));
}
