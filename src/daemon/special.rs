use crate::shared::hypr_ipc::HyprIpc;
use std::thread;
use std::time::Duration;

pub fn toggle_special_workspace(
    hypr: &HyprIpc,
    name: &str,
    launch_cmd: Option<&str>,
) -> std::io::Result<()> {
    let raw_name = if name.is_empty() { "scratchpad" } else { name };
    let full_sp = if raw_name == "special" || raw_name == "scratchpad" {
        "special:scratchpad".to_string()
    } else {
        format!("special:{}", raw_name)
    };
    let toggle_arg = if raw_name == "special" {
        "scratchpad"
    } else {
        raw_name
    };

    // 1. Query monitors
    let mons_str = hypr
        .query_json("monitors")
        .unwrap_or_else(|_| "[]".to_string());
    let mons: serde_json::Value = serde_json::from_str(&mons_str).unwrap_or(serde_json::json!([]));
    let mons_arr = mons.as_array().cloned().unwrap_or_default();

    // Find focused monitor
    let cur_mon = mons_arr
        .iter()
        .find(|m| m.get("focused").and_then(|v| v.as_bool()).unwrap_or(false))
        .or_else(|| mons_arr.first())
        .cloned();

    let cur_mon_name = cur_mon
        .as_ref()
        .and_then(|m| m.get("name").and_then(|v| v.as_str()))
        .unwrap_or("DP-2")
        .to_string();

    let cur_sp_name = cur_mon
        .as_ref()
        .and_then(|m| {
            m.get("specialWorkspace")
                .and_then(|sw| sw.get("name").and_then(|n| n.as_str()))
        })
        .unwrap_or("")
        .to_string();

    let is_open_here =
        cur_sp_name == full_sp || (full_sp == "special:scratchpad" && cur_sp_name == "special");

    // If already open on current monitor, toggle it off
    if is_open_here {
        let _ = hypr.dispatch(&format!("togglespecialworkspace {}", toggle_arg));
        return Ok(());
    }

    // 2. Close this special workspace if open on another monitor
    for m in &mons_arr {
        let m_name = m.get("name").and_then(|v| v.as_str()).unwrap_or("");
        if m_name != cur_mon_name {
            let m_sp = m
                .get("specialWorkspace")
                .and_then(|sw| sw.get("name").and_then(|n| n.as_str()))
                .unwrap_or("");
            if m_sp == full_sp || (full_sp == "special:scratchpad" && m_sp == "special") {
                let _ = hypr.dispatch(&format!("focusmonitor {}", m_name));
                let _ = hypr.dispatch(&format!("togglespecialworkspace {}", toggle_arg));
                let _ = hypr.dispatch(&format!("focusmonitor {}", cur_mon_name));
            }
        }
    }

    // 3. Close any different special workspace open on the current monitor
    if !cur_sp_name.is_empty() && cur_sp_name != full_sp {
        let other = cur_sp_name
            .trim_start_matches("special:")
            .trim_start_matches("special");
        let other_arg = if other.is_empty() {
            "scratchpad"
        } else {
            other
        };
        let _ = hypr.dispatch(&format!("togglespecialworkspace {}", other_arg));
    }

    // 4. Relocate special workspace to active monitor if it exists
    let wss_str = hypr
        .query_json("workspaces")
        .unwrap_or_else(|_| "[]".to_string());
    let wss: serde_json::Value = serde_json::from_str(&wss_str).unwrap_or(serde_json::json!([]));
    let mut ws_exists = false;
    if let Some(arr) = wss.as_array() {
        for w in arr {
            if let Some(n) = w.get("name").and_then(|v| v.as_str())
                && (n == full_sp || (full_sp == "special:scratchpad" && n == "special"))
            {
                ws_exists = true;
                break;
            }
        }
    }

    if ws_exists {
        let _ = hypr.dispatch(&format!(
            "moveworkspacetomonitor {} {}",
            full_sp, cur_mon_name
        ));
    }

    // 5. Toggle special workspace on active monitor
    let _ = hypr.dispatch(&format!("togglespecialworkspace {}", toggle_arg));

    // 6. Geometry calculations
    let transform = cur_mon
        .as_ref()
        .and_then(|m| m.get("transform").and_then(|v| v.as_i64()))
        .unwrap_or(0);
    let is_vert = transform == 1 || transform == 3;

    let width = cur_mon
        .as_ref()
        .and_then(|m| m.get("width").and_then(|v| v.as_i64()))
        .unwrap_or(1920);
    let height = cur_mon
        .as_ref()
        .and_then(|m| m.get("height").and_then(|v| v.as_i64()))
        .unwrap_or(1080);
    let scale = cur_mon
        .as_ref()
        .and_then(|m| m.get("scale").and_then(|v| v.as_f64()))
        .unwrap_or(1.0);

    let raw_w = if is_vert { height } else { width };
    let raw_h = if is_vert { width } else { height };
    let log_w = (raw_w as f64 / scale) as i64;
    let log_h = (raw_h as f64 / scale) as i64;

    let (mut target_w, mut target_h) = if is_vert {
        match raw_name {
            "music" => ((log_w as f64 * 0.90) as i64, (log_h as f64 * 0.50) as i64),
            "discord" => ((log_w as f64 * 0.92) as i64, (log_h as f64 * 0.60) as i64),
            "telegram" | "ai" => ((log_w as f64 * 0.90) as i64, (log_h as f64 * 0.58) as i64),
            _ => ((log_w as f64 * 0.90) as i64, (log_h as f64 * 0.58) as i64),
        }
    } else {
        match raw_name {
            "music" => (1000, 660),
            "discord" => (1020, 680),
            "telegram" => (960, 660),
            "ai" => (960, 640),
            _ => ((log_w as f64 * 0.65) as i64, (log_h as f64 * 0.68) as i64),
        }
    };

    target_w = target_w.clamp(400, (log_w as f64 * 0.95) as i64);
    target_h = target_h.clamp(300, (log_h as f64 * 0.88) as i64);

    // 7. Query windows on this special workspace and collect the targets.
    let wins_str = hypr
        .query_json("clients")
        .unwrap_or_else(|_| "[]".to_string());
    let wins: serde_json::Value = serde_json::from_str(&wins_str).unwrap_or(serde_json::json!([]));
    let mut targets: Vec<(String, bool)> = Vec::new(); // (address, already floating)

    if let Some(arr) = wins.as_array() {
        for w in arr {
            let w_ws = w
                .get("workspace")
                .and_then(|ws| ws.get("name").and_then(|n| n.as_str()))
                .unwrap_or("");
            if (w_ws == full_sp || (full_sp == "special:scratchpad" && w_ws == "special"))
                && let Some(addr) = w.get("address").and_then(|v| v.as_str())
            {
                let is_floating = w.get("floating").and_then(|v| v.as_bool()).unwrap_or(false);
                targets.push((addr.to_string(), is_floating));
            }
        }
    }

    // 8. Float + size + center every target (helper shared with the cold-start
    //    path below).
    float_and_size(hypr, &targets, target_w, target_h);

    // 9. Launch if missing, then settle the freshly mapped window. Window rules
    //    alone are not enough: Chromium/Electron re-syncs its geometry right
    //    after map (hyprwm/Hyprland#17223 family), so the window can land with
    //    the wrong size even when the rule says float+size+center. Poll for the
    //    window (bounded, early-exit as soon as one is mapped) and apply the
    //    same float/resize/center logic.
    if targets.is_empty()
        && let Some(cmd) = launch_cmd
    {
        let _ = crate::shared::app_launch::launch_exec(cmd, "Special workspace app", false);
        for _ in 0..20 {
            thread::sleep(Duration::from_millis(300));
            let fresh = windows_on_special(hypr, &full_sp);
            if !fresh.is_empty() {
                float_and_size(hypr, &fresh, target_w, target_h);
                break;
            }
        }
    }

    Ok(())
}

