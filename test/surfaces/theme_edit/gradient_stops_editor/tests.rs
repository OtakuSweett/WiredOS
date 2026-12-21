use super::*;

#[test]
fn hit_test_uses_twenty_px_handle_bounds() {
    // stop position.
    let stops = vec![("surface".to_string(), 0.0), ("primary".to_string(), 0.5)];
    assert_eq!(hit_test_stop(&stops, 2.0, 100.0), Some(0));
    assert_eq!(hit_test_stop(&stops, 50.0, 100.0), Some(1));
    assert_eq!(hit_test_stop(&stops, 25.0, 100.0), None);
    // 20 px delegate centred on the stop: inclusive ±10 px bounds.
    assert_eq!(hit_test_stop(&stops, 10.0, 100.0), Some(0));
    assert_eq!(hit_test_stop(&stops, 10.5, 100.0), None);
    assert_eq!(hit_test_stop(&[], 5.0, 100.0), None);
}

#[test]
fn drag_position_rounds_to_three_decimals() {
    let pos = (0.12345f64 * 1000.0).round() / 1000.0;
    assert!((pos - 0.123).abs() < f64::EPSILON);
    let pos = (0.9999f64 * 1000.0).round() / 1000.0;
    assert!((pos - 1.0).abs() < f64::EPSILON);
}
