//! Open-Meteo weather client, RPC payload builder, and reactive WeatherService state
use chrono::{Datelike, NaiveDate, Weekday};
use serde::{Deserialize, Serialize};
use std::time::Duration;

pub const VISUAL_SUNRISE_HOUR: f64 = 6.0;
pub const VISUAL_SUNSET_HOUR: f64 = 18.0;
pub const REFRESH_INTERVAL_MS: u64 = 600_000;
pub const SUN_POSITION_INTERVAL_MS: u64 = 60_000;
pub const RETRY_INTERVAL_MS: u64 = 3_000;
pub const WAKE_REFRESH_DELAY_MS: u64 = 5_000;
pub const MAX_RETRIES: u32 = 3;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WeatherTarget {
    GeoIp,
    Coordinates { lat: String, lon: String },
    GeocodeCity(String),
}

pub fn weather_code_emoji(code: i32) -> &'static str {
    match code {
        0 => "☀️",
        1 => "🌤️",
        2 => "⛅",
        3 => "☁️",
        45 => "🌫️",
        48 => "🌨️",
        51..=53 => "🌦️",
        55 => "🌧️",
        56..=57 => "🧊",
        61..=65 => "🌧️",
        66..=67 => "🧊",
        71..=77 => "❄️",
        80..=81 => "🌦️",
        82 => "🌧️",
        85..=86 => "🌨️",
        95 => "⛈️",
        96..=99 => "🌩️",
        _ => "❓",
    }
}

pub fn weather_percent_encode(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '%' => out.push_str("%25"),
            ' ' => out.push_str("%20"),
            '!' => out.push_str("%21"),
            '"' => out.push_str("%22"),
            '#' => out.push_str("%23"),
            '$' => out.push_str("%24"),
            '&' => out.push_str("%26"),
            '\'' => out.push_str("%27"),
            '(' => out.push_str("%28"),
            ')' => out.push_str("%29"),
            '*' => out.push_str("%2A"),
            '+' => out.push_str("%2B"),
            ',' => out.push_str("%2C"),
            '/' => out.push_str("%2F"),
            ':' => out.push_str("%3A"),
            ';' => out.push_str("%3B"),
            '=' => out.push_str("%3D"),
            '?' => out.push_str("%3F"),
            '@' => out.push_str("%40"),
            '[' => out.push_str("%5B"),
            ']' => out.push_str("%5D"),
            _ => out.push(ch),
        }
    }
    out
}

pub fn weather_parse_target(raw_location: &str) -> WeatherTarget {
    let location = raw_location.trim();
    if location.is_empty() {
        return WeatherTarget::GeoIp;
    }
    let parts: Vec<&str> = location.split(',').collect();
    if parts.len() == 2 {
        let a = parts[0].trim();
        let b = parts[1].trim();
        if a.parse::<f64>().is_ok_and(f64::is_finite) && b.parse::<f64>().is_ok_and(f64::is_finite)
        {
            return WeatherTarget::Coordinates {
                lat: a.to_owned(),
                lon: b.to_owned(),
            };
        }
    }
    WeatherTarget::GeocodeCity(location.to_owned())
}

pub fn fetch_http_json(url: &str) -> Option<serde_json::Value> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(10)))
        .build()
        .into();
    let body = agent
        .get(url)
        .header("User-Agent", "WiredOS-Shell/0.1")
        .call()
        .ok()?
        .body_mut()
        .with_config()
        .limit(512 * 1024)
        .read_to_string()
        .ok()?;
    serde_json::from_str(body.trim()).ok()
}

