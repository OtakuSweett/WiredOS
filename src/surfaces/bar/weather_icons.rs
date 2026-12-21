//! Weather de la barra — iconos simbólicos: clasificación de símbolo y
//! cambios de comportamiento.

use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum WeatherSymbolicKind {
    Sun,
    Moon,
    PartlyCloudy,
    PartlyCloudyNight,
    Cloud,
    Fog,
    Rain,
    Snow,
    Thunder,
}

pub(crate) fn weather_symbolic_kind(symbol_or_emoji: &str) -> WeatherSymbolicKind {
    match symbol_or_emoji.trim() {
        "☀️" | "🌞" | "clear" => WeatherSymbolicKind::Sun,
        "🌙" | "🌜" | "🌛" | "clear_night" | "moon" => WeatherSymbolicKind::Moon,
        "partly_cloudy_night" | "moon_cloud" => WeatherSymbolicKind::PartlyCloudyNight,
        "⛅" | "🌤️" | "partly_cloudy" => WeatherSymbolicKind::PartlyCloudy,
        "☁️" | "cloudy" => WeatherSymbolicKind::Cloud,
        "🌫️" | "fog" => WeatherSymbolicKind::Fog,
        "❄️" | "🧊" | "🌨️" | "snow" => WeatherSymbolicKind::Snow,
        "⛈️" | "🌩️" | "thunder" => WeatherSymbolicKind::Thunder,
        "🌧️" | "🌦️" | "rain" | "drizzle" => WeatherSymbolicKind::Rain,
        _ => WeatherSymbolicKind::Cloud,
    }
}

/// Time-aware symbolic weather icon selection: guarantees moon / moon-with-clouds
/// at night instead of a sun glyph.
pub(crate) fn weather_symbolic_kind_for_time(
    symbol_or_emoji: &str,
    is_day: bool,
) -> WeatherSymbolicKind {
    let base = weather_symbolic_kind(symbol_or_emoji);
    if !is_day {
        match base {
            WeatherSymbolicKind::Sun => WeatherSymbolicKind::Moon,
            WeatherSymbolicKind::PartlyCloudy => WeatherSymbolicKind::PartlyCloudyNight,
            other => other,
        }
    } else {
        base
    }
}

/// Draws a monochromatic symbolic weather vector icon in `rgb` (`ThemePalette` token).
pub(crate) fn draw_symbolic_weather_icon(
    cr: &gtk4::cairo::Context,
    w: f64,
    h: f64,
    symbol_or_emoji: &str,
    rgb: (f64, f64, f64),
) {
    draw_symbolic_weather_icon_for_time(cr, w, h, symbol_or_emoji, true, rgb);
}

