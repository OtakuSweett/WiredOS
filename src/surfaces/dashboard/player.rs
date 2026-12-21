use super::*;

/// Shared artwork buffers for the FullPlayer background/disc layers
/// `hasArtwork || wallpaperPath !== ""` — it decides whether the background
/// layers render and whether the cover-disc placeholder shows.
#[derive(Default)]
pub struct PlayerArt {
    pub cover: Option<Pixbuf>,
    pub blur: Option<Pixbuf>,
    /// down to keep memory bounded — documented deviation).
    pub full: Option<Pixbuf>,
    pub has_source: bool,
}

/// `rotateAnim` (360° per 8000 ms while playing and visible) plus the
/// `springAnim` snap to the nearest rest position (0/360) when playback stops.
/// with an exponential glide (documented deviation).
#[derive(Default)]
pub struct PlayerRotation {
    pub angle: f64,
    pub last_ms: i64,
    pub snap_target: Option<f64>,
}

/// target box, centred, with the optional alpha.
pub fn draw_aspect_fill(
    cr: &gtk4::cairo::Context,
    pb: &Pixbuf,
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    alpha: f64,
) {
    let iw = f64::from(pb.width());
    let ih = f64::from(pb.height());
    if iw <= 0.0 || ih <= 0.0 || w <= 0.0 || h <= 0.0 {
        return;
    }
    let scale = (w / iw).max(h / ih);
    let dw = iw * scale;
    let dh = ih * scale;
    cr.save().ok();
    cr.translate(x + (w - dw) / 2.0, y + (h - dh) / 2.0);
    cr.scale(scale, scale);
    cr.set_source_pixbuf(pb, 0.0, 0.0);
    let _ = cr.paint_with_alpha(alpha);
    let _ = cr.restore();
}

/// Rounded-rectangle path (used for the player-radius scrim and the
/// full-art inner-area mask clip).
pub fn rounded_rect_path(cr: &gtk4::cairo::Context, x: f64, y: f64, w: f64, h: f64, r: f64) {
    let r = r.clamp(0.0, w.min(h) / 2.0);
    cr.new_sub_path();
    cr.arc(x + w - r, y + r, r, -std::f64::consts::FRAC_PI_2, 0.0);
    cr.arc(x + w - r, y + h - r, r, 0.0, std::f64::consts::FRAC_PI_2);
    cr.arc(
        x + r,
        y + h - r,
        r,
        std::f64::consts::FRAC_PI_2,
        std::f64::consts::PI,
    );
    cr.arc(
        x + r,
        y + r,
        r,
        std::f64::consts::PI,
        1.5 * std::f64::consts::PI,
    );
    cr.close_path();
}

/// canvas): `width = disc × 0.6`, height 20, centred; amp = lineWidth 2 ×
/// amplitudeMultiplier 2; freq 2; phase = `Date.now() / 400` (same formula,
pub fn draw_player_placeholder_wave(
    cr: &gtk4::cairo::Context,
    cx: f64,
    cy: f64,
    phase: f64,
    rgb: (f64, f64, f64),
) {
    let full_length = 128.0 * 0.6;
    let amp = 2.0 * 2.0;
    let freq = 2.0;
    let line_width = 2.0;
    let left = cx - full_length / 2.0;
    cr.set_source_rgb(rgb.0, rgb.1, rgb.2);
    cr.set_line_width(line_width);
    cr.set_line_cap(gtk4::cairo::LineCap::Round);
    let mut first = true;
    let mut x = line_width / 2.0;
    while x <= full_length - line_width / 2.0 {
        let wave_y = cy + amp * (freq * 2.0 * std::f64::consts::PI * x / full_length + phase).sin();
        if first {
            cr.move_to(left + x, wave_y);
            first = false;
        } else {
            cr.line_to(left + x, wave_y);
        }
        x += 1.0;
    }
    let _ = cr.stroke();
}