pub fn resolve_coordinates_with<F>(
    raw_location: &str,
    mut fetch_json: F,
) -> Option<(String, String)>
where
    F: FnMut(&str) -> Option<serde_json::Value>,
{
    match weather_parse_target(raw_location) {
        WeatherTarget::GeoIp => {
            let data = fetch_json("https://ipapi.co/json/")?;
            let lat = data
                .get("latitude")
                .and_then(|v| {
                    v.as_f64()
                        .map(|n| n.to_string())
                        .or_else(|| v.as_str().map(str::to_owned))
                })
                .filter(|s| !s.is_empty())?;
            let lon = data
                .get("longitude")
                .and_then(|v| {
                    v.as_f64()
                        .map(|n| n.to_string())
                        .or_else(|| v.as_str().map(str::to_owned))
                })
                .filter(|s| !s.is_empty())?;
            Some((lat, lon))
        }
        WeatherTarget::Coordinates { lat, lon } => Some((lat, lon)),
        WeatherTarget::GeocodeCity(city) => {
            let url = format!(
                "https://geocoding-api.open-meteo.com/v1/search?name={}",
                weather_percent_encode(&city)
            );
            let data = fetch_json(&url)?;
            let first = data
                .get("results")
                .and_then(serde_json::Value::as_array)
                .and_then(|arr| arr.first())?;
            let lat = first
                .get("latitude")
                .and_then(|v| v.as_f64().map(|n| n.to_string()))?;
            let lon = first
                .get("longitude")
                .and_then(|v| v.as_f64().map(|n| n.to_string()))?;
            Some((lat, lon))
        }
    }
}

pub fn fetch_weather_json_with<F>(
    raw_location: &str,
    mut fetch_json: F,
) -> Result<serde_json::Value, String>
where
    F: FnMut(&str) -> Option<serde_json::Value>,
{
    let (lat, lon) = resolve_coordinates_with(raw_location, &mut fetch_json)
        .ok_or_else(|| "Failed to resolve location coordinates".to_string())?;
    let url = format!(
        "https://api.open-meteo.com/v1/forecast?latitude={lat}&longitude={lon}&current_weather=true&daily=weathercode,temperature_2m_max,temperature_2m_min,sunrise,sunset&timezone=auto"
    );
    let data = fetch_json(&url).ok_or_else(|| "Failed to fetch weather forecast".to_string())?;
    if data.get("current_weather").is_none() || data.get("daily").is_none() {
        return Err("Invalid weather response structure".to_string());
    }
    Ok(data)
}

pub fn fetch_weather_json(raw_location: &str) -> Result<serde_json::Value, String> {
    fetch_weather_json_with(raw_location, fetch_http_json)
}

pub fn parse_time_hours(time_str: &str) -> f64 {
    if time_str.is_empty() {
        return 0.0;
    }
    let Some((h, m)) = time_str.split_once(':') else {
        return 0.0;
    };
    let hours = h.trim().parse::<f64>().unwrap_or(0.0);
    let mins = m.trim().parse::<f64>().unwrap_or(0.0);
    hours + mins / 60.0
}

/// solar (sunrise→sunset) or lunar (sunset→next sunrise) arc in local hours.
pub fn calculate_sun_progress(hour: f64, sunrise_h: f64, sunset_h: f64) -> f64 {
    let day_len = sunset_h - sunrise_h;
    if day_len <= 0.0 {
        return 0.5;
    }
    let h = hour.rem_euclid(24.0);
    if h >= sunrise_h && h <= sunset_h {
        ((h - sunrise_h) / day_len).clamp(0.0, 1.0)
    } else {
        let night_duration = (24.0 - day_len).max(0.001);
        let raw = if h > sunset_h {
            (h - sunset_h) / night_duration
        } else {
            (h + (24.0 - sunset_h)) / night_duration
        };
        raw.clamp(0.0, 1.0)
    }
}

/// Returns whether a local hour falls within the daytime `[sunrise_h, sunset_h]` window.
pub fn is_local_daytime(hour: f64, sunrise_h: f64, sunset_h: f64) -> bool {
    let h = hour.rem_euclid(24.0);
    h >= sunrise_h && h <= sunset_h
}

/// Time-aware weather emoji/symbol: at night, clear/mainly-clear codes show the moon.
pub fn weather_code_emoji_for_time(code: i32, is_day: bool) -> &'static str {
    if !is_day && matches!(code, 0 | 1) {
        "🌙"
    } else {
        weather_code_emoji(code)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct TimeBlend {
    pub day: f64,
    pub evening: f64,
    pub night: f64,
}

pub fn calculate_time_blend(hour: f64) -> TimeBlend {
    let mut day = 0.0;
    let mut evening = 0.0;
    let mut night = 0.0;

    if (9.0..=17.0).contains(&hour) {
        day = 1.0;
    } else if hour > 8.0 && hour < 9.0 {
        let t = hour - 8.0;
        evening = 1.0 - t;
        day = t;
    } else if hour > 17.0 && hour < 18.0 {
        let t = hour - 17.0;
        day = 1.0 - t;
        evening = t;
    } else if ((6.0..=8.0).contains(&hour)) || ((18.0..=20.0).contains(&hour)) {
        evening = 1.0;
    } else if hour > 5.0 && hour < 6.0 {
        let t = hour - 5.0;
        night = 1.0 - t;
        evening = t;
    } else if hour > 20.0 && hour < 21.0 {
        let t = hour - 20.0;
        evening = 1.0 - t;
        night = t;
    } else {
        night = 1.0;
    }

    TimeBlend {
        day,
        evening,
        night,
    }
}

pub fn blend_time_of_day(blend: TimeBlend) -> &'static str {
    if blend.day >= blend.evening && blend.day >= blend.night {
        "Day"
    } else if blend.evening >= blend.night {
        "Evening"
    } else {
        "Night"
    }
}

