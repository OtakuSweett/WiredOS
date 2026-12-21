use super::*;

#[test]
fn shadow_offset_parts_match_qml_parse_int() {
    assert_eq!(shadow_offset_part("0 2", 0), 0);
    assert_eq!(shadow_offset_part("0 2", 1), 2);
    assert_eq!(shadow_offset_part("-5 10", 0), -5);
    assert_eq!(shadow_offset_part("abc 3", 0), 0);
    assert_eq!(shadow_offset_part("7", 1), 0);
    assert_eq!(shadow_offset_part("12px 3", 0), 12);
}
