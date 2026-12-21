//! height 140, `showDebugControls: true`, `animationsEnabled` bound to the
//! popup open state).
//!
//! The data layer (`WeatherServiceState` + `effective_*` accessors) lives in
//! `crate::weather`; this module renders a `ClockWeatherView` snapshot
//! pushed by `BarWidgets::update_weather_view`. The conditional fetch on
//! `open_clock_popup` → `request_weather_update_if_needed`.
//!
//! Documented deviations (global conventions / platform limits):
//! - MultiEffect text shadows (temp/description) are NOT reproduced.
//! - Particle randomness uses a seeded LCG instead of `Math.random()`
//!   (deterministic + testable); rain/snow pools rebuild when the visible
//!   ticker while the widget is visible (`animationsEnabled` ≡ visible).
//! - The debug toggle "D" glyph is a synchronised Label overlay (crisp
//!   pango) instead of cairo toy text.

use crate::services;
use crate::shell::animation::{AnimTrack, EasingCurve};
use crate::shell::icons;
use crate::surfaces::bar::ClockWeatherView;
use crate::theme::ThemePalette;
use gtk4::DrawingArea;
use gtk4::Label;
use gtk4::glib;
use gtk4::prelude::*;
use std::cell::RefCell;
use std::f64::consts::PI;
use std::rc::Rc;
use std::time::Duration;

#[derive(Clone, Copy)]
struct Lcg(u64);

impl Lcg {
    fn next_f64(&mut self) -> f64 {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        ((self.0 >> 33) as f64) / ((1u64 << 31) as f64)
    }
}

fn ease_in_out_sine(t: f64) -> f64 {
    0.5 * (1.0 - (PI * t).cos())
}

fn ease_in_out_quad(t: f64) -> f64 {
    if t < 0.5 {
        2.0 * t * t
    } else {
        1.0 - (-2.0 * t + 2.0).powi(2) / 2.0
    }
}

fn hex_rgb(hex: &str) -> (f64, f64, f64) {
    let hex = hex.trim_start_matches('#');
    let r = u8::from_str_radix(&hex[0..2], 16).unwrap_or(0) as f64 / 255.0;
    let g = u8::from_str_radix(&hex[2..4], 16).unwrap_or(0) as f64 / 255.0;
    let b = u8::from_str_radix(&hex[4..6], 16).unwrap_or(0) as f64 / 255.0;
    (r, g, b)
}

const DAY_TOP: (f64, f64, f64) = (0.529, 0.808, 0.922); // #87CEEB
const DAY_MID: (f64, f64, f64) = (0.690, 0.878, 0.902); // #B0E0E6
const DAY_BOT: (f64, f64, f64) = (0.878, 0.965, 1.000); // #E0F6FF
const EVENING_TOP: (f64, f64, f64) = (0.102, 0.102, 0.180); // #1a1a2e
const EVENING_MID: (f64, f64, f64) = (0.914, 0.271, 0.376); // #e94560
const EVENING_BOT: (f64, f64, f64) = (1.000, 0.918, 0.655); // #ffeaa7
const NIGHT_TOP: (f64, f64, f64) = (0.059, 0.059, 0.137); // #0f0f23
const NIGHT_MID: (f64, f64, f64) = (0.102, 0.102, 0.227); // #1a1a3a
const NIGHT_BOT: (f64, f64, f64) = (0.176, 0.176, 0.353); // #2d2d5a

fn blend3(
    c1: (f64, f64, f64),
    c2: (f64, f64, f64),
    c3: (f64, f64, f64),
    day: f64,
    evening: f64,
    night: f64,
) -> (f64, f64, f64) {
    (
        c1.0 * day + c2.0 * evening + c3.0 * night,
        c1.1 * day + c2.1 * evening + c3.1 * night,
        c1.2 * day + c2.2 * evening + c3.2 * night,
    )
}

// ── Particle state ────────────────────────────────────────────────────────

struct Star {
    base_x: f64,
    base_y: f64,
    size: f64,
    twinkle_speed: f64,
    base_opacity: f64,
}

struct Cloud {
    start_x: f64,
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    cycle_ms: f64,
    progress: f64,
    first_pass: bool,
    fade_t: f64,
    fade_dur: f64,
    fade_target: f64,
    dark_alpha: f64,
    light_alpha: f64,
}

/// drop with a pre-fall pause, then a linear fall + horizontal drift.
struct Drop {
    initial_x: f64,
    x: f64,
    y: f64,
    cycle_t: f64,
    delay: f64,
    fall_speed: f64,
    start_y: f64,
    fall_to: f64,
    drift: f64,
    w: f64,
    h: f64,
    alpha: f64,
    /// Re-spawn span/offset (`:535-539` rain `rand*(w+50)−25`,
    /// `:663-667` storm `rand*(w+60)−30`).
    respawn_span: f64,
    respawn_off: f64,
}

struct Flake {
    start_x: f64,
    sway: f64,
    size: f64,
    alpha: f64,
    fall_speed: f64,
    cycle_t: f64,
    x: f64,
    y: f64,
    y_start: f64,
    x_start: f64,
}

struct Ray {
    length: f64,
    pulse_speed: f64,
}

struct WeatherFx {
    view: ClockWeatherView,
    stars: Vec<Star>,
    rays: Vec<Ray>,
    bg_clouds: Vec<Cloud>,
    fg_clouds: Vec<Cloud>,
    rain: Vec<Drop>,
    snow: Vec<Flake>,
    storm: Vec<Drop>,
    rng: Lcg,
    lightning_pause_ms: f64,
    lightning_t: f64,
    anim_clock: f64,
    last_ms: i64,
    was_visible: bool,
    debug_hover: bool,
    rain_count: i32,
    snow_count: i32,
    overcast_active: bool,
    overcast: AnimTrack,
    stars_op: AnimTrack,
    rays_op: AnimTrack,
    debug_op: AnimTrack,
    body_x: AnimTrack,
    body_y: AnimTrack,
}

