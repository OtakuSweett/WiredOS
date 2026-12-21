use std::fs::{self, OpenOptions};
use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;
use wl_clipboard_rs::copy::{
    ClipboardType as CopyClipboardType, MimeType as CopyMimeType, Options as CopyOptions,
    Seat as CopySeat, Source as CopySource,
};
use wl_clipboard_rs::watch::{ClipboardEvent, ClipboardType as WatchClipboardType, Watcher};

use hypr_ipc::HyprIpc;

mod shared;
use crate::shared::{
    app_launch, audio_feedback, desktop, hypr_ipc, metrics, network, power, presets, state,
    wayland_screenshot, weather,
};

// Shared GPU/Mesa/malloc environment configuration.

use apps::AppManager;

use desktop::DesktopManager;

use emoji::EmojiEngine;
use hardware::{AudioWatchEvent, HardwareManager};
use notes::NotesManager;
use power::PowerManager;
mod daemon;
use daemon::*;

fn ui_path() -> PathBuf {
    std::env::var_os("WIREDOS_SHELL")
        .map(PathBuf::from)
        .or_else(|| {
            let source_tree = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("resources");
            source_tree.is_dir().then_some(source_tree)
        })
        .unwrap_or_else(|| PathBuf::from("/usr/share/wiredos/resources"))
}

struct SystemMonitorConfig {
    enabled: bool,
    interval_ms: u64,
    disks: Vec<String>,
}

impl Default for SystemMonitorConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            interval_ms: metrics::DEFAULT_UPDATE_INTERVAL_MS,
            disks: vec!["/".to_string()],
        }
    }
}

#[derive(Clone)]
struct ClientContext {
    hypr: Arc<Option<HyprIpc>>,
    subscribers: Arc<Mutex<Vec<UnixStream>>>,
    clipboard_store: Arc<Mutex<ClipboardStore>>,
    app_manager: Arc<Mutex<AppManager>>,
    desktop_manager: Arc<Mutex<DesktopManager>>,
    emoji_engine: Arc<EmojiEngine>,
    idle_monitors: Arc<idle::IdleMonitorManager>,
    keystore: Arc<Mutex<keystore::KeyStore>>,
    mods_manager: Arc<Mutex<mods::ModsManager>>,
    notes_manager: Arc<Mutex<NotesManager>>,
    system_monitor: Arc<(Mutex<SystemMonitorConfig>, std::sync::Condvar)>,
}

fn get_runtime_dir() -> PathBuf {
    let xdg = std::env::var("XDG_RUNTIME_DIR").unwrap_or_else(|_| {
        let uid = unsafe { libc::getuid() };
        format!("/run/user/{}", uid)
    });
    PathBuf::from(xdg)
}

fn get_sock_path() -> PathBuf {
    get_runtime_dir().join("wiredos.sock")
}

fn get_pipe_path() -> PathBuf {
    get_runtime_dir().join("wiredos_ipc.pipe")
}

fn get_pid_path() -> PathBuf {
    get_runtime_dir().join("wiredos.pid")
}

// Dynamic Hardware & GPU Detection (Intel, AMD Radeon, NVIDIA RTX)

fn configure_hardware_environment() {
    // SAFETY (edition 2024): `set_var`/`remove_var` are unsafe because
    // concurrent environment mutation is UB. This runs once at daemon
    // startup, before any thread reads or writes env vars; no WiredOS
    // thread touches the environment concurrently. Same contract the
    // 2021 edition enforced only by convention.
    unsafe {
        println!("[WiredOS-Daemon] Probing GPU hardware architecture...");

        let has_intel = Path::new("/sys/bus/pci/drivers/i915").exists()
            || Path::new("/sys/bus/pci/drivers/xe").exists();
        let has_amd = Path::new("/sys/bus/pci/drivers/amdgpu").exists()
            || Path::new("/sys/bus/pci/drivers/radeon").exists();
        let has_nvidia = Path::new("/sys/bus/pci/drivers/nvidia").exists();

        if has_intel && !has_nvidia {
            println!(
                "[WiredOS-Daemon] Detected Intel Iris/Xe GPU -> Configuring iHD VA-API & Iris EGL isolation."
            );
            std::env::set_var("LIBVA_DRIVER_NAME", "iHD");
            std::env::set_var("MESA_LOADER_DRIVER_OVERRIDE", "iris");
            if Path::new("/usr/share/glvnd/egl_vendor.d/50_mesa.json").exists() {
                std::env::set_var(
                    "__EGL_VENDOR_LIBRARY_FILENAMES",
                    "/usr/share/glvnd/egl_vendor.d/50_mesa.json",
                );
            }
        } else if has_amd && !has_nvidia {
            println!(
                "[WiredOS-Daemon] Detected AMD Radeon GPU -> Configuring radeonsi VA-API & Mesa EGL."
            );
            std::env::set_var("LIBVA_DRIVER_NAME", "radeonsi");
            std::env::set_var("MESA_LOADER_DRIVER_OVERRIDE", "radeonsi");
            if Path::new("/usr/share/glvnd/egl_vendor.d/50_mesa.json").exists() {
                std::env::set_var(
                    "__EGL_VENDOR_LIBRARY_FILENAMES",
                    "/usr/share/glvnd/egl_vendor.d/50_mesa.json",
                );
            }
        } else if has_nvidia && !has_intel && !has_amd {
            println!(
                "[WiredOS-Daemon] Detected NVIDIA RTX/GTX GPU only -> Configuring nvidia-drm & proprietary EGL."
            );
            std::env::set_var("LIBVA_DRIVER_NAME", "nvidia");
            std::env::set_var("GBM_BACKEND", "nvidia-drm");
            std::env::set_var("__GLX_VENDOR_LIBRARY_NAME", "nvidia");
            std::env::remove_var("__EGL_VENDOR_LIBRARY_FILENAMES");
            std::env::remove_var("MESA_LOADER_DRIVER_OVERRIDE");
        } else if has_intel && has_nvidia {
            // Hybrid Dual GPU (like this laptop: Intel Iris iGPU + NVIDIA RTX dGPU)
            println!(
                "[WiredOS-Daemon] Detected Hybrid Dual GPU (Intel iGPU + NVIDIA RTX dGPU) -> Offloading desktop shell to low-power Intel Iris to save VRAM and battery."
            );
            std::env::set_var("LIBVA_DRIVER_NAME", "iHD");
            std::env::set_var("MESA_LOADER_DRIVER_OVERRIDE", "iris");
            if Path::new("/usr/share/glvnd/egl_vendor.d/50_mesa.json").exists() {
                std::env::set_var(
                    "__EGL_VENDOR_LIBRARY_FILENAMES",
                    "/usr/share/glvnd/egl_vendor.d/50_mesa.json",
                );
            }
        } else if has_amd && has_nvidia {
            // Hybrid Dual GPU (AMD Ryzen iGPU + NVIDIA RTX dGPU)
            println!(
                "[WiredOS-Daemon] Detected Hybrid Dual GPU (AMD iGPU + NVIDIA RTX dGPU) -> Offloading desktop shell to low-power AMD Radeon iGPU."
            );
            std::env::set_var("LIBVA_DRIVER_NAME", "radeonsi");
            std::env::set_var("MESA_LOADER_DRIVER_OVERRIDE", "radeonsi");
            if Path::new("/usr/share/glvnd/egl_vendor.d/50_mesa.json").exists() {
                std::env::set_var(
                    "__EGL_VENDOR_LIBRARY_FILENAMES",
                    "/usr/share/glvnd/egl_vendor.d/50_mesa.json",
                );
            }
        } else {
            println!("[WiredOS-Daemon] Generic / Fallback GPU environment.");
        }
    }
}

