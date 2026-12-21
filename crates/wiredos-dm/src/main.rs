//! `wiredos-dm`: ultra-lightweight native PAM Display Manager supervisor.
//!
//! Zero GTK / GLib / Tokio dependencies. Creates a `socketpair(AF_UNIX)`,
//! spawns an isolated unprivileged Wayland compositor (`Hyprland`) running
//! `wiredos-greeter`, authenticates via `libpam.so.0`, completely destroys the
//! greeter process group on success (0 B residual RAM/VRAM), and launches the
//! real user session.
//!
//! Sessions are discovered dynamically from the freedesktop session
//! directories (`/usr/share/wayland-sessions`,
//! `/usr/local/share/wayland-sessions`, `/usr/share/xsessions`), advertised to
//! the greeter over the IPC socket (`SessionList`), and the chosen session's
//! `Exec` is launched verbatim with matching `XDG_*` environment. The last
//! used session is persisted in `/var/lib/wiredos-dm/last-session`.

mod pam;
mod proto;
mod sessions;
mod tty_login;
mod users;

use pam::PamSession;
use proto::{ClientMsg, ServerMsg, read_client_msg, validate_username, write_server_msg};
use sessions::SessionEntry;
use std::ffi::{CStr, CString, c_int};
use std::fs::{self, File};
use std::os::fd::{FromRawFd, RawFd};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitCode, Stdio};
use std::thread;
use std::time::{Duration, Instant};
use tty_login::{TtyAction, prompt_login, show_establishing};

const VT_ACTIVATE: libc::c_ulong = 0x5606;
const VT_WAITACTIVE: libc::c_ulong = 0x5607;
const TIOCSCTTY: libc::c_ulong = 0x540e;

struct Config {
    vt: u32,
    greeter_mode: bool,
    default_user: String,
    greeter_user: String,
    greeter_bin: PathBuf,
    compositor_cmd: PathBuf,
    compositor_config: PathBuf,
    pam_service: Option<String>,
    session_cmd: Vec<String>,
    /// True when `--session-cmd` was passed explicitly on the CLI: the
    /// selector-discovered session is then ignored and the override wins.
    session_cmd_explicit: bool,
    dry_run: bool,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            vt: 1,
            greeter_mode: false,
            default_user: String::new(),
            greeter_user: "_wiredos".to_string(),
            greeter_bin: PathBuf::from("/usr/local/bin/wiredos-greeter"),
            compositor_cmd: PathBuf::from("/usr/bin/Hyprland"),
            compositor_config: PathBuf::from("/etc/wiredos/greeter-hyprland.conf"),
            pam_service: None,
            session_cmd: vec![
                "uwsm".to_string(),
                "start".to_string(),
                "-e".to_string(),
                "-D".to_string(),
                "Hyprland".to_string(),
                "hyprland.desktop".to_string(),
            ],
            session_cmd_explicit: false,
            dry_run: false,
        }
    }
}

struct PasswdEntry {
    uid: libc::uid_t,
    gid: libc::gid_t,
    home: String,
    shell: String,
}

fn lookup_user(name: &str) -> Result<PasswdEntry, String> {
    let c_name = CString::new(name).map_err(|_| "invalid user name".to_string())?;
    let mut pwd: libc::passwd = unsafe { std::mem::zeroed() };
    let mut result: *mut libc::passwd = std::ptr::null_mut();
    let mut buf = vec![0i8; 4096];
    let rc = unsafe {
        libc::getpwnam_r(
            c_name.as_ptr(),
            &mut pwd,
            buf.as_mut_ptr(),
            buf.len(),
            &mut result,
        )
    };
    if rc != 0 || result.is_null() {
        return Err(format!("user '{name}' not found"));
    }
    let home = if pwd.pw_dir.is_null() {
        "/".to_string()
    } else {
        unsafe { CStr::from_ptr(pwd.pw_dir) }
            .to_str()
            .unwrap_or("/")
            .to_string()
    };
    let shell = if pwd.pw_shell.is_null() {
        "/bin/sh".to_string()
    } else {
        unsafe { CStr::from_ptr(pwd.pw_shell) }
            .to_str()
            .unwrap_or("/bin/sh")
            .to_string()
    };
    Ok(PasswdEntry {
        uid: pwd.pw_uid,
        gid: pwd.pw_gid,
        home,
        shell,
    })
}

