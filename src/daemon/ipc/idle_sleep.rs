//! Brazos IPC del dominio idle_sleep: brazos `idle.monitor.*`, `sleep.setCommands`, `suspend.prepare` y `suspend.wake`.
//! `daemon_main.rs`; el bucle de lectura y el control de flujo viven allí.

use std::os::unix::net::UnixStream;

use super::ArmOutcome;
use crate::*;

pub(super) fn dispatch(
    stream: &mut UnixStream,
    id: i64,
    method: &str,
    params: &serde_json::Value,
    context: &ClientContext,
) -> Option<ArmOutcome> {
    let subscribers = context.subscribers.clone();
    let idle_monitors = context.idle_monitors.clone();
    match method {
        "idle.monitor.create" => {
            let timeout_ms = params
                .get("timeoutMs")
                .and_then(|v| v.as_u64())
                .unwrap_or(0)
                .min(u64::from(u32::MAX)) as u32;
            let respect = params
                .get("respectInhibitors")
                .and_then(|v| v.as_bool())
                .unwrap_or(true);
            let enabled = params
                .get("enabled")
                .and_then(|v| v.as_bool())
                .unwrap_or(true);
            let monitor_id = idle_monitors.create(timeout_ms, respect, enabled);
            let resp = serde_json::json!({
                "id": id,
                "result": { "id": monitor_id }
            });
            let _ = stream.write_all(format!("{}\n", resp).as_bytes());
            Some(ArmOutcome::Done)
        }
        "idle.monitor.get" => {
            let monitor_id = params.get("id").and_then(|v| v.as_u64()).unwrap_or(0);
            let resp = if let Some(state) = idle_monitors.get(monitor_id) {
                serde_json::json!({ "id": id, "result": state })
            } else {
                serde_json::json!({ "id": id, "result": { "id": monitor_id, "is_idle": false } })
            };
            let _ = stream.write_all(format!("{}\n", resp).as_bytes());
            Some(ArmOutcome::Done)
        }
        "idle.monitor.update" => {
            let monitor_id = params.get("id").and_then(|v| v.as_u64()).unwrap_or(0);
            let timeout_ms = params
                .get("timeoutMs")
                .and_then(|v| v.as_u64())
                .unwrap_or(0)
                .min(u64::from(u32::MAX)) as u32;
            let respect = params
                .get("respectInhibitors")
                .and_then(|v| v.as_bool())
                .unwrap_or(true);
            let enabled = params
                .get("enabled")
                .and_then(|v| v.as_bool())
                .unwrap_or(true);
            let ok = idle_monitors.update(monitor_id, timeout_ms, respect, enabled);
            let state = idle_monitors.get(monitor_id);
            let resp = serde_json::json!({
                "id": id,
                "result": { "success": ok, "state": state }
            });
            let _ = stream.write_all(format!("{}\n", resp).as_bytes());
            Some(ArmOutcome::Done)
        }
        "idle.monitor.destroy" => {
            let monitor_id = params.get("id").and_then(|v| v.as_u64()).unwrap_or(0);
            let ok = idle_monitors.destroy(monitor_id);
            let resp = serde_json::json!({
                "id": id,
                "result": { "success": ok }
            });
            let _ = stream.write_all(format!("{}\n", resp).as_bytes());
            Some(ArmOutcome::Done)
        }
        "sleep.setCommands" => {
            let mut cmds = current_sleep_commands();
            if let Some(s) = params.get("lock").and_then(|v| v.as_str()) {
                cmds.lock = s.to_string();
            }
            if let Some(s) = params.get("before").and_then(|v| v.as_str()) {
                cmds.before = s.to_string();
            }
            if let Some(s) = params.get("after").and_then(|v| v.as_str()) {
                cmds.after = s.to_string();
            }
            if let Ok(mut guard) = SLEEP_COMMANDS.lock() {
                *guard = Some(cmds);
            }
            let resp = serde_json::json!({ "id": id, "result": "ok" });
            let _ = stream.write_all(format!("{}\n", resp).as_bytes());
            Some(ArmOutcome::Done)
        }
        "suspend.prepare" => {
            broadcast_daemon_event(
                &subscribers,
                "sleep",
                serde_json::json!({ "event": "SUSPEND" }),
            );
            let resp = serde_json::json!({ "id": id, "result": "ok" });
            let _ = stream.write_all(format!("{}\n", resp).as_bytes());
            Some(ArmOutcome::Done)
        }
        "suspend.wake" => {
            broadcast_daemon_event(
                &subscribers,
                "sleep",
                serde_json::json!({ "event": "WAKE" }),
            );
            let resp = serde_json::json!({ "id": id, "result": "ok" });
            let _ = stream.write_all(format!("{}\n", resp).as_bytes());
            Some(ArmOutcome::Done)
        }
        _ => None,
    }
}