/// Float, wait for the float to land, then apply the exact size and center for
/// every `(address, already_floating)` target.
///
/// Hyprland ignores `window.resize` on tiled Chromium/Electron windows
/// (hyprwm/Hyprland#17223) and `centerwindow` is only reliable once the window
/// is floating, so the float is polled (bounded, early-exit) before sizing.
/// After sizing, one re-application is made if the size did not stick —
/// Electron re-syncs its geometry right after a float, and even windows that
/// were already floating (e.g. via a window rule) can end up with the wrong
/// size, so the re-check is unconditional.
fn float_and_size(hypr: &HyprIpc, targets: &[(String, bool)], target_w: i64, target_h: i64) {
    if targets.is_empty() {
        return;
    }
    for (addr, was_floating) in targets {
        let _ = hypr.dispatch(&format!("focuswindow address:{addr}"));
        if !was_floating {
            let _ = hypr.dispatch(&format!("setfloating address:{addr}"));
        }
    }
    for _ in 0..12 {
        let all_floated = targets.iter().all(|(addr, was_floating)| {
            *was_floating || window_floating(hypr, addr).unwrap_or(false)
        });
        if all_floated {
            break;
        }
        thread::sleep(Duration::from_millis(40));
    }

    for (addr, _) in targets {
        let _ = hypr.dispatch(&format!(
            "resizewindowpixel exact {target_w} {target_h},address:{addr}"
        ));
        let _ = hypr.dispatch(&format!("centerwindow address:{addr}"));
    }

    thread::sleep(Duration::from_millis(120));
    for (addr, _) in targets {
        if let Some((w, h)) = window_size(hypr, addr)
            && ((w - target_w).abs() > 8 || (h - target_h).abs() > 8)
        {
            let _ = hypr.dispatch(&format!(
                "resizewindowpixel exact {target_w} {target_h},address:{addr}"
            ));
            let _ = hypr.dispatch(&format!("centerwindow address:{addr}"));
        }
    }
}