impl Default for WeatherFx {
    fn default() -> Self {
        Self {
            view: ClockWeatherView::default(),
            stars: Vec::new(),
            rays: Vec::new(),
            bg_clouds: Vec::new(),
            fg_clouds: Vec::new(),
            rain: Vec::new(),
            snow: Vec::new(),
            storm: Vec::new(),
            rng: Lcg(0),
            lightning_pause_ms: 0.0,
            lightning_t: 0.0,
            anim_clock: 0.0,
            last_ms: 0,
            was_visible: false,
            debug_hover: false,
            rain_count: 0,
            snow_count: 0,
            overcast_active: false,
            overcast: AnimTrack::new(0.0, EasingCurve::InOutQuad),
            stars_op: AnimTrack::new(0.0, EasingCurve::InOutQuad),
            rays_op: AnimTrack::new(0.0, EasingCurve::InOutQuad),
            debug_op: AnimTrack::new(0.0, EasingCurve::InOutQuad),
            body_x: AnimTrack::new(0.0, EasingCurve::OutQuad),
            body_y: AnimTrack::new(0.0, EasingCurve::OutQuad),
        }
    }
}

impl WeatherFx {
    fn new() -> Self {
        let mut rng = Lcg(0x5eed_c0de_1234_5678);
        // Stars (`:144-179`): 20, upper 70% of the widget.
        let stars = (0..20)
            .map(|_| Star {
                base_x: rng.next_f64() * 300.0,
                base_y: rng.next_f64() * (140.0 * 0.7),
                size: 1.0 + rng.next_f64() * 2.0,
                twinkle_speed: 1500.0 + rng.next_f64() * 2000.0,
                base_opacity: 0.4 + rng.next_f64() * 0.4,
            })
            .collect();
        // Sun rays (`:203-249`): 8, every 45°.
        let rays = (0..8)
            .map(|_| Ray {
                length: 60.0 + rng.next_f64() * 30.0,
                pulse_speed: 3000.0 + rng.next_f64() * 1500.0,
            })
            .collect();
        // Clouds (`:276-417`): 4 bg + 6 fg, spread across the screen.
        let bg_clouds = (0..4)
            .map(|idx| {
                let w = 160.0 + idx as f64 * 40.0;
                let speed = 0.15 + idx as f64 * 0.05;
                let total_distance = 300.0 + w + 100.0;
                Cloud {
                    start_x: (idx as f64 * total_distance / 4.0) % (300.0 + w) - w,
                    x: 0.0,
                    y: 5.0 + idx as f64 * 15.0,
                    w,
                    h: 60.0 + idx as f64 * 16.0,
                    cycle_ms: 40000.0 / speed,
                    progress: 0.0,
                    first_pass: true,
                    fade_t: 0.0,
                    fade_dur: 2000.0,
                    fade_target: 0.8,
                    dark_alpha: 0.5,
                    light_alpha: 0.4,
                }
            })
            .collect();
        let fg_clouds = (0..6)
            .map(|idx| {
                let w = 90.0 + idx as f64 * 24.0;
                let speed = 0.25 + idx as f64 * 0.1;
                let total_distance = 300.0 + w + 100.0;
                Cloud {
                    start_x: (idx as f64 * total_distance / 6.0) % (300.0 + w) - w,
                    x: 0.0,
                    y: 20.0 + idx as f64 * 15.0,
                    w,
                    h: 36.0 + idx as f64 * 10.0,
                    cycle_ms: 25000.0 / speed,
                    progress: 0.0,
                    first_pass: true,
                    fade_t: 0.0,
                    fade_dur: 1500.0,
                    fade_target: 0.9,
                    dark_alpha: 0.65 - idx as f64 * 0.08,
                    light_alpha: 0.55 - idx as f64 * 0.06,
                }
            })
            .collect();
        // Storm drops (`:616-669`): fixed 25, stronger wind (20°).
        let storm = (0..25).map(|_| make_storm_drop(&mut rng, 140.0)).collect();
        let lightning_pause_ms = 3000.0 + rng.next_f64() * 5000.0;
        let mut fx = Self {
            stars,
            rays,
            bg_clouds,
            fg_clouds,
            storm,
            rng,
            lightning_pause_ms,
            overcast: AnimTrack::new(0.0, EasingCurve::InOutQuad),
            stars_op: AnimTrack::new(0.0, EasingCurve::InOutQuad),
            rays_op: AnimTrack::new(0.0, EasingCurve::InOutQuad),
            debug_op: AnimTrack::new(0.0, EasingCurve::InOutQuad),
            body_x: AnimTrack::new(10.0, EasingCurve::OutQuad),
            body_y: AnimTrack::new(118.0, EasingCurve::OutQuad),
            ..Default::default()
        };
        fx.last_ms = glib::monotonic_time() / 1000;
        fx
    }

    /// recreates the Repeater on model change → fresh randomness).
    fn sync_pool_counts(&mut self, w: f64, h: f64) {
        let rain_count = (20.0 * self.view.weather_intensity).round().max(0.0) as i32;
        let snow_count = (25.0 * self.view.weather_intensity).round().max(0.0) as i32;
        let drizzle = self.view.weather_effect == "drizzle";
        if rain_count != self.rain_count {
            self.rain_count = rain_count;
            self.rain = (0..rain_count as usize)
                .map(|_| make_rain_drop(&mut self.rng, w, h, drizzle))
                .collect();
        }
        if snow_count != self.snow_count {
            self.snow_count = snow_count;
            self.snow = (0..snow_count as usize)
                .map(|_| Flake {
                    start_x: self.rng.next_f64() * w,
                    sway: 20.0 + self.rng.next_f64() * 30.0,
                    size: 3.0 + self.rng.next_f64() * 3.0,
                    alpha: 0.7 + self.rng.next_f64() * 0.3,
                    fall_speed: 3000.0 + self.rng.next_f64() * 2000.0,
                    cycle_t: 0.0,
                    x: 0.0,
                    y: -10.0,
                    y_start: -10.0 - self.rng.next_f64() * 30.0,
                    x_start: self.rng.next_f64() * w,
                })
                .collect();
        }
    }

