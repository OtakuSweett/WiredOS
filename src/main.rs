mod components;
mod services;
mod shared;
mod shell;
mod surfaces;
mod theme;

thread_local! {
    static SHELL_CSS_PROVIDER: RefCell<Option<gtk4::CssProvider>> = const { RefCell::new(None) };
}

use crate::shared::hypr_ipc::HyprIpc;
use gtk4::gdk;
use gtk4::prelude::*;
use shell::build_ui::build_ui;
use std::cell::RefCell;

fn main() {
    let args: Vec<String> = std::env::args().collect();

    // Bounded glibc malloc arenas (heredado del daemon en producción; fallback
    // para lanzamientos manuales). Debe ir antes del re-exec de saneamiento GL
    // para que el nuevo entorno lo incluya.
    if std::env::var_os("MALLOC_ARENA_MAX").is_none() {
        // SAFETY (edition 2024): single-threaded at startup.
        unsafe {
            std::env::set_var("MALLOC_ARENA_MAX", "2");
        }
    }
    // SAFETY: mallopt es thread-safe y estas constantes glibc acotan arenas y devuelven heap.
    unsafe {
        libc::mallopt(libc::M_ARENA_MAX, 2);
        libc::mallopt(libc::M_TRIM_THRESHOLD, 65_536);
        libc::mallopt(libc::M_MMAP_THRESHOLD, 65_536);
    }

    // Sanitize GPU/GL environment BEFORE any library constructor runs. The daemon
    // injects NVIDIA/GBM/GLX vars (GBM_BACKEND=nvidia-drm, __EGL_VENDOR_LIBRARY_FILENAMES,
    // ...); this shell renders through Cairo/shm (GSK_RENDERER=cairo) and never opens a
    // GL/EGL/Vulkan context, but libEGL/libgbm/libvulkan/libGLX are DT_NEEDED and read
    // these vars during early init, mapping ~77 MiB of the unused NVIDIA stack
    // (libnvidia-gpucomp/glcore/etc.). User code cannot clear them in time — those
    // constructors run before main() — so re-exec once with the sanitized environment.
    // `exec` keeps the same PID, so daemon shell-supervision (waitpid) is unaffected.
    // Guarded: after re-exec the vars are empty, so this never loops.
    const GL_VARS: [&str; 5] = [
        "GBM_BACKEND",
        "__GLX_VENDOR_LIBRARY_NAME",
        "LIBVA_DRIVER_NAME",
        "__EGL_VENDOR_LIBRARY_FILENAMES",
        "MESA_LOADER_DRIVER_OVERRIDE",
    ];
    // glvnd resolves its EGL vendor list when the dispatch libraries load; an
    // empty `__EGL_VENDOR_LIBRARY_FILENAMES` poisons it for the whole process
    // (NVIDIA driver 620 + glvnd 1.7 on Wayland). When the persisted wallpaper
    // config needs GL (tint or video), skip sanitization so the vendor stack
    // loads exactly like it does for Hyprland.
    let gl_sanitize_blocked = crate::surfaces::wallpaper::persisted_wallpaper_needs_gl();
    if args.len() <= 1
        && !gl_sanitize_blocked
        && GL_VARS
            .iter()
            .any(|v| std::env::var_os(v).is_some_and(|x| !x.is_empty()))
    {
        // SAFETY (edition 2024): single-threaded at startup — no other
        // thread reads or mutates the environment yet.
        unsafe {
            for v in GL_VARS {
                std::env::set_var(v, "");
            }
        }
        if let Ok(exe) = std::env::current_exe() {
            use std::os::unix::process::CommandExt;
            let err = std::process::Command::new(exe).exec();
            // exec() only returns on failure; fall through with the in-process
            // clearing below as a best-effort fallback.
            eprintln!("[WiredOS] GL env sanitize re-exec failed: {err}");
        }
    }

    // 2D shell: Cairo renderer avoids loading the whole NVIDIA/Vulkan/LLVM stack (~100 MiB RSS)
    if args.len() <= 1 && std::env::var_os("GSK_RENDERER").is_none() {
        // SAFETY (edition 2024): single-threaded at startup.
        unsafe {
            std::env::set_var("GSK_RENDERER", "cairo");
        }
    }

    // The daemon injects NVIDIA/GBM/GLX env vars for GPU hardware detection, but
    // this shell renders through Cairo/shm (GSK_RENDERER=cairo) and never opens a
    // GL/EGL/Vulkan context. Keeping those vars makes the dynamic loader map the
    // full NVIDIA stack (~77 MiB RSS measured) without ever using it.
    //
    // They must be set to EMPTY, not removed: removing __EGL_VENDOR_LIBRARY_FILENAMES
    // makes the EGL loader fall back to its default vendor search path (which contains
    // the NVIDIA vendor file) and load libnvidia-gpucomp/glcore anyway. An empty value
    // yields no vendor file, so the GL stack is never mapped. Verified: 310 MiB -> 233 MiB.
    //
    // Exception: when the persisted wallpaper config needs GL (tint or video),
    // sanitization is skipped entirely (see `GL_SANITIZE_BLOCKED`) so glvnd
    // loads the vendor stack at startup, like Hyprland does. The tint route
    // also calls `restore_gl_vendor_env()` as a best-effort fallback.
    if !gl_sanitize_blocked {
        // SAFETY (edition 2024): single-threaded at startup.
        unsafe {
            for var in [
                "GBM_BACKEND",
                "__GLX_VENDOR_LIBRARY_NAME",
                "LIBVA_DRIVER_NAME",
                "__EGL_VENDOR_LIBRARY_FILENAMES",
                "MESA_LOADER_DRIVER_OVERRIDE",
            ] {
                std::env::set_var(var, "");
            }
        }
    }

    // Acotar el thread pool por defecto de GLib: GTK/GIO crean hilos `pool-N`
    // bajo demanda y los mantienen inactivos sin límite (medido: ~15-18 en
    // reposo). Va tras el re-exec de saneamiento GL, que reemplaza la imagen
    // del proceso y descartaría cualquier ajuste previo.
    gtk4::glib::ThreadPool::set_max_unused_threads(Some(1));
    gtk4::glib::ThreadPool::stop_unused_threads();

    // If subcommands are passed, act as CLI client
    if args.len() > 1 {
        if args.len() >= 3 && args[1] == "system" && args[2] == "get-cursor-position" {
            if let Some(ipc) = HyprIpc::new()
                && let Ok(text) = ipc.query_json("cursorpos")
            {
                println!("{}", text.trim());
                std::process::exit(0);
            }
            eprintln!("[WiredOS] Could not query cursor position from Hyprland IPC");
            std::process::exit(1);
        }
        let cmd = args[1..].join(" ");
        match shell::ipc_server::send_ipc_command(&cmd) {
            Ok(_) => {
                std::process::exit(0);
            }
            Err(e) => {
                eprintln!("[WiredOS] IPC dispatch error: {}", e);
                std::process::exit(1);
            }
        }
    }

    println!("╔════════════════════════════════════════════════════════════╗");
    println!("║   CoplandOS / WiredOS-Shell — Native Wayland Desktop Shell ║");
    println!("║   Rust + GTK4 migration; QML parity is in progress         ║");
    println!("║   Wayland surfaces with compositor and session services   ║");
    println!("╚════════════════════════════════════════════════════════════╝");

    let app = gtk4::Application::builder()
        .application_id("org.wiredos.shell")
        .build();

    app.connect_startup(|_| {
        register_bundled_phosphor_font();
        load_css();
    });

    app.connect_activate(build_ui);

    app.run_with_args::<String>(&[]);
}

