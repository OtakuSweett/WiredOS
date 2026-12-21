//! port 1:1): highlight deslizante, estado y widget pill
//! comportamiento.

#[cfg_attr(not(test), allow(dead_code))]
pub fn power_profile_highlight_offset(index: usize) -> f64 {
    2.0 + (index as f64) * 34.0
}
