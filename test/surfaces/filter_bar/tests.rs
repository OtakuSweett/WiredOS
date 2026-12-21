use super::*;

#[test]
fn chip_variant_matches_qml_matrix() {
    assert_eq!(chip_variant(false, false, false), "common");
    assert_eq!(chip_variant(false, true, false), "focus");
    assert_eq!(chip_variant(false, false, true), "focus");
    assert_eq!(chip_variant(false, true, true), "focus");
    assert_eq!(chip_variant(true, false, false), "primary");
    assert_eq!(chip_variant(true, true, false), "primaryfocus");
    assert_eq!(chip_variant(true, false, true), "primaryfocus");
    assert_eq!(chip_variant(true, true, true), "primaryfocus");
}

#[test]
fn chip_width_formula() {
    assert!((chip_width(100.0, 16.0, false) - 124.0).abs() < f64::EPSILON);
    assert!((chip_width(100.0, 16.0, true) - 144.0).abs() < f64::EPSILON);
    assert!((chip_width(0.0, 0.0, false) - 24.0).abs() < f64::EPSILON);
}

#[test]
fn ensure_visible_target_cases() {
    // Fully visible → no scroll.
    assert_eq!(ensure_visible_target(50.0, 40.0, 0.0, 200.0), None);
    // Off-screen left → scroll to item start.
    assert_eq!(ensure_visible_target(10.0, 40.0, 50.0, 200.0), Some(10.0));
    // Off-screen right → scroll to item end - viewport.
    assert_eq!(
        ensure_visible_target(300.0, 40.0, 100.0, 200.0),
        Some(140.0)
    );
    // Exactly at the right edge → visible.
    assert_eq!(ensure_visible_target(160.0, 40.0, 0.0, 200.0), None);
}

#[test]
fn subfolder_filter_type_prefix() {
    assert_eq!(subfolder_filter_type("Nature"), "subfolder_Nature");
    assert_eq!(subfolder_filter_type(""), "subfolder_");
}

#[test]
fn toggle_membership_semantics() {
    let mut active = vec!["image".to_owned()];
    assert!(toggle_membership(&mut active, "gif"));
    assert_eq!(active, vec!["image", "gif"]);
    assert!(!toggle_membership(&mut active, "image"));
    assert_eq!(active, vec!["gif"]);
    assert!(!toggle_membership(&mut active, "gif"));
    assert!(active.is_empty());
}

#[test]
fn chip_display_text_falls_back_to_label() {
    // subfolders show their literal label.
    assert_eq!(chip_display_text("gif", "GIF"), "GIF");
    assert_eq!(chip_display_text("subfolder_Nature", "Nature"), "Nature");
}
