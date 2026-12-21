//! Brazos IPC del dominio system_info: brazos `systemmonitor.*`, `wallpaper.*`, `weather.get` y `notification.send`.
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
    let system_monitor = context.system_monitor.clone();
    match method {
        "systemmonitor.static" => {
            let disks = system_monitor
                .0
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .disks
                .clone();
            let resp = serde_json::json!({
                "id": id,
                "result": get_static_system_info(&disks)
            });
            let _ = stream.write_all(format!("{}\n", resp).as_bytes());
            Some(ArmOutcome::Done)
        }
        "systemmonitor.configure" => {
            let (disks_for_static, should_wake) = {
                let (lock, _) = &*system_monitor;
                let mut guard = lock.lock().unwrap_or_else(|e| e.into_inner());
                let prev_enabled = guard.enabled;
                let mut disks_changed = false;
                if let Some(en) = params.get("enabled").and_then(|v| v.as_bool()) {
                    guard.enabled = en;
                }
                if let Some(ms) = params.get("interval_ms").and_then(|v| v.as_u64()) {
                    guard.interval_ms = ms.max(metrics::MIN_UPDATE_INTERVAL_MS);
                }
                if let Some(disks) = params.get("disks").and_then(|v| v.as_array()) {
                    let raw: Vec<&str> = disks.iter().filter_map(|v| v.as_str()).collect();
                    let validated = metrics::validate_disks(&raw);
                    if validated != guard.disks {
                        guard.disks = validated;
                        disks_changed = true;
                    }
                }
                let send_static = disks_changed || guard.enabled;
                (
                    send_static.then(|| guard.disks.clone()),
                    guard.enabled != prev_enabled || guard.enabled,
                )
            };
            if let Some(disks) = disks_for_static {
                broadcast_daemon_event(
                    &subscribers,
                    "systemmonitor.static",
                    get_static_system_info(&disks),
                );
            }
            if should_wake {
                system_monitor.1.notify_all();
            }
            let resp = serde_json::json!({ "id": id, "result": "ok" });
            let _ = stream.write_all(format!("{}\n", resp).as_bytes());
            Some(ArmOutcome::Done)
        }
        "wallpaper.scan" => {
            let path_str = params.get("path").and_then(|v| v.as_str()).unwrap_or("");
            let resp = serde_json::json!({
                "id": id,
                "result": scan_wallpapers_dir(path_str)
            });
            let _ = stream.write_all(format!("{}\n", resp).as_bytes());
            Some(ArmOutcome::Done)
        }
        "wallpaper.set" => {
            let raw_path = params
                .get("path")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .trim();
            let resolved = if raw_path.is_empty() {
                None
            } else {
                let candidate = Path::new(raw_path);
                let abs = if candidate.is_absolute() {
                    candidate.to_path_buf()
                } else {
                    std::env::current_dir().unwrap_or_default().join(candidate)
                };
                abs.canonicalize()
                    .ok()
                    .or_else(|| abs.is_file().then_some(abs))
            };
            let resp = match resolved {
                Some(abs_path) if abs_path.is_file() => {
                    let mut ev = params.as_object().cloned().unwrap_or_default();
                    let path_str = abs_path.to_string_lossy().into_owned();
                    ev.insert("path".into(), serde_json::Value::String(path_str.clone()));
                    broadcast_daemon_event(
                        &subscribers,
                        "wallpaper.set",
                        serde_json::Value::Object(ev),
                    );
                    serde_json::json!({
                        "id": id,
                        "result": { "success": true, "path": path_str }
                    })
                }
                _ => serde_json::json!({
                    "id": id,
                    "error": format!("Wallpaper file not found: {raw_path}")
                }),
            };
            let _ = stream.write_all(format!("{}\n", resp).as_bytes());
            Some(ArmOutcome::Done)
        }
        "notification.send" => {
            let app = params
                .get("app")
                .and_then(|v| v.as_str())
                .unwrap_or("WiredOS");
            let icon = params.get("icon").and_then(|v| v.as_str()).unwrap_or("");
            let summary = params.get("summary").and_then(|v| v.as_str()).unwrap_or("");
            let body = params.get("body").and_then(|v| v.as_str()).unwrap_or("");
            let urgency = params
                .get("urgency")
                .and_then(|v| v.as_u64())
                .unwrap_or(1)
                .min(2) as u8;
            let success = send_notification(app, icon, summary, body, urgency);
            let resp = serde_json::json!({ "id": id, "result": { "success": success } });
            let _ = stream.write_all(format!("{}\n", resp).as_bytes());
            Some(ArmOutcome::Done)
        }
        "weather.get" => {
            let location = params
                .get("location")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            let resp = match weather::fetch_weather_json(location) {
                Ok(data) => serde_json::json!({ "id": id, "result": data }),
                Err(err) => serde_json::json!({ "id": id, "error": err }),
            };
            let _ = stream.write_all(format!("{}\n", resp).as_bytes());
            Some(ArmOutcome::Done)
        }
        "firewall.status" => {
            // `{"available": false, …}` si firewalld no está en el bus.
            let resp = serde_json::json!({ "id": id, "result": firewall_status() });
            let _ = stream.write_all(format!("{}\n", resp).as_bytes());
            Some(ArmOutcome::Done)
        }
        _ => None,
    }
}