/// (minute/second zero-padded).
pub fn format_player_time(seconds: f64) -> String {
    let total = seconds.floor() as i64;
    let hours = total.div_euclid(3600);
    let minutes = total.rem_euclid(3600) / 60;
    let secs = total.rem_euclid(60);
    if hours > 0 {
        format!("{hours}:{minutes:02}:{secs:02}")
    } else {
        format!("{minutes}:{secs:02}")
    }
}

#[cfg_attr(not(test), allow(dead_code))]
/// Resolves a GTK icon-theme icon name from `org.mpris.MediaPlayer2.DesktopEntry`,
/// `Identity`, or D-Bus bus name (`org.mpris.MediaPlayer2.<player>[.instance...]`).
/// Returns `None` when no real application icon exists (caller falls back to disc).
pub fn resolve_mpris_player_icon_name(
    desktop_entry: &str,
    identity: &str,
    dbus_name: &str,
    has_icon: impl Fn(&str) -> bool,
) -> Option<String> {
    let mut candidates: Vec<String> = Vec::new();
    let push_candidate = |list: &mut Vec<String>, raw: &str| {
        let trimmed = raw.trim().trim_end_matches(".desktop");
        if trimmed.is_empty() {
            return;
        }
        let lower = trimmed.to_lowercase();
        for c in [trimmed.to_string(), lower.clone(), lower.replace(' ', "-")] {
            if !c.is_empty() && !list.contains(&c) {
                list.push(c);
            }
        }
        if let Some(first_word) = lower.split_whitespace().next()
            && !first_word.is_empty()
            && !list.iter().any(|x| x == first_word)
        {
            list.push(first_word.to_string());
        }
    };

    push_candidate(&mut candidates, desktop_entry);
    push_candidate(&mut candidates, identity);
    if let Some(rest) = dbus_name.strip_prefix("org.mpris.MediaPlayer2.") {
        for part in rest.split('.') {
            if part.starts_with("instance") {
                continue;
            }
            push_candidate(&mut candidates, part);
        }
    }

    for cand in &candidates {
        if has_icon(cand) {
            return Some(cand.clone());
        }
    }

    let desktop_apps = crate::shared::app_search::scan_desktop_apps();
    for cand in &candidates {
        let guessed = crate::shared::app_search::guess_icon_with(&desktop_apps, cand, &has_icon);
        if !guessed.is_empty() && guessed != "image-missing" && has_icon(&guessed) {
            return Some(guessed);
        }
    }
    None
}

#[cfg_attr(not(test), allow(dead_code))]
pub fn player_icon_for(dbus_name: &str, identity: &str) -> &'static str {
    let d = dbus_name.to_lowercase();
    let i = identity.to_lowercase();
    if d.contains("spotify") || i.contains("spotify") {
        icons::SPOTIFY
    } else if d.contains("zen") || i.contains("zen") {
        icons::GLOBE
    } else if d.contains("chromium") || d.contains("chrome") {
        icons::CHROMIUM
    } else if d.contains("firefox") {
        icons::FIREFOX
    } else if d.contains("telegram") || i.contains("telegram") {
        icons::TELEGRAM
    } else {
        icons::PLAYER
    }
}

/// the rich text via `AutoText`).
pub fn read_real_hostname() -> String {
    if let Ok(h) = std::fs::read_to_string("/proc/sys/kernel/hostname") {
        let trimmed = h.trim();
        if !trimmed.is_empty() {
            return trimmed.to_string();
        }
    }
    if let Ok(h) = std::fs::read_to_string("/etc/hostname") {
        let trimmed = h.trim();
        if !trimmed.is_empty() {
            return trimmed.to_string();
        }
    }
    let mut buf = [0u8; 256];
    let rc = unsafe { libc::gethostname(buf.as_mut_ptr() as *mut libc::c_char, buf.len()) };
    if rc == 0 {
        let len = buf.iter().position(|&b| b == 0).unwrap_or(buf.len());
        let s = String::from_utf8_lossy(&buf[..len]).trim().to_string();
        if !s.is_empty() {
            return s;
        }
    }
    "localhost".to_string()
}

