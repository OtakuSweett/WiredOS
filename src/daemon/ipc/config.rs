//! Brazos IPC del dominio config: brazos `config.*` + `subscribe` (registro de suscriptores ypush inicial de estados).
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
        "config.statesGet" => {
            let response = match state::get() {
                Ok(data) => serde_json::json!({ "id": id, "result": data }),
                Err(error) => serde_json::json!({ "id": id, "error": error.to_string() }),
            };
            let _ = stream.write_all(format!("{}\n", response).as_bytes());
            Some(ArmOutcome::Done)
        }
        "config.stateSet" => {
            let key = params.get("key").and_then(|value| value.as_str());
            let value = params.get("value").cloned();
            let response = match (key, value) {
                (Some(key), Some(value)) => match state::set(key, value) {
                    Ok(saved) => serde_json::json!({ "id": id, "result": saved }),
                    Err(error) => {
                        serde_json::json!({ "id": id, "error": error.to_string() })
                    }
                },
                _ => serde_json::json!({
                    "id": id,
                    "error": "config.stateSet requires string key and value"
                }),
            };
            let _ = stream.write_all(format!("{}\n", response).as_bytes());
            Some(ArmOutcome::Done)
        }
        "config.statesSet" => {
            let data = params.get("data").cloned().unwrap_or_default();
            let response = match state::merge(data) {
                Ok(data) => serde_json::json!({ "id": id, "result": data }),
                Err(error) => serde_json::json!({ "id": id, "error": error.to_string() }),
            };
            let _ = stream.write_all(format!("{}\n", response).as_bytes());
            Some(ArmOutcome::Done)
        }
        "config.statesClear" => {
            let response = match state::clear() {
                Ok(data) => serde_json::json!({ "id": id, "result": data }),
                Err(error) => serde_json::json!({ "id": id, "error": error.to_string() }),
            };
            let _ = stream.write_all(format!("{}\n", response).as_bytes());
            Some(ArmOutcome::Done)
        }
        "subscribe" => {
            // Register stream into subscribers list and break out to let thread hold connection
            if let Ok(cloned) = stream.try_clone() {
                let _ = cloned.set_write_timeout(Some(Duration::from_millis(50)));
                let mut subs = lock_recover(&subscribers);
                subs.push(cloned);
            }
            // Acknowledge subscription
            let ack = serde_json::json!({
                "id": id,
                "result": "subscribed"
            });
            let _ = stream.write_all(format!("{}\n", ack).as_bytes());

            // Immediately push initial systemmonitor static state (and dynamic only if active)
            let (mon_enabled, mon_disks) = {
                let guard = system_monitor.0.lock().unwrap_or_else(|e| e.into_inner());
                (guard.enabled, guard.disks.clone())
            };
            let static_msg = serde_json::json!({
                "id": 1,
                "result": {
                    "service": "systemmonitor.static",
                    "data": get_static_system_info(&mon_disks)
                }
            });
            let _ = stream.write_all(format!("{}\n", static_msg).as_bytes());

            if mon_enabled {
                let mut s = MetricsSampler::new();
                let dyn_msg = serde_json::json!({
                    "id": 1,
                    "result": {
                        "service": "systemmonitor",
                        "data": s.sample(&mon_disks)
                    }
                });
                let _ = stream.write_all(format!("{}\n", dyn_msg).as_bytes());
            }

            // Push initial network state
            let net_msg = serde_json::json!({
                "id": 1,
                "result": {
                    "service": "network.state",
                    "data": get_network_status()
                }
            });
            let _ = stream.write_all(format!("{}\n", net_msg).as_bytes());

            // Push initial caffeine state
            let caf_msg = serde_json::json!({
                "id": 1,
                "result": {
                    "service": "caffeine.state",
                    "data": { "inhibit": CAFFEINE_ACTIVE.load(std::sync::atomic::Ordering::Relaxed) }
                }
            });
            let _ = stream.write_all(format!("{}\n", caf_msg).as_bytes());

            // Push initial gamemode state
            let gm_msg = serde_json::json!({
                "id": 1,
                "result": {
                    "service": "gamemode.state",
                    "data": { "enabled": GAMEMODE_ACTIVE.load(std::sync::atomic::Ordering::Relaxed) }
                }
            });
            let _ = stream.write_all(format!("{}\n", gm_msg).as_bytes());

            // Push initial nightlight state
            let nl_msg = serde_json::json!({
                "id": 1,
                "result": {
                    "service": "nightlight.state",
                    "data": {
                        "active": NIGHTLIGHT_ACTIVE.load(std::sync::atomic::Ordering::Relaxed),
                        "temp": NIGHTLIGHT_TEMP.load(std::sync::atomic::Ordering::Relaxed)
                    }
                }
            });
            let _ = stream.write_all(format!("{}\n", nl_msg).as_bytes());

            // Push initial easyeffects state
            let ee_msg = serde_json::json!({
                "id": 1,
                "result": {
                    "service": "easyeffects.state",
                    "data": easyeffects::query_state(),
                }
            });
            let _ = stream.write_all(format!("{}\n", ee_msg).as_bytes());

            // Push initial powerprofile state
            let pp_msg = serde_json::json!({
                "id": 1,
                "result": {
                    "service": "powerprofile.state",
                    "data": PowerManager::read_power_profiles_state(),
                }
            });
            let _ = stream.write_all(format!("{}\n", pp_msg).as_bytes());
            // Subscription established. Loop continues to hold socket open for client.
            Some(ArmOutcome::Done)
        }
        _ => None,
    }
}