// CLI Mode (Ultra-fast command routing: < 0.5 ms)

fn parse_wallpaper_cli_params(args: &[String]) -> serde_json::Value {
    let mut path = String::new();
    let mut scheme: Option<String> = None;
    let mut oled: Option<bool> = None;
    let mut tint: Option<bool> = None;
    let mut monitor: Option<String> = None;
    let mut i = 0;
    while i < args.len() {
        let arg = args[i].as_str();
        match arg {
            "-scheme" | "--scheme" if i + 1 < args.len() => {
                i += 1;
                scheme = Some(args[i].clone());
            }
            "-monitor" | "--monitor" if i + 1 < args.len() => {
                i += 1;
                monitor = Some(args[i].clone());
            }
            "-oled" | "--oled" => oled = Some(true),
            "-no-oled" | "--no-oled" => oled = Some(false),
            "-tint" | "--tint" => tint = Some(true),
            "-no-tint" | "--no-tint" => tint = Some(false),
            _ if !arg.starts_with('-') && path.is_empty() => {
                path = args[i].clone();
            }
            _ => {}
        }
        i += 1;
    }
    let mut obj = serde_json::Map::new();
    obj.insert("path".into(), serde_json::Value::String(path));
    if let Some(s) = scheme {
        obj.insert("scheme".into(), serde_json::Value::String(s));
    }
    if let Some(v) = oled {
        obj.insert("oled".into(), serde_json::Value::Bool(v));
    }
    if let Some(v) = tint {
        obj.insert("tint".into(), serde_json::Value::Bool(v));
    }
    if let Some(m) = monitor {
        obj.insert("monitor".into(), serde_json::Value::String(m));
    }
    serde_json::Value::Object(obj)
}

