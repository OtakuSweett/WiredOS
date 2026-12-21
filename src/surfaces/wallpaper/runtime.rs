//! Override runtime del tint de wallpaper, sonda de necesidad de GL de la
//! config persistida y restauración del entorno de vendor GL.

use super::config::{is_video, wallpaper_cache_path};
use super::*;

static RUNTIME_TINT_OVERRIDE: AtomicI8 = AtomicI8::new(-1);
static WALLPAPER_GEN: AtomicU64 = AtomicU64::new(0);

fn wallpaper_changed_tx() -> &'static tokio::sync::watch::Sender<u64> {
    static TX: OnceLock<tokio::sync::watch::Sender<u64>> = OnceLock::new();
    TX.get_or_init(|| {
        let (tx, _rx) = tokio::sync::watch::channel(0u64);
        tx
    })
}

pub fn wallpaper_generation() -> u64 {
    WALLPAPER_GEN.load(Ordering::Relaxed)
}

pub fn subscribe_wallpaper_changed() -> tokio::sync::watch::Receiver<u64> {
    wallpaper_changed_tx().subscribe()
}

pub fn notify_wallpaper_changed() {
    let next = WALLPAPER_GEN
        .fetch_add(1, Ordering::Relaxed)
        .wrapping_add(1);
    let _ = wallpaper_changed_tx().send(next);
}

pub fn set_runtime_tint_override(tint: Option<bool>) {
    let val = match tint {
        Some(true) => 1,
        Some(false) => 0,
        None => -1,
    };
    RUNTIME_TINT_OVERRIDE.store(val, Ordering::Relaxed);
}

pub fn effective_tint_enabled() -> bool {
    match RUNTIME_TINT_OVERRIDE.load(Ordering::Relaxed) {
        1 => true,
        0 => false,
        _ => fs::read_to_string(wallpaper_cache_path())
            .ok()
            .and_then(|raw| serde_json::from_str::<serde_json::Value>(&raw).ok())
            // persisted JSON key is `tintEnabled`, not `tint`.
            .and_then(|v| v.get("tintEnabled").and_then(serde_json::Value::as_bool))
            .unwrap_or(false),
    }
}

/// True when the persisted wallpaper config needs a GL context (palette tint
/// or a video wallpaper). `main.rs` uses it to skip GL-env sanitization:
/// glvnd resolves its EGL vendor list when the dispatch libraries load, and
/// an empty `__EGL_VENDOR_LIBRARY_FILENAMES` poisons it for the process
/// lifetime (observed with NVIDIA driver 620 + glvnd 1.7 on Wayland).
pub fn persisted_wallpaper_needs_gl() -> bool {
    let Ok(raw) = fs::read_to_string(wallpaper_cache_path()) else {
        return false;
    };
    let Ok(v) = serde_json::from_str::<serde_json::Value>(&raw) else {
        return false;
    };
    if v.get("tintEnabled")
        .and_then(serde_json::Value::as_bool)
        .unwrap_or(false)
    {
        return true;
    }
    let mut paths: Vec<String> = Vec::new();
    if let Some(w) = v.get("currentWall").and_then(serde_json::Value::as_str) {
        paths.push(w.to_string());
    }
    if let Some(map) = v
        .get("perScreenWallpapers")
        .and_then(serde_json::Value::as_object)
    {
        for val in map.values() {
            if let Some(p) = val.as_str() {
                paths.push(p.to_string());
            }
        }
    }
    paths.iter().any(|p| is_video(Path::new(p)))
}

/// The shell sanitizes GL vendor env vars at startup (set to EMPTY) so the
/// never-used NVIDIA stack is not mapped (`main.rs`). The palette tint is its
/// only GL consumer, so restore a clean vendor state (vars UNSET, like a plain
/// TTY session) right before the first EGL call; empty strings confuse the
/// NVIDIA/glvnd loader. Idempotent; no-op when already unset.
pub(super) fn restore_gl_vendor_env() {
    // SAFETY (edition 2024): `remove_var` is unsafe under concurrent env
    // access. This runs from the tint route right before the first EGL
    // call; no WiredOS thread reads or mutates the environment at that
    // point (GL sanitization at startup is the only other env writer).
    // Same contract the 2021 edition enforced only by convention.
    unsafe {
        for var in [
            "GBM_BACKEND",
            "__GLX_VENDOR_LIBRARY_NAME",
            "LIBVA_DRIVER_NAME",
            "__EGL_VENDOR_LIBRARY_FILENAMES",
            "MESA_LOADER_DRIVER_OVERRIDE",
        ] {
            std::env::remove_var(var);
        }
    }
}
