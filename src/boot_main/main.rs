//! Native WiredOS session supervisor (`wiredos-boot`).
//!    (cero herramientas externas);
//! 4. spawn del daemon redirigiendo stdout/stderr al log;
//! 5. supervisión **event-driven con pidfd** (kernel ≥5.3): `poll()` bloqueante
//!    sobre el pidfd del hijo → 0 Hz en reposo, sin busy-poll de 5 s del bash.
//!    Fallback a tick de 5 s si el kernel no expone pidfd.
//!
//! Excepción documentada: `Command::new` sobre el **propio binario**
//! `wiredos-daemon` (fork/exec nativo de std; el supervisor existe para eso —
//! no es una herramienta de terceros).
//!
//! Env: `WIREDOS_BIN`, `WIREDOS_LOG`, `WIREDOS_MAX_WAIT`, `WIREDOS_SHELL`.

// Módulo compartido con el daemon (`src/daemon/gpu_env.rs`): misma matriz GPU/Mesa
// para el supervisor y para el arranque bajo systemd (BLOQUE 3).
#[path = "../daemon/gpu_env.rs"]
mod gpu;
mod procutil;

#[cfg(test)]
#[path = "../../test/boot_main/tests.rs"]
mod tests;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

const DAEMON_NAME: &str = "wiredos-daemon";
const LEGACY_NAME: &str = "wiredos";
const RESTART_BACKOFF: Duration = Duration::from_secs(2);
const FALLBACK_TICK: Duration = Duration::from_secs(5);
const DEFAULT_MAX_WAIT_SECS: u64 = 60;

/// Estado del supervisor: log abierto + binario resuelto + raíz de assets.
struct Boot {
    log: std::fs::File,
    bin: PathBuf,
}

impl Boot {
    fn log(&mut self, msg: &str) {
        let _ = writeln!(self.log, "{} [WiredOS] {}", timestamp(), msg);
    }
}

fn timestamp() -> String {
    chrono::Local::now().format("%H:%M:%S").to_string()
}

fn home_dir() -> PathBuf {
    if let Ok(h) = std::env::var("HOME")
        && !h.is_empty()
    {
        return PathBuf::from(h);
    }
    // Fallback sin env: passwd del uid actual.
    match nix::unistd::User::from_uid(nix::unistd::getuid()) {
        Ok(Some(u)) => u.dir,
        _ => PathBuf::from("/"),
    }
}

/// Espejo de la resolución bash: `WIREDOS_BIN` → `~/.local/bin/wiredos-daemon`
/// → `~/.local/bin/wiredos`.
fn resolve_bin_at(home: &Path) -> PathBuf {
    if let Ok(p) = std::env::var("WIREDOS_BIN") {
        let p = PathBuf::from(p);
        if p.is_file() {
            return p;
        }
    }
    let daemon = home.join(".local/bin/wiredos-daemon");
    if daemon.is_file() {
        return daemon;
    }
    home.join(".local/bin/wiredos")
}

/// Sesión realmente utilizable: el socket Wayland de `$WAYLAND_DISPLAY` en el
/// filesystem es la señal primaria (agnóstico al compositor: Hyprland, SwayFX
/// y Niri lo crean). La confirmación específica del compositor es opcional y
/// sólo se exige cuando su variable existe: Hyprland (`.socket2.sock`, espejo
/// nativo de `hyprctl instances`), `SWAYSOCK` o `NIRI_SOCKET` (rutas absolutas
/// al socket IPC). Sin ninguna de esas variables, el socket Wayland basta.
fn session_ready_at(
    runtime_dir: &Path,
    wayland: &str,
    hypr_sig: &str,
    sway_sock: &str,
    niri_sock: &str,
) -> bool {
    if wayland.is_empty() {
        return false;
    }
    if !runtime_dir.join(wayland).exists() {
        return false;
    }
    if !hypr_sig.is_empty() {
        return runtime_dir
            .join("hypr")
            .join(hypr_sig)
            .join(".socket2.sock")
            .exists();
    }
    if !sway_sock.is_empty() {
        return Path::new(sway_sock).exists();
    }
    if !niri_sock.is_empty() {
        return Path::new(niri_sock).exists();
    }
    true
}

