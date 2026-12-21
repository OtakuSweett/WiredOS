//! Writes config files atomically via `std::fs` with zero external shell processes (`Command::new`).
use crate::shell::config::WiredConfig;
use crate::theme::{ThemePalette, parse_hex_rgb};
use std::fs;
use std::path::{Path, PathBuf};

/// Atomically writes `content` to `path`, creating parent directories as needed.
pub fn write_atomic_text(path: &Path, content: &str) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let tmp = path.with_file_name(format!(
        ".{}.tmp",
        path.file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("generated")
    ));
    fs::write(&tmp, content)?;
    fs::rename(tmp, path)
}

fn rgb_to_hsv(r: f64, g: f64, b: f64) -> (f64, f64, f64) {
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let d = max - min;
    let s = if max <= 1e-9 { 0.0 } else { d / max };
    let h = if d <= 1e-9 {
        0.0
    } else if (max - r).abs() <= 1e-9 {
        ((g - b) / d).rem_euclid(6.0) / 6.0
    } else if (max - g).abs() <= 1e-9 {
        ((b - r) / d + 2.0) / 6.0
    } else {
        ((r - g) / d + 4.0) / 6.0
    };
    (h, s, max)
}

fn hsv_to_rgb(h: f64, s: f64, v: f64) -> (f64, f64, f64) {
    let c = v * s;
    let hp = (h.rem_euclid(1.0)) * 6.0;
    let x = c * (1.0 - ((hp % 2.0) - 1.0).abs());
    let (r1, g1, b1) = match hp as i32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    let m = v - c;
    (
        (r1 + m).clamp(0.0, 1.0),
        (g1 + m).clamp(0.0, 1.0),
        (b1 + m).clamp(0.0, 1.0),
    )
}

/// Port of Qt's `Qt.lighter(color, factor)` (`QColor::lighter(factor * 100)`).
pub fn qt_lighter_rgb(hex: &str, factor: f64) -> (u8, u8, u8) {
    let (r, g, b) = parse_hex_rgb(hex);
    if !factor.is_finite() || factor <= 0.0 || (factor - 1.0).abs() <= 1e-9 {
        return (
            (r * 255.0).round() as u8,
            (g * 255.0).round() as u8,
            (b * 255.0).round() as u8,
        );
    }
    let (h, mut s, mut v) = rgb_to_hsv(r, g, b);
    v *= factor;
    if v > 1.0 {
        s = (s - (v - 1.0)).max(0.0);
        v = 1.0;
    }
    let (nr, ng, nb) = hsv_to_rgb(h, s, v);
    (
        (nr * 255.0).round() as u8,
        (ng * 255.0).round() as u8,
        (nb * 255.0).round() as u8,
    )
}

/// Port of Qt's `Qt.darker(color, factor)` (`QColor::darker(factor * 100)`).
pub fn qt_darker_rgb(hex: &str, factor: f64) -> (u8, u8, u8) {
    if !factor.is_finite() || factor <= 0.0 {
        return qt_lighter_rgb(hex, 1.0);
    }
    qt_lighter_rgb(hex, 1.0 / factor)
}

pub fn format_rgb_csv(rgb: (u8, u8, u8)) -> String {
    format!("{},{},{}", rgb.0, rgb.1, rgb.2)
}

pub fn hex_to_rgb_csv(hex: &str) -> String {
    format_rgb_csv(qt_lighter_rgb(hex, 1.0))
}

pub fn vesktop_theme_path() -> PathBuf {
    crate::shared::paths::home_dir().join(".config/vesktop/themes/wiredos.css")
}