pub fn get_weather_effect(code: i32) -> &'static str {
    match code {
        0 | 1 => "clear",
        2 | 3 => "clouds",
        45 | 48 => "fog",
        51..=57 => "drizzle",
        61..=67 | 80..=82 => "rain",
        71..=77 | 85..=86 => "snow",
        95..=99 => "thunderstorm",
        _ => "clear",
    }
}

pub fn get_weather_intensity(code: i32) -> f64 {
    match code {
        0 | 1 => 0.0,
        2 | 45 | 53 | 73 | 80 => 0.5,
        3 | 82 => 1.0,
        48 | 55 | 57 | 81 => 0.7,
        51 | 56 | 71 => 0.3,
        61 => 0.4,
        63 | 66 | 85 => 0.6,
        65 | 67 | 86 => 0.9,
        75..=77 | 95 => 0.8,
        c if c >= 96 => 1.0,
        _ => 0.0,
    }
}

pub fn get_weather_description(code: i32) -> &'static str {
    match code {
        0 => "Clear sky",
        1 => "Mainly clear",
        2 => "Partly cloudy",
        3 => "Overcast",
        45 => "Foggy",
        48 => "Rime fog",
        51..=53 => "Light drizzle",
        55 => "Dense drizzle",
        56..=57 => "Freezing drizzle",
        61 => "Light rain",
        63 => "Moderate rain",
        65 => "Heavy rain",
        66..=67 => "Freezing rain",
        71 => "Light snow",
        73 => "Moderate snow",
        75 => "Heavy snow",
        77 => "Snow grains",
        80..=81 => "Rain showers",
        82 => "Heavy showers",
        85..=86 => "Snow showers",
        95 => "Thunderstorm",
        96..=99 => "Thunderstorm with hail",
        _ => "Unknown",
    }
}