fn session_ready() -> bool {
    let Ok(runtime) = std::env::var("XDG_RUNTIME_DIR") else {
        return false;
    };
    let Ok(wayland) = std::env::var("WAYLAND_DISPLAY") else {
        return false;
    };
    let hypr_sig = std::env::var("HYPRLAND_INSTANCE_SIGNATURE").unwrap_or_default();
    let sway_sock = std::env::var("SWAYSOCK").unwrap_or_default();
    let niri_sock = std::env::var("NIRI_SOCKET").unwrap_or_default();
    session_ready_at(
        Path::new(&runtime),
        &wayland,
        &hypr_sig,
        &sway_sock,
        &niri_sock,
    )
}

/// Abre (o crea) el log del supervisor.
fn open_log() -> Option<std::fs::File> {
    let path = std::env::var("WIREDOS_LOG")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("/tmp/wiredos-boot.log"));
    std::fs::OpenOptions::new()
        .append(true)
        .create(true)
        .open(path)
        .ok()
}

/// Exporta `WIREDOS_SHELL` sólo si los assets UI existen (espejo bash).
fn export_shell_root(boot: &mut Boot) {
    let root = std::env::var("WIREDOS_SHELL").unwrap_or_else(|_| {
        let data = std::env::var("XDG_DATA_HOME")
            .ok()
            .filter(|s| !s.is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| home_dir().join(".local/share"));
        data.join("wiredos/ui").to_string_lossy().into_owned()
    });
    let root = PathBuf::from(root);
    if root.join("assets/emojis.json").is_file() {
        // SAFETY: single-thread durante el arranque del supervisor.
        unsafe { std::env::set_var("WIREDOS_SHELL", &root) };
        boot.log(&format!("using UI assets from {}", root.display()));
    } else {
        boot.log(&format!(
            "WARN: UI assets not found under {}; daemon will use installed assets",
            root.display()
        ));
    }
}

/// Abre un pidfd (kernel ≥5.3). `None` si no está disponible.
///
/// `libc` 0.2 no exporta `SYS_pidfd_open`; el número 434 es estable en las
/// dos arquitecturas reales del proyecto (x86_64 desktop, aarch64 Pi).
#[cfg(any(target_arch = "x86_64", target_arch = "aarch64"))]
const SYS_PIDFD_OPEN: libc::c_long = 434;

fn pidfd_open(pid: u32) -> Option<i32> {
    // SAFETY: syscall pura con argumentos triviales; el fd devuelto se cierra.
    let fd = unsafe { libc::syscall(SYS_PIDFD_OPEN, pid as i32, 0u32) };
    if fd < 0 { None } else { Some(fd as i32) }
}

/// Bloquea hasta que el proceso Associated al pidfd muera. `true` = exito,
/// `false` = pidfd no disponible (el llamador cae al fallback de tick).
fn pidfd_wait(pidfd: i32) -> bool {
    let mut pfd = libc::pollfd {
        fd: pidfd,
        events: libc::POLLIN,
        revents: 0,
    };
    // SAFETY: pfd apilado válido; poll bloqueante sin timeout.
    let r = unsafe { libc::poll(&mut pfd, 1, -1) };
    // SAFETY: close sobre fd propio.
    unsafe { libc::close(pidfd) };
    r >= 0
}

/// Espera la salida de un hijo: pidfd event-driven, con reap vía `Child`.
fn wait_child_exit(child: &mut Child) {
    if let Some(fd) = pidfd_open(child.id())
        && pidfd_wait(fd)
    {
        let _ = child.wait(); // ya murió: reap inmediato, sin zombie
        return;
    }
    // Fallback kernel sin pidfd: tick de 5 s (idéntico al bash).
    loop {
        match child.try_wait() {
            Ok(Some(_)) => return,
            Ok(None) => std::thread::sleep(FALLBACK_TICK),
            Err(_) => return,
        }
    }
}

/// Espera la salida de un proceso adoptado (no-hijo): pidfd, o tick.
fn wait_adopted_exit(pid: u32) {
    if let Some(fd) = pidfd_open(pid)
        && pidfd_wait(fd)
    {
        return;
    }
    while procutil::pid_alive(pid) {
        std::thread::sleep(FALLBACK_TICK);
    }
}

