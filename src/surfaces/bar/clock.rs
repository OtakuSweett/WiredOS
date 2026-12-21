//! comportamiento.

use crate::shell::i18n;
use chrono::{Datelike, NaiveDate, Timelike};

pub fn format_clock_parts<Tz: chrono::TimeZone>(
    dt: &chrono::DateTime<Tz>,
    use_12h: bool,
) -> (String, String, String) {
    let h24 = dt.hour();
    let min = dt.minute();
    if use_12h {
        let (h12, ap) = if h24 == 0 {
            (12, "am")
        } else if h24 < 12 {
            (h24, "am")
        } else if h24 == 12 {
            (12, "pm")
        } else {
            (h24 - 12, "pm")
        };
        let h_s = h12.to_string();
        let m_s = format!("{min:02} {ap}");
        (format!("{h_s}:{m_s}"), h_s, m_s)
    } else {
        let h_s = format!("{h24:02}");
        let m_s = format!("{min:02}");
        (format!("{h_s}:{m_s}"), h_s, m_s)
    }
}

pub fn clock_day_abbrev_i18n(weekday_sun0: u32) -> String {
    const KEYS: [&str; 7] = [
        "calendar.day.sun",
        "calendar.day.mon",
        "calendar.day.tue",
        "calendar.day.wed",
        "calendar.day.thu",
        "calendar.day.fri",
        "calendar.day.sat",
    ];
    i18n::t(
        KEYS.get(weekday_sun0 as usize)
            .copied()
            .unwrap_or("calendar.day.mon"),
    )
}

pub fn clock_month_i18n(month_1_12: u32) -> String {
    const KEYS: [&str; 12] = [
        "calendar.month.january",
        "calendar.month.february",
        "calendar.month.march",
        "calendar.month.april",
        "calendar.month.may",
        "calendar.month.june",
        "calendar.month.july",
        "calendar.month.august",
        "calendar.month.september",
        "calendar.month.october",
        "calendar.month.november",
        "calendar.month.december",
    ];
    let idx = month_1_12.saturating_sub(1).min(11) as usize;
    i18n::t(KEYS[idx])
}

pub fn clock_full_date_i18n(date: NaiveDate) -> String {
    const FULL_DAYS: [&str; 7] = [
        "calendar.day_full.sunday",
        "calendar.day_full.monday",
        "calendar.day_full.tuesday",
        "calendar.day_full.wednesday",
        "calendar.day_full.thursday",
        "calendar.day_full.friday",
        "calendar.day_full.saturday",
    ];
    let day_idx = date.weekday().num_days_from_sunday() as usize;
    format!(
        "{}, {} {}, {}",
        i18n::t(
            FULL_DAYS
                .get(day_idx)
                .copied()
                .unwrap_or("calendar.day_full.monday")
        ),
        clock_month_i18n(date.month()),
        date.day(),
        date.year()
    )
}

pub fn clock_week_cells(today: NaiveDate) -> Vec<(String, u32, bool)> {
    const MON_FIRST: [&str; 7] = [
        "calendar.day.mon",
        "calendar.day.tue",
        "calendar.day.wed",
        "calendar.day.thu",
        "calendar.day.fri",
        "calendar.day.sat",
        "calendar.day.sun",
    ];
    let from_mon = i64::from(today.weekday().num_days_from_monday());
    let mon = today - chrono::Duration::days(from_mon);
    (0..7)
        .map(|i| {
            let d = mon + chrono::Duration::days(i);
            (i18n::t(MON_FIRST[i as usize]), d.day(), d == today)
        })
        .collect()
}

pub fn clock_forecast_temp_str(temp: f64) -> String {
    let rounded = temp.round() as i32;
    if rounded >= 0 {
        format!("+{rounded}°")
    } else {
        format!("{rounded}°")
    }
}

pub fn clock_debug_time_tooltip(hour_float: f64) -> String {
    let clamped = hour_float.clamp(0.0, 24.0);
    let hour = clamped.floor() as i32;
    let minutes = ((clamped - f64::from(hour)) * 60.0).round() as i32;
    format!("{hour:02}:{minutes:02}")
}