pub fn render_discord_css(palette: &ThemePalette, font: &str, light_mode: bool) -> String {
    let font = if font.trim().is_empty() {
        "gg sans"
    } else {
        font.trim()
    };
    let accentcolor = hex_to_rgb_csv(&palette.primary);
    let accentcolor2 = hex_to_rgb_csv(&palette.secondary);
    let linkcolor = hex_to_rgb_csv(&palette.blue);
    let mentioncolor = hex_to_rgb_csv(&palette.yellow);

    let bg = &palette.background;
    let backgroundaccent = format_rgb_csv(if light_mode {
        qt_darker_rgb(bg, 1.05)
    } else {
        qt_lighter_rgb(bg, 1.66)
    });
    let backgroundprimary = hex_to_rgb_csv(bg);
    let backgroundsecondary = format_rgb_csv(qt_darker_rgb(bg, if light_mode { 1.1 } else { 1.5 }));
    let backgroundsecondaryalt =
        format_rgb_csv(qt_darker_rgb(bg, if light_mode { 1.15 } else { 2.0 }));
    let backgroundtertiary = format_rgb_csv(qt_darker_rgb(bg, if light_mode { 1.2 } else { 3.0 }));
    let backgroundfloating = if light_mode {
        format_rgb_csv(qt_darker_rgb(bg, 1.05))
    } else {
        "0,0,0".to_string()
    };

    let fg = &palette.over_background;
    let adjust_fg = |factor: f64| -> String {
        format_rgb_csv(if light_mode {
            qt_lighter_rgb(fg, factor)
        } else {
            qt_darker_rgb(fg, factor)
        })
    };
    let textbrightest = hex_to_rgb_csv(fg);
    let textbrighter = adjust_fg(1.15);
    let textbright = adjust_fg(1.38);
    let textdark = adjust_fg(1.82);
    let textdarker = adjust_fg(2.22);
    let textdarkest = adjust_fg(3.19);

    format!(
        "/**\n * @name WiredOS\n * @description A Discord recolor theme, generated with WiredOS.\n * @author Axenide\n * @version 1.0.0\n * @invite gHG9WHyNvH\n * @website https://axeni.de/wiredos\n * @source https://github.com/Axenide/WiredOS\n * @authorId 294856304969908224\n * @authorLink https://axeni.de\n*/ \n\n@import url('https://mwittrien.github.io/BetterDiscordAddons/Themes/DiscordRecolor/DiscordRecolor.css');\n\n:root {{\n  --accentcolor: {accentcolor};\n  --accentcolor2: {accentcolor2};\n  --linkcolor: {linkcolor};\n  --mentioncolor: {mentioncolor};\n  --textbrightest: {textbrightest};\n  --textbrighter: {textbrighter};\n  --textbright: {textbright};\n  --textdark: {textdark};\n  --textdarker: {textdarker};\n  --textdarkest: {textdarkest};\n  --font: {font}, gg sans;\n  --backgroundaccent: {backgroundaccent};\n  --backgroundprimary: {backgroundprimary};\n  --backgroundsecondary: {backgroundsecondary};\n  --backgroundsecondaryalt: {backgroundsecondaryalt};\n  --backgroundtertiary: {backgroundtertiary};\n  --backgroundfloating: {backgroundfloating};\n  --settingsicons: 1;\n}}\n\n/* Any custom CSS below here */ \n"
    )
}

pub fn generate_discord_to(
    palette: &ThemePalette,
    font: &str,
    light_mode: bool,
    path: &Path,
) -> std::io::Result<()> {
    let css = render_discord_css(palette, font, light_mode);
    write_atomic_text(path, &css)
}

pub fn format_js_number(val: f64) -> String {
    let clamped = val.clamp(0.0, 1.0);
    let clean = if clamped == 0.0 { 0.0 } else { clamped };
    format!("{clean}")
}

pub fn format_rgba_js(hex: &str, alpha: f64) -> String {
    let (r, g, b) = qt_lighter_rgb(hex, 1.0);
    format!("rgba({r}, {g}, {b}, {})", format_js_number(alpha))
}

/// Signals only processes owned by the current UID whose `/proc/<pid>/comm` matches `target_comm`.
pub fn signal_processes_by_comm(target_comm: &str, sig: libc::c_int) -> usize {
    use std::os::unix::fs::MetadataExt;
    let my_uid = unsafe { libc::getuid() };
    let Ok(entries) = fs::read_dir("/proc") else {
        return 0;
    };
    let mut signaled = 0;
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(name_str) = name.to_str() else {
            continue;
        };
        if !name_str.bytes().all(|b| b.is_ascii_digit()) {
            continue;
        }
        let Ok(pid) = name_str.parse::<libc::pid_t>() else {
            continue;
        };
        let proc_dir = entry.path();
        let Ok(meta) = fs::metadata(&proc_dir) else {
            continue;
        };
        if meta.uid() != my_uid {
            continue;
        }
        let Ok(comm) = fs::read_to_string(proc_dir.join("comm")) else {
            continue;
        };
        if comm.trim() == target_comm && unsafe { libc::kill(pid, sig) } == 0 {
            signaled += 1;
        }
    }
    signaled
}

/// `((r * 299 + g * 587 + b * 114) / 1000) < 128`.
pub fn is_dark_yuv(hex: &str) -> bool {
    let clean = hex.trim().trim_start_matches('#');
    if clean.len() < 6 {
        return true;
    }
    let (Ok(r), Ok(g), Ok(b)) = (
        u32::from_str_radix(&clean[0..2], 16),
        u32::from_str_radix(&clean[2..4], 16),
        u32::from_str_radix(&clean[4..6], 16),
    ) else {
        return true;
    };
    ((r * 299 + g * 587 + b * 114) as f64 / 1000.0) < 128.0
}

pub fn gtk3_css_path() -> PathBuf {
    crate::shared::paths::home_dir().join(".config/gtk-3.0/gtk.css")
}

