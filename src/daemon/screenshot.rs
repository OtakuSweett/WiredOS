//! Ciclos de espacio de trabajo, selección de región, capturas de ventana activa, RPC interno y utilidades de datos.
//!
//! comportamiento); la raíz del binario conserva `main()`, el CLI, el
//! bucle IPC y el supervisor.

use crate::*;

pub fn get_data_dir() -> PathBuf {
    std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| crate::shared::paths::home_dir().join(".local/share"))
        .join("wiredos")
}

// Workspace Cycler (Ultra-fast circular workspace navigation: < 0.2 ms)

pub fn cycle_workspace(step: i32) -> Result<(), String> {
    let hypr = HyprIpc::new().ok_or_else(|| "Failed to connect to Hyprland".to_string())?;

    let mons_str = hypr
        .query_json("monitors")
        .map_err(|e| format!("hypr ipc error: {}", e))?;
    let mons: serde_json::Value = serde_json::from_str(&mons_str).map_err(|e| e.to_string())?;

    let mon = mons.as_array().and_then(|arr| {
        arr.iter()
            .find(|m| m.get("focused").and_then(|v| v.as_bool()).unwrap_or(false))
            .or_else(|| arr.first())
    });

    let (cur_id, mon_name) = if let Some(m) = mon {
        let id = m
            .get("activeWorkspace")
            .and_then(|w| w.get("id"))
            .and_then(|v| v.as_i64())
            .unwrap_or(1);
        let name = m
            .get("name")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        (id, name)
    } else {
        let act_str = hypr.query_json("activeworkspace").unwrap_or_default();
        let act: serde_json::Value =
            serde_json::from_str(&act_str).unwrap_or(serde_json::json!({"id": 1}));
        let id = act.get("id").and_then(|v| v.as_i64()).unwrap_or(1);
        (id, String::new())
    };

    let target_id = if mon_name == "HDMI-A-2" || (11..=20).contains(&cur_id) {
        let offset = ((cur_id - 11 + (step as i64)) % 10 + 10) % 10;
        11 + offset
    } else {
        let offset = ((cur_id - 1 + (step as i64)) % 10 + 10) % 10;
        1 + offset
    };

    hypr.dispatch(&format!("workspace {}", target_id))
        .map_err(|e| format!("hypr dispatch error: {}", e))?;
    Ok(())
}

// KeePass / Vault helpers now live in `src/daemon/vault.rs`.

// Native Screen Capture, OCR, and QR Tools (Zero-bloat bare-metal primitives)

pub fn signal_processes_by_name(name: &str) {
    signal_processes(|path| {
        fs::read_to_string(path.join("comm")).is_ok_and(|comm| comm.trim_end() == name)
    });
}

pub fn signal_processes(mut matches: impl FnMut(&Path) -> bool) {
    let Ok(entries) = fs::read_dir("/proc") else {
        return;
    };
    for entry in entries.flatten() {
        let Ok(pid) = entry.file_name().to_string_lossy().parse::<libc::pid_t>() else {
            continue;
        };
        if pid != std::process::id() as libc::pid_t && matches(&entry.path()) {
            unsafe {
                libc::kill(pid, libc::SIGTERM);
            }
        }
    }
}

pub fn request_shell_region_selection(action: &str) -> std::io::Result<()> {
    if !matches!(action, "screenshot" | "ocr" | "qr" | "lens") {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "unsupported region selection action",
        ));
    }
    let mut stream = UnixStream::connect("/tmp/wiredos_ipc.sock")?;
    stream.write_all(format!("region {action}\n").as_bytes())
}