fn run_cli_command(args: &[String]) -> Result<(), String> {
    let action = &args[0];
    let payload = if args.len() > 1 {
        args[1..].join(" ")
    } else {
        String::new()
    };

    if action == "cycle-workspace" {
        let step = if args.len() > 1 {
            args[1].parse::<i32>().unwrap_or(1)
        } else {
            1
        };
        return cycle_workspace(step);
    }

    if action == "screenshot" {
        let mode = if args.len() > 1 {
            args[1].as_str()
        } else {
            "region"
        };
        return run_screenshot(mode).map_err(|e| e.to_string());
    }

    if action == "copy-image" {
        if args.len() > 1 {
            let path = &args[1];
            if let Ok(bytes) = fs::read(path) {
                let _ = copy_clipboard(bytes, "image/png");
                return Ok(());
            }
        }
        return Err("Usage: wiredos copy-image <path>".to_string());
    }

    if action == "ocr" {
        return request_shell_region_selection("ocr").map_err(|e| e.to_string());
    }

    if action == "qr" || action == "barcode" {
        return request_shell_region_selection("qr").map_err(|e| e.to_string());
    }

    if action == "lens" {
        let custom_file = if args.len() > 1 {
            Some(args[1].as_str())
        } else {
            None
        };
        return run_lens(custom_file).map_err(|e| e.to_string());
    }

    if action == "volume" {
        let sub = if args.len() > 1 {
            args[1].as_str()
        } else {
            "up"
        };
        let step = if args.len() > 2 {
            args[2].parse::<i32>().ok()
        } else {
            None
        };
        let source = args.get(3).is_some_and(|v| v == "source" || v == "mic");
        return HardwareManager::set_volume_protected(
            sub,
            step,
            source,
            volume_protection_enabled(),
        )
        .map(|_| ())
        .map_err(|e| e.to_string());
    }

    if action == "brightness" {
        let arg = if args.len() > 1 {
            args[1].as_str()
        } else {
            "+5"
        };
        let sync = sync_brightness_enabled();
        let res = HardwareManager::set_brightness_synced(arg, sync).map_err(|e| e.to_string());
        if res.is_ok() {
            let (_, _, pct) = HardwareManager::get_brightness();
            let pct_u8 = pct.round().clamp(1.0, 100.0) as u8;
            notify_shell_ipc(&format!("osd brightness {pct_u8}"));
        }
        return res;
    }

    if action == "media" {
        let act = if args.len() > 1 {
            args[1].as_str()
        } else {
            "play-pause"
        };
        return HardwareManager::media_action(act).map_err(|e| e.to_string());
    }

    if action == "vault" {
        let sub = if args.len() > 1 {
            args[1].as_str()
        } else {
            "status"
        };
        match sub {
            "unlock" => {
                let res = vault::unlock()?;
                println!("{}", res);
                return Ok(());
            }
            "lock" => {
                let res = vault::lock()?;
                println!("{}", res);
                return Ok(());
            }
            "sync" => {
                let res = vault::sync()?;
                println!("{}", res);
                return Ok(());
            }
            _ => {
                let res = vault::status();
                println!("{}", res);
                return Ok(());
            }
        }
    }

    if action == "toggle-special" {
        let name = if args.len() > 1 {
            &args[1]
        } else {
            "scratchpad"
        };
        let launch_cmd = if args.len() > 2 {
            Some(args[2..].join(" "))
        } else {
            None
        };
        if let Some(h) = HyprIpc::new() {
            let _ = special::toggle_special_workspace(&h, name, launch_cmd.as_deref());
        }
        return Ok(());
    }

    if action == "toggle-float" {
        if let Some(h) = HyprIpc::new() {
            let _ = window_ops::toggle_float(&h);
        }
        return Ok(());
    }

    let pipe = get_pipe_path();
    if action == "run" || action == "toggle" {
        let msg = if payload.is_empty() {
            action.clone()
        } else {
            payload.clone()
        };
        // Try non-blocking write to pipe
        if pipe.exists()
            && let Ok(mut f) = OpenOptions::new()
                .write(true)
                .custom_flags(libc::O_NONBLOCK)
                .open(&pipe)
        {
            let _ = writeln!(f, "{}", msg);
            return Ok(());
        }
    }

    // Try JSON-RPC socket call
    let sock = get_sock_path();
    if let Ok(mut stream) = UnixStream::connect(&sock) {
        let (method, params) = match action.as_str() {
            "run" => ("ui.run", serde_json::json!({"command": payload})),
            "toggle" => ("ui.toggle", serde_json::json!({"command": payload})),
            "reload" => ("system.reload", serde_json::json!({})),
            "quit" => ("system.shutdown", serde_json::json!({})),
            "preset" if args.get(1).map(String::as_str) == Some("list") => {
                ("preset.list", serde_json::json!({}))
            }
            "preset" if args.get(1).map(String::as_str) == Some("load") => (
                "preset.load",
                serde_json::json!({"name": args[2..].join(" ")}),
            ),
            "suspend" if args.get(1).map(String::as_str) == Some("prepare") => {
                ("suspend.prepare", serde_json::json!({}))
            }
            "suspend" if args.get(1).map(String::as_str) == Some("wake") => {
                ("suspend.wake", serde_json::json!({}))
            }
            "wallpaper" => ("wallpaper.set", parse_wallpaper_cli_params(&args[1..])),
            "ipc" if args.len() >= 3 && args[1] == "call" => {
                let m = &args[2];
                let p: serde_json::Value = if args.len() >= 4 {
                    serde_json::from_str(&args[3]).unwrap_or(serde_json::json!({}))
                } else {
                    serde_json::json!({})
                };
                (m.as_str(), p)
            }
            _ => (action.as_str(), serde_json::json!({"command": payload})),
        };

        let req = serde_json::json!({
            "id": 1,
            "method": method,
            "params": params
        });

        let req_str = req.to_string();
        let _ = stream.write_all(req_str.as_bytes());
        let _ = stream.write_all(b"\n");
        let _ = stream.flush();

        let mut reader = BufReader::new(stream);
        let mut resp_line = String::new();
        if reader.read_line(&mut resp_line).is_ok() && !resp_line.trim().is_empty() {
            println!("{}", resp_line.trim());
        }
        return Ok(());
    }

    Err(format!(
        "Failed to route command '{}': daemon not reachable",
        action
    ))
}

// Master Daemon Core

static SHUTDOWN_PIPE_WRITE: std::sync::atomic::AtomicI32 = std::sync::atomic::AtomicI32::new(-1);

extern "C" fn handle_shutdown_signal(_sig: libc::c_int) {
    let fd = SHUTDOWN_PIPE_WRITE.load(std::sync::atomic::Ordering::Relaxed);
    if fd >= 0 {
        let byte: u8 = 1;
        unsafe {
            libc::write(fd, (&byte as *const u8).cast::<libc::c_void>(), 1);
        }
    }
}

fn install_shutdown_signal_handler(sock_path: PathBuf) {
    let mut fds = [-1i32; 2];
    if unsafe { libc::pipe(fds.as_mut_ptr()) } != 0 {
        return;
    }
    let read_fd = fds[0];
    let write_fd = fds[1];
    SHUTDOWN_PIPE_WRITE.store(write_fd, std::sync::atomic::Ordering::Relaxed);
    unsafe {
        libc::signal(
            libc::SIGTERM,
            handle_shutdown_signal as *const () as libc::sighandler_t,
        );
        libc::signal(
            libc::SIGINT,
            handle_shutdown_signal as *const () as libc::sighandler_t,
        );
    }
    thread::spawn(move || {
        let mut buf = [0u8; 1];
        let _ = unsafe { libc::read(read_fd, buf.as_mut_ptr().cast::<libc::c_void>(), 1) };
        let _ = unsafe { libc::close(read_fd) };
        while !recorder::stop_and_wait(Duration::from_secs(20)) {
            eprintln!("[wiredos-daemon] waiting for screen recorder MP4 finalization");
        }
        let _ = fs::remove_file(&sock_path);
        std::process::exit(0);
    });
}

/// Lock a mutex, recovering the guard even if poisoned. Every handler in
/// this daemon is infallible by construction, so poisoning should never
/// occur; if it ever did, the shared state is still usable and killing the
/// handler thread would be worse than continuing. Never panics.
fn lock_recover<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Autodescubre el display Wayland activo (`wayland-N` en `XDG_RUNTIME_DIR`)
/// cuando el entorno no lo trae (arranque bajo systemd sin el entorno de
/// Hyprland). Elige el más reciente; ignora los companions `.lock`.
fn detect_wayland_display() -> Option<String> {
    let xdg = std::env::var("XDG_RUNTIME_DIR").unwrap_or_else(|_| {
        let uid = unsafe { libc::getuid() };
        format!("/run/user/{}", uid)
    });
    discover_wayland_display(Path::new(&xdg))
}

