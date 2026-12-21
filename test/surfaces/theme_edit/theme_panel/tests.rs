use super::*;

#[test]
fn sanitize_family_strips_markup_unsafe_chars() {
    assert_eq!(sanitize_family("Roboto Condensed"), "Roboto Condensed");
    assert_eq!(
        sanitize_family("Iosevka Nerd Font Mono"),
        "Iosevka Nerd Font Mono"
    );
    assert_eq!(sanitize_family(""), "Roboto Condensed");
    assert_eq!(sanitize_family("<script>"), "script");
}

#[test]
fn slider_value_mappings_match_qml() {
    // animDuration: value = ms/1000, write round(value*1000).
    assert_eq!(theme_common::round_i64((300.0f64 / 1000.0) * 1000.0), 300);
    // roundness: value = r/20, write round(value*20).
    assert_eq!(theme_common::round_i64((16.0f64 / 20.0) * 20.0), 16);
    // blur: value = blur/4, write value*4.
    assert!(((0.25f64 * 4.0 * 10.0).round() / 10.0 - 1.0).abs() < f64::EPSILON);
    // offset: slider value = (x+20)/40; written offset = round((value-0.5)*40).
    let offset_value = |x: f64| (x + 20.0) / 40.0;
    let offset_written = |v: f64| theme_common::round_i64((v - 0.5) * 40.0);
    assert!((offset_value(0.0) - 0.5).abs() < f64::EPSILON);
    assert_eq!(offset_written(offset_value(0.0)), 0);
    assert_eq!(offset_written(offset_value(20.0)), 20);
    assert_eq!(offset_written(offset_value(-20.0)), -20);
}