    /// Per-update Behavior retargets (called from `update`).
    fn apply_view(&mut self) {
        let view = &self.view;
        let is_overcast = matches!(
            view.weather_effect.as_str(),
            "clouds" | "rain" | "drizzle" | "snow" | "thunderstorm" | "fog"
        );
        // only animates intensity changes while visible. Snap on the
        // overcast-state edge, animate intensity drift otherwise.
        let overcast_target = if is_overcast {
            view.weather_intensity * 0.7
        } else {
            0.0
        };
        let now = glib::monotonic_time();
        if is_overcast != self.overcast_active {
            self.overcast_active = is_overcast;
            let t = &mut self.overcast;
            t.current = overcast_target;
            t.from = overcast_target;
            t.target = overcast_target;
            t.active = false;
        } else {
            self.overcast.set_target(overcast_target, 500, now);
        }
        // Stars (`:134-142`): night > 0.3 && clear.
        let stars_target = if view.blend_night > 0.3 && view.weather_effect == "clear" {
            ((view.blend_night - 0.3) / 0.4).min(1.0)
        } else {
            0.0
        };
        self.stars_op.set_target(stars_target, 1000, now);
        // Sun rays (`:193-201`): day > 0.3 && clear.
        let rays_target = if view.blend_day > 0.3 && view.weather_effect == "clear" {
            ((view.blend_day - 0.3) * 1.5).min(1.0)
        } else {
            0.0
        };
        self.rays_op.set_target(rays_target, 800, now);
        // Debug toggle (`:946-954`): hover || debugMode → 0.8.
        let debug_target = if view.debug_mode || self.debug_hover {
            0.8
        } else {
            0.0
        };
        self.debug_op.set_target(debug_target, 150, now);
        // Celestial body (`:797-818`): elliptical arc position. Snap immediately
        // when hidden / on first update so the sun/moon never flies in from (0, 0).
        let (bx, by) = celestial_position(view.sun_progress, 300.0, 140.0);
        let anim_dur = if self.was_visible { 300 } else { 0 };
        self.body_x.set_target(bx, anim_dur, now);
        self.body_y.set_target(by, anim_dur, now);
        if !self.was_visible {
            self.body_x.current = bx;
            self.body_y.current = by;
        }
        self.sync_pool_counts(300.0, 140.0);
    }

    fn tick(&mut self, dt: f64, now_us: i64, visible: bool) {
        let w = 300.0;
        let h = 140.0;
        if !visible {
            self.was_visible = false;
            return;
        }
        if !self.was_visible {
            self.was_visible = true;
            for cloud in self.bg_clouds.iter_mut().chain(self.fg_clouds.iter_mut()) {
                cloud.fade_t = 0.0;
            }
        }
        self.anim_clock += dt;
        self.overcast.advance(now_us);
        self.stars_op.advance(now_us);
        self.rays_op.advance(now_us);
        self.debug_op.advance(now_us);
        self.body_x.advance(now_us);
        self.body_y.advance(now_us);

        let effect = self.view.weather_effect.clone();

        // Clouds (`:317-343`, `:389-415`): linear traverse to `width + 50`
        // over `cycle_ms`, instant reset to `-width - 50`.
        let clouds_visible = matches!(
            effect.as_str(),
            "clouds" | "rain" | "drizzle" | "snow" | "thunderstorm"
        );
        if clouds_visible {
            for cloud in self.bg_clouds.iter_mut().chain(self.fg_clouds.iter_mut()) {
                cloud.fade_t += dt;
                let target_x = w + 50.0;
                let loop_start = -cloud.w - 50.0;
                cloud.progress += dt / cloud.cycle_ms;
                if cloud.progress >= 1.0 {
                    cloud.progress = 0.0;
                    cloud.first_pass = false;
                    cloud.x = loop_start;
                } else if cloud.first_pass {
                    cloud.x = cloud.start_x + (target_x - cloud.start_x) * cloud.progress;
                } else {
                    cloud.x = loop_start + (target_x - loop_start) * cloud.progress;
                }
            }
        }

        // Rain (`:508-540`).
        if matches!(effect.as_str(), "rain" | "drizzle") {
            for drop in self.rain.iter_mut() {
                tick_drop(drop, dt, &mut self.rng, w);
            }
        }

        // Snow (`:570-601`).
        if effect == "snow" {
            for flake in self.snow.iter_mut() {
                tick_flake(flake, dt, w, h, &mut self.rng);
            }
        }

        // Thunderstorm (`:635-712`): rain + lightning sequence.
        if effect == "thunderstorm" {
            for drop in self.storm.iter_mut() {
                tick_drop(drop, dt, &mut self.rng, w);
            }
            self.lightning_t += dt;
        }
    }

    /// Lightning flash opacity (`:680-712`): pause → 0.9 (50ms) → 0
    /// (100ms) → 0.7 (50ms) → 0 (150ms), linear, looping.
    fn lightning_opacity(&self) -> f64 {
        let cycle = self.lightning_pause_ms + 300.0;
        let t = self.lightning_t % cycle;
        if t < self.lightning_pause_ms {
            return 0.0;
        }
        let t = t - self.lightning_pause_ms;
        if t < 50.0 {
            0.9 * (t / 50.0)
        } else if t < 150.0 {
            0.9 * (1.0 - (t - 50.0) / 100.0)
        } else if t < 200.0 {
            0.7 * ((t - 150.0) / 50.0)
        } else {
            0.7 * (1.0 - (t - 200.0) / 150.0)
        }
    }
}

fn make_rain_drop(rng: &mut Lcg, w: f64, h: f64, drizzle: bool) -> Drop {
    let fall_distance = h + 40.0;
    let fall_speed = 400.0 + rng.next_f64() * 200.0;
    Drop {
        initial_x: rng.next_f64() * (w + 50.0) - 25.0,
        x: 0.0,
        y: -20.0,
        cycle_t: 0.0,
        delay: rng.next_f64() * fall_speed,
        fall_speed,
        start_y: -20.0,
        fall_to: fall_distance - 20.0,
        drift: fall_distance * 15.0f64.to_radians().tan(),
        w: if drizzle { 1.0 } else { 2.0 },
        h: if drizzle { 8.0 } else { 12.0 },
        alpha: 0.6,
        respawn_span: w + 50.0,
        respawn_off: 25.0,
    }
}

fn make_storm_drop(rng: &mut Lcg, h: f64) -> Drop {
    let fall_distance = h + 50.0;
    let fall_speed = 500.0 + rng.next_f64() * 300.0;
    Drop {
        initial_x: rng.next_f64() * 360.0 - 30.0,
        x: 0.0,
        y: -25.0,
        cycle_t: 0.0,
        delay: rng.next_f64() * fall_speed,
        fall_speed,
        start_y: -25.0,
        fall_to: fall_distance - 25.0,
        drift: fall_distance * 20.0f64.to_radians().tan(),
        w: 2.0,
        h: 15.0,
        alpha: 0.7,
        respawn_span: 360.0,
        respawn_off: 30.0,
    }
}