/// Versión testeable de `detect_wayland_display` con raíz inyectable.
fn discover_wayland_display(xdg: &Path) -> Option<String> {
    let entries = std::fs::read_dir(xdg).ok()?;
    let mut best: Option<(std::time::SystemTime, String)> = None;
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if !name.starts_with("wayland-") || name.ends_with(".lock") {
            continue;
        }
        let mtime = entry
            .metadata()
            .and_then(|m| m.modified())
            .unwrap_or(std::time::SystemTime::UNIX_EPOCH);
        if best
            .as_ref()
            .is_none_or(|(best_mtime, _)| mtime > *best_mtime)
        {
            best = Some((mtime, name));
        }
    }
    best.map(|(_, name)| name)
}

fn main() {
    // Ignore SIGPIPE to avoid aborts when clients drop Unix domain socket connections
    unsafe {
        libc::signal(libc::SIGPIPE, libc::SIG_IGN);
    }

    // Bounded glibc malloc arenas: por defecto glibc crea hasta 8*ncpu arenas
    // (~50 hilos del daemon pueden inflar RSS). El shell lo hereda vía el
    // `environ` que pasa `spawn_and_wait_shell`.
    if std::env::var_os("MALLOC_ARENA_MAX").is_none() {
        // SAFETY (edition 2024): single-threaded at startup.
        unsafe {
            std::env::set_var("MALLOC_ARENA_MAX", "2");
        }
    }
    // glibc lee MALLOC_ARENA_MAX en el primer malloc (antes de main), así que
    // el set_var anterior llega tarde para este proceso; mallopt aplica el
    // límite a las arenas creadas desde aquí (los hilos nacen después de main).
    // SAFETY: mallopt es thread-safe y M_ARENA_MAX es una constant glibc.
    unsafe {
        libc::mallopt(libc::M_ARENA_MAX, 2);
    }
    // Acotar el thread pool por defecto de GLib: GTK/GIO crean hilos `pool-N`
    // bajo demanda y los mantienen inactivos sin límite.
    gtk4::glib::ThreadPool::set_max_unused_threads(Some(1));
    gtk4::glib::ThreadPool::stop_unused_threads();

    // BLOQUE 3 (systemd): aprovisionar el entorno que antes heredaba el
    // supervisor lanzado por Hyprland. Idempotente: si las variables ya
    // existen (arranque vía boot/Hyprland), el plan las sobrescribe con los
    // mismos valores. El shell lo hereda vía `environ` en `posix_spawn`.
    gpu_env::apply_detected();
    if std::env::var_os("WAYLAND_DISPLAY").is_none()
        && let Some(display) = detect_wayland_display()
    {
        // SAFETY (edition 2024): single-threaded aquí (antes de cualquier spawn).
        unsafe {
            std::env::set_var("WAYLAND_DISPLAY", display);
        }
    }

    let args: Vec<String> = std::env::args().skip(1).collect();

    // 1. If no arguments provided and daemon is already running, show status and exit
    if args.is_empty() {
        let sock = get_sock_path();
        if UnixStream::connect(&sock).is_ok() {
            println!(
                "WiredOS daemon is running. Use 'wiredos --help' for options or 'wiredos run <module>'."
            );
            return;
        }
    }

    // 2. If arguments provided, run in CLI dispatch mode
    if !args.is_empty() && args[0] != "daemon" {
        if let Err(e) = run_cli_command(&args) {
            eprintln!("[WiredOS] {}", e);
            std::process::exit(1);
        }
        return;
    }

    // 3. Strict Single-Instance Enforcement via kernel flock
    let lock_path = get_runtime_dir().join("wiredos.lock");
    let lock_file = match fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(&lock_path)
    {
        Ok(f) => f,
        Err(e) => {
            eprintln!(
                "[WiredOS] Cannot open lock file {}: {}",
                lock_path.display(),
                e
            );
            std::process::exit(1);
        }
    };

    use std::os::unix::io::AsRawFd;
    let lock_res = unsafe { libc::flock(lock_file.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) };
    if lock_res != 0 {
        eprintln!("[WiredOS] Core Daemon is already running (process locked). Exiting cleanly.");
        std::process::exit(0);
    }

    // Load persisted Vault ACL rules on daemon startup.
    vault::init_acl();

    println!("╔════════════════════════════════════════════════════════════╗");
    println!("║ WiredOS-Daemon / Copland Protocol — Native Rust IPC Core   ║");
    println!("║ High-Performance Wayland Backend | Zero-Bloat | Hardware   ║");
    println!("╚════════════════════════════════════════════════════════════╝");

    let sock_path = get_sock_path();
    let pipe_path = get_pipe_path();
    let pid_path = get_pid_path();
    install_shutdown_signal_handler(sock_path.clone());
    let axctl_sock = get_runtime_dir().join("axctl.sock");

    // 2. Clean up any stale files
    let _ = fs::remove_file(&sock_path);
    let _ = fs::remove_file(&pipe_path);
    let _ = fs::remove_file(&pid_path);
    let _ = fs::remove_file(&axctl_sock);

    // 3. Write PID
    let pid = std::process::id();
    let _ = fs::write(&pid_path, format!("{}\n", pid));

    // 4. Create FIFO for instant CLI command reception. A non-UTF-8 or
    // NUL-containing path is effectively impossible for our runtime dir;
    // if it ever happened we simply skip the FIFO (the reader thread
    // degrades gracefully when the pipe is missing).
    if let Some(c_pipe) = pipe_path
        .to_str()
        .and_then(|s| std::ffi::CString::new(s).ok())
    {
        unsafe {
            libc::mkfifo(c_pipe.as_ptr(), 0o666);
        }
    }

    // 5. Connect to Hyprland
    let hypr = Arc::new(HyprIpc::new());
    if hypr.is_some() {
        println!("[WiredOS-Daemon] Connected to Hyprland UNIX socket.");
    } else {
        println!("[WiredOS-Daemon] WARN: Hyprland instance not found, running standalone.");
    }

    // 5b. Shared Subscribers List
    let subscribers: Arc<Mutex<Vec<UnixStream>>> = Arc::new(Mutex::new(Vec::new()));
    vault::ensure_keepassxc_fdosecrets_enabled();

    // 6. Setup FIFO reader thread (Open with O_RDWR so it never reaches EOF)
    let pipe_path_clone = pipe_path.clone();
    let subs_fifo = Arc::clone(&subscribers);
    thread::spawn(move || {
        if let Ok(file) = OpenOptions::new()
            .read(true)
            .write(true)
            .open(&pipe_path_clone)
        {
            let reader = BufReader::new(file);
            for line in reader.lines().map_while(Result::ok) {
                let cmd = line.trim();
                if !cmd.is_empty() {
                    println!("[WiredOS-Daemon] FIFO command: {}", cmd);
                    let notify = serde_json::json!({
                        "id": 1,
                        "result": {
                            "service": "ui.command",
                            "data": cmd
                        }
                    });
                    let line = notify.to_string() + "\n";
                    let mut subs = lock_recover(&subs_fifo);
                    subs.retain_mut(|s| s.write_all(line.as_bytes()).is_ok());
                }
            }
        }
    });

    // 6b. NetworkManager D-Bus signals wake the broadcaster; no periodic status polling.
    let subs_net = Arc::clone(&subscribers);
    thread::spawn(move || {
        let changes = match network::monitor_changes() {
            Ok(changes) => changes,
            Err(error) => {
                eprintln!("[WiredOS-Daemon] NetworkManager monitor unavailable: {error}");
                return;
            }
        };
        let mut last_status = get_network_status();
        loop {
            if changes.recv().is_err() {
                break;
            }
            let curr = get_network_status();
            if curr != last_status {
                last_status = curr.clone();
                let notify = serde_json::json!({
                    "id": 1,
                    "result": {
                        "service": "network.state",
                        "data": curr
                    }
                });
                let line = notify.to_string() + "\n";
                let mut subs = lock_recover(&subs_net);
                subs.retain_mut(|s| s.write_all(line.as_bytes()).is_ok());
            }
        }
    });

    // 6c. BlueZ D-Bus signals wake the broadcaster; real-time device discovery without polling.
    let subs_bt = Arc::clone(&subscribers);
    thread::spawn(move || {
        let Ok(changes) = bluetooth::monitor_changes() else {
            return;
        };
        let mut last_status = get_bluetooth_status();
        loop {
            if changes.recv().is_err() {
                break;
            }
            let curr = get_bluetooth_status();
            if curr != last_status {
                last_status = curr.clone();
                broadcast_daemon_event(&subs_bt, "bluetooth.state", curr);
            }
        }
    });

    // 7. Bind UNIX domain socket for WiredOS shell clients (JSON-RPC)
    let listener = match UnixListener::bind(&sock_path) {
        Ok(l) => l,
        Err(e) => {
            eprintln!(
                "[WiredOS] Failed to bind wiredos.sock at {}: {}",
                sock_path.display(),
                e
            );
            std::process::exit(1);
        }
    };
    let _ = std::os::unix::fs::symlink(&sock_path, &axctl_sock);
    println!(
        "[WiredOS-Daemon] Listening for JSON-RPC on {}",
        sock_path.display()
    );

    // Configure hardware environment before launching the native shell.
    configure_hardware_environment();

    // never a runtime fallback.
    signal_processes_by_name("qs");
    thread::sleep(Duration::from_millis(150));
    println!("[WiredOS-Daemon] Launching native GTK shell (wiredos-shell)");
    thread::spawn(move || {
        let mut retry_delay = Duration::from_millis(500);
        loop {
            match spawn_and_wait_shell() {
                Ok(_status) => {
                    retry_delay = Duration::from_millis(500);
                    thread::sleep(Duration::from_millis(500));
                }
                Err(error) => {
                    eprintln!("[WiredOS-Daemon] Could not start/wait wiredos-shell: {error}");
                    thread::sleep(retry_delay);
                    retry_delay = (retry_delay * 2).min(Duration::from_secs(10));
                }
            }
        }
    });

    // 10. Persistent Clipboard Store on Disk
    let clipboard_store = Arc::new(Mutex::new(ClipboardStore::load(
        get_data_dir().join("clipboard_history.json"),
    )));

    // 10b. Native Application Manager & Desktop Grid Manager
    let app_manager = Arc::new(Mutex::new(AppManager::new()));
    {
        let watcher_apps = Arc::clone(&app_manager);
        crate::shared::app_search::start_desktop_watcher(move || {
            if let Ok(mut mgr) = watcher_apps.lock() {
                mgr.rescan();
            }
        });
    }
    let desktop_manager = Arc::new(Mutex::new(DesktopManager::new()));
    let emoji_engine = Arc::new(EmojiEngine::new(ui_path().join("assets/emojis.json")));
    let idle_monitors = Arc::new(idle::IdleMonitorManager::new());
    let keystore = Arc::new(Mutex::new(keystore::KeyStore::open_default()));
    let mods_manager = Arc::new(Mutex::new(mods::ModsManager::open_default(
        ui_path().to_string_lossy().into_owned(),
    )));
    let notes_manager = Arc::new(Mutex::new(NotesManager::new()));

    // Trim glibc arenas immediately after loading startup caches (emojis, apps, clipboard).
    // SAFETY: `malloc_trim` is thread-safe and only releases free top-of-heap pages.
    unsafe {
        libc::malloc_trim(0);
    }

    // Clipboard changes arrive through Wayland's data-control protocol.
    start_clipboard_watcher(Arc::clone(&clipboard_store), Arc::clone(&subscribers));
    bluetooth::spawn_sleep_watcher();

    let sleep_subs = Arc::clone(&subscribers);
    idle::spawn_sleep_dbus_watcher(move |event| {
        let cmds = current_sleep_commands();
        match event {
            "SUSPEND" => {
                // `get_network_status` drives the shared tokio network runtime with
                // `block_on`, which panics ("Cannot start a runtime from within a
                // runtime") when the calling thread already runs a runtime — this
                // sleep watcher owns one. Hop to a fresh thread and wait for the
                // result so the pre-sleep WiFi state is captured before we continue.
                let (tx, rx) = std::sync::mpsc::channel();
                std::thread::spawn(move || {
                    let wifi_on = get_network_status()
                        .get("wifi_enabled")
                        .and_then(serde_json::Value::as_bool)
                        .unwrap_or(false);
                    let _ = tx.send(wifi_on);
                });
                let wifi_on = rx
                    .recv_timeout(std::time::Duration::from_secs(3))
                    .unwrap_or(false);
                WIFI_ENABLED_BEFORE_SLEEP.store(wifi_on, std::sync::atomic::Ordering::Relaxed);
                if !idle::should_use_internal_sleep_lock(&cmds.before) {
                    execute_native_idle_command(&cmds.before);
                }
            }
            "WAKE" => {
                execute_native_idle_command(&cmds.after);
                if WIFI_ENABLED_BEFORE_SLEEP.swap(false, std::sync::atomic::Ordering::Relaxed) {
                    // Same runtime-nesting constraint as SUSPEND: re-enable WiFi and
                    // broadcast the new state from a fresh thread, not the watcher's.
                    let subs = Arc::clone(&sleep_subs);
                    std::thread::spawn(move || {
                        if network::set_enabled(true).is_ok() {
                            broadcast_daemon_event(&subs, "network.state", get_network_status());
                        }
                    });
                }
            }
            "LOCK" if !idle::should_use_internal_sleep_lock(&cmds.lock) => {
                execute_native_idle_command(&cmds.lock);
            }
            _ => {}
        }
        broadcast_daemon_event(&sleep_subs, "sleep", serde_json::json!({ "event": event }));
    });
    idle::spawn_master_idle_loop(Arc::clone(&idle_monitors), execute_native_idle_command);
    let pp_subs = Arc::clone(&subscribers);
    PowerManager::spawn_powerprofile_watcher(move |state| {
        broadcast_daemon_event(&pp_subs, "powerprofile.state", serde_json::json!(state));
    });

    let audio_subs = Arc::clone(&subscribers);
    HardwareManager::spawn_audio_watcher(move |event| match event {
        AudioWatchEvent::Volume { volume, muted } => {
            notify_shell_ipc(&format!("osd volume {volume} {muted}"));
            broadcast_daemon_event(
                &audio_subs,
                "audio.volumeChanged",
                serde_json::json!({ "volume": volume, "muted": muted }),
            );
        }
        AudioWatchEvent::MicVolume { volume, muted } => {
            notify_shell_ipc(&format!("osd mic {volume} {muted}"));
            broadcast_daemon_event(
                &audio_subs,
                "audio.micVolumeChanged",
                serde_json::json!({ "volume": volume, "muted": muted }),
            );
        }
        AudioWatchEvent::Nodes => {
            broadcast_daemon_event(&audio_subs, "audio.nodesChanged", serde_json::json!({}));
        }
    });

    let system_monitor = Arc::new((
        Mutex::new(SystemMonitorConfig::default()),
        std::sync::Condvar::new(),
    ));
    let system_monitor_sampler = Arc::clone(&system_monitor);
    let subs_timer = Arc::clone(&subscribers);
    thread::spawn(move || {
        let mut sampler = MetricsSampler::new();
        loop {
            let (interval_ms, disks) = {
                let (lock, cvar) = &*system_monitor_sampler;
                let mut guard = lock.lock().unwrap_or_else(|e| e.into_inner());
                while !guard.enabled {
                    guard = cvar.wait(guard).unwrap_or_else(|e| e.into_inner());
                }
                (
                    guard.interval_ms.max(metrics::MIN_UPDATE_INTERVAL_MS),
                    guard.disks.clone(),
                )
            };
            let data = sampler.sample(&disks);
            broadcast_daemon_event(&subs_timer, "systemmonitor", data);
            let (lock, cvar) = &*system_monitor_sampler;
            let guard = lock.lock().unwrap_or_else(|e| e.into_inner());
            if guard.enabled {
                let _ = cvar
                    .wait_timeout(guard, Duration::from_millis(interval_ms))
                    .unwrap_or_else(|e| e.into_inner());
            }
        }
    });

    // 13. Hyprland Event Streamer Thread
    let hypr_events = Arc::clone(&hypr);
    let subs_events = Arc::clone(&subscribers);
    thread::spawn(move || {
        if let Some(h) = (*hypr_events).clone() {
            let h_query = h.clone();
            let _ = h.listen_events(move |event| {
                // Forward raw event to all subscribers (eliminates client socat processes)
                let raw_msg = serde_json::json!({
                    "id": 1,
                    "result": {
                        "service": "hypr.event",
                        "data": {
                            "raw": event,
                            "workspace_id": parse_hypr_workspace_event_id(event)
                        }
                    }
                });
                let raw_line = raw_msg.to_string() + "\n";
                {
                    let mut subs = lock_recover(&subs_events);
                    subs.retain_mut(|stream| stream.write_all(raw_line.as_bytes()).is_ok());
                }

                if event.starts_with("workspace>>")
                    || event.starts_with("workspacev2>>")
                    || event.starts_with("focusedmon>>")
                    || event.starts_with("activewindow>>")
                    || event.starts_with("activewindowv2>>")
                    || event.starts_with("openwindow>>")
                    || event.starts_with("closewindow>>")
                    || event.starts_with("movewindow>>")
                    || event.starts_with("movewindowv2>>")
                    || event.starts_with("windowtitle>>")
                    || event.starts_with("windowtitlev2>>")
                    || event.starts_with("fullscreen>>")
                    || event.starts_with("changefloatingmode>>")
                {
                    // Query compositor state
                    let mons_res = h_query.query_json("monitors").unwrap_or_default();
                    let wss_res = h_query.query_json("workspaces").unwrap_or_default();
                    let wins_res = h_query.query_json("clients").unwrap_or_default();

                    let mons: serde_json::Value =
                        serde_json::from_str(&mons_res).unwrap_or(serde_json::json!([]));
                    let wss: serde_json::Value =
                        serde_json::from_str(&wss_res).unwrap_or(serde_json::json!([]));
                    let wins: serde_json::Value =
                        serde_json::from_str(&wins_res).unwrap_or(serde_json::json!([]));

                    let state_msg = serde_json::json!({
                        "id": 1,
                        "result": {
                            "service": "compositor.state",
                            "data": {
                                "monitors": mons,
                                "workspaces": wss,
                                "windows": wins
                            }
                        }
                    });
                    let line = state_msg.to_string() + "\n";
                    let mut subs = lock_recover(&subs_events);
                    subs.retain_mut(|stream| stream.write_all(line.as_bytes()).is_ok());
                }
            });
        }
    });

    // 14. Main Request Listener Loop
    // per connection. The shell generates ~6 RPC/s (each `backend::async_call`
    // opens a fresh connection) and thread-per-connection grew the daemon to
    // 44 threads with 16 stable `unix_stream_read_generic` readers. Four
    // named workers drain a queue instead: idle connections cost zero
    // threads, and `ipc::dispatch` (which can block on slow arms such as
    // screenshots or recording) stays isolated from the accept loop.
    const RPC_WORKERS: usize = 2;
    let (rpc_tx, rpc_rx) = std::sync::mpsc::channel::<UnixStream>();
    let rpc_rx = Arc::new(Mutex::new(rpc_rx));
    for worker_id in 0..RPC_WORKERS {
        let rx = Arc::clone(&rpc_rx);
        let context = ClientContext {
            hypr: Arc::clone(&hypr),
            subscribers: Arc::clone(&subscribers),
            clipboard_store: Arc::clone(&clipboard_store),
            app_manager: Arc::clone(&app_manager),
            desktop_manager: Arc::clone(&desktop_manager),
            emoji_engine: Arc::clone(&emoji_engine),
            idle_monitors: Arc::clone(&idle_monitors),
            keystore: Arc::clone(&keystore),
            mods_manager: Arc::clone(&mods_manager),
            notes_manager: Arc::clone(&notes_manager),
            system_monitor: Arc::clone(&system_monitor),
        };
        let _ = thread::Builder::new()
            .name(format!("wiredos-rpc-{worker_id}"))
            .spawn(move || {
                loop {
                    let stream = {
                        let guard = rx.lock().unwrap_or_else(|e| e.into_inner());
                        match guard.recv() {
                            Ok(stream) => stream,
                            Err(_) => break,
                        }
                    };
                    handle_client(stream, context.clone());
                }
            });
    }

    for stream in listener.incoming() {
        match stream {
            Ok(stream) => {
                if rpc_tx.send(stream).is_err() {
                    eprintln!("[WiredOS-Daemon] RPC pool unavailable; dropping connection.");
                    break;
                }
            }
            Err(e) => {
                eprintln!("[WiredOS-Daemon] Socket error: {}", e);
            }
        }
    }
}

