use super::{
    MAX_RETRIES, WeatherServiceState, calculate_sun_progress, calculate_time_blend,
    get_weather_description, get_weather_effect, get_weather_intensity, parse_time_hours,
};

#[test]
fn weather_service_math_forecast_token_guard_and_retry_cap_match_qml_1_to_1() {
    assert!((parse_time_hours("06:30") - 6.5).abs() < 1e-9);
    assert_eq!(parse_time_hours(""), 0.0);

    // Daylight and overnight arc math
    assert!((calculate_sun_progress(12.0, 6.0, 18.0) - 0.5).abs() < 1e-9);
    assert!((calculate_sun_progress(24.0, 6.0, 18.0) - 0.5).abs() < 1e-9);

    let noon_blend = calculate_time_blend(12.0);
    assert_eq!(
        (noon_blend.day, noon_blend.evening, noon_blend.night),
        (1.0, 0.0, 0.0)
    );
    let dawn_blend = calculate_time_blend(8.25);
    assert!((dawn_blend.day - 0.25).abs() < 1e-9);
    assert!((dawn_blend.evening - 0.75).abs() < 1e-9);

    assert_eq!(get_weather_effect(53), "drizzle");
    assert_eq!(get_weather_effect(99), "thunderstorm");
    assert!((get_weather_intensity(65) - 0.9).abs() < 1e-9);
    assert_eq!(get_weather_description(96), "Thunderstorm with hail");

    let mut ws = WeatherServiceState::default();
    let tok1 = ws.next_request_token();
    let tok2 = ws.next_request_token();

    let sample = serde_json::json!({
        "current_weather": { "weathercode": 2, "temperature": 20.0, "windspeed": 12.5 },
        "daily": {
            "time": ["2026-12-07", "2026-12-08"],
            "weathercode": [2, 61],
            "temperature_2m_max": [25.0, 18.0],
            "temperature_2m_min": [10.0, 8.0],
            "sunrise": ["2026-12-07T06:30"],
            "sunset": ["2026-12-07T18:30"]
        }
    });

    assert!(
        ws.apply_response(tok1, Some(&sample), "F", 12.5, &|k| k.to_string())
            .is_none()
    );

    let res = ws
        .apply_response(tok2, Some(&sample), "F", 12.5, &|k| k.to_string())
        .unwrap();
    assert_eq!(res, (true, false));
    assert!(ws.data_available);
    assert!((ws.current_temp - 68.0).abs() < 1e-9);
    assert_eq!(ws.sunrise, "06:30");
    assert_eq!(ws.forecast.len(), 2);
    assert_eq!(ws.forecast[0].day_name, "weather.today");
    assert_eq!(ws.forecast[1].day_name, "weather.day.tue");
    assert!((ws.forecast[0].max_temp - 77.0).abs() < 1e-9);
    assert_eq!(ws.effective_weather_effect(), "clouds");

    ws.debug_mode = true;
    ws.debug_weather_code = 95;
    ws.debug_hour = 22.0;
    assert_eq!(ws.effective_weather_effect(), "thunderstorm");
    assert_eq!(ws.effective_time_of_day(), "Night");

    // Retries stop cleanly at maxRetries == 3.
    for expected_retry in 1..=MAX_RETRIES {
        let tok = ws.next_request_token();
        let err_res = ws
            .apply_response(tok, None, "C", 12.0, &|k| k.to_string())
            .unwrap();
        assert_eq!(err_res, (false, true));
        assert_eq!(ws.retry_count, expected_retry);
    }
    let tok_final = ws.next_request_token();
    let final_err = ws
        .apply_response(tok_final, None, "C", 12.0, &|k| k.to_string())
        .unwrap();
    assert_eq!(final_err, (false, false));
    assert!(ws.has_failed);
}
