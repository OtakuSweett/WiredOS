//! Funciones puras 1:1 del lockscreen: easings (`out_expo`/`out_quint`/
//! `out_quad`/`in_out_quad`), reloj (`lockscreen_clock_parts`), shake de error
//! (`wrong_password_shake_offset`) y helpers del reproductor (`lock_player_*`).

use super::*;

pub fn lock_player_title(title: &str) -> String {
    if title.is_empty() {
        "No hay reproducción activa".to_string()
    } else {
        title.to_string()
    }
}

pub fn lock_player_mode_icon(shuffle: bool, loop_status: &str) -> &'static str {
    if shuffle {
        icons::SHUFFLE
    } else if loop_status == "Track" {
        icons::REPEAT_ONCE
    } else if loop_status == "Playlist" {
        icons::REPEAT
    } else {
        icons::SHUFFLE
    }
}

pub fn lock_player_mode_dim(
    shuffle: bool,
    shuffle_supported: bool,
    loop_supported: bool,
    loop_status: &str,
) -> bool {
    !(shuffle_supported || loop_supported)
        || (!shuffle && loop_status != "Track" && loop_status != "Playlist")
}

pub fn lock_player_icon(
    dbus_name: &str,
    desktop_entry: &str,
    identity: &str,
    include_zen: bool,
) -> &'static str {
    let dbus = dbus_name.to_lowercase();
    let desk = desktop_entry.to_lowercase();
    let ident = identity.to_lowercase();
    if dbus.contains("spotify") || desk.contains("spotify") || ident.contains("spotify") {
        icons::SPOTIFY
    } else if include_zen && (dbus.contains("zen") || desk.contains("zen") || ident.contains("zen"))
    {
        icons::GLOBE
    } else if dbus.contains("chromium")
        || dbus.contains("chrome")
        || desk.contains("chromium")
        || desk.contains("chrome")
    {
        icons::CHROMIUM
    } else if dbus.contains("firefox") || desk.contains("firefox") {
        icons::FIREFOX
    } else if dbus.contains("telegram") || desk.contains("telegram") || ident.contains("telegram") {
        icons::TELEGRAM
    } else {
        icons::PLAYER
    }
}

pub fn lock_player_slider_ratio(
    is_dragging: bool,
    drag_ratio: f64,
    position_us: i64,
    duration_us: i64,
) -> f64 {
    if is_dragging {
        drag_ratio.clamp(0.0, 1.0)
    } else if duration_us > 0 {
        (position_us.max(0) as f64 / duration_us as f64).clamp(0.0, 1.0)
    } else {
        0.0
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LockRingState {
    Idle,
    Authenticating,
    Error,
}

/// Determines the reactive accent ring state around the Lockscreen circular PFP.
pub fn lockscreen_ring_state(authenticating: bool, show_error: bool) -> LockRingState {
    if show_error {
        LockRingState::Error
    } else if authenticating {
        LockRingState::Authenticating
    } else {
        LockRingState::Idle
    }
}

/// Computes a staggered eased sub-progress (`0.0..=1.0`) for layered lockscreen
/// entry/exit animations (clock -> date pill -> unlock card -> media pill).
pub fn lockscreen_stagger_progress(global_prog: f64, delay: f64, span: f64) -> f64 {
    if span <= 0.0 {
        return if global_prog >= delay { 1.0 } else { 0.0 };
    }
    let norm = ((global_prog - delay) / span).clamp(0.0, 1.0);
    out_quint(norm)
}

pub fn lockscreen_clock_parts(hour24: u32, minute: u32, use_12h: bool) -> (String, String, String) {
    let min_str = format!("{:02}", minute % 60);
    if use_12h {
        let h12 = match hour24 % 12 {
            0 => 12,
            h => h,
        };
        let ap = if hour24 < 12 { "am" } else { "pm" };
        (h12.to_string(), min_str, ap.to_string())
    } else {
        (format!("{:02}", hour24 % 24), min_str, String::new())
    }
}

pub fn wrong_password_shake_offset(elapsed_ms: f64) -> f64 {
    if elapsed_ms <= 0.0 {
        0.0
    } else if elapsed_ms < 50.0 {
        10.0 * in_out_quad(elapsed_ms / 50.0)
    } else if elapsed_ms < 150.0 {
        10.0 - 20.0 * in_out_quad((elapsed_ms - 50.0) / 100.0)
    } else if elapsed_ms < 250.0 {
        -10.0 + 20.0 * in_out_quad((elapsed_ms - 150.0) / 100.0)
    } else if elapsed_ms < 300.0 {
        10.0 - 10.0 * in_out_quad((elapsed_ms - 250.0) / 50.0)
    } else {
        0.0
    }
}

pub fn out_expo(t: f64) -> f64 {
    let t = t.clamp(0.0, 1.0);
    if t >= 1.0 {
        1.0
    } else if t <= 0.0 {
        0.0
    } else {
        1.0 - 2.0_f64.powf(-10.0 * t)
    }
}

pub fn out_quint(t: f64) -> f64 {
    let t = t.clamp(0.0, 1.0);
    1.0 - (1.0 - t).powi(5)
}

fn in_out_quad(t: f64) -> f64 {
    let t = t.clamp(0.0, 1.0);
    if t < 0.5 {
        2.0 * t * t
    } else {
        1.0 - (-2.0 * t + 2.0).powi(2) / 2.0
    }
}