fn handle_client(mut stream: UnixStream, context: ClientContext) {
    let Ok(stream_clone) = stream.try_clone() else {
        eprintln!("[WiredOS-Daemon] Cannot clone client stream; dropping connection.");
        return;
    };
    let mut reader = BufReader::new(stream_clone);
    let mut line = String::new();

    while let Ok(n) = reader.read_line(&mut line) {
        if n == 0 {
            break;
        }
        let trimmed = line.trim();
        if trimmed.is_empty() {
            line.clear();
            continue;
        }

        if let Ok(req) = serde_json::from_str::<serde_json::Value>(trimmed) {
            let id = req.get("id").and_then(|v| v.as_i64()).unwrap_or(1);
            let method = req.get("method").and_then(|v| v.as_str()).unwrap_or("");
            let params = req.get("params").cloned().unwrap_or(serde_json::json!({}));

            // `src/ipc/` (dominios funcionales); `handle_client` conserva el
            // bucle de lectura y el control de flujo original.
            let outcome = ipc::dispatch(&mut stream, id, method, &params, &context);
            // `subscribers` and the client never writes on that connection
            // again (the daemon pushes events into the clone). Release the
            // worker slot right away; the event-loop `retain` prunes dead
            // clones when a push write fails.
            if method == "subscribe" {
                break;
            }
            match outcome {
                ipc::ArmOutcome::Done => {}
                ipc::ArmOutcome::Continue => continue,
                ipc::ArmOutcome::ClearedContinue => {
                    line.clear();
                    continue;
                }
            }
        }
        line.clear();
    }
}

