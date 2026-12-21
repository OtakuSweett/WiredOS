//! `wiredos-install` — instalador nativo de escritorio Arch/CachyOS
//! (reemplaza a `install.sh`, eliminado): perfil hardware vía sysfs PCI,
//! paquetes, build Rust, binarios a `~/.local/bin`, symlinks de config con
//! backup, y resolved DoT+DNSSEC + systemd por D-Bus nativo.
//!
//! Requiere root (pacman, /etc, system bus): `sudo wiredos-install`. El home
//! de usuario se resuelve vía `SUDO_USER` (passwd), y todo artefacto creado
//! como root se `lchown` de vuelta al usuario.
//!
//! Excepciones documentadas (instaladores/build tools de sistema, sin
//! alternativa kernel): `pacman` (gestor de paquetes), `cargo`/`rustup`
//! (toolchain de build). Cero sh, cero Python: toda la lógica es Rust.

mod config;
mod hw;
#[cfg(test)]
#[path = "../../test/install_main/tests.rs"]
mod tests;
use std::path::{Path, PathBuf};
use std::process::Command;

const CORE_PKGS: [&str; 21] = [
    "hyprland",
    "uwsm",
    "hyprpolkitagent",
    "xdg-desktop-portal-hyprland",
    "gtk4",
    "gtk4-layer-shell",
    "slurp",
    "wl-clip-persist",
    "wlsunset",
    "kitty",
    "yazi",
    "zed",
    "cifs-utils",
    "rustup",
    "pkgconf",
    "gcc",
    "make",
    "pipewire",
    "pipewire-pulse",
    "wireplumber",
    "nftables",
];
const LAPTOP_PKGS: [&str; 3] = ["brightnessctl", "intel-media-driver", "libva-utils"];

/// Binarios que se instalan en `~/.local/bin` (take-screenshot fuera: el
/// daemon ya tiene subcomando `screenshot` — redundancia eliminada).
const INSTALLED_BINS: [&str; 3] = ["wiredos-shell", "wiredos-daemon", "wiredos-boot"];

struct Args {
    profile: Option<String>,
    skip_pkgs: bool,
}

fn parse_args() -> Result<Args, String> {
    let mut args = Args {
        profile: None,
        skip_pkgs: false,
    };
    let mut it = std::env::args().skip(1);
    while let Some(a) = it.next() {
        match a.as_str() {
            "--profile" => {
                args.profile = Some(it.next().ok_or("--profile requiere valor")?);
            }
            "--skip-pkgs" => args.skip_pkgs = true,
            "-h" | "--help" => {
                println!(
                    "Usage: sudo wiredos-install [--profile auto|desktop|laptop] [--skip-pkgs]"
                );
                std::process::exit(0);
            }
            other => return Err(format!("argumento desconocido: {other}")),
        }
    }
    Ok(args)
}

/// Home del usuario real bajo sudo (SUDO_USER → passwd), fallback HOME.
fn user_home() -> Option<(PathBuf, Option<(u32, u32)>)> {
    if let Ok(su) = std::env::var("SUDO_USER")
        && let Ok(Some(u)) = nix::unistd::User::from_name(&su)
    {
        return Some((u.dir, Some((u.uid.as_raw(), u.gid.as_raw()))));
    }
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .map(|h| (h, None))
}

/// Raíz del repo: `WIREDOS_REPO` → heurística del exe (target/release/..) → CWD.
fn repo_dir() -> PathBuf {
    if let Ok(r) = std::env::var("WIREDOS_REPO") {
        return PathBuf::from(r);
    }
    if let Ok(exe) = std::env::current_exe()
        && let Some(bin_dir) = exe.parent().and_then(|p| p.parent())
        && bin_dir.join("Cargo.toml").is_file()
    {
        return bin_dir.to_path_buf();
    }
    std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
}

fn pacman(pkgs: &[&str]) -> Result<(), String> {
    let status = Command::new("pacman")
        .arg("-S")
        .args(["--needed", "--noconfirm"])
        .args(pkgs)
        .status()
        .map_err(|e| e.to_string())?;
    if status.success() {
        Ok(())
    } else {
        Err("pacman falló".into())
    }
}