fn resolve_pam_service(requested: Option<&str>) -> String {
    if let Some(name) = requested {
        return name.to_string();
    }
    if Path::new("/etc/pam.d/wiredos-dm").is_file() {
        "wiredos-dm".to_string()
    } else {
        "login".to_string()
    }
}

fn parse_args() -> Result<Option<Config>, String> {
    let mut cfg = Config::default();
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--vt" => {
                let v = args
                    .next()
                    .ok_or_else(|| "missing value for --vt".to_string())?;
                let vt: u32 = v.parse().map_err(|_| format!("invalid --vt '{v}'"))?;
                if vt == 0 || vt > 63 {
                    return Err(format!("--vt out of range (1..=63): {vt}"));
                }
                cfg.vt = vt;
            }
            "--mode" => {
                let v = args
                    .next()
                    .ok_or_else(|| "missing value for --mode".to_string())?;
                match v.as_str() {
                    "native" | "tty" => cfg.greeter_mode = false,
                    "greeter" => cfg.greeter_mode = true,
                    other => return Err(format!("invalid --mode '{other}' (use native|greeter)")),
                }
            }
            "--user" => {
                cfg.default_user = args
                    .next()
                    .ok_or_else(|| "missing value for --user".to_string())?;
            }
            "--greeter-user" => {
                cfg.greeter_user = args
                    .next()
                    .ok_or_else(|| "missing value for --greeter-user".to_string())?;
            }
            "--greeter-bin" => {
                let v = args
                    .next()
                    .ok_or_else(|| "missing value for --greeter-bin".to_string())?;
                cfg.greeter_bin = PathBuf::from(v);
            }
            "--compositor-cmd" => {
                let v = args
                    .next()
                    .ok_or_else(|| "missing value for --compositor-cmd".to_string())?;
                cfg.compositor_cmd = PathBuf::from(v);
            }
            "--compositor-config" => {
                let v = args
                    .next()
                    .ok_or_else(|| "missing value for --compositor-config".to_string())?;
                cfg.compositor_config = PathBuf::from(v);
            }
            "--pam-service" => {
                let v = args
                    .next()
                    .ok_or_else(|| "missing value for --pam-service".to_string())?;
                cfg.pam_service = Some(v);
            }
            "--session-cmd" => {
                let rest: Vec<String> = args.collect();
                if rest.is_empty() {
                    return Err("--session-cmd requires at least one argument".to_string());
                }
                cfg.session_cmd = rest;
                cfg.session_cmd_explicit = true;
                break;
            }
            "--dry-run" => {
                cfg.dry_run = true;
            }
            "-h" | "--help" => {
                println!(
                    "Usage: wiredos-dm [OPTIONS] [--session-cmd CMD ...]\n\
                     Options:\n\
                       --vt N                  Virtual terminal number (default: 1)\n\
                       --greeter-user USER     Unprivileged greeter user (default: _wiredos)\n\
                       --greeter-bin PATH      Greeter binary path\n\
                       --compositor-cmd PATH   Compositor binary (default: /usr/bin/Hyprland)\n\
                       --compositor-config P   Greeter Hyprland config path\n\
                       --pam-service NAME      PAM service (default: wiredos-dm or login)\n\
                       --dry-run               Print resolved plan and exit without switching VT"
                );
                return Ok(None);
            }
            other => return Err(format!("unknown argument '{other}'")),
        }
    }
    Ok(Some(cfg))
}

fn activate_vt(vt: u32) -> Result<(), String> {
    let tty_path = format!("/dev/tty{vt}");
    let c_path = CString::new(tty_path.as_str()).map_err(|_| "invalid tty path".to_string())?;
    let fd = unsafe {
        libc::open(
            c_path.as_ptr(),
            libc::O_RDWR | libc::O_NOCTTY | libc::O_CLOEXEC,
        )
    };
    if fd < 0 {
        return Err(format!(
            "failed to open {tty_path}: {}",
            std::io::Error::last_os_error()
        ));
    }
    let res_act = unsafe { libc::ioctl(fd, VT_ACTIVATE as _, vt as c_int) };
    if res_act < 0 {
        let err = std::io::Error::last_os_error();
        unsafe { libc::close(fd) };
        return Err(format!("VT_ACTIVATE({vt}) failed: {err}"));
    }
    let res_wait = unsafe { libc::ioctl(fd, VT_WAITACTIVE as _, vt as c_int) };
    unsafe { libc::close(fd) };
    if res_wait < 0 {
        return Err(format!(
            "VT_WAITACTIVE({vt}) failed: {}",
            std::io::Error::last_os_error()
        ));
    }
    Ok(())
}