fn tick_drop(drop: &mut Drop, dt: f64, rng: &mut Lcg, w: f64) {
    let _ = w;
    drop.cycle_t += dt;
    let total = drop.delay + drop.fall_speed;
    if drop.cycle_t >= total {
        drop.cycle_t %= total;
        // ScriptAction (`:535-539`, `:663-667`): re-randomise the spawn x.
        drop.initial_x = rng.next_f64() * drop.respawn_span - drop.respawn_off;
    }
    if drop.cycle_t < drop.delay {
        // Pause: the drop waits above the widget at its start values.
        drop.x = drop.initial_x;
        drop.y = drop.start_y;
    } else {
        let t = ((drop.cycle_t - drop.delay) / drop.fall_speed).clamp(0.0, 1.0);
        drop.y = drop.start_y + (drop.fall_to - drop.start_y) * t;
        drop.x = drop.initial_x + drop.drift * t;
    }
}

fn tick_flake(flake: &mut Flake, dt: f64, w: f64, h: f64, rng: &mut Lcg) {
    flake.cycle_t += dt;
    if flake.cycle_t >= flake.fall_speed {
        flake.cycle_t %= flake.fall_speed;
        // PropertyAction re-rolls (`:574-577`, `:588-590`).
        flake.y_start = -10.0 - rng.next_f64() * 30.0;
        flake.x_start = rng.next_f64() * w;
    }
    let t = (flake.cycle_t / flake.fall_speed).clamp(0.0, 1.0);
    flake.y = flake.y_start + (h + 10.0 - flake.y_start) * t;
    if t < 0.5 {
        let u = ease_in_out_sine(t * 2.0);
        flake.x = flake.x_start + (flake.start_x + flake.sway - flake.x_start) * u;
    } else {
        let u = ease_in_out_sine((t - 0.5) * 2.0);
        flake.x = flake.start_x
            + flake.sway
            + (flake.start_x - flake.sway - (flake.start_x + flake.sway)) * u;
    }
}

/// Exact `(x(t), y(t))` center of the sun/moon on the elliptical arc
/// (shared single source of truth for both the arc stroke and celestial body).
pub(crate) fn celestial_arc_center(progress: f64, w: f64, h: f64) -> (f64, f64) {
    let rx = (w - 40.0) / 2.0;
    let ry = 70.0f64.min(h * 0.5);
    let cx = w / 2.0;
    let cy = h - 12.0;
    let angle = PI * (1.0 - progress.clamp(0.0, 1.0));
    (cx + rx * angle.cos(), cy - ry * angle.sin())
}

/// Top-left draw origin of the 20×20 celestial body whose center lies exactly
/// on [`celestial_arc_center`].
fn celestial_position(progress: f64, w: f64, h: f64) -> (f64, f64) {
    let (ax, ay) = celestial_arc_center(progress, w, h);
    (ax - 10.0, ay - 10.0)
}

// ── Widget ────────────────────────────────────────────────────────────────

/// arc, celestial body), the temp/description labels and the debug toggle.
pub struct WeatherWidget {
    pub overlay: gtk4::Overlay,
    pub area: DrawingArea,
    pub temp_lbl: Label,
    pub desc_lbl: Label,
    pub toggle_area: DrawingArea,
    fx: Rc<RefCell<WeatherFx>>,
    debug_hover: Rc<std::cell::Cell<bool>>,
    alert_px: i32,
}