fn build(repo: &Path) -> Result<(), String> {
    if config::find_in_path("cargo").is_none() {
        // Excepción documentada: rustup es la toolchain oficial de Rust.
        let _ = Command::new("rustup").args(["default", "stable"]).status();
    }
    let status = Command::new("cargo")
        .args(["build", "--release"])
        .arg("--manifest-path")
        .arg(repo.join("Cargo.toml"))
        .status()
        .map_err(|e| e.to_string())?;
    if status.success() {
        Ok(())
    } else {
        Err("cargo build falló".into())
    }
}

/// Copia binario a ~/.local/bin con 0755 y chown opcional al usuario.
fn install_bin(
    repo: &Path,
    bin: &str,
    dest_dir: &Path,
    owner: Option<(u32, u32)>,
) -> Result<(), String> {
    let src = repo.join("target/release").join(bin);
    if !src.is_file() {
        return Err(format!("{bin} no compilado"));
    }
    std::fs::create_dir_all(dest_dir).map_err(|e| e.to_string())?;
    let dst = dest_dir.join(bin);
    std::fs::copy(&src, &dst).map_err(|e| e.to_string())?;
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(&dst, std::fs::Permissions::from_mode(0o755))
        .map_err(|e| e.to_string())?;
    if let Some((uid, gid)) = owner {
        let _ = fstab_chown(&dst, uid, gid);
    }
    Ok(())
}

fn fstab_chown(path: &Path, uid: u32, gid: u32) -> std::io::Result<()> {
    use std::ffi::CString;
    use std::os::unix::ffi::OsStrExt;
    let c = CString::new(path.as_os_str().as_bytes())
        .map_err(|_| std::io::Error::other("path con NUL"))?;
    // SAFETY: CString vivo durante la llamada.
    let rc = unsafe { libc::lchown(c.as_ptr(), uid, gid) };
    if rc == 0 {
        Ok(())
    } else {
        Err(std::io::Error::last_os_error())
    }
}

/// Espejo nativo de `link_config` del bash: backup de ficheros reales,
/// reemplazo de symlinks, symlink nuevo.
fn link_config(
    src: &Path,
    dst: &Path,
    backup_dir: &Path,
    owner: Option<(u32, u32)>,
) -> Result<(), String> {
    if let Some(parent) = dst.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    match config::link_action(dst.symlink_metadata().ok()) {
        config::LinkAction::BackupThenLink => {
            std::fs::create_dir_all(backup_dir).map_err(|e| e.to_string())?;
            let name = dst.file_name().ok_or("dst sin nombre")?;
            std::fs::rename(dst, backup_dir.join(name)).map_err(|e| e.to_string())?;
        }
        config::LinkAction::ReplaceSymlink => {
            std::fs::remove_file(dst).map_err(|e| e.to_string())?;
        }
        config::LinkAction::Link => {}
    }
    std::os::unix::fs::symlink(src, dst).map_err(|e| e.to_string())?;
    if let Some((uid, gid)) = owner {
        let _ = fstab_chown(dst, uid, gid);
    }
    Ok(())
}