pub fn convert_temp(temp_c: f64, unit: &str) -> f64 {
    if unit == "F" {
        (temp_c * 9.0 / 5.0) + 32.0
    } else {
        temp_c
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ForecastDay {
    pub date: String,
    pub day_name: String,
    pub weather_code: i32,
    pub emoji: String,
    pub max_temp: f64,
    pub min_temp: f64,
}

#[derive(Debug, Clone)]
pub struct WeatherServiceState {
    pub weather_symbol: String,
    pub current_temp: f64,
    pub max_temp: f64,
    pub min_temp: f64,
    pub weather_code: i32,
    pub wind_speed: f64,
    pub data_available: bool,
    pub is_loading: bool,
    pub has_failed: bool,
    pub forecast: Vec<ForecastDay>,
    pub sunrise: String,
    pub sunset: String,
    pub sun_progress: f64,
    pub is_day: bool,
    pub time_of_day: String,
    pub weather_description: String,
    pub debug_mode: bool,
    pub debug_hour: f64,
    pub debug_weather_code: i32,
    pub request_token: u64,
    pub retry_count: u32,
    pub current_hour: f64,
}

impl Default for WeatherServiceState {
    fn default() -> Self {
        Self {
            weather_symbol: String::new(),
            current_temp: 0.0,
            max_temp: 0.0,
            min_temp: 0.0,
            weather_code: 0,
            wind_speed: 0.0,
            data_available: false,
            is_loading: false,
            has_failed: false,
            forecast: Vec::new(),
            sunrise: String::new(),
            sunset: String::new(),
            sun_progress: 0.0,
            is_day: true,
            time_of_day: "Day".to_string(),
            weather_description: String::new(),
            debug_mode: false,
            debug_hour: 12.0,
            debug_weather_code: 0,
            request_token: 0,
            retry_count: 0,
            current_hour: 12.0,
        }
    }
}

impl WeatherServiceState {
    pub fn next_request_token(&mut self) -> u64 {
        self.request_token = self.request_token.wrapping_add(1);
        self.request_token
    }

    pub fn invalidate_requests(&mut self) {
        self.request_token = self.request_token.wrapping_add(1);
    }

    pub fn calculate_sun_position_at(&mut self, hour: f64) {
        self.current_hour = hour;
        let sunrise_h = if self.sunrise.is_empty() {
            VISUAL_SUNRISE_HOUR
        } else {
            parse_time_hours(&self.sunrise)
        };
        let sunset_h = if self.sunset.is_empty() {
            VISUAL_SUNSET_HOUR
        } else {
            parse_time_hours(&self.sunset)
        };
        self.is_day = hour >= sunrise_h && hour <= sunset_h;
        self.sun_progress = calculate_sun_progress(hour, sunrise_h, sunset_h);
        self.time_of_day = blend_time_of_day(calculate_time_blend(hour)).to_string();
    }

    pub fn record_error(&mut self) -> bool {
        self.data_available = false;
        if self.retry_count < MAX_RETRIES {
            self.retry_count += 1;
            true
        } else {
            self.is_loading = false;
            self.has_failed = true;
            self.retry_count = 0;
            false
        }
    }

    pub fn apply_response(
        &mut self,
        token: u64,
        data: Option<&serde_json::Value>,
        unit: &str,
        hour_now: f64,
        tr: &dyn Fn(&str) -> String,
    ) -> Option<(bool, bool)> {
        if token != self.request_token {
            return None;
        }
        let Some(data) = data else {
            return Some((false, self.record_error()));
        };
        if data.get("error").is_some() {
            return Some((false, self.record_error()));
        }
        let (Some(weather), Some(daily)) = (data.get("current_weather"), data.get("daily")) else {
            return Some((false, self.record_error()));
        };

        self.weather_code = weather
            .get("weathercode")
            .and_then(serde_json::Value::as_i64)
            .unwrap_or(0) as i32;
        self.current_temp = convert_temp(
            weather
                .get("temperature")
                .and_then(serde_json::Value::as_f64)
                .unwrap_or(0.0),
            unit,
        );
        self.wind_speed = weather
            .get("windspeed")
            .and_then(serde_json::Value::as_f64)
            .unwrap_or(0.0);

        if let Some(max0) = daily
            .get("temperature_2m_max")
            .and_then(|v| v.as_array())
            .and_then(|a| a.first())
            .and_then(serde_json::Value::as_f64)
        {
            self.max_temp = convert_temp(max0, unit);
        }
        if let Some(min0) = daily
            .get("temperature_2m_min")
            .and_then(|v| v.as_array())
            .and_then(|a| a.first())
            .and_then(serde_json::Value::as_f64)
        {
            self.min_temp = convert_temp(min0, unit);
        }
        if let Some(sr) = daily
            .get("sunrise")
            .and_then(|v| v.as_array())
            .and_then(|a| a.first())
            .and_then(serde_json::Value::as_str)
            && let Some((_, time_part)) = sr.split_once('T')
        {
            self.sunrise = time_part.to_owned();
        }
        if let Some(ss) = daily
            .get("sunset")
            .and_then(|v| v.as_array())
            .and_then(|a| a.first())
            .and_then(serde_json::Value::as_str)
            && let Some((_, time_part)) = ss.split_once('T')
        {
            self.sunset = time_part.to_owned();
        }

        let times = daily
            .get("time")
            .and_then(serde_json::Value::as_array)
            .map(|a| a.as_slice())
            .unwrap_or(&[]);
        let codes = daily
            .get("weathercode")
            .and_then(serde_json::Value::as_array);
        let max_temps = daily
            .get("temperature_2m_max")
            .and_then(serde_json::Value::as_array);
        let min_temps = daily
            .get("temperature_2m_min")
            .and_then(serde_json::Value::as_array);

        let day_count = times.len().min(7);
        let mut forecast = Vec::with_capacity(day_count);
        for (i, time_val) in times.iter().take(day_count).enumerate() {
            let date_str = time_val.as_str().unwrap_or("");
            let day_name = if i == 0 {
                tr("weather.today")
            } else {
                let key = NaiveDate::parse_from_str(date_str, "%Y-%m-%d")
                    .map(|d| match d.weekday() {
                        Weekday::Sun => "weather.day.sun",
                        Weekday::Mon => "weather.day.mon",
                        Weekday::Tue => "weather.day.tue",
                        Weekday::Wed => "weather.day.wed",
                        Weekday::Thu => "weather.day.thu",
                        Weekday::Fri => "weather.day.fri",
                        Weekday::Sat => "weather.day.sat",
                    })
                    .unwrap_or("weather.day.mon");
                tr(key)
            };
            let code = codes
                .and_then(|a| a.get(i))
                .and_then(serde_json::Value::as_i64)
                .unwrap_or(0) as i32;
            let max_c = max_temps
                .and_then(|a| a.get(i))
                .and_then(serde_json::Value::as_f64)
                .unwrap_or(0.0);
            let min_c = min_temps
                .and_then(|a| a.get(i))
                .and_then(serde_json::Value::as_f64)
                .unwrap_or(0.0);
            forecast.push(ForecastDay {
                date: date_str.to_owned(),
                day_name,
                weather_code: code,
                emoji: weather_code_emoji(code).to_owned(),
                max_temp: convert_temp(max_c, unit),
                min_temp: convert_temp(min_c, unit),
            });
        }
        self.forecast = forecast;
        self.weather_symbol = weather_code_emoji(self.weather_code).to_owned();
        self.weather_description = get_weather_description(self.weather_code).to_owned();
        self.calculate_sun_position_at(hour_now);
        self.data_available = true;
        self.is_loading = false;
        self.has_failed = false;
        self.retry_count = 0;
        Some((true, false))
    }

    fn effective_sunrise_sunset(&self) -> (f64, f64) {
        let sr = if self.sunrise.is_empty() {
            VISUAL_SUNRISE_HOUR
        } else {
            parse_time_hours(&self.sunrise)
        };
        let ss = if self.sunset.is_empty() {
            VISUAL_SUNSET_HOUR
        } else {
            parse_time_hours(&self.sunset)
        };
        if ss > sr {
            (sr, ss)
        } else {
            (VISUAL_SUNRISE_HOUR, VISUAL_SUNSET_HOUR)
        }
    }

    pub fn effective_sun_progress(&self) -> f64 {
        let (sr, ss) = self.effective_sunrise_sunset();
        let hour = if self.debug_mode {
            self.debug_hour
        } else {
            self.current_hour
        };
        calculate_sun_progress(hour, sr, ss)
    }

    pub fn effective_time_blend(&self) -> TimeBlend {
        if self.debug_mode {
            calculate_time_blend(self.debug_hour)
        } else {
            calculate_time_blend(self.current_hour)
        }
    }

    pub fn effective_time_of_day(&self) -> &str {
        if self.debug_mode {
            blend_time_of_day(self.effective_time_blend())
        } else {
            &self.time_of_day
        }
    }

    pub fn effective_is_day(&self) -> bool {
        if self.debug_mode {
            let (sr, ss) = self.effective_sunrise_sunset();
            is_local_daytime(self.debug_hour, sr, ss)
        } else {
            self.is_day
        }
    }

    pub fn effective_weather_code(&self) -> i32 {
        if self.debug_mode {
            self.debug_weather_code
        } else {
            self.weather_code
        }
    }

    pub fn effective_weather_symbol(&self) -> &str {
        let code = self.effective_weather_code();
        let is_day = self.effective_is_day();
        if self.debug_mode || !is_day {
            weather_code_emoji_for_time(code, is_day)
        } else {
            &self.weather_symbol
        }
    }

    pub fn effective_weather_description(&self) -> &str {
        if self.debug_mode {
            get_weather_description(self.debug_weather_code)
        } else {
            &self.weather_description
        }
    }

    pub fn effective_weather_effect(&self) -> &'static str {
        get_weather_effect(self.effective_weather_code())
    }

    pub fn effective_weather_intensity(&self) -> f64 {
        get_weather_intensity(self.effective_weather_code())
    }
}

#[cfg(test)]
#[path = "../../test/weather/tests.rs"]
mod tests;