fn create_socketpair() -> Result<(RawFd, RawFd), String> {
    let mut fds = [0 as c_int; 2];
    let rc = unsafe {
        libc::socketpair(
            libc::AF_UNIX,
            libc::SOCK_STREAM | libc::SOCK_CLOEXEC,
            0,
            fds.as_mut_ptr(),
        )
    };
    if rc != 0 {
        return Err(format!(
            "socketpair failed: {}",
            std::io::Error::last_os_error()
        ));
    }
    Ok((fds[0], fds[1]))
}

fn create_greeter_runtime_dir(uid: libc::uid_t, gid: libc::gid_t) -> Result<PathBuf, String> {
    let pid = std::process::id();
    let dir = PathBuf::from(format!("/run/wiredos-greeter-{pid}"));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).map_err(|e| format!("create {}: {e}", dir.display()))?;
    let c_dir =
        CString::new(dir.as_os_str().as_bytes()).map_err(|_| "invalid runtime dir".to_string())?;
    unsafe {
        if libc::chown(c_dir.as_ptr(), uid, gid) != 0 {
            return Err(format!(
                "chown {} failed: {}",
                dir.display(),
                std::io::Error::last_os_error()
            ));
        }
        if libc::chmod(c_dir.as_ptr(), 0o700) != 0 {
            return Err(format!(
                "chmod {} failed: {}",
                dir.display(),
                std::io::Error::last_os_error()
            ));
        }
    }
    Ok(dir)
}

fn resolve_greeter_pam_service() -> String {
    if Path::new("/etc/pam.d/wiredos-dm-greeter").is_file() {
        "wiredos-dm-greeter".to_string()
    } else if Path::new("/etc/pam.d/sddm-greeter").is_file() {
        "sddm-greeter".to_string()
    } else {
        "login".to_string()
    }
}

fn spawn_greeter_compositor(
    cfg: &Config,
    greeter_pw: &PasswdEntry,
    runtime_dir: &Path,
    child_fd: RawFd,
    greeter_pam_env: &[(String, String)],
) -> Result<Child, String> {
    let mut cmd = Command::new(&cfg.compositor_cmd);
    cmd.arg("-c").arg(&cfg.compositor_config);
    cmd.env_clear();
    cmd.env("XDG_RUNTIME_DIR", runtime_dir);
    cmd.env("XDG_SESSION_TYPE", "wayland");
    cmd.env("XDG_SESSION_CLASS", "greeter");
    cmd.env("GSK_RENDERER", "cairo");
    cmd.env("HOME", &greeter_pw.home);
    cmd.env("USER", &cfg.greeter_user);
    cmd.env("LOGNAME", &cfg.greeter_user);
    cmd.env("PATH", "/usr/local/bin:/usr/bin:/bin");
    cmd.env("WIREDOS_DM_FD", child_fd.to_string());
    cmd.env("WIREDOS_GREETER_BIN", &cfg.greeter_bin);
    cmd.env("XDG_SEAT", "seat0");
    cmd.env("XDG_VTNR", cfg.vt.to_string());
    cmd.env("XCURSOR_THEME", "Lain-Terrifyingstick");
    cmd.env("XCURSOR_SIZE", "24");
    cmd.env("HYPRCURSOR_THEME", "Lain-Terrifyingstick");
    cmd.env("HYPRCURSOR_SIZE", "24");
    cmd.env("NO_AT_BRIDGE", "1");
    for (k, v) in greeter_pam_env {
        cmd.env(k, v);
    }
    cmd.stdin(Stdio::null());
    cmd.stdout(Stdio::null());
    cmd.stderr(Stdio::null());

    let uid = greeter_pw.uid;
    let gid = greeter_pw.gid;
    let home = greeter_pw.home.clone();
    let user_c =
        CString::new(cfg.greeter_user.as_str()).map_err(|_| "invalid greeter user".to_string())?;
    let tty_c =
        CString::new(format!("/dev/tty{}", cfg.vt)).map_err(|_| "invalid tty".to_string())?;

    // SAFETY: only async-signal-safe syscalls are invoked in `pre_exec`.
    unsafe {
        cmd.pre_exec(move || {
            // Put compositor + greeter in a dedicated process group so post-login
            // teardown kills every descendant with 0 B residual RAM/VRAM.
            if libc::setpgid(0, 0) != 0 {
                return Err(std::io::Error::last_os_error());
            }
            // Clear FD_CLOEXEC ONLY on the inherited greeter IPC socket FD.
            let flags = libc::fcntl(child_fd, libc::F_GETFD);
            if flags < 0 {
                return Err(std::io::Error::last_os_error());
            }
            if libc::fcntl(child_fd, libc::F_SETFD, flags & !libc::FD_CLOEXEC) != 0 {
                return Err(std::io::Error::last_os_error());
            }
            // Attach to target VT if accessible.
            let tty_fd = libc::open(tty_c.as_ptr(), libc::O_RDWR | libc::O_NOCTTY);
            if tty_fd >= 0 {
                let _ = libc::dup2(tty_fd, 0);
                if tty_fd > 2 {
                    libc::close(tty_fd);
                }
            }
            // Drop privileges to the unprivileged greeter user.
            if libc::initgroups(user_c.as_ptr(), gid) != 0 {
                return Err(std::io::Error::last_os_error());
            }
            if libc::setgid(gid) != 0 {
                return Err(std::io::Error::last_os_error());
            }
            if libc::setuid(uid) != 0 {
                return Err(std::io::Error::last_os_error());
            }
            if let Ok(home_c) = CString::new(home.as_str()) {
                let _ = libc::chdir(home_c.as_ptr());
            }
            Ok(())
        });
    }

    cmd.spawn().map_err(|e| {
        format!(
            "failed to spawn compositor {}: {e}",
            cfg.compositor_cmd.display()
        )
    })
}