fn run() -> i32 {
    if nix::unistd::geteuid().as_raw() != 0 {
        eprintln!("wiredos-install: ejecuta como root: sudo wiredos-install");
        return 2;
    }
    let args = match parse_args() {
        Ok(a) => a,
        Err(e) => {
            eprintln!("wiredos-install: {e}");
            return 2;
        }
    };
    let Some((home, owner)) = user_home() else {
        eprintln!("wiredos-install: no se pudo resolver el home de usuario");
        return 2;
    };
    let repo = repo_dir();
    let active = hw::profile(args.profile.as_deref(), Path::new("/sys"));
    println!("[WiredOS] Perfil de hardware: {active}");

    if !args.skip_pkgs {
        println!("[WiredOS] Instalando paquetes Arch/CachyOS...");
        if let Err(e) = pacman(&CORE_PKGS) {
            eprintln!("wiredos-install: {e}");
            return 1;
        }
        if active == "laptop"
            && let Err(e) = pacman(&LAPTOP_PKGS)
        {
            eprintln!("wiredos-install: {e}");
            return 1;
        }
    }

    println!("[WiredOS] Compilando binarios Rust...");
    if let Err(e) = build(&repo) {
        eprintln!("wiredos-install: {e}");
        return 1;
    }

    let bin_dir = home.join(".local/bin");
    for bin in INSTALLED_BINS {
        if let Err(e) = install_bin(&repo, bin, &bin_dir, owner) {
            eprintln!("wiredos-install: WARN {bin}: {e}");
        }
    }

    // zed → zeditor si existe (espejo bash, scan PATH nativo).
    if config::find_in_path("zed").is_none()
        && let Some(zeditor) = config::find_in_path("zededitor")
    {
        let _ = std::os::unix::fs::symlink(zeditor, bin_dir.join("zed"));
    }

    let stamp = chrono::Local::now().format("%Y%m%d_%H%M%S");
    let backup_dir = home
        .join(".config")
        .join(format!(".wiredos_backup_{stamp}"));
    println!("[WiredOS] Linkeando configuración...");
    for (src, dst) in config::config_pairs(&repo, &home) {
        if !src.exists() {
            println!("  skip (no existe): {}", src.display());
            continue;
        }
        if let Err(e) = link_config(&src, &dst, &backup_dir, owner) {
            eprintln!("wiredos-install: WARN {}: {e}", dst.display());
        }
    }

    println!("[WiredOS] resolved DoT+DNSSEC y servicios systemd...");
    if let Err(e) = std::fs::write("/etc/systemd/resolved.conf", config::RESOLVED_CONF) {
        eprintln!("wiredos-install: WARN resolved.conf: {e}");
    }
    if let Ok(conn) = zbus::blocking::Connection::system() {
        let mgr = zbus::blocking::Proxy::new(
            &conn,
            "org.freedesktop.systemd1",
            "/org/freedesktop/systemd1",
            "org.freedesktop.systemd1.Manager",
        );
        if let Ok(mgr) = mgr {
            // Firma real: EnableUnitFiles(as bb) → (b, a(sss))
            let _ = mgr.call::<_, _, (bool, Vec<(String, String, String)>)>(
                "EnableUnitFiles",
                &(
                    vec!["systemd-resolved.service", "nftables.service"],
                    false,
                    false,
                ),
            );
            for u in ["systemd-resolved.service", "nftables.service"] {
                let _ =
                    mgr.call::<_, _, zbus::zvariant::OwnedObjectPath>("StartUnit", &(u, "replace"));
            }
        }
    }
    // Unidad de usuario (hyprpolkitagent) vía el bus de sesión del usuario
    // real (/run/user/<uid>/bus): bajo sudo, Connection::session() apuntaría
    // al bus de root, que no existe.
    if let Some((uid, _)) = owner {
        let addr = format!("unix:path=/run/user/{uid}/bus");
        // SAFETY: instalador single-thread; zbus::session() lee estas vars al
        // conectar.
        unsafe {
            std::env::set_var("DBUS_SESSION_BUS_ADDRESS", &addr);
            std::env::set_var("XDG_RUNTIME_DIR", format!("/run/user/{uid}"));
        }
        if let Ok(conn) = zbus::blocking::Connection::session()
            && let Ok(mgr) = zbus::blocking::Proxy::new(
                &conn,
                "org.freedesktop.systemd1",
                "/org/freedesktop/systemd1",
                "org.freedesktop.systemd1.Manager",
            )
        {
            let _ = mgr.call::<_, _, (bool, Vec<(String, String, String)>)>(
                "EnableUnitFiles",
                &(vec!["hyprpolkitagent.service"], false, false),
            );
            let _ = mgr.call::<_, _, zbus::zvariant::OwnedObjectPath>(
                "StartUnit",
                &("hyprpolkitagent.service", "replace"),
            );
        }
    }

    println!("[WiredOS] Instalación completa (perfil '{active}').");
    println!(
        "[WiredOS] Binarios en {}; backups en {}.",
        bin_dir.display(),
        backup_dir.display()
    );
    0
}

fn main() {
    std::process::exit(run());
}
