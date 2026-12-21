use super::*;

#[test]
fn blend_colors_weight_day_evening_night() {
    let full_day = blend3(DAY_TOP, EVENING_TOP, NIGHT_TOP, 1.0, 0.0, 0.0);
    assert!((full_day.0 - DAY_TOP.0).abs() < 1e-9);
    let full_night = blend3(DAY_TOP, EVENING_TOP, NIGHT_TOP, 0.0, 0.0, 1.0);
    assert!((full_night.0 - NIGHT_TOP.0).abs() < 1e-9);
    let half = blend3(
        (0.0, 0.0, 0.0),
        (1.0, 0.0, 0.0),
        (0.0, 0.0, 0.0),
        0.5,
        0.5,
        0.0,
    );
    assert!((half.0 - 0.5).abs() < 1e-9);
}

#[test]
fn celestial_position_travels_the_upper_arc() {
    // progress 0 → left end; 0.5 → top; 1 → right end.
    let (x0, y0) = celestial_position(0.0, 300.0, 140.0);
    let (xh, yh) = celestial_position(0.5, 300.0, 140.0);
    let (x1, y1) = celestial_position(1.0, 300.0, 140.0);
    assert!((x0 - 10.0).abs() < 1e-6);
    assert!((y0 - 118.0).abs() < 1e-6);
    assert!((xh - 140.0).abs() < 1e-6);
    assert!((yh - 48.0).abs() < 1e-6);
    assert!((x1 - 270.0).abs() < 1e-6);
    assert!((y1 - 118.0).abs() < 1e-6);
}

#[test]
fn lightning_sequence_peaks_and_decays() {
    let mut fx = WeatherFx::new();
    fx.lightning_pause_ms = 1000.0;
    fx.lightning_t = 500.0;
    assert_eq!(fx.lightning_opacity(), 0.0);
    fx.lightning_t = 1000.0;
    assert_eq!(fx.lightning_opacity(), 0.0);
    fx.lightning_t = 1025.0;
    assert!((fx.lightning_opacity() - 0.45).abs() < 1e-9);
    fx.lightning_t = 1050.0;
    assert!((fx.lightning_opacity() - 0.9).abs() < 1e-9);
    fx.lightning_t = 1150.0;
    assert_eq!(fx.lightning_opacity(), 0.0);
    fx.lightning_t = 1175.0;
    assert!((fx.lightning_opacity() - 0.35).abs() < 1e-9);
    fx.lightning_t = 1300.0;
    assert_eq!(fx.lightning_opacity(), 0.0);
}

#[test]
fn rain_drop_count_scales_with_intensity() {
    let mut fx = WeatherFx::new();
    fx.view.weather_intensity = 0.5;
    fx.sync_pool_counts(300.0, 140.0);
    assert_eq!(fx.rain.len(), 10);
    fx.view.weather_intensity = 1.0;
    fx.sync_pool_counts(300.0, 140.0);
    assert_eq!(fx.rain.len(), 20);
    fx.view.weather_intensity = 0.0;
    fx.sync_pool_counts(300.0, 140.0);
    assert_eq!(fx.rain.len(), 0);
}

#[test]
fn star_positions_stay_in_the_upper_band() {
    let fx = WeatherFx::new();
    for star in &fx.stars {
        assert!(star.base_x >= 0.0 && star.base_x <= 300.0);
        assert!(star.base_y >= 0.0 && star.base_y <= 140.0 * 0.7);
        assert!(star.base_opacity >= 0.4 && star.base_opacity <= 0.8);
    }
}
