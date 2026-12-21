use std::fs;
use std::io::{BufRead, BufReader};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::Path;
use std::thread;

pub const WIREDOS_SOCK: &str = "/tmp/wiredos_ipc.sock";
pub const WIREDOS_COMPAT_PIPE: &str = "/tmp/wiredos_ipc.pipe";

pub fn start_ipc_server<F>(callback: F)
where
    F: Fn(String) + Send + Sync + 'static,
{
    let cb = std::sync::Arc::new(callback);

    // 1. Setup UNIX socket
    if Path::new(WIREDOS_SOCK).exists() {
        let _ = fs::remove_file(WIREDOS_SOCK);
    }

    if let Ok(listener) = UnixListener::bind(WIREDOS_SOCK) {
        let cb_sock = std::sync::Arc::clone(&cb);
        thread::spawn(move || {
            for stream in listener.incoming().map_while(Result::ok) {
                let reader = BufReader::new(stream);
                for line in reader.lines().map_while(Result::ok) {
                    let cmd = line.trim().to_string();
                    if !cmd.is_empty() {
                        cb_sock(cmd);
                    }
                }
            }
        });
    }

    // 2. Setup WiredOS compatibility pipe if not present
    if !Path::new(WIREDOS_COMPAT_PIPE).exists() {
        let _ = nix::unistd::mkfifo(
            Path::new(WIREDOS_COMPAT_PIPE),
            nix::sys::stat::Mode::from_bits_truncate(0o666),
        );
    }

    let cb_pipe = std::sync::Arc::clone(&cb);
    thread::spawn(move || {
        while let Ok(f) = fs::File::open(WIREDOS_COMPAT_PIPE) {
            let reader = BufReader::new(f);
            for line in reader.lines().map_while(Result::ok) {
                let cmd = line.trim().to_string();
                if !cmd.is_empty() {
                    cb_pipe(cmd);
                }
            }
        }
    });
}

pub fn send_ipc_command(command: &str) -> std::io::Result<()> {
    use std::io::Write;

    // Route UI surface toggles/commands directly to wiredos-shell when active
    if let Some(message) = shell_ipc_message(command) {
        if !Path::new(WIREDOS_SOCK).exists() {
            // Continue through the daemon RPC path below.
        } else {
            if let Ok(mut stream) = UnixStream::connect(WIREDOS_SOCK) {
                stream.write_all(format!("{}\n", message).as_bytes())?;
                return Ok(());
            }
        }
    }

    let runtime_dir = std::env::var("XDG_RUNTIME_DIR").unwrap_or_else(|_| "/tmp".to_string());
    let primary_sock = std::path::PathBuf::from(runtime_dir).join("wiredos.sock");
    if primary_sock.exists()
        && let Ok(mut stream) = UnixStream::connect(&primary_sock)
    {
        let msg = if let Some(rest) = command.strip_prefix("cycle-workspace") {
            let step: i64 = rest.trim().parse().unwrap_or(1);
            serde_json::json!({
                "id": 1,
                "method": "workspace.cycle",
                "params": { "step": step }
            })
        } else if command == "screenshot" {
            serde_json::json!({
                "id": 1,
                "method": "ui.run",
                "params": { "command": "screenshot" }
            })
        } else if command.starts_with("screenshot ") {
            let mode = command.strip_prefix("screenshot").unwrap_or("").trim();
            let mode = if mode.is_empty() { "region" } else { mode };
            serde_json::json!({
                "id": 1,
                "method": "screenshot.capture",
                "params": { "mode": mode }
            })
        } else if command == "toggle-float" {
            serde_json::json!({
                "id": 1,
                "method": "window.toggle_float",
                "params": {}
            })
        } else if let Some(rest) = command.strip_prefix("toggle-special") {
            let trimmed = rest.trim();
            let mut parts = trimmed.splitn(2, char::is_whitespace);
            let name = parts.next().unwrap_or("scratchpad");
            let launch = parts.next().map(|s| s.trim()).filter(|s| !s.is_empty());
            let mut params = serde_json::json!({ "name": name });
            if let Some(l) = launch {
                params["launch"] = serde_json::Value::String(l.to_string());
            }
            serde_json::json!({
                "id": 1,
                "method": "special.toggle",
                "params": params
            })
        } else {
            let (method, actual_cmd) = if let Some(rest) = command.strip_prefix("run ") {
                ("ui.run", rest)
            } else if let Some(rest) = command.strip_prefix("toggle ") {
                ("ui.toggle", rest)
            } else {
                ("ui.run", command)
            };
            serde_json::json!({
                "id": 1,
                "method": method,
                "params": { "command": actual_cmd }
            })
        };
        stream.write_all(format!("{}\n", msg).as_bytes())?;
        return Ok(());
    }

    if Path::new(WIREDOS_SOCK).exists()
        && let Ok(mut stream) = UnixStream::connect(WIREDOS_SOCK)
    {
        stream.write_all(format!("{}\n", command).as_bytes())?;
        return Ok(());
    }

    Ok(())
}