pub fn read_real_distro_name() -> String {
    if let Ok(os_rel) = std::fs::read_to_string("/etc/os-release") {
        for key in ["PRETTY_NAME=", "NAME="] {
            if let Some(val) = os_rel
                .lines()
                .find_map(|line| line.strip_prefix(key))
                .map(|v| v.trim().trim_matches('"').trim())
                .filter(|v| !v.is_empty())
            {
                return val.to_string();
            }
        }
    }
    "Linux".to_string()
}

pub fn sidebar_arch_color_hex(pal: &crate::theme::ThemePalette, active: bool) -> String {
    if active {
        pal.sr_item("primary")
    } else {
        pal.over_background.clone()
    }
}

/// Renders the native Arch Linux SVG logo (`wiredos-icon.svg` path, `256x256`
/// viewBox) centered inside `(w, h)` and colored with the active theme token.
pub fn draw_arch_logo_svg(cr: &gtk4::cairo::Context, w: f64, h: f64, rgb: (f64, f64, f64)) {
    let target = w.min(h) * 0.50;
    if target <= 1.0 {
        return;
    }
    let scale = target / 256.0;
    let dx = (w - target) * 0.5;
    let dy = (h - target) * 0.5;

    let _ = cr.save();
    cr.set_antialias(gtk4::cairo::Antialias::Best);
    cr.translate(dx, dy);
    cr.scale(scale, scale);
    cr.set_source_rgba(rgb.0, rgb.1, rgb.2, 1.0);
    cr.set_fill_rule(gtk4::cairo::FillRule::EvenOdd);

    // Exact path from `ui/assets/wiredos/wiredos-icon.svg` (256x256 viewBox).
    cr.new_path();
    cr.move_to(127.98, 12.07);
    cr.curve_to(117.664, 37.379, 111.437, 53.925, 99.949, 78.48);
    cr.curve_to(106.992, 85.9409, 115.64, 94.636, 129.683, 104.457);
    cr.curve_to(114.585, 98.25, 104.288, 92.012, 96.589, 85.539);
    cr.curve_to(81.886, 116.219, 58.847, 159.93, 12.097, 243.929);
    cr.curve_to(48.843, 222.71, 77.327, 209.636, 103.87, 204.64);
    cr.curve_to(102.7294, 199.7455, 102.0848, 194.445, 102.1278, 188.906);
    cr.line_to(102.170769, 187.7341);
    cr.curve_to(
        102.7528, 164.1831, 114.998769, 146.0891, 129.506769, 147.3161,
    );
    cr.curve_to(
        144.014769, 148.5427, 155.287769, 168.6321, 154.705769, 192.1831,
    );
    cr.curve_to(
        154.596389, 196.605, 154.096389, 200.8745, 153.225269, 204.8241,
    );
    cr.curve_to(
        179.483269, 209.9569, 207.663269, 223.0041, 243.909269, 243.9291,
    );
    cr.curve_to(
        236.760869, 230.7731, 230.382269, 218.9131, 224.288269, 207.6131,
    );
    cr.curve_to(
        214.694469, 200.1795, 204.683269, 190.4961, 184.265269, 180.0191,
    );
    cr.curve_to(
        198.300269, 183.6597, 208.347269, 187.8707, 216.179269, 192.5741,
    );
    cr.curve_to(
        154.238269, 77.2541, 149.222269, 61.9141, 127.980269, 12.0741,
    );
    cr.close_path();
    let _ = cr.fill();
    let _ = cr.restore();
}

pub fn media_glyph_markup(glyph: &str, px: i32) -> String {
    format!(
        "<span font_desc=\"{} {}\">{}</span>",
        icons::glyph_font(glyph),
        px,
        glyph
    )
}