pub fn active_window_screenshot_region() -> std::io::Result<(i32, i32, u32, u32)> {
    let hypr = crate::shared::hypr_ipc::HyprIpc::new()
        .ok_or_else(|| std::io::Error::other("Hyprland IPC is unavailable"))?;
    let response = hypr.query_json("j/activewindow")?;
    let window: serde_json::Value = serde_json::from_str(&response)
        .map_err(|error| std::io::Error::new(std::io::ErrorKind::InvalidData, error))?;
    let position = window
        .get("at")
        .and_then(serde_json::Value::as_array)
        .ok_or_else(|| std::io::Error::other("Active window has no position"))?;
    let size = window
        .get("size")
        .and_then(serde_json::Value::as_array)
        .ok_or_else(|| std::io::Error::other("Active window has no size"))?;
    let x = position
        .first()
        .and_then(serde_json::Value::as_i64)
        .and_then(|value| i32::try_from(value).ok())
        .ok_or_else(|| std::io::Error::other("Invalid active window x coordinate"))?;
    let y = position
        .get(1)
        .and_then(serde_json::Value::as_i64)
        .and_then(|value| i32::try_from(value).ok())
        .ok_or_else(|| std::io::Error::other("Invalid active window y coordinate"))?;
    let width = size
        .first()
        .and_then(serde_json::Value::as_u64)
        .and_then(|value| u32::try_from(value).ok())
        .filter(|value| *value > 0)
        .ok_or_else(|| std::io::Error::other("Invalid active window width"))?;
    let height = size
        .get(1)
        .and_then(serde_json::Value::as_u64)
        .and_then(|value| u32::try_from(value).ok())
        .filter(|value| *value > 0)
        .ok_or_else(|| std::io::Error::other("Invalid active window height"))?;
    Ok((x, y, width, height))
}

pub fn run_screenshot(mode: &str) -> std::io::Result<()> {
    if mode != "full" && mode != "window" {
        return request_shell_region_selection("screenshot");
    }
    // Clipboard ownership must stay with the resident daemon. A one-shot CLI
    // process that publishes the image itself exits immediately and leaves an
    // advertised `image/png` MIME with no data provider for the next paste.
    let result = daemon_rpc_call(
        "screenshot.capture",
        serde_json::json!({
            "mode": if mode == "window" { "window" } else { "screen" },
            "clipboard": true,
        }),
    )?;
    let filepath = result
        .get("path")
        .and_then(serde_json::Value::as_str)
        .ok_or_else(|| std::io::Error::other("Screenshot daemon returned no file path"))?;
    let copied = result
        .get("clipboard_copied")
        .and_then(serde_json::Value::as_bool)
        .unwrap_or(false);
    if !copied {
        let error = result
            .get("clipboard_error")
            .and_then(serde_json::Value::as_str)
            .unwrap_or("daemon did not confirm clipboard ownership");
        return Err(std::io::Error::other(format!(
            "Screenshot was saved but not copied: {error}"
        )));
    }
    // Shutter audio feedback (no desktop notification; the floating preview is the sole UI).
    let sound = "/usr/share/sounds/freedesktop/stereo/camera-shutter.oga";
    if Path::new(sound).exists() {
        std::thread::spawn(|| {
            let _ = audio_feedback::play_shutter_sound();
        });
    }

    println!("{filepath}");
    Ok(())
}

pub fn daemon_rpc_call(
    method: &str,
    params: serde_json::Value,
) -> std::io::Result<serde_json::Value> {
    let mut stream = UnixStream::connect(get_sock_path())?;
    stream.set_read_timeout(Some(Duration::from_secs(5)))?;
    stream.set_write_timeout(Some(Duration::from_secs(2)))?;
    stream.write_all(
        format!(
            "{}\n",
            serde_json::json!({"id": 1, "method": method, "params": params })
        )
        .as_bytes(),
    )?;
    let mut line = String::new();
    BufReader::new(stream).read_line(&mut line)?;
    let response: serde_json::Value = serde_json::from_str(&line)
        .map_err(|error| std::io::Error::new(std::io::ErrorKind::InvalidData, error))?;
    if let Some(error) = response.get("error") {
        return Err(std::io::Error::other(error.to_string()));
    }
    response
        .get("result")
        .cloned()
        .ok_or_else(|| std::io::Error::other("Screenshot daemon returned an empty response"))
}