/// Completely terminates and reaps the ephemeral greeter compositor process
/// group so zero GUI RAM/VRAM remains before starting the user session.
fn destroy_greeter(mut child: Child, runtime_dir: &Path, remove_runtime_dir: bool) {
    let pgid = -(child.id() as libc::pid_t);
    unsafe {
        let _ = libc::kill(pgid, libc::SIGTERM);
    }
    let deadline = Instant::now() + Duration::from_secs(2);
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if Instant::now() < deadline => {
                thread::sleep(Duration::from_millis(50));
            }
            _ => {
                unsafe {
                    let _ = libc::kill(pgid, libc::SIGKILL);
                }
                let _ = child.wait();
                break;
            }
        }
    }
    // Belt-and-suspenders: ensure no orphan processes remain in the group.
    unsafe {
        let _ = libc::kill(pgid, libc::SIGKILL);
    }
    if remove_runtime_dir {
        let _ = fs::remove_dir_all(runtime_dir);
    }
}

fn run_systemctl_action(action: &str) -> Result<(), String> {
    let status = Command::new("/usr/bin/systemctl")
        .arg(action)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map_err(|e| format!("systemctl {action}: {e}"))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("systemctl {action} exited with {status}"))
    }
}

/// Launches the user session. When `session` is `Some`, its `.desktop` `Exec`
/// argv is executed verbatim and the `XDG_SESSION_*`/`XDG_*_DESKTOP` env vars
/// are derived from the entry (type + `DesktopNames`); otherwise the static
/// `cfg.session_cmd` override/default is used (legacy behavior).
fn run_user_session(
    cfg: &Config,
    user: &str,
    pw: &PasswdEntry,
    pam: &mut PamSession,
    session: Option<&SessionEntry>,
) -> Result<(), String> {
    let (session_cmd, session_type, desktop) = match session {
        Some(s) if !cfg.session_cmd_explicit => {
            let desktop = s.desktop_name();
            (s.exec.clone(), s.session_type.as_str().to_string(), desktop)
        }
        _ => {
            // Legacy: static command; keep the historical Hyprland/wayland env.
            let desktop = match session {
                Some(s) => s.desktop_name(),
                None => "Hyprland".to_string(),
            };
            (cfg.session_cmd.clone(), "wayland".to_string(), desktop)
        }
    };

    pam.put_env("XDG_SEAT", "seat0");
    pam.put_env("XDG_VTNR", &cfg.vt.to_string());
    pam.put_env("XDG_SESSION_TYPE", &session_type);
    pam.put_env("XDG_SESSION_CLASS", "user");
    pam.put_env("XDG_SESSION_DESKTOP", &desktop);
    pam.put_env("XDG_CURRENT_DESKTOP", &desktop);
    pam.put_env("HOME", &pw.home);
    pam.put_env("USER", user);
    pam.put_env("LOGNAME", user);
    pam.put_env("SHELL", &pw.shell);
    pam.open_session()?;

    let pam_env = pam.env_list();
    let Some(program) = session_cmd.first() else {
        return Err("empty session command".to_string());
    };
    let mut cmd = Command::new(program);
    cmd.args(&session_cmd[1..]);
    cmd.env_clear();
    cmd.env("PATH", "/usr/local/sbin:/usr/local/bin:/usr/bin:/bin");
    cmd.env("TERM", "linux");
    cmd.env("USER", user);
    cmd.env("LOGNAME", user);
    cmd.env("HOME", &pw.home);
    cmd.env("SHELL", &pw.shell);
    cmd.env("XDG_SEAT", "seat0");
    cmd.env("XDG_VTNR", cfg.vt.to_string());
    cmd.env("XDG_SESSION_TYPE", &session_type);
    cmd.env("XDG_SESSION_CLASS", "user");
    cmd.env("XDG_SESSION_DESKTOP", &desktop);
    cmd.env("XDG_CURRENT_DESKTOP", &desktop);
    for (k, v) in pam_env {
        cmd.env(k, v);
    }

    let uid = pw.uid;
    let gid = pw.gid;
    let user_c = CString::new(user).map_err(|_| "invalid user".to_string())?;
    let home_c = CString::new(pw.home.as_str()).map_err(|_| "invalid home".to_string())?;
    let tty_c =
        CString::new(format!("/dev/tty{}", cfg.vt)).map_err(|_| "invalid tty".to_string())?;

    // Clear VT to pure black with hidden cursor before handing off to uwsm so
    // zero "Starting Hyprland..." text ever flashes on screen.
    if let Ok(mut tty) = std::fs::OpenOptions::new()
        .write(true)
        .open(format!("/dev/tty{}", cfg.vt))
    {
        use std::io::Write;
        let _ = tty.write_all(b"\x1b[48;2;0;0;0m\x1b[2J\x1b[H\x1b[?25l");
        let _ = tty.flush();
    }

    // SAFETY: only async-signal-safe syscalls inside `pre_exec`.
    unsafe {
        cmd.pre_exec(move || {
            let _ = libc::setsid();
            let tty_fd = libc::open(tty_c.as_ptr(), libc::O_RDWR);
            if tty_fd >= 0 {
                let _ = libc::ioctl(tty_fd, TIOCSCTTY as _, 0);
                let _ = libc::dup2(tty_fd, 0);
                if tty_fd > 2 {
                    libc::close(tty_fd);
                }
            }
            let null_c = c"/dev/null";
            let null_fd = libc::open(null_c.as_ptr(), libc::O_WRONLY);
            if null_fd >= 0 {
                let _ = libc::dup2(null_fd, 1);
                let _ = libc::dup2(null_fd, 2);
                if null_fd > 2 {
                    libc::close(null_fd);
                }
            }
            if libc::initgroups(user_c.as_ptr(), gid) != 0 {
                return Err(std::io::Error::last_os_error());
            }
            if libc::setgid(gid) != 0 {
                return Err(std::io::Error::last_os_error());
            }
            if libc::setuid(uid) != 0 {
                return Err(std::io::Error::last_os_error());
            }
            let _ = libc::chdir(home_c.as_ptr());
            Ok(())
        });
    }

    let mut child = cmd
        .spawn()
        .map_err(|e| format!("failed to start session '{program}': {e}"))?;
    let status = child
        .wait()
        .map_err(|e| format!("wait session '{program}': {e}"))?;
    eprintln!("wiredos-dm: session '{program}' exited with {status}");
    Ok(())
}

