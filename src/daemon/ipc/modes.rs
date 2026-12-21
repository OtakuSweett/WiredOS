//! Brazos IPC del dominio modes: brazos `caffeine.*`, `gamemode.*`, `nightlight.*` y `ai-mode.*` (modos del sistema).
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
    match method {
        "caffeine.get" => {
            let active = CAFFEINE_ACTIVE.load(std::sync::atomic::Ordering::Relaxed);
            let resp = serde_json::json!({
                "id": id,
                "result": { "inhibit": active }
            });
            let _ = stream.write_all(format!("{}\n", resp).as_bytes());
            Some(ArmOutcome::Done)
        }
        "caffeine.set" => {
            let enabled = params
                .get("inhibit")
                .and_then(|value| value.as_bool())
                .unwrap_or(false);
            let active = set_caffeine_enabled(enabled);
            let notify = serde_json::json!({
                "id": 1,
                "result": {
                    "service": "caffeine.state",
                    "data": { "inhibit": active }
                }
            });
            let line = notify.to_string() + "\n";
            let mut subs = lock_recover(&subscribers);
            subs.retain_mut(|subscriber| subscriber.write_all(line.as_bytes()).is_ok());
            let response = serde_json::json!({ "id": id, "result": { "inhibit": active } });
            let _ = stream.write_all(format!("{}\n", response).as_bytes());
            Some(ArmOutcome::Done)
        }
        "caffeine.toggle" => {
            let active = toggle_caffeine_enabled();
            let notify = serde_json::json!({
                "id": 1,
                "result": {
                    "service": "caffeine.state",
                    "data": { "inhibit": active }
                }
            });
            let line = notify.to_string() + "\n";
            let mut subs = lock_recover(&subscribers);
            subs.retain_mut(|subscriber| subscriber.write_all(line.as_bytes()).is_ok());
            let response = serde_json::json!({ "id": id, "result": { "inhibit": active } });
            let _ = stream.write_all(format!("{}\n", response).as_bytes());
            Some(ArmOutcome::Done)
        }
        "gamemode.get" => {
            let enabled = GAMEMODE_ACTIVE.load(std::sync::atomic::Ordering::Relaxed);
            let resp = serde_json::json!({
                "id": id,
                "result": { "enabled": enabled }
            });
            let _ = stream.write_all(format!("{}\n", resp).as_bytes());
            Some(ArmOutcome::Done)
        }
        "gamemode.set" => {
            let enabled = params
                .get("enabled")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            GAMEMODE_ACTIVE.store(enabled, std::sync::atomic::Ordering::Relaxed);
            apply_gamemode(enabled);

            let notify = serde_json::json!({
                "id": 1,
                "result": {
                    "service": "gamemode.state",
                    "data": { "enabled": enabled }
                }
            });
            let line = notify.to_string() + "\n";
            let mut subs = lock_recover(&subscribers);
            subs.retain_mut(|s| s.write_all(line.as_bytes()).is_ok());

            let resp = serde_json::json!({ "id": id, "result": { "enabled": enabled } });
            let _ = stream.write_all(format!("{}\n", resp).as_bytes());
            Some(ArmOutcome::Done)
        }
        "gamemode.toggle" => {
            let curr = GAMEMODE_ACTIVE.load(std::sync::atomic::Ordering::Relaxed);
            let new_val = !curr;
            GAMEMODE_ACTIVE.store(new_val, std::sync::atomic::Ordering::Relaxed);
            apply_gamemode(new_val);

            let notify = serde_json::json!({
                "id": 1,
                "result": {
                    "service": "gamemode.state",
                    "data": { "enabled": new_val }
                }
            });
            let line = notify.to_string() + "\n";
            let mut subs = lock_recover(&subscribers);
            subs.retain_mut(|s| s.write_all(line.as_bytes()).is_ok());

            let resp = serde_json::json!({ "id": id, "result": { "enabled": new_val } });
            let _ = stream.write_all(format!("{}\n", resp).as_bytes());
            Some(ArmOutcome::Done)
        }
        "ai-mode.get" => {
            // brazos `ai-mode.*` y reflejada en el toggle 6 de QuickControls.
            let enabled = AI_MODE_ACTIVE.load(std::sync::atomic::Ordering::Relaxed);
            let resp = serde_json::json!({
                "id": id,
                "result": { "enabled": enabled }
            });
            let _ = stream.write_all(format!("{}\n", resp).as_bytes());
            Some(ArmOutcome::Done)
        }
        "ai-mode.set" => {
            let enabled = params
                .get("enabled")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            AI_MODE_ACTIVE.store(enabled, std::sync::atomic::Ordering::Relaxed);
            // gamemode.set, pero sin tocar la config de input).
            apply_ai_mode(enabled);

            let notify = serde_json::json!({
                "id": 1,
                "result": {
                    "service": "ai-mode.state",
                    "data": { "enabled": enabled }
                }
            });
            let line = notify.to_string() + "\n";
            let mut subs = lock_recover(&subscribers);
            subs.retain_mut(|s| s.write_all(line.as_bytes()).is_ok());

            let resp = serde_json::json!({ "id": id, "result": { "enabled": enabled } });
            let _ = stream.write_all(format!("{}\n", resp).as_bytes());
            Some(ArmOutcome::Done)
        }
        "ai-mode.toggle" => {
            let curr = AI_MODE_ACTIVE.load(std::sync::atomic::Ordering::Relaxed);
            let new_val = !curr;
            AI_MODE_ACTIVE.store(new_val, std::sync::atomic::Ordering::Relaxed);
            apply_ai_mode(new_val);

            let notify = serde_json::json!({
                "id": 1,
                "result": {
                    "service": "ai-mode.state",
                    "data": { "enabled": new_val }
                }
            });
            let line = notify.to_string() + "\n";
            let mut subs = lock_recover(&subscribers);
            subs.retain_mut(|s| s.write_all(line.as_bytes()).is_ok());

            let resp = serde_json::json!({ "id": id, "result": { "enabled": new_val } });
            let _ = stream.write_all(format!("{}\n", resp).as_bytes());
            Some(ArmOutcome::Done)
        }
        "nightlight.get" => {
            let active = NIGHTLIGHT_ACTIVE.load(std::sync::atomic::Ordering::Relaxed);
            let temp = NIGHTLIGHT_TEMP.load(std::sync::atomic::Ordering::Relaxed);
            let resp = serde_json::json!({
                "id": id,
                "result": { "active": active, "temp": temp }
            });
            let _ = stream.write_all(format!("{}\n", resp).as_bytes());
            Some(ArmOutcome::Done)
        }
        "nightlight.set" => {
            let mut active = NIGHTLIGHT_ACTIVE.load(std::sync::atomic::Ordering::Relaxed);
            let mut temp = NIGHTLIGHT_TEMP.load(std::sync::atomic::Ordering::Relaxed);

            if let Some(act) = params
                .get("enabled")
                .or_else(|| params.get("active"))
                .and_then(|v| v.as_bool())
            {
                active = act;
            }
            if let Some(t) = params.get("temp").and_then(|v| v.as_u64()) {
                temp = t as u32;
            }

            if let Err(error) = apply_nightlight(active, temp) {
                let resp = serde_json::json!({ "id": id, "error": error.to_string() });
                let _ = stream.write_all(format!("{}\n", resp).as_bytes());
                return Some(ArmOutcome::Continue);
            }
            NIGHTLIGHT_ACTIVE.store(active, std::sync::atomic::Ordering::Relaxed);
            NIGHTLIGHT_TEMP.store(temp, std::sync::atomic::Ordering::Relaxed);

            let notify = serde_json::json!({
                "id": 1,
                "result": {
                    "service": "nightlight.state",
                    "data": { "active": active, "temp": temp }
                }
            });
            let line = notify.to_string() + "\n";
            let mut subs = lock_recover(&subscribers);
            subs.retain_mut(|s| s.write_all(line.as_bytes()).is_ok());

            let resp =
                serde_json::json!({ "id": id, "result": { "active": active, "temp": temp } });
            let _ = stream.write_all(format!("{}\n", resp).as_bytes());
            Some(ArmOutcome::Done)
        }
        "nightlight.toggle" => {
            let curr = NIGHTLIGHT_ACTIVE.load(std::sync::atomic::Ordering::Relaxed);
            let new_val = !curr;
            let temp = NIGHTLIGHT_TEMP.load(std::sync::atomic::Ordering::Relaxed);
            if let Err(error) = apply_nightlight(new_val, temp) {
                let resp = serde_json::json!({ "id": id, "error": error.to_string() });
                let _ = stream.write_all(format!("{}\n", resp).as_bytes());
                return Some(ArmOutcome::Continue);
            }
            NIGHTLIGHT_ACTIVE.store(new_val, std::sync::atomic::Ordering::Relaxed);

            let notify = serde_json::json!({
                "id": 1,
                "result": {
                    "service": "nightlight.state",
                    "data": { "active": new_val, "temp": temp }
                }
            });
            let line = notify.to_string() + "\n";
            let mut subs = lock_recover(&subscribers);
            subs.retain_mut(|s| s.write_all(line.as_bytes()).is_ok());

            let resp =
                serde_json::json!({ "id": id, "result": { "active": new_val, "temp": temp } });
            let _ = stream.write_all(format!("{}\n", resp).as_bytes());
            Some(ArmOutcome::Done)
        }
        _ => None,
    }
}
