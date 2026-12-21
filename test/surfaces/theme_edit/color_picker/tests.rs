use super::*;

#[test]
fn current_hex_matches_qml_rules() {
    assert_eq!(theme_common::current_hex(""), "000000");
    assert_eq!(theme_common::current_hex("#a1b2c3"), "A1B2C3");
    assert_eq!(theme_common::current_hex("#A1B2C3D4"), "A1B2C3D4");
    let resolved = theme_common::current_hex("overBackground");
    assert_eq!(resolved.len(), 6);
    assert!(resolved.chars().all(|c| c.is_ascii_hexdigit()));
}

#[test]
fn palette_cell_variant_rule() {
    // common.
    let variant = |selected: bool, hovered: bool| {
        if selected {
            "primary"
        } else if hovered {
            "focus"
        } else {
            "common"
        }
    };
    assert_eq!(variant(true, true), "primary");
    assert_eq!(variant(false, true), "focus");
    assert_eq!(variant(false, false), "common");
}