pub fn gtk4_css_path() -> PathBuf {
    crate::shared::paths::home_dir().join(".config/gtk-4.0/gtk.css")
}

pub fn render_gtk_css(palette: &ThemePalette, bg_opacity: f64) -> (String, &'static str) {
    let color_scheme = if is_dark_yuv(&palette.background) {
        "prefer-dark"
    } else {
        "prefer-light"
    };
    let primary = &palette.primary;
    let on_primary = &palette.over_primary;
    let background = format_rgba_js(&palette.background, bg_opacity);
    let on_background = &palette.over_background;
    let surface = &palette.surface;
    let on_surface = &palette.over_surface;
    let surface_container = &palette.surface_container;

    let css = format!(
        "/* GTK Colors generated by WiredOS */\n\n\
@define-color accent_color {primary};\n\
@define-color accent_fg_color {on_primary};\n\
@define-color accent_bg_color {primary};\n\
@define-color window_bg_color {background};\n\
@define-color window_fg_color {on_background};\n\
@define-color headerbar_bg_color {background};\n\
@define-color headerbar_fg_color {on_background};\n\
@define-color popover_bg_color {surface};\n\
@define-color popover_fg_color {on_surface};\n\
@define-color view_bg_color {background};\n\
@define-color view_fg_color {on_background};\n\
@define-color card_bg_color {surface_container};\n\
@define-color card_fg_color {on_surface};\n\
@define-color sidebar_bg_color @window_bg_color;\n\
@define-color sidebar_fg_color @window_fg_color;\n\
@define-color sidebar_border_color @window_bg_color;\n\
@define-color sidebar_backdrop_color @window_bg_color;\n"
    );
    (css, color_scheme)
}

pub fn generate_gtk_to(
    palette: &ThemePalette,
    bg_opacity: f64,
    gtk3_path: &Path,
    gtk4_path: &Path,
    apply_gsettings: bool,
) -> std::io::Result<()> {
    use gtk4::gio;
    use gtk4::gio::prelude::SettingsExt;

    let (css, color_scheme) = render_gtk_css(palette, bg_opacity);
    write_atomic_text(gtk3_path, &css)?;
    write_atomic_text(gtk4_path, &css)?;

    if apply_gsettings {
        let has_schema = gio::SettingsSchemaSource::default()
            .and_then(|src| src.lookup("org.gnome.desktop.interface", true))
            .is_some();
        if has_schema {
            let settings = gio::Settings::new("org.gnome.desktop.interface");
            let _ = settings.set_string("gtk-theme", "");
            let _ = settings.set_string("gtk-theme", "adw-gtk3");
            let _ = settings.set_string("color-scheme", color_scheme);
            gio::Settings::sync();
        }
    }
    Ok(())
}

pub fn kitty_conf_path() -> PathBuf {
    crate::shared::paths::home_dir().join(".cache/wiredos/kitty.conf")
}

pub fn render_kitty_conf(palette: &ThemePalette, bg_opacity: f64) -> String {
    let bg_opacity_str = format_js_number(bg_opacity);
    format!(
        "cursor {cursor}\n\
cursor_text_color {cursor_text}\n\n\
foreground {foreground}\n\
background {background}\n\
background_opacity {bg_opacity_str}\n\
selection_foreground {selection_fg}\n\
selection_background {selection_bg}\n\
url_color {url_color}\n\n\
# black\n\
color0 {c0}\n\
color8 {c8}\n\n\
# red\n\
color1 {c1}\n\
color9 {c9}\n\n\
# green\n\
color2 {c2}\n\
color10 {c10}\n\n\
# yellow\n\
color3 {c3}\n\
color11 {c11}\n\n\
# blue\n\
color4 {c4}\n\
color12 {c12}\n\n\
# magenta\n\
color5 {c5}\n\
color13 {c13}\n\n\
# cyan\n\
color6 {c6}\n\
color14 {c14}\n\n\
# white\n\
color7 {c7}\n\
color15 {c15}\n",
        cursor = palette.over_surface,
        cursor_text = palette.over_surface_variant,
        foreground = palette.over_surface,
        background = palette.background,
        selection_fg = palette.over_secondary,
        selection_bg = palette.secondary_fixed_dim,
        url_color = palette.primary,
        c0 = palette.surface_container_low,
        c8 = palette.surface_bright,
        c1 = palette.red,
        c9 = palette.light_red,
        c2 = palette.green,
        c10 = palette.light_green,
        c3 = palette.yellow,
        c11 = palette.light_yellow,
        c4 = palette.primary,
        c12 = palette.light_blue,
        c5 = palette.magenta,
        c13 = palette.light_magenta,
        c6 = palette.cyan,
        c14 = palette.light_cyan,
        c7 = palette.outline,
        c15 = palette.over_surface,
    )
}

