//! formateo de temperatura, backoff de reintentos y fetch con transporte
//! comportamiento.

pub const WEATHER_DEBUG_TYPES: [(i32, &str, &str); 12] = [
    (0, "☀️", "Clear"),
    (1, "🌤️", "Mainly clear"),
    (2, "⛅", "Partly cloudy"),
    (3, "☁️", "Overcast"),
    (45, "🌫️", "Fog"),
    (51, "🌦️", "Drizzle"),
    (61, "🌧️", "Rain"),
    (65, "🌧️", "Heavy rain"),
    (71, "❄️", "Snow"),
    (75, "❄️", "Heavy snow"),
    (95, "⛈️", "Thunder"),
    (96, "🌩️", "Hail"),
];

#[allow(unused_imports)]
pub(crate) use crate::shared::weather::{
    WeatherTarget, weather_code_emoji, weather_parse_target, weather_percent_encode,
};

#[cfg_attr(not(test), allow(dead_code))]
pub(crate) fn weather_format_temp(celsius: f64, unit: &str) -> String {
    let val = if unit == "F" {
        (celsius * 9.0 / 5.0) + 32.0
    } else {
        celsius
    };
    let mut rounded = val.round() as i64;
    if rounded == 0 {
        rounded = 0;
    }
    format!("{rounded}°{unit}")
}

#[cfg_attr(not(test), allow(dead_code))]
pub(crate) fn weather_vertical_temp_text(vertical: bool, weather_temp: &str) -> String {
    if vertical && !weather_temp.is_empty() {
        let mut chars = weather_temp.chars();
        chars.next_back();
        chars.as_str().to_owned()
    } else {
        weather_temp.to_owned()
    }
}

#[cfg_attr(not(test), allow(dead_code))]
pub(crate) fn weather_retry_backoff_ms(retry_count_after_inc: u32) -> u64 {
    let shift = retry_count_after_inc.saturating_sub(1).min(20);
    (5000u64.saturating_mul(1u64 << shift)).min(600_000)
}

#[cfg_attr(not(test), allow(dead_code))]
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct BarWeatherFetchResult {
    pub lat: String,
    pub lon: String,
    pub symbol: String,
    pub temp: String,
}

#[cfg_attr(not(test), allow(dead_code))]
pub(crate) fn weather_fetch_with_transport<F>(
    raw_location: &str,
    unit: &str,
    mut fetch_json: F,
) -> Result<BarWeatherFetchResult, bool>
where
    // Error bool indicates whether weather-endpoint backoff retry applies (`true`)
    F: FnMut(&str) -> Option<serde_json::Value>,
{
    let (lat, lon) =
        crate::shared::weather::resolve_coordinates_with(raw_location, &mut fetch_json)
            .ok_or(false)?;

    let url = format!(
        "https://api.open-meteo.com/v1/forecast?latitude={lat}&longitude={lon}&current_weather=true"
    );
    let forecast = fetch_json(&url).ok_or(true)?;
    let cw = forecast.get("current_weather").ok_or(true)?;
    let code = cw
        .get("weathercode")
        .and_then(serde_json::Value::as_i64)
        .ok_or(true)? as i32;
    let temp_c = cw
        .get("temperature")
        .and_then(serde_json::Value::as_f64)
        .ok_or(true)?;

    Ok(BarWeatherFetchResult {
        lat,
        lon,
        symbol: weather_code_emoji(code).to_owned(),
        temp: weather_format_temp(temp_c, unit),
    })
}