fn run_native_tty(
    cfg: Config,
    pam_service: &str,
    discovered: &[SessionEntry],
    last_entry: Option<&SessionEntry>,
) -> Result<(), String> {
    let mut status_msg: Option<&str> = None;
    // With an explicit `--session-cmd` override the session choice is moot
    // (legacy static-cmd behavior): hide the table and keep F2 inert.
    let visible: &[SessionEntry] = if cfg.session_cmd_explicit {
        &[]
    } else {
        discovered
    };
    // Preselect the last-used session when it is still discoverable; `F2`
    // cycles the choice right inside the login prompt (no separate stage).
    let session_idx = visible
        .iter()
        .position(|s| last_entry.is_some_and(|l| l.id == s.id))
        .unwrap_or(0);
    let initial_user = if !cfg.default_user.is_empty() {
        cfg.default_user.clone()
    } else {
        let loginable = users::list_loginable_users();
        let last = users::read_last_user();
        users::select_initial_user(&loginable, last.as_deref()).unwrap_or_default()
    };
    loop {
        match prompt_login(cfg.vt, &initial_user, status_msg, visible, session_idx)? {
            TtyAction::Poweroff => {
                let _ = run_systemctl_action("poweroff");
                return Ok(());
            }
            TtyAction::Reboot => {
                let _ = run_systemctl_action("reboot");
                return Ok(());
            }
            TtyAction::Login {
                user,
                password,
                session,
            } => {
                if !validate_username(&user) {
                    status_msg = Some("Invalid username");
                    continue;
                }
                let Ok(pw) = lookup_user(&user) else {
                    thread::sleep(Duration::from_millis(400));
                    status_msg = Some("Authentication failed");
                    continue;
                };
                match PamSession::authenticate(pam_service, &user, password.as_slice()) {
                    Ok(mut pam) => {
                        drop(password);
                        show_establishing(cfg.vt, &user);
                        let entry = visible.get(session);
                        // Persistent memory of the chosen session for the next
                        // boot (never under $HOME).
                        if let Some(e) = entry {
                            sessions::write_last_session(&e.id);
                        }
                        users::write_last_user(&user);
                        eprintln!("wiredos-dm: authenticated '{user}', launching session");
                        return run_user_session(&cfg, &user, &pw, &mut pam, entry.or(last_entry));
                    }
                    Err(err) => {
                        drop(password);
                        eprintln!("wiredos-dm: auth failed for '{user}': {err}");
                        thread::sleep(Duration::from_millis(400));
                        status_msg = Some("ACCESS DENIED // SIGNAL LOST");
                    }
                }
            }
        }
    }
}