impl WeatherWidget {
    pub fn new() -> Self {
        let alert_px =
            (crate::shell::config::WiredConfig::qml_theme_integer("fontSize", 14) + 10).max(8);
        let overlay = gtk4::Overlay::new();
        let area = DrawingArea::new();
        area.set_hexpand(true);
        area.set_vexpand(true);
        let fx = Rc::new(RefCell::new(WeatherFx::new()));

        // Main layer: sky + effects + arc + celestial body.
        {
            let fx = Rc::clone(&fx);
            area.set_draw_func(move |_, cr, w, h| {
                let fx = fx.borrow();
                draw_weather(cr, f64::from(w), f64::from(h), &fx);
            });
        }
        overlay.set_child(Some(&area));

        // Temperature (top-left, margin 12; `:866-902`).
        let temp_lbl = Label::new(None);
        temp_lbl.add_css_class("ww-temp");
        temp_lbl.set_halign(gtk4::Align::Start);
        temp_lbl.set_valign(gtk4::Align::Start);
        temp_lbl.set_margin_start(12);
        temp_lbl.set_margin_top(12);
        overlay.add_overlay(&temp_lbl);
        overlay.set_measure_overlay(&temp_lbl, true);

        // Description (top-right, margin 12; `:904-930`).
        let desc_lbl = Label::new(None);
        desc_lbl.add_css_class("ww-desc");
        desc_lbl.set_halign(gtk4::Align::End);
        desc_lbl.set_valign(gtk4::Align::Start);
        desc_lbl.set_margin_end(12);
        desc_lbl.set_margin_top(12);
        overlay.add_overlay(&desc_lbl);
        overlay.set_measure_overlay(&desc_lbl, true);

        // Debug toggle (bottom-left, margin 8, 20×20; `:937-970`).
        let debug_hover = Rc::new(std::cell::Cell::new(false));
        let toggle_area = DrawingArea::new();
        toggle_area.set_size_request(20, 20);
        toggle_area.set_halign(gtk4::Align::Start);
        toggle_area.set_valign(gtk4::Align::End);
        toggle_area.set_margin_start(8);
        toggle_area.set_margin_bottom(8);
        toggle_area.set_cursor_from_name(Some("pointer"));
        {
            let fx = Rc::clone(&fx);
            toggle_area.set_draw_func(move |_, cr, w, h| {
                let fx = fx.borrow();
                draw_debug_toggle(cr, f64::from(w), f64::from(h), &fx);
            });
        }
        {
            let motion = gtk4::EventControllerMotion::new();
            {
                let fx = Rc::clone(&fx);
                let hover = Rc::clone(&debug_hover);
                motion.connect_enter(move |_, _, _| {
                    hover.set(true);
                    fx.borrow_mut().apply_view();
                });
            }
            {
                let fx = Rc::clone(&fx);
                let hover = Rc::clone(&debug_hover);
                motion.connect_leave(move |_| {
                    hover.set(false);
                    fx.borrow_mut().apply_view();
                });
            }
            toggle_area.add_controller(motion);
        }
        {
            let click = gtk4::GestureClick::new();
            click.set_button(1);
            click.connect_released(move |_, _, _, _| {
                services::weather_toggle_debug_mode();
            });
            toggle_area.add_controller(click);
        }
        overlay.add_overlay(&toggle_area);
        overlay.set_measure_overlay(&toggle_area, true);

        // "D" glyph (10px bold white, centred; `:956-962`) — a Label kept
        // in sync with the toggle opacity (crisp pango instead of cairo).
        let toggle_lbl = Label::new(Some("D"));
        toggle_lbl.add_css_class("ww-debug-d");
        toggle_lbl.set_size_request(20, 20);
        toggle_lbl.set_halign(gtk4::Align::Start);
        toggle_lbl.set_valign(gtk4::Align::End);
        toggle_lbl.set_margin_start(8);
        toggle_lbl.set_margin_bottom(8);
        overlay.add_overlay(&toggle_lbl);
        overlay.set_measure_overlay(&toggle_lbl, true);

        // `animationsEnabled: clockPopup.isOpen`. A closed popup no longer
        // wakes the main loop every 16ms (~21% of the shell's wakeups), and
        // dropping the source also releases the widget's Rc clones.
        let ticker_timer: Rc<RefCell<Option<glib::SourceId>>> = Rc::new(RefCell::new(None));
        {
            let fx = Rc::clone(&fx);
            let toggle_area = toggle_area.clone();
            let toggle_lbl = toggle_lbl.clone();
            let hover = Rc::clone(&debug_hover);
            let timer = Rc::clone(&ticker_timer);
            // Dedicated `area` clone consumed by the closure so the outer
            // `area` stays available for is_mapped()/connect_map()/connect_unmap().
            let area_for_ticker = area.clone();
            // Fn (not FnOnce): each call clones its captures into the timeout
            // closure, so the ticker can restart after every remap.
            let start_ticker = move || {
                if timer.borrow().is_some() {
                    return;
                }
                // Resync the clock so the first tick after a long unmapped
                // period gets dt≈0 instead of a huge snap.
                fx.borrow_mut().last_ms = glib::monotonic_time() / 1000;
                let fx = fx.clone();
                let area = area_for_ticker.clone();
                let toggle_area = toggle_area.clone();
                let toggle_lbl = toggle_lbl.clone();
                let hover = hover.clone();
                let id = glib::timeout_add_local(Duration::from_millis(16), move || {
                    let now_us = glib::monotonic_time();
                    let now_ms = now_us / 1000;
                    let visible = area.is_visible();
                    let debug_op = {
                        let mut fx = fx.borrow_mut();
                        let dt = (now_ms - fx.last_ms).max(0) as f64;
                        fx.last_ms = now_ms;
                        fx.debug_hover = hover.get();
                        fx.tick(dt, now_us, visible);
                        fx.debug_op.current
                    };
                    if visible {
                        area.queue_draw();
                        toggle_area.queue_draw();
                        toggle_lbl.set_opacity(debug_op);
                    }
                    glib::ControlFlow::Continue
                });
                *timer.borrow_mut() = Some(id);
            };
            if area.is_mapped() {
                start_ticker();
            }
            area.connect_map(move |_| start_ticker());
            area.connect_unmap(move |_| {
                if let Some(id) = ticker_timer.borrow_mut().take() {
                    crate::shell::animation::safe_remove_source(id);
                }
            });
        }

        Self {
            overlay,
            area,
            temp_lbl,
            desc_lbl,
            toggle_area,
            fx,
            debug_hover,
            alert_px,
        }
    }

    /// Push a fresh `ClockWeatherView` (called by `update_weather_view`).
    pub fn update(&self, view: &ClockWeatherView) {
        {
            let mut fx = self.fx.borrow_mut();
            fx.view = view.clone();
            fx.debug_hover = self.debug_hover.get();
            fx.apply_view();
        }
        // Temperature / error icon (`:875-892`).
        if view.data_available {
            self.temp_lbl.set_markup("");
            self.temp_lbl.set_text(&format!(
                "{}°{}",
                view.current_temp.round() as i64,
                view.unit
            ));
        } else {
            self.temp_lbl.set_text("");
            self.temp_lbl.set_markup(&format!(
                "<span font_desc=\"{} {}\">{}</span>",
                icons::glyph_font(icons::ALERT),
                self.alert_px,
                icons::ALERT
            ));
        }
        // Description (`:913-920`).
        let desc = if view.data_available {
            view.description.clone()
        } else {
            "Error".to_owned()
        };
        self.desc_lbl.set_text(&desc);
        self.area.queue_draw();
        self.toggle_area.queue_draw();
    }
}

impl Default for WeatherWidget {
    fn default() -> Self {
        Self::new()
    }
}

// ── Drawing ───────────────────────────────────────────────────────────────

fn fill_rounded_rect(
    cr: &gtk4::cairo::Context,
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    r: f64,
    rgba: (f64, f64, f64, f64),
) {
    let r = r.clamp(0.0, w.min(h) / 2.0);
    cr.new_sub_path();
    cr.arc(x + w - r, y + r, r, -PI / 2.0, 0.0);
    cr.arc(x + w - r, y + h - r, r, 0.0, PI / 2.0);
    cr.arc(x + r, y + h - r, r, PI / 2.0, PI);
    cr.arc(x + r, y + r, r, PI, 1.5 * PI);
    cr.close_path();
    cr.set_source_rgba(rgba.0, rgba.1, rgba.2, rgba.3);
    let _ = cr.fill();
}