pub fn generate_kitty_to(
    palette: &ThemePalette,
    bg_opacity: f64,
    path: &Path,
    reload_live: bool,
) -> std::io::Result<()> {
    let conf = render_kitty_conf(palette, bg_opacity);
    write_atomic_text(path, &conf)?;
    if reload_live {
        let _ = signal_processes_by_comm("kitty", libc::SIGUSR1);
    }
    Ok(())
}

// ============================================================================
// ============================================================================

/// Returns the Lua module source ending in `return M` (no trailing newline — the
/// `lighten(...)` calls are emitted verbatim: NvChad/Neovim resolves them at runtime,
/// so this is pure templating (verified byte-exact against `~/.cache/wal/base46-dark.lua`).
pub fn render_nvchad_lua(palette: &ThemePalette) -> (String, &'static str) {
    let mode = if is_dark_yuv(&palette.background) {
        "dark"
    } else {
        "light"
    };
    let on_background = &palette.over_background;
    let background = &palette.background;
    let surface_variant = &palette.surface_variant;
    let outline = &palette.outline;
    let red = &palette.red;
    let tertiary = &palette.tertiary;
    let green = &palette.green;
    let blue = &palette.blue;
    let yellow = &palette.yellow;
    let secondary_container = &palette.secondary_container;
    let primary_fixed_dim = &palette.primary_fixed_dim;
    let cyan = &palette.cyan;
    let on_surface_variant = &palette.over_surface_variant;
    let on_surface = &palette.over_surface;
    let inverse_surface = &palette.inverse_surface;

    let lua = format!(
        "local M = {{}}\n\n\
local lighten = require(\"base46.colors\").change_hex_lightness\n\n\
M.base_30 = {{\n\
\twhite = \"{on_background}\",\n\
\tblack = \"{background}\",\n\
\tdarker_black = lighten(\"{background}\", -3),\n\
\tblack2 = lighten(\"{background}\", 6),\n\
\tone_bg = lighten(\"{background}\", 10),\n\
\tone_bg2 = lighten(\"{background}\", 16),\n\
\tone_bg3 = lighten(\"{background}\", 22),\n\
\tgrey = \"{surface_variant}\",\n\
\tgrey_fg = lighten(\"{surface_variant}\", -10),\n\
\tgrey_fg2 = lighten(\"{surface_variant}\", -20),\n\
\tlight_grey = \"{outline}\",\n\
\tred = \"{red}\",\n\
\tbaby_pink = lighten(\"{red}\", 10),\n\
\tpink = \"{tertiary}\",\n\
\tline = \"{outline}\",\n\
\tgreen = \"{green}\",\n\
\tvibrant_green = lighten(\"{green}\", 10),\n\
\tblue = \"{blue}\",\n\
\tnord_blue = lighten(\"{blue}\", 10),\n\
\tyellow = \"{yellow}\",\n\
\tsun = lighten(\"{yellow}\", 10),\n\
\tpurple = \"{tertiary}\",\n\
\tdark_purple = lighten(\"{tertiary}\", -10),\n\
\tteal = \"{secondary_container}\",\n\
\torange = \"{red}\",\n\
\tcyan = \"{cyan}\",\n\
\tstatusline_bg = lighten(\"{background}\", 6),\n\
\tpmenu_bg = \"{surface_variant}\",\n\
\tfolder_bg = lighten(\"{primary_fixed_dim}\", 0),\n\
\tlightbg = lighten(\"{background}\", 10),\n\
}}\n\n\
M.base_16 = {{\n\
\tbase00 = \"{background}\",\n\
\tbase01 = lighten(\"{surface_variant}\", 0),\n\
\tbase02 = lighten(\"{surface_variant}\", 3),\n\
\tbase03 = lighten(\"{outline}\", 0),\n\
\tbase04 = lighten(\"{on_surface_variant}\", 0),\n\
\tbase05 = \"{on_surface}\",\n\
\tbase06 = lighten(\"{on_surface}\", 0),\n\
\tbase07 = \"{background}\",\n\
\tbase08 = \"{red}\",\n\
\tbase09 = \"{yellow}\",\n\
\tbase0A = \"{blue}\",\n\
\tbase0B = \"{green}\",\n\
\tbase0C = \"{cyan}\",\n\
\tbase0D = lighten(\"{blue}\", 20),\n\
\tbase0E = \"{tertiary}\",\n\
\tbase0F = \"{inverse_surface}\",\n\
}}\n\n\
M.type = \"{mode}\"\n\n\
M.polish_hl = {{\n\
\tdefaults = {{\n\
\t\tComment = {{\n\
\t\t\titalic = true,\n\
\t\t\tfg = M.base_16.base03,\n\
\t\t}},\n\
\t}},\n\
\tSyntax = {{\n\
\t\tString = {{\n\
\t\t\tfg = \"{tertiary}\",\n\
\t\t}},\n\
\t}},\n\
\ttreesitter = {{\n\
\t\t[\"@comment\"] = {{\n\
\t\t\tfg = M.base_16.base03,\n\
\t\t}},\n\
\t\t[\"@string\"] = {{\n\
\t\t\tfg = \"{tertiary}\",\n\
\t\t}},\n\
\t}},\n\
}}\n\n\
return M"
    );
    (lua, mode)
}

