//! Control slider de la barra — geometría compartida y estado de fila

use super::*;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ControlSliderGeometry {
    pub handle_x: f64,
    pub handle_w: f64,
    pub handle_h: f64,
    pub handle_radius: f64,
    pub track_radius: f64,
    pub fill_end: f64,
    pub bg_start: f64,
}

pub fn control_slider_value_at(mouse_x: f64, width: f64) -> f64 {
    if !mouse_x.is_finite() || !width.is_finite() || width <= 0.0 {
        return 0.0;
    }
    (mouse_x / width).clamp(0.0, 1.0)
}

pub fn control_slider_wheel_step(current: f64, delta_y: f64) -> Option<f64> {
    if !delta_y.is_finite() || delta_y.abs() <= f64::EPSILON {
        return None;
    }
    let next = if delta_y < 0.0 {
        (current + 0.05).min(1.0)
    } else {
        (current - 0.05).max(0.0)
    };
    Some(next)
}

pub fn control_slider_tooltip_text(value: f64) -> String {
    format!("{}%", (value.clamp(0.0, 1.0) * 100.0).round() as i32)
}

pub fn compute_control_slider_geometry(
    width: f64,
    animated_progress: f64,
    handle_w: f64,
    handle_h: f64,
    radius_p0: f64,
) -> ControlSliderGeometry {
    let w = width.max(0.0);
    let progress = animated_progress.clamp(0.0, 1.0);
    let hw = handle_w.max(1.0);
    let hh = handle_h.max(1.0);
    let handle_cx = w * progress;
    let handle_x = handle_cx - hw / 2.0;
    let fill_end = (handle_x - 4.0).clamp(0.0, w);
    let bg_start = (handle_x + hw + 4.0).clamp(0.0, w);
    ControlSliderGeometry {
        handle_x,
        handle_w: hw,
        handle_h: hh,
        handle_radius: radius_p0.max(0.0).min(hw / 2.0),
        track_radius: (radius_p0.max(0.0) / 4.0).min(2.0),
        fill_end,
        bg_start,
    }
}

pub(super) struct ControlSliderRowState {
    pub(super) icon: String,
    pub(super) slider_value: f64,
    pub(super) progress_color: Option<String>,
    pub(super) wavy: bool,
    pub(super) wavy_amplitude: AnimTrack,
    pub(super) wavy_frequency: AnimTrack,
    pub(super) animated_progress: AnimTrack,
    pub(super) icon_rotation: AnimTrack,
    pub(super) icon_scale: AnimTrack,
    pub(super) handle_w: AnimTrack,
    pub(super) handle_h: AnimTrack,
    pub(super) icon_hover_t: AnimTrack,
    pub(super) pressed: bool,
    pub(super) drag_start_x: f64,
    pub(super) wave_phase: f64,
    pub(super) last_tick_us: Option<i64>,
    pub(super) tick_active: bool,
    pub(super) tip_pop: gtk4::Popover,
    pub(super) tip_label: Label,
    pub(super) on_value_changed: Option<Rc<dyn Fn(f64)>>,
    pub(super) on_icon_clicked: Option<Rc<dyn Fn()>>,
    pub(super) tooltip_formatter: Option<Rc<dyn Fn(f64) -> String>>,
}

impl ControlSliderRowState {
    pub(super) fn needs_animation(&self) -> bool {
        self.wavy_amplitude.active
            || self.wavy_frequency.active
            || self.animated_progress.active
            || self.icon_rotation.active
            || self.icon_scale.active
            || self.handle_w.active
            || self.handle_h.active
            || self.icon_hover_t.active
            || (self.wavy && self.wavy_amplitude.current > 0.001)
    }

    pub(super) fn update_tooltip(&self, slider_w: f64) {
        // is the StyledSlider percentage format.
        let text = match &self.tooltip_formatter {
            Some(f) => f(self.slider_value),
            None => control_slider_tooltip_text(self.slider_value),
        };
        self.tip_label.set_text(&text);
        let cx =
            (slider_w.max(1.0) * self.animated_progress.current.clamp(0.0, 1.0)).round() as i32;
        self.tip_pop
            .set_pointing_to(Some(&gtk4::gdk::Rectangle::new(cx, 6, 1, 1)));
    }
}