fn draw_weather(cr: &gtk4::cairo::Context, w: f64, h: f64, fx: &WeatherFx) {
    let view = &fx.view;
    // 1. Sky gradient (`:66-82`).
    let top = blend3(
        DAY_TOP,
        EVENING_TOP,
        NIGHT_TOP,
        view.blend_day,
        view.blend_evening,
        view.blend_night,
    );
    let mid = blend3(
        DAY_MID,
        EVENING_MID,
        NIGHT_MID,
        view.blend_day,
        view.blend_evening,
        view.blend_night,
    );
    let bot = blend3(
        DAY_BOT,
        EVENING_BOT,
        NIGHT_BOT,
        view.blend_day,
        view.blend_evening,
        view.blend_night,
    );
    let grad = gtk4::cairo::LinearGradient::new(0.0, 0.0, 0.0, h);
    grad.add_color_stop_rgb(0.0, top.0, top.1, top.2);
    grad.add_color_stop_rgb(0.5, mid.0, mid.1, mid.2);
    grad.add_color_stop_rgb(1.0, bot.0, bot.1, bot.2);
    let _ = cr.set_source(&grad);
    let _ = cr.paint();

    let effect = view.weather_effect.as_str();
    let is_overcast = matches!(
        effect,
        "clouds" | "rain" | "drizzle" | "snow" | "thunderstorm" | "fog"
    );

    // 2. Overcast overlay (`:92-123`).
    if is_overcast && fx.overcast.current > 0.001 {
        let (s0, s1) = if view.blend_night > 0.5 {
            ((0.15, 0.15, 0.2, 0.9), (0.2, 0.2, 0.25, 0.7))
        } else if view.blend_evening > 0.3 {
            ((0.3, 0.25, 0.3, 0.85), (0.35, 0.3, 0.35, 0.6))
        } else {
            ((0.5, 0.52, 0.55, 0.8), (0.6, 0.62, 0.65, 0.5))
        };
        let grad = gtk4::cairo::LinearGradient::new(0.0, 0.0, 0.0, h);
        grad.add_color_stop_rgba(0.0, s0.0, s0.1, s0.2, s0.3);
        grad.add_color_stop_rgba(0.6, s1.0, s1.1, s1.2, s1.3);
        grad.add_color_stop_rgba(1.0, 0.5, 0.5, 0.5, 0.2);
        let _ = cr.set_source(&grad);
        let _ = cr.paint_with_alpha(fx.overcast.current);
    }

    // 3. Stars (`:144-179`).
    if fx.stars_op.current > 0.001 {
        for star in &fx.stars {
            let phase = (fx.anim_clock % star.twinkle_speed) / star.twinkle_speed;
            let op = if phase < 0.5 {
                let u = ease_in_out_sine(phase * 2.0);
                star.base_opacity + (star.base_opacity * 0.3 - star.base_opacity) * u
            } else {
                let u = ease_in_out_sine((phase - 0.5) * 2.0);
                star.base_opacity * 0.3 + (star.base_opacity - star.base_opacity * 0.3) * u
            };
            cr.set_source_rgba(1.0, 1.0, 1.0, op * fx.stars_op.current);
            cr.arc(
                star.base_x + star.size / 2.0,
                star.base_y + star.size / 2.0,
                star.size / 2.0,
                0.0,
                2.0 * PI,
            );
            let _ = cr.fill();
        }
    }

    // 4. Sun rays (`:183-250`), centred on the (animated) celestial body.
    if fx.rays_op.current > 0.001 {
        let cx = fx.body_x.current + 10.0;
        let cy = fx.body_y.current + 10.0;
        for (idx, ray) in fx.rays.iter().enumerate() {
            let angle = idx as f64 * 45.0 * PI / 180.0;
            let phase = (fx.anim_clock % ray.pulse_speed) / ray.pulse_speed;
            let pulse = if phase < 0.5 {
                let u = ease_in_out_sine(phase * 2.0);
                1.0 + (0.5 - 1.0) * u
            } else {
                let u = ease_in_out_sine((phase - 0.5) * 2.0);
                0.5 + (1.0 - 0.5) * u
            };
            let alpha = pulse * fx.rays_op.current;
            let _ = cr.save();
            cr.translate(cx + angle.cos() * 15.0, cy + angle.sin() * 15.0 + 1.0);
            cr.rotate(angle);
            let grad = gtk4::cairo::LinearGradient::new(0.0, 0.0, ray.length, 0.0);
            grad.add_color_stop_rgba(0.0, 1.0, 0.95, 0.7, 0.9 * alpha);
            grad.add_color_stop_rgba(1.0, 1.0, 0.95, 0.7, 0.0);
            let _ = cr.set_source(&grad);
            cr.rectangle(0.0, -1.0, ray.length, 2.0);
            let _ = cr.fill();
            let _ = cr.restore();
        }
    }

    // 5. Clouds (`:256-418`).
    let clouds_visible = matches!(
        effect,
        "clouds" | "rain" | "drizzle" | "snow" | "thunderstorm"
    );
    if clouds_visible {
        let stormy = matches!(effect, "rain" | "thunderstorm" | "drizzle");
        let (dark, light) = if view.blend_night > 0.5 {
            ((0.2, 0.2, 0.25), (0.3, 0.3, 0.35))
        } else if view.blend_evening > 0.3 {
            ((0.35, 0.3, 0.35), (0.45, 0.4, 0.45))
        } else if stormy {
            ((0.4, 0.42, 0.45), (0.5, 0.52, 0.55))
        } else {
            ((0.85, 0.87, 0.9), (0.92, 0.94, 0.96))
        };
        let clouds_opacity = if effect == "clouds" {
            view.weather_intensity
        } else {
            0.8
        };
        // Background layer (`:279-344`).
        for cloud in &fx.bg_clouds {
            let fade = ease_in_out_quad((cloud.fade_t / cloud.fade_dur).min(1.0))
                * cloud.fade_target
                * clouds_opacity;
            // Centre puff: 0.8w×0.6h centred, dark alpha 0.5.
            fill_rounded_rect(
                cr,
                cloud.x + cloud.w * 0.1,
                cloud.y + cloud.h * 0.2,
                cloud.w * 0.8,
                cloud.h * 0.6,
                cloud.h * 0.3,
                (dark.0, dark.1, dark.2, cloud.dark_alpha * fade),
            );
            // Left puff: 0.4w×0.5h at (0.1w, 0.2h), light alpha 0.4.
            fill_rounded_rect(
                cr,
                cloud.x + cloud.w * 0.1,
                cloud.y + cloud.h * 0.2,
                cloud.w * 0.4,
                cloud.h * 0.5,
                cloud.h * 0.25,
                (light.0, light.1, light.2, cloud.light_alpha * fade),
            );
            // Right puff: 0.45w×0.55h at (0.5w, 0.15h), light alpha 0.4.
            fill_rounded_rect(
                cr,
                cloud.x + cloud.w * 0.5,
                cloud.y + cloud.h * 0.15,
                cloud.w * 0.45,
                cloud.h * 0.55,
                cloud.h * 0.275,
                (light.0, light.1, light.2, cloud.light_alpha * fade),
            );
        }
        // Foreground layer (`:351-416`).
        for cloud in &fx.fg_clouds {
            let fade = ease_in_out_quad((cloud.fade_t / cloud.fade_dur).min(1.0))
                * cloud.fade_target
                * clouds_opacity;
            fill_rounded_rect(
                cr,
                cloud.x + cloud.w * 0.15,
                cloud.y + cloud.h * 0.15,
                cloud.w * 0.7,
                cloud.h * 0.7,
                cloud.h * 0.35,
                (dark.0, dark.1, dark.2, cloud.dark_alpha * fade),
            );
            fill_rounded_rect(
                cr,
                cloud.x + cloud.w * 0.05,
                cloud.y + cloud.h * 0.25,
                cloud.w * 0.35,
                cloud.h * 0.5,
                cloud.h * 0.25,
                (light.0, light.1, light.2, cloud.light_alpha * fade),
            );
            fill_rounded_rect(
                cr,
                cloud.x + cloud.w * 0.55,
                cloud.y + cloud.h * 0.2,
                cloud.w * 0.4,
                cloud.h * 0.55,
                cloud.h * 0.275,
                (light.0, light.1, light.2, cloud.light_alpha * fade),
            );
        }
    }

    // 6. Fog (`:420-477`).
    if effect == "fog" {
        let grad = gtk4::cairo::LinearGradient::new(0.0, 0.0, 0.0, h);
        grad.add_color_stop_rgba(0.0, 1.0, 1.0, 1.0, 0.1);
        grad.add_color_stop_rgba(0.5, 1.0, 1.0, 1.0, 0.3);
        grad.add_color_stop_rgba(1.0, 1.0, 1.0, 1.0, 0.4);
        let _ = cr.set_source(&grad);
        let _ = cr.paint_with_alpha(view.weather_intensity * 0.5);
        // Wisps (`:443-475`).
        let wisp_w = w * 1.5;
        for idx in 0..4usize {
            let wisp_h = 25.0 + idx as f64 * 5.0;
            let y = idx as f64 * (h / 4.0);
            let xd = 8000.0 + idx as f64 * 2000.0;
            let u = ease_in_out_sine((fx.anim_clock % xd) / xd);
            let x = -wisp_w / 2.0 + (wisp_w / 2.0) * u;
            let od = 4000.0 + idx as f64 * 1000.0;
            let op = 0.1 + 0.15 * ease_in_out_sine((fx.anim_clock % od) / od);
            fill_rounded_rect(
                cr,
                x,
                y,
                wisp_w,
                wisp_h,
                wisp_h / 2.0,
                (1.0, 1.0, 1.0, 0.15 * op),
            );
        }
    }

    // 7. Rain (`:479-543`).
    if matches!(effect, "rain" | "drizzle") {
        for drop in &fx.rain {
            let _ = cr.save();
            cr.translate(drop.x + drop.w / 2.0, drop.y + drop.h / 2.0);
            cr.rotate(-15.0f64.to_radians());
            fill_rounded_rect(
                cr,
                -drop.w / 2.0,
                -drop.h / 2.0,
                drop.w,
                drop.h,
                1.0,
                (0.7, 0.85, 1.0, drop.alpha),
            );
            let _ = cr.restore();
        }
    }

    // 8. Snow (`:545-604`).
    if effect == "snow" {
        for flake in &fx.snow {
            cr.set_source_rgba(1.0, 1.0, 1.0, flake.alpha);
            cr.arc(
                flake.x + flake.size / 2.0,
                flake.y + flake.size / 2.0,
                flake.size / 2.0,
                0.0,
                2.0 * PI,
            );
            let _ = cr.fill();
        }
    }

    // 9. Thunderstorm (`:606-714`).
    if effect == "thunderstorm" {
        for drop in &fx.storm {
            let _ = cr.save();
            cr.translate(drop.x + drop.w / 2.0, drop.y + drop.h / 2.0);
            cr.rotate(-20.0f64.to_radians());
            fill_rounded_rect(
                cr,
                -drop.w / 2.0,
                -drop.h / 2.0,
                drop.w,
                drop.h,
                1.0,
                (0.7, 0.85, 1.0, drop.alpha),
            );
            let _ = cr.restore();
        }
        let flash = fx.lightning_opacity();
        if flash > 0.001 {
            cr.set_source_rgba(1.0, 1.0, 0.9, 0.8 * flash);
            let _ = cr.paint();
        }
    }

    // 10. Sun/moon arc (`:720-788`).
    let rx = (w - 40.0) / 2.0;
    let cx = w / 2.0;
    let cy = h - 12.0;
    let arc_alpha = if view.is_day { 0.7 } else { 0.4 };
    let grad = gtk4::cairo::LinearGradient::new(cx - rx, cy, cx + rx, cy);
    grad.add_color_stop_rgba(0.0, 1.0, 1.0, 1.0, 0.0);
    grad.add_color_stop_rgba(0.5, 1.0, 1.0, 1.0, arc_alpha);
    grad.add_color_stop_rgba(1.0, 1.0, 1.0, 1.0, 0.0);
    let _ = cr.set_source(&grad);
    cr.set_line_width(20.0);
    cr.set_line_cap(gtk4::cairo::LineCap::Round);
    cr.new_sub_path();
    let steps = 60;
    for i in 0..=steps {
        let t = i as f64 / steps as f64;
        let (x, y) = celestial_arc_center(t, w, h);
        if i == 0 {
            cr.move_to(x, y);
        } else {
            cr.line_to(x, y);
        }
    }
    let _ = cr.stroke();

    // 11. Celestial body (`:790-858`) at the animated position.
    let bx = fx.body_x.current;
    let by = fx.body_y.current;
    let bcx = bx + 10.0;
    let bcy = by + 10.0;
    // Outer glow (z −1): +12 → r16, 3px border.
    cr.set_line_width(3.0);
    if view.is_day {
        cr.set_source_rgba(1.0, 0.95, 0.7, 0.4);
    } else {
        cr.set_source_rgba(1.0, 1.0, 1.0, 0.2);
    }
    cr.arc(bcx, bcy, 14.5, 0.0, 2.0 * PI);
    let _ = cr.stroke();
    // Inner glow (z −1): +6 → r13, 2px border.
    cr.set_line_width(2.0);
    if view.is_day {
        cr.set_source_rgba(1.0, 0.95, 0.7, 0.6);
    } else {
        cr.set_source_rgba(1.0, 1.0, 1.0, 0.3);
    }
    cr.arc(bcx, bcy, 12.0, 0.0, 2.0 * PI);
    let _ = cr.stroke();
    // Body: 20×20 circle with a vertical 3-stop gradient.
    let body_grad = gtk4::cairo::LinearGradient::new(bcx, bcy - 10.0, bcx, bcy + 10.0);
    if view.is_day {
        body_grad.add_color_stop_rgb(0.0, 1.0, 0.976, 0.769); // #FFF9C4
        body_grad.add_color_stop_rgb(0.5, 1.0, 0.878, 0.510); // #FFE082
        body_grad.add_color_stop_rgb(1.0, 1.0, 0.718, 0.302); // #FFB74D
    } else {
        body_grad.add_color_stop_rgb(0.0, 1.0, 1.0, 1.0); // #FFFFFF
        body_grad.add_color_stop_rgb(0.5, 0.910, 0.910, 0.910); // #E8E8E8
        body_grad.add_color_stop_rgb(1.0, 0.753, 0.753, 0.753); // #C0C0C0
    }
    let _ = cr.set_source(&body_grad);
    cr.arc(bcx, bcy, 10.0, 0.0, 2.0 * PI);
    let _ = cr.fill();
}