fn run_dm(cfg: Config) -> Result<(), String> {
    let pam_service = resolve_pam_service(cfg.pam_service.as_deref());
    // Dynamic session discovery (no hardcoded compositors): standard
    // freedesktop session directories, TryExec-filtered, UWSM-aware.
    let discovered = sessions::scan_default();
    let last_session = sessions::read_last_session();
    let loginable_users = users::list_loginable_users();
    let last_user = users::read_last_user();
    let initial_user = users::select_initial_user(&loginable_users, last_user.as_deref());
    let last_entry = discovered
        .iter()
        .find(|s| Some(s.id.as_str()) == last_session.as_deref());
    if cfg.dry_run {
        println!("wiredos-dm dry-run OK");
        println!("  vt:                {}", cfg.vt);
        println!("  greeter_user:      {}", cfg.greeter_user);
        println!("  greeter_bin:       {}", cfg.greeter_bin.display());
        println!("  compositor_cmd:    {}", cfg.compositor_cmd.display());
        println!("  compositor_config: {}", cfg.compositor_config.display());
        println!("  pam_service:       {pam_service}");
        if cfg.session_cmd_explicit {
            println!(
                "  session_cmd:       {} (explicit override)",
                cfg.session_cmd.join(" ")
            );
        }
        println!("  sessions discovered: {}", discovered.len());
        for (i, s) in discovered.iter().enumerate() {
            let pre = if last_entry.is_some_and(|l| l.id == s.id) {
                " (last-used)"
            } else {
                ""
            };
            println!("    [{i}] {} — {} [{}]{}", s.id, s.name, s.badge(), pre);
            println!("         exec: {}", s.exec.join(" "));
        }
        println!(
            "  last_session:      {}",
            last_session.as_deref().unwrap_or("(none)")
        );
        println!("  loginable_users:   {}", loginable_users.len());
        println!(
            "  initial_user:      {}",
            initial_user.as_deref().unwrap_or("(prompt)")
        );
        println!(
            "  greeter_user_ok:   {}",
            lookup_user(&cfg.greeter_user).is_ok()
        );
        return Ok(());
    }

    if unsafe { libc::geteuid() } != 0 {
        return Err("wiredos-dm must run as root (use --dry-run to inspect config)".to_string());
    }

    activate_vt(cfg.vt)?;

    if !cfg.greeter_mode {
        return run_native_tty(cfg, &pam_service, &discovered, last_entry);
    }

    let greeter_pw = lookup_user(&cfg.greeter_user)?;

    // Open a dedicated PAM session for `_wiredos` so systemd-logind / libseat
    // grants DRM master access to the ephemeral Wayland compositor.
    let greeter_pam_service = resolve_greeter_pam_service();
    let mut greeter_pam = PamSession::start_greeter(&greeter_pam_service, &cfg.greeter_user)?;
    greeter_pam.put_env("XDG_SEAT", "seat0");
    greeter_pam.put_env("XDG_VTNR", &cfg.vt.to_string());
    greeter_pam.put_env("XDG_SESSION_TYPE", "wayland");
    greeter_pam.put_env("XDG_SESSION_CLASS", "greeter");
    greeter_pam.put_env("HOME", &greeter_pw.home);
    greeter_pam.put_env("USER", &cfg.greeter_user);
    greeter_pam.put_env("LOGNAME", &cfg.greeter_user);
    greeter_pam.put_env("SHELL", &greeter_pw.shell);
    greeter_pam.open_session()?;
    let greeter_pam_env = greeter_pam.env_list();

    let (parent_fd, child_fd) = create_socketpair()?;
    let runtime_dir = greeter_pam_env
        .iter()
        .find(|(k, _)| k == "XDG_RUNTIME_DIR")
        .map(|(_, v)| PathBuf::from(v))
        .unwrap_or_else(|| {
            create_greeter_runtime_dir(greeter_pw.uid, greeter_pw.gid).unwrap_or_else(|_| {
                PathBuf::from(format!("/run/wiredos-greeter-{}", std::process::id()))
            })
        });
    let owns_runtime_dir = !greeter_pam_env.iter().any(|(k, _)| k == "XDG_RUNTIME_DIR");

    let compositor =
        match spawn_greeter_compositor(&cfg, &greeter_pw, &runtime_dir, child_fd, &greeter_pam_env)
        {
            Ok(c) => c,
            Err(e) => {
                unsafe {
                    libc::close(parent_fd);
                    libc::close(child_fd);
                }
                if owns_runtime_dir {
                    let _ = fs::remove_dir_all(&runtime_dir);
                }
                return Err(e);
            }
        };
    // Close our copy of the child socket end so EOF is detected if greeter dies.
    unsafe {
        libc::close(child_fd);
    }

    let mut sock_read = unsafe { File::from_raw_fd(parent_fd) };
    let mut sock_write = sock_read
        .try_clone()
        .map_err(|e| format!("clone socket fd: {e}"))?;

    // Advertise the discovered sessions to the greeter before the auth loop.
    // Skipped when `--session-cmd` overrides the launch (no selector needed).
    if !cfg.session_cmd_explicit && !discovered.is_empty() {
        let items: Vec<proto::SessionListItem> = discovered
            .iter()
            .map(|s| {
                let mut flags = 0u8;
                if s.session_type == sessions::SessionType::X11 {
                    flags |= proto::SESSION_FLAG_X11;
                }
                if s.uwsm {
                    flags |= proto::SESSION_FLAG_UWSM;
                }
                proto::SessionListItem {
                    id: s.id.clone(),
                    name: s.name.clone(),
                    comment: s.comment.clone(),
                    flags,
                }
            })
            .collect();
        let preselect = discovered
            .iter()
            .position(|s| last_entry.is_some_and(|l| l.id == s.id))
            .unwrap_or(0);
        write_server_msg(
            &mut sock_write,
            &ServerMsg::SessionList {
                sessions: items,
                preselect: preselect as u16,
            },
        )
        .map_err(|e| format!("send session list: {e}"))?;
    }

    let auth_result: Option<(String, PasswdEntry, PamSession, Option<SessionEntry>)> = loop {
        match read_client_msg(&mut sock_read) {
            Ok(ClientMsg::Auth { user, password }) => {
                if !validate_username(&user) {
                    let _ = write_server_msg(
                        &mut sock_write,
                        &ServerMsg::AuthErr("Invalid username".to_string()),
                    );
                    continue;
                }
                let pw = match lookup_user(&user) {
                    Ok(p) => p,
                    Err(_) => {
                        thread::sleep(Duration::from_millis(500));
                        let _ = write_server_msg(
                            &mut sock_write,
                            &ServerMsg::AuthErr("Authentication failed".to_string()),
                        );
                        continue;
                    }
                };
                match PamSession::authenticate(&pam_service, &user, password.as_slice()) {
                    Ok(pam) => {
                        // `password` is zeroized immediately on drop here.
                        drop(password);
                        let _ = write_server_msg(&mut sock_write, &ServerMsg::AuthOk);
                        // Legacy greeter (no session selector): reuse the last
                        // used session when known, else the static default.
                        break Some((user, pw, pam, last_entry.cloned()));
                    }
                    Err(_err) => {
                        drop(password);
                        thread::sleep(Duration::from_millis(500));
                        let _ = write_server_msg(
                            &mut sock_write,
                            &ServerMsg::AuthErr("Authentication failed".to_string()),
                        );
                    }
                }
            }
            Ok(ClientMsg::AuthSession {
                user,
                password,
                session_id,
            }) => {
                let entry = match discovered.iter().find(|s| s.id == session_id) {
                    Some(e) => e.clone(),
                    None => {
                        drop(password);
                        thread::sleep(Duration::from_millis(500));
                        let _ = write_server_msg(
                            &mut sock_write,
                            &ServerMsg::AuthErr("Unknown session".to_string()),
                        );
                        continue;
                    }
                };
                if !validate_username(&user) {
                    drop(password);
                    let _ = write_server_msg(
                        &mut sock_write,
                        &ServerMsg::AuthErr("Invalid username".to_string()),
                    );
                    continue;
                }
                let pw = match lookup_user(&user) {
                    Ok(p) => p,
                    Err(_) => {
                        drop(password);
                        thread::sleep(Duration::from_millis(500));
                        let _ = write_server_msg(
                            &mut sock_write,
                            &ServerMsg::AuthErr("Authentication failed".to_string()),
                        );
                        continue;
                    }
                };
                match PamSession::authenticate(&pam_service, &user, password.as_slice()) {
                    Ok(pam) => {
                        drop(password);
                        let _ = write_server_msg(&mut sock_write, &ServerMsg::AuthOk);
                        // Persistent memory of the chosen session for the next
                        // boot (never under $HOME).
                        sessions::write_last_session(&entry.id);
                        users::write_last_user(&user);
                        break Some((user, pw, pam, Some(entry)));
                    }
                    Err(_err) => {
                        drop(password);
                        thread::sleep(Duration::from_millis(500));
                        let _ = write_server_msg(
                            &mut sock_write,
                            &ServerMsg::AuthErr("Authentication failed".to_string()),
                        );
                    }
                }
            }
            Ok(ClientMsg::Poweroff) => {
                drop(sock_read);
                drop(sock_write);
                destroy_greeter(compositor, &runtime_dir, owns_runtime_dir);
                drop(greeter_pam);
                let _ = run_systemctl_action("poweroff");
                return Ok(());
            }
            Ok(ClientMsg::Reboot) => {
                drop(sock_read);
                drop(sock_write);
                destroy_greeter(compositor, &runtime_dir, owns_runtime_dir);
                drop(greeter_pam);
                let _ = run_systemctl_action("reboot");
                return Ok(());
            }
            Ok(ClientMsg::Suspend) => {
                if let Err(e) = run_systemctl_action("suspend") {
                    let _ = write_server_msg(&mut sock_write, &ServerMsg::PowerErr(e));
                }
            }
            Err(_) => {
                break None;
            }
        }
    };

    drop(sock_read);
    drop(sock_write);
    // 100% destroy greeter + ephemeral compositor and close its logind session
    // so seat0/DRM master is released before starting the user session.
    destroy_greeter(compositor, &runtime_dir, owns_runtime_dir);
    drop(greeter_pam);

    if let Some((user, pw, mut pam, session)) = auth_result {
        run_user_session(&cfg, &user, &pw, &mut pam, session.as_ref())?;
        Ok(())
    } else {
        Err("greeter exited unexpectedly".to_string())
    }
}

fn main() -> ExitCode {
    match parse_args() {
        Ok(None) => ExitCode::SUCCESS,
        Ok(Some(cfg)) => match run_dm(cfg) {
            Ok(()) => ExitCode::SUCCESS,
            Err(e) => {
                eprintln!("wiredos-dm: {e}");
                ExitCode::FAILURE
            }
        },
        Err(e) => {
            eprintln!("wiredos-dm: {e}");
            ExitCode::from(2)
        }
    }
}