/// Writes `base46-<mode>.lua` into `wal_dir`. The heredoc's trailing `\n` after
pub fn generate_nvchad_to(palette: &ThemePalette, wal_dir: &Path) -> std::io::Result<()> {
    let (lua, mode) = render_nvchad_lua(palette);
    write_atomic_text(
        &wal_dir.join(format!("base46-{mode}.lua")),
        &format!("{lua}\n"),
    )
}

// ============================================================================
// ============================================================================

pub fn wal_dir() -> PathBuf {
    crate::shared::paths::home_dir().join(".cache/wal")
}

/// `Qt.tint(c, Qt.rgba(0,0,0,percent/100)).toString()` — blends `c` toward `#000000`
/// by `percent/100`.
///
/// LIMITATION (documented): Qt's `Qt.tint` blends in floating point with channel
/// quantization noise that is not reproducible byte-for-byte outside Qt. Verified
/// against the host ground-truth `~/.cache/wal/colors.sh`: exact `.5` ties round
/// inconsistently (192.5→192 but 214.5→215), so no single rounding rule matches all.
/// This port uses round-half-away-from-zero (same semantics as `theme::blend_hex`);
pub fn qt_darken_hex(hex: &str, percent: f64) -> String {
    let (r, g, b) = parse_hex_rgb(hex);
    let keep = 1.0 - (percent / 100.0).clamp(0.0, 1.0);
    let nr = (r * keep * 255.0).round().clamp(0.0, 255.0) as u8;
    let ng = (g * keep * 255.0).round().clamp(0.0, 255.0) as u8;
    let nb = (b * keep * 255.0).round().clamp(0.0, 255.0) as u8;
    format!("#{nr:02x}{ng:02x}{nb:02x}")
}

pub fn render_pywal_colors(palette: &ThemePalette) -> String {
    [
        palette.background.as_str(),
        palette.surface_variant.as_str(),
        palette.red.as_str(),
        palette.light_red.as_str(),
        palette.green.as_str(),
        palette.light_green.as_str(),
        palette.yellow.as_str(),
        palette.light_yellow.as_str(),
        palette.primary.as_str(),
        palette.light_blue.as_str(),
        palette.magenta.as_str(),
        palette.light_magenta.as_str(),
        palette.cyan.as_str(),
        palette.light_cyan.as_str(),
        palette.over_surface.as_str(),
        palette.over_surface.as_str(),
    ]
    .join("\n")
}

/// Minimal JSON string escaping (backslash + double quote) for the wallpaper path.
fn json_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            _ => out.push(c),
        }
    }
    out
}

/// Reproduces `JSON.stringify(jsonColors, null, 2)` key order and 2-space indentation;
/// ground-truth `~/.cache/wal/colors.json`.
pub fn render_pywal_colors_json(palette: &ThemePalette, image: &str) -> String {
    let special_bg = qt_darken_hex(&palette.background, 5.0);
    let color8 = qt_darken_hex(&palette.error, 10.0);
    format!(
        "{{\n  \"wallpaper\": \"{}\",\n  \"alpha\": \"100\",\n  \"special\": {{\n    \"background\": \"{}\",\n    \"foreground\": \"{}\",\n    \"cursor\": \"{}\"\n  }},\n  \"colors\": {{\n    \"color0\": \"{}\",\n    \"color1\": \"{}\",\n    \"color2\": \"{}\",\n    \"color3\": \"{}\",\n    \"color4\": \"{}\",\n    \"color5\": \"{}\",\n    \"color6\": \"{}\",\n    \"color7\": \"{}\",\n    \"color8\": \"{}\",\n    \"color9\": \"{}\",\n    \"color10\": \"{}\",\n    \"color11\": \"{}\",\n    \"color12\": \"{}\",\n    \"color13\": \"{}\",\n    \"color14\": \"{}\",\n    \"color15\": \"{}\"\n  }}\n}}",
        json_escape(image),
        special_bg,
        palette.over_background,
        palette.surface_bright,
        palette.background,
        palette.surface_variant,
        palette.secondary_fixed_dim,
        palette.outline,
        palette.over_surface_variant,
        palette.over_surface,
        palette.over_surface,
        palette.surface,
        color8,
        palette.tertiary,
        palette.primary,
        palette.tertiary_fixed,
        palette.primary_fixed_dim,
        palette.surface_bright,
        palette.over_primary_container,
        palette.over_surface
    )
}

