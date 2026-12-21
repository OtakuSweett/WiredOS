//! Wavy waveform and Phosphor icon Cairo drawing helpers.

#[inline]
pub fn wavy_line_y(
    x: f64,
    center_y: f64,
    line_width: f64,
    amplitude_multiplier: f64,
    frequency: f64,
    full_length: f64,
    phase: f64,
) -> f64 {
    let amp = line_width.max(0.5) * amplitude_multiplier.max(0.0);
    let omega = (2.0 * std::f64::consts::PI * frequency.max(0.0)) / full_length.max(1.0);
    center_y + (x * omega + phase).sin() * amp
}

#[allow(clippy::too_many_arguments)]
pub fn draw_wavy_wave_bar_with_width(
    cr: &gtk4::cairo::Context,
    origin_x: f64,
    cy: f64,
    fill_len: f64,
    full_len: f64,
    amp_mult: f64,
    freq: f64,
    phase: f64,
    line_width: f64,
    rgb: (f64, f64, f64),
) {
    if fill_len <= 0.5 {
        return;
    }
    let lw = line_width.max(0.5);
    let cap_pad = (lw * 0.5).max(0.25);
    let end_x = (fill_len - cap_pad).max(cap_pad);
    cr.set_source_rgba(rgb.0, rgb.1, rgb.2, 1.0);
    cr.set_line_width(lw);
    cr.set_line_cap(gtk4::cairo::LineCap::Round);
    cr.set_line_join(gtk4::cairo::LineJoin::Round);
    cr.move_to(
        origin_x + cap_pad,
        wavy_line_y(cap_pad, cy, lw, amp_mult, freq, full_len, phase),
    );
    let mut x = cap_pad + 1.0;
    while x < end_x {
        let y = wavy_line_y(x, cy, lw, amp_mult, freq, full_len, phase);
        cr.line_to(origin_x + x, y);
        x += 1.0;
    }
    cr.line_to(
        origin_x + end_x,
        wavy_line_y(end_x, cy, lw, amp_mult, freq, full_len, phase),
    );
    let _ = cr.stroke();
}

#[allow(clippy::too_many_arguments)]
pub fn draw_phosphor_icon(
    cr: &gtk4::cairo::Context,
    cx: f64,
    cy: f64,
    glyph: &str,
    size_px: f64,
    rotation_deg: f64,
    scale: f64,
    rgb: (f64, f64, f64),
) {
    let _ = cr.save();
    cr.translate(cx, cy);
    if rotation_deg.abs() > 1e-6 {
        cr.rotate(rotation_deg.to_radians());
    }
    if (scale - 1.0).abs() > 1e-6 {
        let s = scale.max(0.01);
        cr.scale(s, s);
    }
    cr.set_source_rgba(rgb.0, rgb.1, rgb.2, 1.0);
    // carry a `<font face='Symbols Nerd Font Mono'>` wrapper; everything else is
    cr.select_font_face(
        crate::shell::icons::glyph_font(glyph),
        gtk4::cairo::FontSlant::Normal,
        gtk4::cairo::FontWeight::Normal,
    );
    cr.set_font_size(size_px);
    if let Ok(ext) = cr.text_extents(glyph) {
        cr.move_to(
            -(ext.x_bearing() + ext.width() / 2.0),
            -(ext.y_bearing() + ext.height() / 2.0),
        );
        let _ = cr.show_text(glyph);
    }
    let _ = cr.restore();
}