/// Registers the bundled `Phosphor-Bold.ttf` icon font natively with Fontconfig
/// so `wiredos-shell` never depends on the `ttf-phosphor-icons` system package.
fn register_bundled_phosphor_font() {
    const FONT_BYTES: &[u8] = include_bytes!("../resources/fonts/Phosphor-Bold.ttf");
    let dest = crate::shared::paths::home_dir()
        .join(".local/share/fonts")
        .join("Phosphor-Bold.ttf");
    let needs_write = std::fs::metadata(&dest)
        .map(|m| m.len() != FONT_BYTES.len() as u64)
        .unwrap_or(true);
    if needs_write {
        if let Some(parent) = dest.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let _ = std::fs::write(&dest, FONT_BYTES);
    }
    let Ok(cpath) = std::ffi::CString::new(dest.to_string_lossy().as_bytes()) else {
        return;
    };
    type FcAddFileFn =
        unsafe extern "C" fn(*mut std::ffi::c_void, *const std::ffi::c_char) -> std::ffi::c_int;
    unsafe {
        let lib = libc::dlopen(c"libfontconfig.so.1".as_ptr(), libc::RTLD_LAZY);
        if !lib.is_null() {
            let sym = libc::dlsym(lib, c"FcConfigAppFontAddFile".as_ptr());
            if !sym.is_null() {
                let add: FcAddFileFn = std::mem::transmute(sym);
                let _ = add(std::ptr::null_mut(), cpath.as_ptr());
            }
        }
    }
}

fn load_css() {
    if gdk::Display::default().is_some() {
        SHELL_CSS_PROVIDER.with(|stored| {
            // End the immutable RefCell borrow before entering the creation
            // path; keeping it in the if-let temporary caused startup panic.
            let existing = stored.borrow().clone();
            if let Some(provider) = existing {
                provider.load_from_data(&theme::generate_css());
            } else {
                let provider = gtk4::CssProvider::new();
                provider.load_from_data(&theme::generate_css());
                theme::add_css_provider(&provider, gtk4::STYLE_PROVIDER_PRIORITY_APPLICATION);
                *stored.borrow_mut() = Some(provider);
            }
        });
    }
}