/// more `\n` on disk, so the file ends with `\n\n` (verified against ground-truth).
pub fn render_pywal_colors_sh(palette: &ThemePalette) -> String {
    let mut s = String::new();
    s.push_str(&format!("color0=\"{}\"\n", palette.surface));
    s.push_str(&format!(
        "color1=\"{}\"\n",
        qt_darken_hex(&palette.primary, 12.5)
    ));
    s.push_str(&format!(
        "color2=\"{}\"\n",
        qt_darken_hex(&palette.primary, 10.0)
    ));
    s.push_str(&format!(
        "color3=\"{}\"\n",
        qt_darken_hex(&palette.primary, 7.5)
    ));
    s.push_str(&format!(
        "color4=\"{}\"\n",
        qt_darken_hex(&palette.primary, 5.0)
    ));
    s.push_str(&format!(
        "color5=\"{}\"\n",
        qt_darken_hex(&palette.primary, 2.5)
    ));
    s.push_str(&format!("color6=\"{}\"\n", palette.primary));
    s.push_str(&format!("color7=\"{}\"\n", palette.over_surface_variant));
    s.push_str(&format!("color8=\"{}\"\n", palette.surface_variant));
    s.push_str(&format!(
        "color9=\"{}\"\n",
        qt_darken_hex(&palette.primary_fixed, 12.5)
    ));
    s.push_str(&format!(
        "color10=\"{}\"\n",
        qt_darken_hex(&palette.primary_fixed, 10.0)
    ));
    s.push_str(&format!(
        "color11=\"{}\"\n",
        qt_darken_hex(&palette.primary_fixed, 7.5)
    ));
    s.push_str(&format!(
        "color12=\"{}\"\n",
        qt_darken_hex(&palette.primary_fixed, 5.0)
    ));
    s.push_str(&format!(
        "color13=\"{}\"\n",
        qt_darken_hex(&palette.primary_fixed, 2.5)
    ));
    s.push_str(&format!("color14=\"{}\"\n", palette.primary_fixed));
    s.push_str(&format!("color15=\"{}\"\n", palette.over_surface));
    s
}

/// Fire-and-forget spawn mirroring `pywalfox update &` / `walogram -B &`
/// null stdio and ignores spawn errors — matching the shell's silent background
/// failure when the binary is absent. These third-party updaters have no native
/// API, so this is the one retained `Command::new` (documented deviation).
fn spawn_detached(program: &str, args: &[&str]) {
    use std::os::unix::process::CommandExt;
    use std::process::{Command, Stdio};
    let mut cmd = Command::new(program);
    cmd.args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .process_group(0);
    let _ = cmd.spawn();
}

/// Writes all four Pywal artifacts into `wal_dir` (`colors`, `colors.json`,
pub fn generate_pywal_to(
    palette: &ThemePalette,
    wal_dir: &Path,
    image: &str,
    notify: bool,
) -> std::io::Result<()> {
    let colors = render_pywal_colors(palette);
    write_atomic_text(&wal_dir.join("colors"), &format!("{colors}\n"))?;
    let json = render_pywal_colors_json(palette, image);
    write_atomic_text(&wal_dir.join("colors.json"), &format!("{json}\n"))?;
    let sh = render_pywal_colors_sh(palette);
    write_atomic_text(&wal_dir.join("colors.sh"), &format!("{sh}\n"))?;
    write_atomic_text(&wal_dir.join("wal"), &format!("{image}\n"))?;
    if notify {
        spawn_detached("pywalfox", &["update"]);
        spawn_detached("walogram", &["-B"]);
    }
    Ok(())
}

// ============================================================================
// ============================================================================

pub fn pywalzen_css_path() -> PathBuf {
    crate::shared::paths::home_dir().join(".cache/wiredos/pywalzen.css")
}

/// so the file ends with `}\n\n` — verified against `~/.cache/wiredos/pywalzen.css`).
pub fn render_pywalzen_css(palette: &ThemePalette) -> String {
    let color4 = &palette.primary;
    let color0 = &palette.background;
    let color7 = &palette.secondary;
    let color8 = &palette.outline;
    format!(
        ":root {{\n  --zen-primary-color: {color4} !important;\n  --zen-branding-dark: {color0} !important;\n  --zen-branding-paper: {color7} !important;\n  --zen-main-browser-background: {color0} !important;\n  --zen-main-browser-background-toolbar: {color0} !important;\n  --zen-navigator-toolbox-background: {color0} !important;\n  --toolbar-bgcolor: {color0} !important;\n  --zen-themed-toolbar-bg-transparent: {color0} !important;\n  --arrowpanel-background: {color0} !important;\n  --arrowpanel-color: {color7} !important;\n  --arrowpanel-border-color: {color8} !important;\n}}\n\n.zen-toolbar-background,\n#zen-main-app-wrapper {{\n  background: {color0} !important;\n}}\n\n.zen-browser-generic-background::after,\n.zen-browser-generic-background::before {{\n  background: {color0} !important;\n}}\n"
    )
}

