//! Tests 1:1 del shell panel: índice del selector, redondeo del slider de
//! escala y toggle de monitores (preserva orden y pertenencia).

use super::selector::{scale_from_slider, selected_index, toggle_screen};

#[test]
fn selector_index_matches_first_or_falls_back_to_zero() {
    let values = ["top", "bottom", "left", "right"];
    assert_eq!(selected_index(&values, "bottom"), 1);
    assert_eq!(selected_index(&values, "right"), 3);
    // Unmatched value → 0 (first cell highlighted).
    assert_eq!(selected_index(&values, "center"), 0);
    assert_eq!(selected_index(&[], "anything"), 0);
}

#[test]
fn scale_slider_rounding_matches_qml() {
    assert_eq!(scale_from_slider(0.75), 0.15);
    assert_eq!(scale_from_slider(1.0), 0.2);
    assert_eq!(scale_from_slider(0.0), 0.0);
    // 0.05 slider steps → 0.01 scale increments.
    assert!((scale_from_slider(0.55) - 0.11).abs() < 1e-9);
    assert!((scale_from_slider(0.05) - 0.01).abs() < 1e-9);
}

#[test]
fn screen_toggle_preserves_order_and_membership() {
    let mut list = vec!["DP-1".to_string(), "HDMI-A-1".to_string()];
    toggle_screen(&mut list, "DP-1");
    assert_eq!(list, vec!["HDMI-A-1".to_string()]);
    toggle_screen(&mut list, "eDP-1");
    assert_eq!(list, vec!["HDMI-A-1".to_string(), "eDP-1".to_string()]);
    toggle_screen(&mut list, "HDMI-A-1");
    assert_eq!(list, vec!["eDP-1".to_string()]);
    let empty: Vec<String> = Vec::new();
    assert!(empty.is_empty() || !empty.iter().any(|s| s == "DP-1"));
}