fn resolve_shell_binary_from(current_exe: Option<&Path>) -> Option<PathBuf> {
    if let Some(exe) = current_exe {
        let sibling = exe.with_file_name("wiredos-shell");
        if sibling.is_file() {
            return Some(sibling);
        }
    }
    gtk4::glib::find_program_in_path("wiredos-shell").filter(|path| path.is_file())
}

fn spawn_and_wait_shell() -> std::io::Result<libc::c_int> {
    use std::ffi::CString;
    use std::os::unix::ffi::OsStrExt;

    let current_exe = std::env::current_exe().ok();
    let binary = resolve_shell_binary_from(current_exe.as_deref()).ok_or_else(|| {
        std::io::Error::new(
            std::io::ErrorKind::NotFound,
            "wiredos-shell binary not found adjacent to daemon or in PATH",
        )
    })?;
    let exe_cstr = CString::new(binary.as_os_str().as_bytes()).map_err(|_| {
        std::io::Error::new(std::io::ErrorKind::InvalidInput, "NUL byte in shell path")
    })?;

    unsafe extern "C" {
        static environ: *const *mut libc::c_char;
    }

    let mut pid: libc::pid_t = 0;
    let argv: [*mut libc::c_char; 2] = [exe_cstr.as_ptr().cast_mut(), std::ptr::null_mut()];
    // SAFETY: `exe_cstr`, `argv`, and `environ` are valid null-terminated C strings/arrays for `posix_spawn`.
    let spawn_rc = unsafe {
        libc::posix_spawn(
            &mut pid,
            exe_cstr.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            argv.as_ptr(),
            environ.cast_mut(),
        )
    };
    if spawn_rc != 0 {
        return Err(std::io::Error::from_raw_os_error(spawn_rc));
    }

    let mut status: libc::c_int = 0;
    loop {
        // SAFETY: `pid` was just returned by `posix_spawn` and `status` is a valid stack pointer.
        let waited = unsafe { libc::waitpid(pid, &mut status, 0) };
        if waited < 0 {
            let err = std::io::Error::last_os_error();
            if err.kind() == std::io::ErrorKind::Interrupted {
                continue;
            }
            return Err(err);
        }
        return Ok(status);
    }
}