pub fn generate_pywalzen_to(palette: &ThemePalette, path: &Path) -> std::io::Result<()> {
    let css = render_pywalzen_css(palette);
    write_atomic_text(path, &format!("{css}\n"))
}

// ============================================================================
// ============================================================================

pub fn qt5ct_colors_path() -> PathBuf {
    crate::shared::paths::home_dir().join(".config/qt5ct/colors/wiredos.colors")
}

pub fn qt6ct_colors_path() -> PathBuf {
    crate::shared::paths::home_dir().join(".config/qt6ct/colors/wiredos.colors")
}

/// LIMITATION (documented): no ground-truth exists for this format (the host's
/// `~/.config/qt5ct/colors` and `~/.config/qt6ct/colors` dirs are empty and
/// `qmlscene6` hangs without output), so the exact `QColor::toString()` serialization
/// cannot be empirically confirmed. This port parses the hex directly (avoiding float
/// round-trips) and follows the `QColor::name()` convention: opaque (alpha=255) →
/// `#rrggbb`; translucent → `#aarrggbb` (alpha first).
pub fn qt_rgba_to_qstring(hex: &str, opacity: f64) -> String {
    let (r, g, b) = parse_hex_rgb(hex);
    let r8 = (r * 255.0).round().clamp(0.0, 255.0) as u8;
    let g8 = (g * 255.0).round().clamp(0.0, 255.0) as u8;
    let b8 = (b * 255.0).round().clamp(0.0, 255.0) as u8;
    let a8 = (opacity * 255.0).round().clamp(0.0, 255.0) as u8;
    if a8 == 255 {
        format!("#{r8:02x}{g8:02x}{b8:02x}")
    } else {
        format!("#{a8:02x}{r8:02x}{g8:02x}{b8:02x}")
    }
}

/// `inactive_fg` varies: `inactive` for every section except `[Colors:Selection]`,
/// which uses `selection_fg` for Active/Inactive/Neutral/Normal.
#[allow(clippy::too_many_arguments)]
fn qtct_colors_block(
    alternate: &str,
    normal: &str,
    focus: &str,
    hover: &str,
    active: &str,
    inactive_fg: &str,
    link: &str,
    negative: &str,
    neutral: &str,
    normal_fg: &str,
    positive: &str,
    visited: &str,
) -> String {
    format!(
        "BackgroundAlternate={alternate}\nBackgroundNormal={normal}\nDecorationFocus={focus}\nDecorationHover={hover}\nForegroundActive={active}\nForegroundInactive={inactive_fg}\nForegroundLink={link}\nForegroundNegative={negative}\nForegroundNeutral={neutral}\nForegroundNormal={normal_fg}\nForegroundPositive={positive}\nForegroundVisited={visited}\n"
    )
}

