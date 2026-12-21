use crate::shared::hypr_ipc::HyprIpc;
use crate::shared::niri_ipc::NiriIpc;

#[allow(dead_code)]
pub fn toggle_float_niri(niri: &NiriIpc) -> Result<(), String> {
    niri.action(serde_json::json!({ "ToggleWindowFloating": {} }))
        .map(|_| ())
        .map_err(|e| format!("Failed to toggle float in niri: {e}"))
}

pub fn toggle_float(hypr: &HyprIpc) -> Result<(), String> {
    // 1. Query activewindow
    let win_str = hypr
        .query_json("j/activewindow")
        .map_err(|e| format!("Failed to query activewindow: {}", e))?;
    let win: serde_json::Value = serde_json::from_str(&win_str)
        .map_err(|e| format!("Failed to parse activewindow JSON: {}", e))?;

    let address = win.get("address").and_then(|v| v.as_str()).unwrap_or("");
    if address.is_empty() {
        return Ok(());
    }

    let is_floating = win
        .get("floating")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);

    if is_floating {
        // Re-tile window
        let _ = hypr.dispatch("togglefloating active");
        return Ok(());
    }

    // Float window
    let _ = hypr.dispatch("togglefloating active");

    // 2. Query focused monitor
    let mons_str = hypr
        .query_json("j/monitors")
        .map_err(|e| format!("Failed to query monitors: {}", e))?;
    let mons: serde_json::Value = serde_json::from_str(&mons_str)
        .map_err(|e| format!("Failed to parse monitors JSON: {}", e))?;

    let focused_mon = mons
        .as_array()
        .and_then(|arr| {
            arr.iter()
                .find(|m| m.get("focused").and_then(|v| v.as_bool()).unwrap_or(false))
        })
        .or_else(|| mons.as_array().and_then(|arr| arr.first()));

    let mon_w = focused_mon
        .and_then(|m| m.get("width").and_then(|v| v.as_i64()))
        .unwrap_or(1920);
    let mon_h = focused_mon
        .and_then(|m| m.get("height").and_then(|v| v.as_i64()))
        .unwrap_or(1080);
    let mon_x = focused_mon
        .and_then(|m| m.get("x").and_then(|v| v.as_i64()))
        .unwrap_or(0);
    let mon_y = focused_mon
        .and_then(|m| m.get("y").and_then(|v| v.as_i64()))
        .unwrap_or(0);

    let win_class = win
        .get("class")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_lowercase();
    let win_title = win
        .get("title")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_lowercase();
    let win_initial = win
        .get("initialTitle")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_lowercase();

    let is_btop =
        win_class.contains("btop") || win_title.contains("btop") || win_initial.contains("btop");
    let is_fastfetch = win_class.contains("fastfetch") || win_title.contains("fastfetch");

    if is_btop {
        let w = 880;
        let h = 760;
        let margin = 16;
        let x = mon_x + mon_w - w - margin;
        let y = mon_y + mon_h - h - margin - 48; // bar offset
        let _ = hypr.dispatch(&format!(
            "resizewindowpixel exact {} {},address:{}",
            w, h, address
        ));
        let _ = hypr.dispatch(&format!(
            "movewindowpixel exact {} {},address:{}",
            x, y, address
        ));
    } else if is_fastfetch {
        let w = 715;
        let h = 350;
        let margin = 18;
        let x = mon_x + mon_w - w - margin;
        let y = mon_y + mon_h - h - margin - 48;
        let _ = hypr.dispatch(&format!(
            "resizewindowpixel exact {} {},address:{}",
            w, h, address
        ));
        let _ = hypr.dispatch(&format!(
            "movewindowpixel exact {} {},address:{}",
            x, y, address
        ));
    } else {
        let w = ((mon_w as f64 * 0.55) as i64).clamp(600, 1100);
        let h = ((mon_h as f64 * 0.60) as i64).clamp(450, 750);
        let _ = hypr.dispatch(&format!(
            "resizewindowpixel exact {} {},address:{}",
            w, h, address
        ));
        let _ = hypr.dispatch("centerwindow");
    }

    Ok(())
}
