//! Brazos IPC del dominio misc: brazos varios: `ui.*`, `preset.*`, `terminal.*`, `power.action`, `hyprland.exit`, `special.toggle`, `window.toggle_float`, `workspace.cycle`, `recorder.*` y `system.shutdown`.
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
    let hypr = context.hypr.clone();
    let subscribers = context.subscribers.clone();
    match method {
        "power.action" => {
            let action = params.get("action").and_then(|v| v.as_str()).unwrap_or("");
            let res = PowerManager::execute(action);
            let resp = serde_json::json!({
                "id": id,
                "result": { "success": res.is_ok() }
            });
            let _ = stream.write_all(format!("{}\n", resp).as_bytes());
            Some(ArmOutcome::Done)
        }
        "hyprland.exit" => {
            let result = hypr
                .as_ref()
                .as_ref()
                .ok_or_else(|| "Hyprland IPC is unavailable".to_string())
                .and_then(|ipc| ipc.dispatch("exit").map_err(|error| error.to_string()));
            let resp = match result {
                Ok(_) => serde_json::json!({ "id": id, "result": { "success": true } }),
                Err(error) => serde_json::json!({ "id": id, "error": error }),
            };
            let _ = stream.write_all(format!("{}\n", resp).as_bytes());
            Some(ArmOutcome::Done)
        }
        "ui.run" | "ui.toggle" => {
            if let Some(cmd) = params.get("command").and_then(|v| v.as_str()) {
                let service_name = if method == "ui.toggle" {
                    "ui.toggle"
                } else {
                    "ui.command"
                };
                let notify = serde_json::json!({
                    "id": 1,
                    "result": {
                        "service": service_name,
                        "data": cmd
                    }
                });
                let line = notify.to_string() + "\n";
                let mut subs = lock_recover(&subscribers);
                subs.retain_mut(|s| s.write_all(line.as_bytes()).is_ok());
            }
            let resp = serde_json::json!({ "id": id, "result": "ok" });
            let _ = stream.write_all(format!("{}\n", resp).as_bytes());
            Some(ArmOutcome::Done)
        }
        "preset.list" => {
            let resp = serde_json::json!({
                "id": id,
                "result": presets::PresetService::new().list_payload()
            });
            let _ = stream.write_all(format!("{}\n", resp).as_bytes());
            Some(ArmOutcome::Done)
        }
        "preset.load" => {
            let name = params
                .get("name")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .trim();
            let svc = presets::PresetService::new();
            let resp = if name.is_empty() {
                serde_json::json!({ "id": id, "error": "Missing preset name" })
            } else if svc.find(name).is_none() {
                serde_json::json!({ "id": id, "error": format!("Preset not found: {name}") })
            } else {
                let has_subscribers = !subscribers.lock().map(|s| s.is_empty()).unwrap_or(true);
                broadcast_daemon_event(
                    &subscribers,
                    "preset.load",
                    serde_json::json!({ "name": name }),
                );
                if !has_subscribers && let Err(err) = svc.apply(name) {
                    let err_resp = serde_json::json!({ "id": id, "error": err });
                    let _ = stream.write_all(format!("{}\n", err_resp).as_bytes());
                    return Some(ArmOutcome::ClearedContinue);
                }
                serde_json::json!({
                    "id": id,
                    "result": { "success": true, "name": name }
                })
            };
            let _ = stream.write_all(format!("{}\n", resp).as_bytes());
            Some(ArmOutcome::Done)
        }
        "terminal.config" => {
            let cfg = app_launch::TerminalConfig::load();
            let resp = serde_json::json!({ "id": id, "result": cfg });
            let _ = stream.write_all(format!("{}\n", resp).as_bytes());
            Some(ArmOutcome::Done)
        }
        "terminal.exec" => {
            let cmd = params.get("command").and_then(|v| v.as_str()).unwrap_or("");
            let resp = if cmd.trim().is_empty() {
                serde_json::json!({ "id": id, "error": "Missing terminal command" })
            } else {
                match app_launch::exec_terminal_detached(cmd) {
                    Ok(()) => {
                        serde_json::json!({ "id": id, "result": { "started": true } })
                    }
                    Err(err) => serde_json::json!({ "id": id, "error": err.to_string() }),
                }
            };
            let _ = stream.write_all(format!("{}\n", resp).as_bytes());
            Some(ArmOutcome::Done)
        }
        "special.toggle" => {
            let name = params
                .get("name")
                .and_then(|v| v.as_str())
                .unwrap_or("scratchpad");
            let launch = params.get("launch").and_then(|v| v.as_str());
            if let Some(h) = hypr.as_ref() {
                let _ = special::toggle_special_workspace(h, name, launch);
            }
            let resp = serde_json::json!({ "id": id, "result": "ok" });
            let _ = stream.write_all(format!("{}\n", resp).as_bytes());
            Some(ArmOutcome::Done)
        }
        "window.toggle_float" => {
            if let Some(h) = hypr.as_ref() {
                let _ = window_ops::toggle_float(h);
            }
            let resp = serde_json::json!({ "id": id, "result": "ok" });
            let _ = stream.write_all(format!("{}\n", resp).as_bytes());
            Some(ArmOutcome::Done)
        }
        "workspace.cycle" => {
            let step = params.get("step").and_then(|v| v.as_i64()).unwrap_or(1) as i32;
            let res = cycle_workspace(step);
            let resp = serde_json::json!({
                "id": id,
                "result": { "success": res.is_ok() }
            });
            let _ = stream.write_all(format!("{}\n", resp).as_bytes());
            Some(ArmOutcome::Done)
        }
        "recorder.status" | "recorder.dir" | "recorder.stop" | "recorder.start" => {
            let result = match method {
                "recorder.status" => Ok(recorder::status()),
                "recorder.dir" => Ok(recorder::dir()),
                "recorder.stop" => recorder::stop(),
                _ => recorder::StartParams::from_json(params).and_then(|start| {
                    let subs = Arc::clone(&subscribers);
                    recorder::start(
                        &start,
                        Arc::new(move |result| {
                            notify_recorder_state(&result);
                            let line =
                                serde_json::json!({ "id": 1, "result": result }).to_string() + "\n";
                            if let Ok(mut subs) = subs.lock() {
                                subs.retain_mut(|s| s.write_all(line.as_bytes()).is_ok());
                            }
                        }),
                    )
                }),
            };
            if method == "recorder.start" {
                match &result {
                    Ok(_) => {
                        send_notification_ext(
                            "ScreenRecorder",
                            "",
                            "Screen Recorder",
                            "Starting recording...",
                            1,
                            &[],
                            2000,
                        );
                    }
                    Err(_) => {
                        send_notification(
                            "ScreenRecorder",
                            "",
                            "Screen Recorder Error",
                            "Failed to start. Check logs.",
                            2,
                        );
                    }
                }
            }
            let resp = match result {
                Ok(result) => serde_json::json!({ "id": id, "result": result }),
                Err(error) => serde_json::json!({ "id": id, "error": error }),
            };
            let _ = stream.write_all(format!("{}\n", resp).as_bytes());
            Some(ArmOutcome::Done)
        }
        "system.shutdown" => {
            let finished = recorder::stop_and_wait(Duration::from_secs(20));
            let resp = if finished {
                serde_json::json!({ "id": id, "result": "shutting_down" })
            } else {
                serde_json::json!({
                    "id": id,
                    "error": "screen recorder did not finalize; daemon remains running"
                })
            };
            let _ = stream.write_all(format!("{}\n", resp).as_bytes());
            if finished {
                std::process::exit(0);
            }
            Some(ArmOutcome::Done)
        }
        _ => None,
    }
}