fn draw_debug_toggle(cr: &gtk4::cairo::Context, w: f64, h: f64, fx: &WeatherFx) {
    let op = fx.debug_op.current;
    if op <= 0.001 {
        return;
    }
    let color = if fx.view.debug_mode {
        let pal = ThemePalette::load();
        let token = pal.sr_item("overprimary");
        parse_token_rgb(&token)
    } else {
        (
            0x55 as f64 / 255.0,
            0x55 as f64 / 255.0,
            0x55 as f64 / 255.0,
        )
    };
    cr.set_source_rgba(color.0, color.1, color.2, op);
    cr.arc(w / 2.0, h / 2.0, 10.0, 0.0, 2.0 * PI);
    let _ = cr.fill();
}

#[cfg(test)]
mod bug5_tests {
    use super::*;

    #[test]
    fn celestial_arc_center_stays_on_ellipse() {
        let w = 300.0;
        let h = 140.0;
        let rx = (w - 40.0) / 2.0;
        let ry = 70.0f64.min(h * 0.5);
        let cx = w / 2.0;
        let cy = h - 12.0;

        for t in [0.0, 0.15, 0.5, 0.69, 0.85, 1.0] {
            let (x, y) = celestial_arc_center(t, w, h);
            let norm = ((x - cx) / rx).powi(2) + ((y - cy) / ry).powi(2);
            assert!(
                (norm - 1.0).abs() < 1e-9,
                "t={t} fell off ellipse: norm={norm}"
            );
            assert!(y <= cy + 1e-9);
        }

        // Noon (t = 0.5) must be at the exact peak.
        let (nx, ny) = celestial_arc_center(0.5, w, h);
        assert!((nx - cx).abs() < 1e-9);
        assert!((ny - (cy - ry)).abs() < 1e-9);

        // Body draw position adds +10 to recover the exact arc center.
        let (bx, by) = celestial_position(0.69, w, h);
        let (ax, ay) = celestial_arc_center(0.69, w, h);
        assert!(((bx + 10.0) - ax).abs() < 1e-9);
        assert!(((by + 10.0) - ay).abs() < 1e-9);
    }