/// appends one more `\n` on disk (so the file ends with `\n\n`).
pub fn render_qtct_ini(palette: &ThemePalette, bg_opacity: f64) -> String {
    let bg = qt_rgba_to_qstring(&palette.background, bg_opacity);
    let fg = &palette.over_background;
    let surface = &palette.surface;
    let primary = &palette.primary;
    let secondary = &palette.secondary;
    let error = &palette.error;
    let inactive = &palette.outline;
    let link = &palette.tertiary;
    let selection = &palette.primary;
    let selection_fg = &palette.over_primary;
    let surface_dim = &palette.surface_dim;

    let mut ini = String::new();

    ini.push_str("[ColorEffects:Disabled]\n");
    ini.push_str(&format!(
        "Color={bg}\nColorAmount=0.5\nColorEffect=3\nContrastAmount=0\nContrastEffect=0\nIntensityAmount=0\nIntensityEffect=0\n\n"
    ));

    ini.push_str("[ColorEffects:Inactive]\n");
    ini.push_str(&format!(
        "ChangeSelectionColor=true\nColor={bg}\nColorAmount=0.025\nColorEffect=0\nContrastAmount=0.1\nContrastEffect=0\nEnable=true\nIntensityAmount=0\nIntensityEffect=0\n\n"
    ));

    ini.push_str("[Colors:Button]\n");
    ini.push_str(&qtct_colors_block(
        surface, surface, primary, primary, fg, inactive, link, error, fg, fg, secondary, link,
    ));
    ini.push('\n');

    ini.push_str("[Colors:Complementary]\n");
    ini.push_str(&qtct_colors_block(
        &bg, &bg, primary, primary, fg, inactive, link, error, fg, fg, secondary, link,
    ));
    ini.push('\n');

    ini.push_str("[Colors:Header]\n");
    ini.push_str(&qtct_colors_block(
        &bg, &bg, primary, primary, fg, inactive, link, error, fg, fg, secondary, link,
    ));
    ini.push('\n');

    ini.push_str("[Colors:Header][Inactive]\n");
    ini.push_str(&qtct_colors_block(
        &bg, &bg, primary, primary, fg, inactive, link, error, fg, fg, secondary, link,
    ));
    ini.push('\n');

    ini.push_str("[Colors:Selection]\n");
    ini.push_str(&qtct_colors_block(
        selection,
        selection,
        selection,
        selection,
        selection_fg,
        selection_fg,
        link,
        error,
        selection_fg,
        selection_fg,
        secondary,
        link,
    ));
    ini.push('\n');

    ini.push_str("[Colors:Tooltip]\n");
    ini.push_str(&qtct_colors_block(
        surface, &bg, primary, primary, fg, inactive, link, error, fg, fg, secondary, link,
    ));
    ini.push('\n');

    ini.push_str("[Colors:View]\n");
    ini.push_str(&qtct_colors_block(
        surface, &bg, primary, primary, fg, inactive, link, error, fg, fg, secondary, link,
    ));
    ini.push('\n');

    ini.push_str("[Colors:Window]\n");
    ini.push_str(&qtct_colors_block(
        surface, &bg, primary, primary, fg, inactive, link, error, fg, fg, secondary, link,
    ));
    ini.push('\n');

    ini.push_str("[General]\n");
    ini.push_str("ColorScheme=WiredOS\nName=WiredOS\nshadeSortColumn=true\n\n");

    ini.push_str("[KDE]\n");
    ini.push_str("contrast=4\n\n");

    ini.push_str("[WM]\n");
    ini.push_str(&format!(
        "activeBackground={bg}\nactiveBlend=252,252,252\nactiveForeground={fg}\ninactiveBackground={surface_dim}\ninactiveBlend=161,169,177\ninactiveForeground={inactive}\n"
    ));

    ini
}

/// Writes the INI to BOTH `~/.config/qt5ct/colors/wiredos.colors` and
/// the `echo` trailing `\n`.
pub fn generate_qtct_to(
    palette: &ThemePalette,
    bg_opacity: f64,
    qt5_path: &Path,
    qt6_path: &Path,
) -> std::io::Result<()> {
    let ini = render_qtct_ini(palette, bg_opacity);
    let content = format!("{ini}\n");
    write_atomic_text(qt5_path, &content)?;
    write_atomic_text(qt6_path, &content)?;
    Ok(())
}

pub fn run_all(palette: &ThemePalette) {
    let font = WiredConfig::qml_theme_string("font", "");
    let light_mode = WiredConfig::qml_theme_bool("lightMode", false);
    if let Err(err) = generate_discord_to(palette, &font, light_mode, &vesktop_theme_path()) {
        eprintln!("[WiredOS] DiscordGenerator write error: {err}");
    }
    let bg_opacity = palette.sr_bg_opacity();
    if let Err(err) = generate_gtk_to(
        palette,
        bg_opacity,
        &gtk3_css_path(),
        &gtk4_css_path(),
        true,
    ) {
        eprintln!("[WiredOS] GtkGenerator write error: {err}");
    }
    if let Err(err) = generate_kitty_to(palette, bg_opacity, &kitty_conf_path(), true) {
        eprintln!("[WiredOS] KittyGenerator write error: {err}");
    }
    // invokes (previously unconnected in `run_all`).
    let wal = wal_dir();
    if let Err(err) = generate_nvchad_to(palette, &wal) {
        eprintln!("[WiredOS] NvChadGenerator write error: {err}");
    }
    let image = crate::surfaces::wallpaper::resolve_wallpaper_path()
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_default();
    if let Err(err) = generate_pywal_to(palette, &wal, &image, true) {
        eprintln!("[WiredOS] PywalGenerator write error: {err}");
    }
    if let Err(err) = generate_pywalzen_to(palette, &pywalzen_css_path()) {
        eprintln!("[WiredOS] PywalZenGenerator write error: {err}");
    }
    if let Err(err) = generate_qtct_to(
        palette,
        bg_opacity,
        &qt5ct_colors_path(),
        &qt6ct_colors_path(),
    ) {
        eprintln!("[WiredOS] QtCtGenerator write error: {err}");
    }
}

#[cfg(test)]
#[path = "../../test/theme_generators/tests.rs"]
mod tests;