/// Spawn del daemon con stdout/stderr al log (espejo `"$BIN" >>"$LOG" 2>&1 &`).
fn spawn_daemon(boot: &Boot) -> std::io::Result<Child> {
    let file = std::fs::OpenOptions::new()
        .append(true)
        .create(true)
        .open(log_path())?;
    let stdout = Stdio::from(file.try_clone()?);
    Command::new(&boot.bin)
        .stdin(Stdio::null())
        // Bounded glibc malloc arenas para el daemon (y el shell que lanza);
        // ver `MALLOC_ARENA_MAX` en daemon_main/main.rs.
        .env("MALLOC_ARENA_MAX", "2")
        .stdout(stdout)
        .stderr(Stdio::from(
            std::fs::OpenOptions::new()
                .append(true)
                .create(true)
                .open(log_path())?,
        ))
        .spawn()
}

fn log_path() -> PathBuf {
    std::env::var("WIREDOS_LOG")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("/tmp/wiredos-boot.log"))
}

fn max_wait() -> Duration {
    let secs = std::env::var("WIREDOS_MAX_WAIT")
        .ok()
        .and_then(|v| v.parse::<u64>().ok())
        .unwrap_or(DEFAULT_MAX_WAIT_SECS);
    Duration::from_secs(secs)
}

/// Bucle principal: spawn → esperar salida → adoptar reinicio externo o
/// relanzar con backoff. Bloqueante para siempre (uwsm lo gestiona como
/// servicio, igual que el bash).
fn supervise_forever(boot: &mut Boot) {
    loop {
        let mut child = match spawn_daemon(boot) {
            Ok(c) => c,
            Err(e) => {
                boot.log(&format!("spawn failed: {e}"));
                std::thread::sleep(RESTART_BACKOFF);
                continue;
            }
        };
        boot.log(&format!("wiredos pid={}", child.id()));
        wait_child_exit(&mut child);
        let _ = child.wait();
        boot.log("wiredos exited");

        // ¿Reinicio externo? (espejo del pgrep+adopt del bash)
        if let Some(ext) = procutil::pids_by_name(DAEMON_NAME).into_iter().next() {
            boot.log(&format!("adopting external instance pid={ext}"));
            wait_adopted_exit(ext);
            continue;
        }
        boot.log(&format!("restarting in {}s", RESTART_BACKOFF.as_secs()));
        std::thread::sleep(RESTART_BACKOFF);
    }
}

fn run() -> i32 {
    gpu::apply_detected();

    let Some(log) = open_log() else {
        eprintln!("wiredos-boot: cannot open log file");
        return 1;
    };
    let mut boot = Boot {
        log,
        bin: resolve_bin_at(&home_dir()),
    };
    boot.log("Starting WiredOS native supervisor...");

    // Dedupe espejo bash: daemon ya corriendo → nada que hacer, exit 0.
    if !procutil::pids_by_name(DAEMON_NAME).is_empty()
        || !procutil::pids_by_name(LEGACY_NAME).is_empty()
    {
        boot.log("wiredos-daemon / wiredos already running, nothing to do");
        return 0;
    }

    if !boot.bin.is_file() {
        boot.log(&format!(
            "FATAL: {} missing or not executable",
            boot.bin.display()
        ));
        return 1;
    }

    export_shell_root(&mut boot);

    // Espera de sesión (espejo del bucle hyprctl, vía sockets nativos).
    let start = Instant::now();
    let deadline = max_wait();
    while start.elapsed() < deadline && !session_ready() {
        std::thread::sleep(Duration::from_millis(100));
    }
    if session_ready() {
        boot.log("session ready (wayland + hyprland sockets)");
    } else {
        boot.log("WARN: session not confirmed after wait; proceeding anyway");
    }

    boot.log(&format!(
        "starting native WiredOS shell daemon: {}",
        boot.bin.display()
    ));
    supervise_forever(&mut boot);
    0
}

fn main() {
    std::process::exit(run());
}
