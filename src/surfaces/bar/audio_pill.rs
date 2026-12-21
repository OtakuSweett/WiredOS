//! Audio pills de la barra — helpers puros (iconos de volumen/micro,
//! parámetros de onda wavy, dimensiones, alpha de hover, step de rueda),
//! tipos `AudioPillKind`/`AudioPillState` y lógica de expansión. Port 1:1

use super::*;

pub fn volume_slider_icon(volume: f64, muted: bool) -> &'static str {
    if muted {
        icons::SPEAKER_SLASH
    } else if volume < 0.01 {
        icons::SPEAKER_X
    } else if volume < 0.19 {
        icons::SPEAKER_NONE
    } else if volume < 0.49 {
        icons::SPEAKER_LOW
    } else {
        icons::SPEAKER_HIGH
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn draw_wavy_wave_bar(
    cr: &gtk4::cairo::Context,
    origin_x: f64,
    cy: f64,
    fill_len: f64,
    full_len: f64,
    amp_mult: f64,
    freq: f64,
    phase: f64,
    rgb: (f64, f64, f64),
) {
    crate::components::draw_wavy_wave_bar_with_width(
        cr, origin_x, cy, fill_len, full_len, amp_mult, freq, phase, 4.0, rgb,
    );
}

pub fn mic_slider_icon(muted: bool) -> &'static str {
    if muted { icons::MIC_SLASH } else { icons::MIC }
}

pub fn audio_wavy_amplitude(volume: f64, muted: bool) -> f64 {
    if muted {
        0.5
    } else {
        1.5 * volume.clamp(0.0, 1.0)
    }
}

pub fn audio_wavy_frequency(volume: f64, muted: bool) -> f64 {
    if muted {
        1.0
    } else {
        8.0 * volume.clamp(0.0, 1.0)
    }
}

pub fn brightness_icon_rotation(brightness: f64) -> f64 {
    brightness.clamp(0.0, 1.0) * 180.0
}

pub fn brightness_icon_scale(brightness: f64) -> f64 {
    0.8 + brightness.clamp(0.0, 1.0) * 0.2
}

#[cfg_attr(not(test), allow(dead_code))]
pub fn compute_audio_pill_dimensions(expanded: bool, is_vertical: bool) -> (i32, i32) {
    if !expanded {
        (36, 36)
    } else if is_vertical {
        (36, 150)
    } else {
        (150, 36)
    }
}

#[cfg_attr(not(test), allow(dead_code))]
pub fn audio_pill_hover_alpha(hovered: bool, expanded: bool) -> f64 {
    if hovered && !expanded { 0.25 } else { 0.0 }
}

#[cfg_attr(not(test), allow(dead_code))]
pub fn audio_pill_wheel_step(current: f64, delta_y: f64, expanded: bool) -> Option<f64> {
    if !expanded || !delta_y.is_finite() || delta_y.abs() <= f64::EPSILON {
        return None;
    }
    Some(if delta_y < 0.0 {
        (current + 0.1).min(1.0)
    } else {
        (current - 0.1).max(0.0)
    })
}

#[cfg_attr(not(test), allow(dead_code))]
pub fn audio_pill_wave_params(visible: bool, value: f64, muted: bool) -> (f64, f64) {
    if !visible {
        (0.0, 0.0)
    } else {
        (
            audio_wavy_amplitude(value, muted),
            audio_wavy_frequency(value, muted),
        )
    }
}

#[cfg_attr(not(test), allow(dead_code))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AudioPillKind {
    Microphone,
    Volume,
}

#[cfg_attr(not(test), allow(dead_code))]
pub fn audio_pill_is_expanded(
    kind: AudioPillKind,
    expanded: bool,
    dragging: bool,
    external_change: bool,
) -> bool {
    expanded || dragging || (kind == AudioPillKind::Volume && external_change)
}
