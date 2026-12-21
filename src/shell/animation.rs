//! Shared motion settings for GTK surfaces.
//!

use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

static GAME_MODE_ACTIVE: AtomicBool = AtomicBool::new(false);
/// duraciones de animación del shell (libera GPU/CPU ante inferencia local).
static AI_MODE_ACTIVE: AtomicBool = AtomicBool::new(false);
static DURATION_MS: OnceLock<AtomicU32> = OnceLock::new();

pub fn set_game_mode(enabled: bool) {
    GAME_MODE_ACTIVE.store(enabled, Ordering::Relaxed);
}

pub fn set_ai_mode(enabled: bool) {
    AI_MODE_ACTIVE.store(enabled, Ordering::Relaxed);
}

/// Removes a GLib source only if it is still attached to the default main context,
/// preventing `glib::SourceId::remove` panics when a one-shot timer already fired.
pub fn safe_remove_source(id: gtk4::glib::SourceId) {
    if gtk4::glib::MainContext::default()
        .find_source_by_id(&id)
        .is_some()
    {
        id.remove();
    }
}

pub fn refresh_settings() {
    let duration = read_duration();
    DURATION_MS
        .get_or_init(|| AtomicU32::new(duration))
        .store(duration, Ordering::Relaxed);
}

fn read_duration() -> u32 {
    let config_home = std::env::var_os("XDG_CONFIG_HOME")
        .map(std::path::PathBuf::from)
        .or_else(|| {
            std::env::var_os("HOME").map(|home| std::path::PathBuf::from(home).join(".config"))
        })
        .unwrap_or_else(|| std::path::PathBuf::from("/tmp"));
    std::fs::read_to_string(config_home.join("wiredos/config/theme.json"))
        .ok()
        .and_then(|raw| serde_json::from_str::<serde_json::Value>(&raw).ok())
        .and_then(|value| {
            value
                .get("animDuration")
                .and_then(serde_json::Value::as_u64)
        })
        .map(|duration| duration.min(1000) as u32)
        .unwrap_or(300)
}

#[derive(Clone, Copy, Debug)]
pub struct Motion {
    pub duration_ms: u32,
}

impl Motion {
    pub fn load() -> Self {
        let configured_duration = DURATION_MS
            .get_or_init(|| AtomicU32::new(read_duration()))
            .load(Ordering::Relaxed);
        let duration_ms =
            if GAME_MODE_ACTIVE.load(Ordering::Relaxed) || AI_MODE_ACTIVE.load(Ordering::Relaxed) {
                0
            } else {
                configured_duration
            };
        Motion { duration_ms }
    }

    pub fn duration(self, scale: f64) -> u32 {
        (self.duration_ms as f64 * scale.clamp(0.0, 2.0)).round() as u32
    }

    /// Cubic ease-out: reaches the target smoothly without overshoot.
    pub fn ease_out(t: f64) -> f64 {
        let t = t.clamp(0.0, 1.0);
        1.0 - (1.0 - t).powi(3)
    }

    /// Quadratic ease-out (`Easing.OutQuad`).
    pub fn ease_out_quad(t: f64) -> f64 {
        let t = t.clamp(0.0, 1.0);
        1.0 - (1.0 - t).powi(2)
    }

    /// Back ease-out (`Easing.OutBack`) with configurable overshoot.
    pub fn ease_out_back(t: f64, overshoot: f64) -> f64 {
        let u = t.clamp(0.0, 1.0) - 1.0;
        1.0 + (overshoot + 1.0) * u.powi(3) + overshoot * u.powi(2)
    }

    /// Quartic ease-out (`Easing.OutQuart`).
    pub fn ease_out_quart(t: f64) -> f64 {
        let t = t.clamp(0.0, 1.0);
        1.0 - (1.0 - t).powi(4)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum EasingCurve {
    Linear,
    OutCubic,
    OutQuart,
    OutQuad,
    InOutQuad,
    OutBack(f64),
}

/// Reusable 1D animated scalar driven by GLib monotonic timestamps (`us`).
#[derive(Clone, Copy, Debug)]
pub struct AnimTrack {
    pub current: f64,
    pub from: f64,
    pub target: f64,
    pub start_us: i64,
    pub duration_us: f64,
    pub curve: EasingCurve,
    pub active: bool,
}

impl AnimTrack {
    pub fn new(initial: f64, curve: EasingCurve) -> Self {
        Self {
            current: initial,
            from: initial,
            target: initial,
            start_us: 0,
            duration_us: 0.0,
            curve,
            active: false,
        }
    }

    /// Retargets the animation. Returns `true` when frames need to be ticked.
    pub fn set_target(&mut self, target: f64, duration_ms: u32, now_us: i64) -> bool {
        if (self.target - target).abs() <= f64::EPSILON && !self.active {
            return false;
        }
        if duration_ms == 0 || (self.current - target).abs() <= 1e-6 {
            self.current = target;
            self.from = target;
            self.target = target;
            self.active = false;
            return false;
        }
        self.from = self.current;
        self.target = target;
        self.start_us = now_us;
        self.duration_us = f64::from(duration_ms) * 1000.0;
        self.active = true;
        true
    }

    /// Advances the interpolated scalar; returns `true` while still running.
    pub fn advance(&mut self, now_us: i64) -> bool {
        if !self.active {
            return false;
        }
        if self.duration_us <= 0.0 {
            self.current = self.target;
            self.active = false;
            return false;
        }
        let raw = ((now_us - self.start_us) as f64 / self.duration_us).clamp(0.0, 1.0);
        let eased = match self.curve {
            EasingCurve::Linear => raw,
            EasingCurve::OutCubic => Motion::ease_out(raw),
            EasingCurve::OutQuart => Motion::ease_out_quart(raw),
            EasingCurve::OutQuad => 1.0 - (1.0 - raw).powi(2),
            EasingCurve::OutBack(overshoot) => Motion::ease_out_back(raw, overshoot),
            EasingCurve::InOutQuad => {
                if raw < 0.5 {
                    2.0 * raw * raw
                } else {
                    1.0 - (-2.0 * raw + 2.0).powi(2) / 2.0
                }
            }
        };
        self.current = self.from + (self.target - self.from) * eased;
        if raw >= 1.0 {
            self.current = self.target;
            self.active = false;
        }
        self.active
    }
}

#[cfg(test)]
#[path = "../../test/animation/tests.rs"]
mod tests;