/// Draws a time-aware monochromatic symbolic weather vector icon in `rgb`.
pub(crate) fn draw_symbolic_weather_icon_for_time(
    cr: &gtk4::cairo::Context,
    w: f64,
    h: f64,
    symbol_or_emoji: &str,
    is_day: bool,
    rgb: (f64, f64, f64),
) {
    let s = w.min(h);
    if s <= 1.0 {
        return;
    }
    let _ = cr.save();
    cr.set_antialias(gtk4::cairo::Antialias::Best);
    cr.translate((w - s) * 0.5, (h - s) * 0.5);
    cr.scale(s / 24.0, s / 24.0);
    cr.set_source_rgba(rgb.0, rgb.1, rgb.2, 1.0);
    cr.set_line_cap(gtk4::cairo::LineCap::Round);
    cr.set_line_join(gtk4::cairo::LineJoin::Round);

    let draw_cloud = |cr: &gtk4::cairo::Context, ox: f64, oy: f64, scale: f64| {
        let _ = cr.save();
        cr.translate(ox, oy);
        cr.scale(scale, scale);
        cr.new_path();
        cr.arc(
            9.5,
            11.0,
            4.2,
            std::f64::consts::PI,
            2.0 * std::f64::consts::PI,
        );
        cr.arc(
            14.5,
            12.2,
            3.2,
            -0.35 * std::f64::consts::PI,
            0.5 * std::f64::consts::PI,
        );
        cr.line_to(7.0, 15.4);
        cr.arc(
            7.0,
            12.6,
            2.8,
            0.5 * std::f64::consts::PI,
            1.5 * std::f64::consts::PI,
        );
        cr.close_path();
        cr.set_line_width(1.8);
        let _ = cr.stroke();
        let _ = cr.restore();
    };

    let draw_sun = |cr: &gtk4::cairo::Context, cx: f64, cy: f64, r: f64, ray: f64| {
        cr.new_path();
        cr.arc(cx, cy, r, 0.0, 2.0 * std::f64::consts::PI);
        cr.set_line_width(1.8);
        let _ = cr.stroke();
        for i in 0..8 {
            let ang = (i as f64) * std::f64::consts::FRAC_PI_4;
            let (sin_a, cos_a) = ang.sin_cos();
            cr.move_to(cx + cos_a * (r + 2.0), cy + sin_a * (r + 2.0));
            cr.line_to(cx + cos_a * (r + 2.0 + ray), cy + sin_a * (r + 2.0 + ray));
            let _ = cr.stroke();
        }
    };

    let draw_moon = |cr: &gtk4::cairo::Context, cx: f64, cy: f64, r: f64| {
        cr.new_path();
        cr.arc(
            cx,
            cy,
            r,
            0.25 * std::f64::consts::PI,
            1.85 * std::f64::consts::PI,
        );
        let ix = cx + r * 0.42;
        let iy = cy - r * 0.34;
        cr.arc_negative(
            ix,
            iy,
            r * 0.78,
            1.65 * std::f64::consts::PI,
            0.48 * std::f64::consts::PI,
        );
        cr.close_path();
        cr.set_line_width(1.7);
        let _ = cr.stroke();
    };

    match weather_symbolic_kind_for_time(symbol_or_emoji, is_day) {
        WeatherSymbolicKind::Sun => {
            draw_sun(cr, 12.0, 12.0, 4.2, 2.2);
        }
        WeatherSymbolicKind::Moon => {
            draw_moon(cr, 12.0, 12.0, 5.8);
        }
        WeatherSymbolicKind::PartlyCloudy => {
            draw_sun(cr, 8.2, 8.2, 2.8, 1.5);
            draw_cloud(cr, 2.0, 2.5, 0.92);
        }
        WeatherSymbolicKind::PartlyCloudyNight => {
            draw_moon(cr, 8.4, 8.0, 3.8);
            draw_cloud(cr, 2.0, 2.5, 0.92);
        }
        WeatherSymbolicKind::Cloud => {
            draw_cloud(cr, 0.0, 0.5, 1.05);
        }
        WeatherSymbolicKind::Fog => {
            draw_cloud(cr, 0.0, -1.5, 0.95);
            cr.set_line_width(1.8);
            for y in [16.5, 19.5] {
                cr.move_to(5.0, y);
                cr.line_to(19.0, y);
                let _ = cr.stroke();
            }
        }
        WeatherSymbolicKind::Rain => {
            draw_cloud(cr, 0.0, -2.0, 0.98);
            cr.set_line_width(1.7);
            for x in [7.5, 11.5, 15.5] {
                cr.move_to(x, 15.5);
                cr.line_to(x - 1.5, 19.8);
                let _ = cr.stroke();
            }
        }
        WeatherSymbolicKind::Snow => {
            draw_cloud(cr, 0.0, -2.0, 0.98);
            for (x, y) in [(7.5, 17.5), (12.0, 19.0), (16.5, 17.5)] {
                cr.new_path();
                cr.arc(x, y, 1.2, 0.0, 2.0 * std::f64::consts::PI);
                let _ = cr.fill();
            }
        }
        WeatherSymbolicKind::Thunder => {
            draw_cloud(cr, 0.0, -2.0, 0.98);
            cr.set_line_width(1.8);
            cr.move_to(13.0, 14.5);
            cr.line_to(10.0, 18.0);
            cr.line_to(12.8, 18.0);
            cr.line_to(10.5, 21.5);
            let _ = cr.stroke();
        }
    }
    let _ = cr.restore();
}

pub(super) fn make_weather_symbolic_icon(initial_symbol: &str, size: i32) -> DrawingArea {
    let area = DrawingArea::new();
    area.set_size_request(size, size);
    area.set_halign(gtk4::Align::Center);
    area.set_valign(gtk4::Align::Center);
    let sym = initial_symbol.to_string();
    area.set_draw_func(move |_, cr, w, h| {
        let pal = ThemePalette::load();
        let rgb = parse_hex_rgb(&pal.over_background);
        draw_symbolic_weather_icon(cr, f64::from(w), f64::from(h), &sym, rgb);
    });
    area
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn weather_symbolic_night_maps_sun_to_moon() {
        assert_eq!(
            weather_symbolic_kind_for_time("☀️", true),
            WeatherSymbolicKind::Sun
        );
        assert_eq!(
            weather_symbolic_kind_for_time("☀️", false),
            WeatherSymbolicKind::Moon
        );
        assert_eq!(
            weather_symbolic_kind_for_time("⛅", false),
            WeatherSymbolicKind::PartlyCloudyNight
        );
        assert_eq!(
            weather_symbolic_kind_for_time("🌤️", false),
            WeatherSymbolicKind::PartlyCloudyNight
        );
        assert_eq!(
            weather_symbolic_kind_for_time("🌙", false),
            WeatherSymbolicKind::Moon
        );
    }
}
