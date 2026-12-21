// WiredOS-Shell 1:1 Material/Lain Palette Engine
// Dynamically loads ~/.cache/wiredos/colors.json with exact fallback hexes
//
// - `constants`: structs de configuración de styled-rects + listas críticas.
// - `palette`: `ThemePalette` (carga, fallback claro, resolución de tokens)
//   + helpers `blend_hex`/`styling_radius`/`parse_hex_rgb` + rutas de assets.
// - `css`: `generate_css()` — preámbulo (`CssCtx`/`build_ctx`) + 60 secciones
//   de la plantilla (división 1:1 del `format!` monolítico original).
// - `generators`: generators externos de temas + timer coalescido de 100ms +

mod constants;
mod css;
mod generators;
mod palette;
#[cfg(test)]
#[path = "../../test/theme/tests.rs"]
mod tests;
pub mod theme_gen;
pub mod theme_generators;
use std::sync::atomic::{AtomicI8, Ordering};

// Los re-exports conservan la superficie de API pública original de `theme`
// de ahí el allow.
#[allow(unused_imports)]
pub use constants::{
    AVAILABLE_COLOR_NAMES, CRITICAL_RED, CRITICAL_TEXT, StyledRectFullConfig, StyledRectStyle,
    TINTED_OPTIMIZED_PALETTE,
};
pub use css::{add_css_provider, generate_css};
#[allow(unused_imports)]
pub use generators::{run_color_generators, schedule_colors_generation, start_colors_watcher};
#[cfg(test)]
use palette::blend_hex;
#[allow(unused_imports)]
pub use palette::{
    ThemePalette, bump_theme_epoch, colors_cache_path, current_theme_epoch, parse_hex_rgb,
    parse_hex_rgba, resolve_ui_asset, styled_rect_to_css_background, styling_radius,
};

static RUNTIME_OLED_OVERRIDE: AtomicI8 = AtomicI8::new(-1);

pub fn set_runtime_oled_override(oled: Option<bool>) {
    let val = match oled {
        Some(true) => 1,
        Some(false) => 0,
        None => -1,
    };
    RUNTIME_OLED_OVERRIDE.store(val, Ordering::Relaxed);
}

pub fn effective_oled_mode() -> bool {
    if crate::shell::config::WiredConfig::qml_theme_bool("lightMode", false) {
        return false;
    }
    match RUNTIME_OLED_OVERRIDE.load(Ordering::Relaxed) {
        1 => true,
        0 => false,
        _ => crate::shell::config::WiredConfig::qml_theme_bool("oledMode", false),
    }
}