/// Mapped windows currently on the special workspace `full_sp`, as
/// `(address, already_floating)`.
fn windows_on_special(hypr: &HyprIpc, full_sp: &str) -> Vec<(String, bool)> {
    let mut out = Vec::new();
    let Ok(raw) = hypr.query_json("clients") else {
        return out;
    };
    let Ok(val) = serde_json::from_str::<serde_json::Value>(&raw) else {
        return out;
    };
    let Some(arr) = val.as_array() else {
        return out;
    };
    for w in arr {
        let w_ws = w
            .get("workspace")
            .and_then(|ws| ws.get("name"))
            .and_then(|n| n.as_str())
            .unwrap_or("");
        let mapped = w.get("mapped").and_then(|v| v.as_bool()).unwrap_or(false);
        if mapped
            && (w_ws == full_sp || (full_sp == "special:scratchpad" && w_ws == "special"))
            && let Some(addr) = w.get("address").and_then(|v| v.as_str())
        {
            let is_floating = w.get("floating").and_then(|v| v.as_bool()).unwrap_or(false);
            out.push((addr.to_string(), is_floating));
        }
    }
    out
}

/// Current floating state of the window at `addr` (None when it cannot be found).
fn window_floating(hypr: &HyprIpc, addr: &str) -> Option<bool> {
    let raw = hypr.query_json("clients").ok()?;
    let val: serde_json::Value = serde_json::from_str(&raw).ok()?;
    val.as_array()?
        .iter()
        .find(|c| c.get("address").and_then(|a| a.as_str()) == Some(addr))
        .map(|w| w.get("floating").and_then(|v| v.as_bool()).unwrap_or(false))
}

/// Current `[width, height]` of the window at `addr` (None when it cannot be found).
fn window_size(hypr: &HyprIpc, addr: &str) -> Option<(i64, i64)> {
    let raw = hypr.query_json("clients").ok()?;
    let val: serde_json::Value = serde_json::from_str(&raw).ok()?;
    let w = val
        .as_array()?
        .iter()
        .find(|c| c.get("address").and_then(|a| a.as_str()) == Some(addr))?;
    let size = w.get("size").and_then(|v| v.as_array());
    Some((
        size.and_then(|s| s.first())
            .and_then(|v| v.as_i64())
            .unwrap_or(0),
        size.and_then(|s| s.get(1))
            .and_then(|v| v.as_i64())
            .unwrap_or(0),
    ))
}
