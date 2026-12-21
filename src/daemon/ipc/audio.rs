//! Brazos IPC del dominio audio: brazos `powerprofile.*`, `easyeffects.*`, `volume.*`, `audio.*`, `brightness.*` y `media.action` (audio/energía/pantalla).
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
        "powerprofile.current" | "powerprofile.available" => {
            let st = PowerManager::read_power_profiles_state();
            let resp = serde_json::json!({ "id": id, "result": st });
            let _ = stream.write_all(format!("{}\n", resp).as_bytes());
            Some(ArmOutcome::Done)
        }
        "powerprofile.set" => {
            let profile = params.get("profile").and_then(|v| v.as_str()).unwrap_or("");
            let ok = PowerManager::set_power_profile(profile).is_ok();
            let st = PowerManager::read_power_profiles_state();
            if ok {
                broadcast_daemon_event(&subscribers, "powerprofile.state", serde_json::json!(st));
            }
            let resp = serde_json::json!({
                "id": id,
                "result": {
                    "success": ok,
                    "available": st.available,
                    "backend": st.backend,
                    "profile": st.profile,
                    "profiles": st.profiles,
                }
            });
            let _ = stream.write_all(format!("{}\n", resp).as_bytes());
            Some(ArmOutcome::Done)
        }
        "easyeffects.state" | "easyeffects.refresh" => {
            let state = easyeffects::query_state();
            let resp = serde_json::json!({ "id": id, "result": state });
            let _ = stream.write_all(format!("{}\n", resp).as_bytes());
            Some(ArmOutcome::Done)
        }
        "easyeffects.bypass.set" => {
            let enabled = params
                .get("enabled")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            let state = easyeffects::set_bypass(enabled);
            broadcast_daemon_event(&subscribers, "easyeffects.state", serde_json::json!(state));
            let resp = serde_json::json!({ "id": id, "result": state });
            let _ = stream.write_all(format!("{}\n", resp).as_bytes());
            Some(ArmOutcome::Done)
        }
        "easyeffects.bypass.toggle" => {
            let cur = easyeffects::query_state().bypassed;
            let state = easyeffects::set_bypass(!cur);
            broadcast_daemon_event(&subscribers, "easyeffects.state", serde_json::json!(state));
            let resp = serde_json::json!({ "id": id, "result": state });
            let _ = stream.write_all(format!("{}\n", resp).as_bytes());
            Some(ArmOutcome::Done)
        }
        "easyeffects.preset.load" => {
            let name = params.get("name").and_then(|v| v.as_str()).unwrap_or("");
            let kind = params.get("presetType").and_then(|v| v.as_str());
            let state = easyeffects::load_preset(name, kind);
            broadcast_daemon_event(&subscribers, "easyeffects.state", serde_json::json!(state));
            let resp = serde_json::json!({ "id": id, "result": state });
            let _ = stream.write_all(format!("{}\n", resp).as_bytes());
            Some(ArmOutcome::Done)
        }
        "easyeffects.open" => {
            let ok = easyeffects::open_app().is_ok();
            let resp = serde_json::json!({ "id": id, "result": { "success": ok } });
            let _ = stream.write_all(format!("{}\n", resp).as_bytes());
            Some(ArmOutcome::Done)
        }
        "volume.get" => {
            match HardwareManager::get_audio_state() {
                Ok((volume, muted)) => {
                    let (source_volume, source_muted) =
                        HardwareManager::get_audio_source_state().unwrap_or((100, false));
                    let resp = serde_json::json!({
                        "id": id,
                        "result": {
                            "ready": true,
                            "volume": volume,
                            "muted": muted,
                            "source_volume": source_volume,
                            "source_muted": source_muted,
                            "protection_enabled": volume_protection_enabled(),
                        }
                    });
                    let _ = stream.write_all(format!("{}\n", resp).as_bytes());
                }
                Err(error) => {
                    let resp = serde_json::json!({ "id": id, "error": error.to_string() });
                    let _ = stream.write_all(format!("{}\n", resp).as_bytes());
                }
            }
            Some(ArmOutcome::Done)
        }
        "volume.set" => {
            let action = params
                .get("action")
                .and_then(|v| v.as_str())
                .unwrap_or("up");
            let step = params
                .get("step")
                .and_then(|v| v.as_i64())
                .map(|s| s as i32);
            let source = params
                .get("source")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            let prot_enabled = params
                .get("protection_enabled")
                .and_then(|v| v.as_bool())
                .unwrap_or_else(volume_protection_enabled);
            let res = HardwareManager::set_volume_protected(action, step, source, prot_enabled);
            let resp = match res {
                Ok((volume, muted, triggered, reason)) => {
                    if triggered {
                        broadcast_daemon_event(
                            &subscribers,
                            "audio.protection",
                            serde_json::json!({
                                "reason": reason.unwrap_or("Volume jump limited"),
                                "volume": volume
                            }),
                        );
                    }
                    serde_json::json!({
                        "id": id,
                        "result": {
                            "success": true,
                            "volume": volume,
                            "muted": muted,
                            "protection_triggered": triggered,
                            "reason": reason
                        }
                    })
                }
                Err(error) => serde_json::json!({
                    "id": id,
                    "result": { "success": false, "error": error.to_string() }
                }),
            };
            let _ = stream.write_all(format!("{}\n", resp).as_bytes());
            Some(ArmOutcome::Done)
        }
        "audio.devices" => {
            let output_devices = HardwareManager::list_audio_devices(true).unwrap_or_default();
            let input_devices = HardwareManager::list_audio_devices(false).unwrap_or_default();
            let resp = serde_json::json!({
                "id": id,
                "result": {
                    "outputDevices": output_devices,
                    "inputDevices": input_devices,
                }
            });
            let _ = stream.write_all(format!("{}\n", resp).as_bytes());
            Some(ArmOutcome::Done)
        }
        "audio.streams" => {
            let output_app_nodes = HardwareManager::list_audio_app_nodes(true).unwrap_or_default();
            let input_app_nodes = HardwareManager::list_audio_app_nodes(false).unwrap_or_default();
            let resp = serde_json::json!({
                "id": id,
                "result": {
                    "outputAppNodes": output_app_nodes,
                    "inputAppNodes": input_app_nodes,
                }
            });
            let _ = stream.write_all(format!("{}\n", resp).as_bytes());
            Some(ArmOutcome::Done)
        }
        "audio.default.set" => {
            let name = params.get("name").and_then(|v| v.as_str()).unwrap_or("");
            let is_sink = params
                .get("is_sink")
                .and_then(|v| v.as_bool())
                .unwrap_or(true);
            let resp = match HardwareManager::set_default_audio_device(is_sink, name) {
                Ok(()) => serde_json::json!({ "id": id, "result": { "success": true } }),
                Err(e) => serde_json::json!({
                    "id": id,
                    "result": { "success": false, "error": e.to_string() }
                }),
            };
            let _ = stream.write_all(format!("{}\n", resp).as_bytes());
            Some(ArmOutcome::Done)
        }
        "audio.stream.set" => {
            let index = params.get("index").and_then(|v| v.as_u64()).unwrap_or(0) as u32;
            let is_sink = params
                .get("is_sink")
                .and_then(|v| v.as_bool())
                .unwrap_or(true);
            let action = params
                .get("action")
                .and_then(|v| v.as_str())
                .unwrap_or("up");
            let step = params
                .get("step")
                .and_then(|v| v.as_i64())
                .map(|s| s as i32);
            let prot_enabled = volume_protection_enabled();
            let resp = match HardwareManager::set_audio_node_volume_or_mute(
                is_sink,
                index,
                action,
                step,
                prot_enabled,
            ) {
                Ok((volume, muted, triggered, reason)) => serde_json::json!({
                    "id": id,
                    "result": {
                        "success": true,
                        "volume": volume,
                        "muted": muted,
                        "protection_triggered": triggered,
                        "reason": reason
                    }
                }),
                Err(e) => serde_json::json!({
                    "id": id,
                    "result": { "success": false, "error": e.to_string() }
                }),
            };
            let _ = stream.write_all(format!("{}\n", resp).as_bytes());
            Some(ArmOutcome::Done)
        }
        "audio.protection.set" => {
            let enabled = params
                .get("enabled")
                .and_then(|v| v.as_bool())
                .unwrap_or(true);
            let resp = match state::set("volumeProtectionEnabled", serde_json::json!(enabled)) {
                Ok(_) => serde_json::json!({
                    "id": id,
                    "result": { "success": true, "enabled": enabled }
                }),
                Err(e) => serde_json::json!({
                    "id": id,
                    "result": { "success": false, "error": e.to_string() }
                }),
            };
            let _ = stream.write_all(format!("{}\n", resp).as_bytes());
            Some(ArmOutcome::Done)
        }
        "brightness.set" => {
            let arg = params.get("value").and_then(|v| v.as_str()).unwrap_or("+5");
            let sync = params
                .get("sync")
                .and_then(|v| v.as_bool())
                .unwrap_or_else(sync_brightness_enabled);
            let (ok, cur, max, pct) = if HardwareManager::has_hardware_brightness() {
                let res = HardwareManager::set_brightness_synced(arg, sync);
                let (cur, max, pct) = HardwareManager::get_brightness();
                (res.is_ok(), cur, max, pct)
            } else {
                let cur = software_brightness_get();
                match hardware::brightness_target(cur, 100, arg) {
                    Ok(next) => {
                        let _ = state::set("softwareBrightness", serde_json::json!(next));
                        (true, next, 100, next as f64)
                    }
                    Err(_) => (false, cur, 100, cur as f64),
                }
            };
            if ok {
                let pct_u8 = pct.round().clamp(1.0, 100.0) as u8;
                notify_shell_ipc(&format!("osd brightness {pct_u8}"));
                broadcast_daemon_event(
                    &subscribers,
                    "brightness.changed",
                    serde_json::json!({ "current": cur, "max": max, "percent": pct }),
                );
            }
            let resp = serde_json::json!({
                "id": id,
                "result": {
                    "success": ok,
                    "current": cur,
                    "max": max,
                    "percent": pct
                }
            });
            let _ = stream.write_all(format!("{}\n", resp).as_bytes());
            Some(ArmOutcome::Done)
        }
        "brightness.adjust" => {
            let delta = params.get("delta").and_then(|v| v.as_f64()).unwrap_or(0.05);
            let sync = params
                .get("sync")
                .and_then(|v| v.as_bool())
                .unwrap_or_else(sync_brightness_enabled);
            let (ok, cur, max, pct) = if HardwareManager::has_hardware_brightness() {
                let (_, _, cur_pct) = HardwareManager::get_brightness();
                let next_norm = hardware::clamp_normalized_brightness((cur_pct / 100.0) + delta);
                let arg = format!("{}", (next_norm * 100.0).round() as i64);
                let res = HardwareManager::set_brightness_synced(&arg, sync);
                let (cur, max, pct) = HardwareManager::get_brightness();
                (res.is_ok(), cur, max, pct)
            } else {
                let cur = software_brightness_get();
                let next_norm = hardware::clamp_normalized_brightness((cur as f64 / 100.0) + delta);
                let next = (next_norm * 100.0).round() as i64;
                let _ = state::set("softwareBrightness", serde_json::json!(next));
                (true, next, 100, next as f64)
            };
            if ok {
                let pct_u8 = pct.round().clamp(1.0, 100.0) as u8;
                notify_shell_ipc(&format!("osd brightness {pct_u8}"));
                broadcast_daemon_event(
                    &subscribers,
                    "brightness.changed",
                    serde_json::json!({ "current": cur, "max": max, "percent": pct }),
                );
            }
            let resp = serde_json::json!({
                "id": id,
                "result": {
                    "success": ok,
                    "current": cur,
                    "max": max,
                    "percent": pct
                }
            });
            let _ = stream.write_all(format!("{}\n", resp).as_bytes());
            Some(ArmOutcome::Done)
        }
        "brightness.get" | "brightness.pull" => {
            let (cur, max, pct) = if HardwareManager::has_hardware_brightness() {
                HardwareManager::get_brightness()
            } else {
                let cur = software_brightness_get();
                (cur, 100, cur as f64)
            };
            let resp = serde_json::json!({
                "id": id,
                "result": {
                    "current": cur,
                    "max": max,
                    "percent": pct,
                    "syncBrightness": sync_brightness_enabled(),
                    "ddcMonitors": HardwareManager::detect_ddc_monitors(),
                }
            });
            let _ = stream.write_all(format!("{}\n", resp).as_bytes());
            Some(ArmOutcome::Done)
        }
        "brightness.sync.set" => {
            let enabled = params
                .get("enabled")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            let ok = state::set("syncBrightness", serde_json::json!(enabled)).is_ok();
            let resp = serde_json::json!({
                "id": id,
                "result": { "success": ok, "syncBrightness": enabled }
            });
            let _ = stream.write_all(format!("{}\n", resp).as_bytes());
            Some(ArmOutcome::Done)
        }
        "media.action" => {
            let action = params
                .get("action")
                .and_then(|v| v.as_str())
                .unwrap_or("play-pause");
            let res = HardwareManager::media_action(action);
            let resp = serde_json::json!({
                "id": id,
                "result": { "success": res.is_ok() }
            });
            let _ = stream.write_all(format!("{}\n", resp).as_bytes());
            Some(ArmOutcome::Done)
        }
        _ => None,
    }
}