fn volume_protection_enabled() -> bool {
    state::get()
        .ok()
        .and_then(|s| s.get("volumeProtectionEnabled").and_then(|v| v.as_bool()))
        .unwrap_or(true)
}

fn software_brightness_get() -> i64 {
    state::get()
        .ok()
        .and_then(|doc| doc.get("softwareBrightness").and_then(|v| v.as_i64()))
        .unwrap_or(75)
        .clamp(0, 100)
}

fn sync_brightness_enabled() -> bool {
    state::get()
        .ok()
        .and_then(|s| s.get("syncBrightness").and_then(|v| v.as_bool()))
        .unwrap_or(false)
}

fn broadcast_daemon_event(
    subscribers: &Arc<Mutex<Vec<UnixStream>>>,
    service: &str,
    data: serde_json::Value,
) {
    let msg = serde_json::json!({
        "id": 1,
        "result": {
            "service": service,
            "data": data,
        }
    });
    let line = format!("{msg}\n");
    if let Ok(mut subs) = subscribers.lock() {
        subs.retain_mut(|stream| stream.write_all(line.as_bytes()).is_ok());
    }
}

fn notify_shell_ipc(cmd: &str) {
    if let Ok(mut s) = UnixStream::connect("/tmp/wiredos_ipc.sock") {
        let _ = s.write_all(format!("{cmd}\n").as_bytes());
    }
}