fn shell_ipc_message(command: &str) -> Option<String> {
    let normalized = command.strip_prefix("run ").unwrap_or(command);
    let region_action = match normalized {
        "screenshot" => Some("screenshot"),
        "ocr" => Some("ocr"),
        "qr" | "barcode" => Some("qr"),
        "lens" => Some("lens"),
        _ => None,
    };
    if let Some(action) = region_action {
        return Some(format!("region {action}"));
    }
    if matches!(
        normalized,
        "screenrecord"
            | "mirror"
            | "pomodoro check"
            | "pomodoro stop"
            | "suspend prepare"
            | "suspend wake"
            | "user cycle"
            | "systray overflow"
    ) {
        return Some(normalized.to_string());
    }
    if !(command.starts_with("toggle ")
        || command.starts_with("run ")
        || matches!(command, "quit" | "reload" | "emoji"))
    {
        return None;
    }
    if normalized.starts_with("toggle ") || matches!(normalized, "quit" | "reload" | "emoji") {
        Some(normalized.to_string())
    } else {
        Some(format!("toggle {normalized}"))
    }
}

/// dashboard → overview → launcher → closed → dashboard.
pub fn user_cycle_next(current: &str) -> &'static str {
    match current {
        "dashboard" => "overview",
        "overview" => "launcher",
        "launcher" => "",
        _ => "dashboard",
    }
}

/// While any lockscreen is visible, shell-surface toggles must be ignored.
/// The original `WlSessionLockSurface` relied on the compositor session lock
/// to block them; the layer-shell port enforces it at the IPC dispatcher.
pub fn surface_toggle_blocked_while_locked(command: &str) -> bool {
    matches!(
        command,
        "launcher"
            | "toggle launcher"
            | "ui.toggle launcher"
            | "launcher button"
            | "toggle launcher button"
            | "ui.run launcher button"
            | "ui.toggle launcher button"
            | "emoji"
            | "launcher emoji"
            | "ui.run emoji"
            | "run emoji"
            | "overview"
            | "toggle overview"
            | "ui.toggle overview"
            | "powermenu"
            | "toggle powermenu"
            | "power"
            | "tools"
            | "toggle tools"
            | "ui.toggle tools"
            | "screenrecord"
            | "toggle screenrecord"
            | "ui.run screenrecord"
            | "ui.toggle screenrecord"
            | "mirror"
            | "toggle mirror"
            | "ui.run mirror"
            | "ui.toggle mirror"
            | "region screenshot"
            | "region ocr"
            | "region qr"
            | "region lens"
            | "clipboard"
            | "toggle clipboard"
            | "ui.toggle clipboard"
            | "notes"
            | "toggle notes"
            | "ui.toggle notes"
            | "ui.run notes"
            | "launcher notes"
            | "dashboard"
            | "toggle dashboard"
            | "ui.toggle dashboard"
            | "user cycle"
            | "ui.user cycle"
            | "notifications"
            | "toggle notifications"
            | "ui.toggle notifications"
            | "presets"
            | "toggle presets"
            | "ui.toggle presets"
            | "notch-media"
            | "toggle notch-media"
            | "ui.toggle notch-media"
            | "bar"
            | "toggle bar"
            | "ui.toggle bar"
            | "pin bar"
            | "ui.pin bar"
            | "dock"
            | "toggle dock"
            | "ui.toggle dock"
            | "notifications clear"
            | "corners on"
            | "corners off"
    )
}

#[cfg(test)]
#[path = "../../test/ipc_server/tests.rs"]
mod tests;