    #[test]
    fn weather_day_night_and_sun_progress_use_local_sunrise_sunset() {
        use crate::shared::weather::{
            WeatherServiceState, calculate_sun_progress, is_local_daytime,
            weather_code_emoji_for_time,
        };

        let mut st = WeatherServiceState {
            sunrise: "07:02".to_owned(),
            sunset: "18:02".to_owned(),
            weather_code: 0,
            weather_symbol: "☀️".to_owned(),
            ..Default::default()
        };

        // Morning (08:00)
        st.calculate_sun_position_at(8.0);
        assert!(st.effective_is_day());
        let p_morn = st.effective_sun_progress();
        assert!(p_morn > 0.05 && p_morn < 0.2);

        // Solar noon (12:32)
        st.calculate_sun_position_at(12.0 + 32.0 / 60.0);
        assert!(st.effective_is_day());
        let p_noon = st.effective_sun_progress();
        assert!((p_noon - 0.5).abs() < 0.02);

        // Afternoon (14:38) — just past peak, NOT near right edge
        st.calculate_sun_position_at(14.0 + 38.0 / 60.0);
        assert!(st.effective_is_day());
        let p_aft = st.effective_sun_progress();
        assert!(p_aft > 0.65 && p_aft < 0.72);
        assert_eq!(st.effective_weather_symbol(), "☀️");

        // Night (22:30) — moon, NOT sun
        st.calculate_sun_position_at(22.5);
        assert!(!st.effective_is_day());
        assert_eq!(st.effective_weather_symbol(), "🌙");
        assert_eq!(weather_code_emoji_for_time(0, false), "🌙");
        let p_night = calculate_sun_progress(22.5, 7.0 + 2.0 / 60.0, 18.0 + 2.0 / 60.0);
        assert!(p_night > 0.2 && p_night < 0.5);
        assert!(!is_local_daytime(22.5, 7.0 + 2.0 / 60.0, 18.0 + 2.0 / 60.0));
    }
}

/// Resolve a theme token (`srItem("overprimary")` output — already a
/// resolved color string, normally `#rrggbb`) to RGB.
fn parse_token_rgb(token: &str) -> (f64, f64, f64) {
    if token.starts_with('#') && token.len() >= 7 {
        hex_rgb(token)
    } else {
        (1.0, 1.0, 1.0)
    }
}

// ── Tests ─────────────────────────────────────────────────────────────────

#[cfg(test)]
#[path = "../../../test/surfaces/bar/weather_widget/tests.rs"]
mod tests;
