//! sistema de wallpapers (escaneo de ficheros, modo per-screen, caché JSON,
//! Matugen nativo, presets de color, modo light/dark y pipeline de tint GL).

use gtk4::gdk;
use gtk4::glib;
use gtk4::prelude::*;
use gtk4::{Box, ContentFit, GLArea, Orientation, Picture};
use gtk4_layer_shell::{Edge, KeyboardMode, Layer, LayerShell};
use serde::Deserialize;
use std::cell::{Cell, RefCell};
use std::collections::HashSet;
use std::ffi::c_void;
use std::fs;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicI8, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

mod apply;
mod cache;
mod config;
mod decode;
mod gl_ffi;
mod runtime;
mod surface;
mod tint;
mod video;

pub use apply::{
    WallpaperCommandPayload, apply_wallpaper_command, configured_wallpaper_dir,
    focused_monitor_name, scan_color_presets, set_active_color_preset, set_light_mode,
    set_matugen_scheme, set_wallpaper,
};
pub use config::{
    is_per_screen, list_wallpapers, resolve_wallpaper_path, resolve_wallpaper_path_for_monitor,
    set_per_screen_mode, set_wallpaper_cache_value, wallpaper_cache_string,
    wallpaper_target_for_mode,
};
pub use runtime::{
    effective_tint_enabled, notify_wallpaper_changed, persisted_wallpaper_needs_gl,
    set_runtime_tint_override, subscribe_wallpaper_changed, wallpaper_generation,
};
pub use surface::WallpaperSurface;

/// solo pintan una miniatura (fondo de la píldora del notch). Evita
/// decodificar el fichero nativo (~16 MiB + frame glycin) por cada
/// consumidor; ver `cache::cached_thumbnail`.
pub fn wallpaper_thumbnail(path: &Path, max_dim: i32) -> Option<gtk4::gdk_pixbuf::Pixbuf> {
    cache::cached_thumbnail(path, max_dim)
}

#[cfg(test)]
#[path = "../../../test/surfaces/wallpaper/tests.rs"]
mod tests;
