//! Network watchdog: reconnects the WiFi connection when NetworkManager
//! reports it as `activated` but there is no real internet connectivity.
//!
//! Faithful Rust migration of `net-watchdog.sh` (the shell original is retired
//! Network watchdog helper. Invoked periodically by
//! `net-watchdog.timer` -> `net-watchdog.service`.
//!
//! Logic (identical to the retired script):
//!   1. If the connection is not `activated`, do nothing.
//!   2. If NetworkManager reports full connectivity, do nothing.
//!   3. If `1.1.1.1` answers a ping, do nothing.
//!   4. Otherwise log, bounce the connection (down, wait 2s, retry `up` up to
//!      5 times with 3s between attempts).
//!
//! The watchdog never fails the unit: it exits 0 on every path (as the retired
//! script did) and records the outcome through `logger(1)`.

use std::process::{Command, ExitCode, Stdio};
use std::thread;
use std::time::Duration;

/// WiFi connection bounced when connectivity is lost. Overridable via the first
/// CLI argument; the systemd unit calls it with none.
const DEFAULT_CONNECTION: &str = "Nezuko";
const PING_TARGET: &str = "1.1.1.1";
const PING_COUNT: &str = "3";
const PING_TIMEOUT_SECS: &str = "2";
const RECONNECT_ATTEMPTS: u32 = 5;

/// Runs a command capturing stdout; returns `Some(trimmed stdout)` only on a
/// successful exit. Never panics.
fn capture(cmd: &mut Command) -> Option<String> {
    let out = cmd
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    Some(String::from_utf8_lossy(&out.stdout).trim().to_owned())
}

/// Runs a command discarding I/O; returns whether it exited successfully.
fn run_quiet(cmd: &mut Command) -> bool {
    cmd.stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|status| status.success())
}

/// `nmcli <args>` capturing stdout, or `None` when nmcli is missing/fails.
fn nmcli(args: &[&str]) -> Option<String> {
    capture(Command::new("nmcli").args(args))
}

fn log(message: &str) {
    run_quiet(Command::new("logger").args(["-t", "net-watchdog", message]));
}

/// Connection name resolution: explicit argument wins, otherwise the default.
fn connection(arg: Option<String>) -> String {
    arg.filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| DEFAULT_CONNECTION.to_owned())
}

pub fn run(connection_arg: Option<String>) -> ExitCode {
    let con = connection(connection_arg);

    // 1. Only act on a connection NetworkManager has actually activated.
    let state = nmcli(&["-g", "GENERAL.STATE", "con", "show", &con]);
    if state.as_deref() != Some("activated") {
        return ExitCode::SUCCESS;
    }

    // 2. NetworkManager already reports full connectivity.
    if nmcli(&["networking", "connectivity"]).as_deref() == Some("full") {
        return ExitCode::SUCCESS;
    }

    // 3. The link may be fine despite NM's view; probe the internet directly.
    if run_quiet(Command::new("ping").args([
        "-c",
        PING_COUNT,
        "-W",
        PING_TIMEOUT_SECS,
        PING_TARGET,
    ])) {
        return ExitCode::SUCCESS;
    }

    // 4. Real outage: log it and bounce the connection.
    log(&format!("Conectividad perdida; reconectando {con}"));
    run_quiet(Command::new("nmcli").args(["con", "down", &con]));
    thread::sleep(Duration::from_secs(2));

    for attempt in 1..=RECONNECT_ATTEMPTS {
        if run_quiet(Command::new("nmcli").args(["con", "up", &con])) {
            return ExitCode::SUCCESS;
        }
        if attempt < RECONNECT_ATTEMPTS {
            thread::sleep(Duration::from_secs(3));
        }
    }

    log(&format!(
        "No se pudo reconectar {con} tras {RECONNECT_ATTEMPTS} intentos"
    ));
    ExitCode::SUCCESS
}
