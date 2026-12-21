use super::*;

#[cfg_attr(not(test), allow(dead_code))]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NotchAnimBehaviorSample {
    pub scale: f64,
    pub opacity: f64,
    pub visible: bool,
}

#[cfg_attr(not(test), allow(dead_code))]
pub fn notch_behavior_targets(is_visible: bool) -> (f64, f64) {
    if is_visible { (1.0, 1.0) } else { (0.8, 0.0) }
}

#[cfg_attr(not(test), allow(dead_code))]
pub fn notch_behavior_sample(
    from_scale: f64,
    from_opacity: f64,
    to_scale: f64,
    to_opacity: f64,
    progress: f64,
) -> NotchAnimBehaviorSample {
    let ps = notch_out_back(progress, 1.2);
    let po = notch_out_quart(progress);
    let scale = from_scale + (to_scale - from_scale) * ps;
    let opacity = (from_opacity + (to_opacity - from_opacity) * po).clamp(0.0, 1.0);
    NotchAnimBehaviorSample {
        scale,
        opacity,
        visible: opacity > 0.0,
    }
}