fn detect_compositor_name() -> &'static str {
    if std::env::var_os("NIRI_SOCKET").is_some() {
        "niri"
    } else if std::env::var_os("MANGO_SOCKET").is_some() {
        "mango"
    } else {
        "hyprland"
    }
}

fn parse_hypr_workspace_event_id(line: &str) -> Option<i32> {
    let parsed = if let Some(rest) = line.strip_prefix("workspace>>") {
        rest.trim().parse::<i32>().ok()
    } else if let Some(rest) = line.strip_prefix("workspacev2>>") {
        rest.split(',').next()?.trim().parse::<i32>().ok()
    } else if let Some(rest) = line.strip_prefix("focusedmon>>") {
        rest.split(',').nth(1)?.trim().parse::<i32>().ok()
    } else {
        None
    }?;
    (parsed > 0).then_some(parsed)
}

fn resolve_compositor_dispatch(full_cmd: &[String]) -> Option<String> {
    if full_cmd.len() >= 3 && full_cmd[0] == "workspace" && full_cmd[1] == "switch" {
        return Some(format!("workspace {}", full_cmd[2]));
    }
    if full_cmd.len() >= 2 && full_cmd[0] == "workspace" && full_cmd[1] == "toggle-special" {
        return Some(match full_cmd.get(2).filter(|s| !s.is_empty()) {
            Some(name) => format!("togglespecialworkspace {name}"),
            None => "togglespecialworkspace".to_string(),
        });
    }
    if full_cmd.len() >= 3 && full_cmd[0] == "window" && full_cmd[1] == "close" {
        return Some(format!("closewindow address:{}", full_cmd[2]));
    }
    if full_cmd.len() >= 3 && full_cmd[0] == "window" && full_cmd[1] == "focus" {
        return Some(format!("focuswindow address:{}", full_cmd[2]));
    }
    if full_cmd.len() >= 3 && full_cmd[0] == "window" && full_cmd[1] == "move-to-workspace-silent" {
        return Some(match full_cmd.get(3).filter(|s| !s.is_empty()) {
            Some(addr) => format!("movetoworkspacesilent {},address:{addr}", full_cmd[2]),
            None => format!("movetoworkspacesilent {}", full_cmd[2]),
        });
    }
    if full_cmd.len() >= 3 && full_cmd[0] == "monitor" && full_cmd[1] == "focus" {
        return Some(format!("focusmonitor {}", full_cmd[2]));
    }
    if full_cmd.len() >= 3 && full_cmd[0] == "system" && full_cmd[1] == "execute" {
        return Some(full_cmd[2..].join(" "));
    }
    None
}

#[cfg(test)]
#[path = "../test/daemon_main/annotation_decode_tests.rs"]
mod annotation_decode_tests;
#[cfg(test)]
#[path = "../test/daemon_main/clipboard_store_tests.rs"]
mod clipboard_store_tests;
#[cfg(test)]
#[path = "../test/daemon_main/clipboard_tests.rs"]
mod clipboard_tests;
#[cfg(test)]
#[path = "../test/daemon_main/nightlight_ipc_tests.rs"]
mod nightlight_ipc_tests;
#[cfg(test)]
#[path = "../test/daemon_main/screenshot_delete_tests.rs"]
mod screenshot_delete_tests;
#[cfg(test)]
#[path = "../test/daemon_main/shell_supervisor_tests.rs"]
mod shell_supervisor_tests;
#[cfg(test)]
#[path = "../test/daemon_main/tool_action_tests.rs"]
mod tool_action_tests;
#[cfg(test)]
#[path = "../test/daemon_main/wayland_discovery_tests.rs"]
mod wayland_discovery_tests;
use crate::daemon::{
    apps, barcode, bluetooth, compositor_toml, easyeffects, emoji, gpu_env, hardware, idle, ipc,
    keybinds, keystore, mods, notes, ocr, recorder, special, vault, virtual_keyboard, window_ops,
};
