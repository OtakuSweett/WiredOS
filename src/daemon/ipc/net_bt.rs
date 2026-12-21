//! Brazos IPC del dominio net_bt: brazos `network.*` y `bluetooth.*` (conectividad).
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
        "network.status" | "network.state" => {
            let status = get_network_status();
            let resp = serde_json::json!({
                "id": id,
                "result": status
            });
            let _ = stream.write_all(format!("{}\n", resp).as_bytes());
            Some(ArmOutcome::Done)
        }
        "network.enable" => {
            let enabled = params
                .get("enabled")
                .and_then(|v| v.as_bool())
                .unwrap_or(true);
            let changed = network::set_enabled(enabled).is_ok();
            let mut status = get_network_status();
            status["ok"] = serde_json::json!(changed);

            let notify = serde_json::json!({
                "id": 1,
                "result": {
                    "service": "network.state",
                    "data": status
                }
            });
            let line = notify.to_string() + "\n";
            let mut subs = lock_recover(&subscribers);
            subs.retain_mut(|s| s.write_all(line.as_bytes()).is_ok());

            let resp = serde_json::json!({
                "id": id,
                "result": status
            });
            let _ = stream.write_all(format!("{}\n", resp).as_bytes());
            Some(ArmOutcome::Done)
        }
        "bluetooth.status" | "bluetooth.state" => {
            let status = get_bluetooth_status();
            let resp = serde_json::json!({ "id": id, "result": status });
            let _ = stream.write_all(format!("{}\n", resp).as_bytes());
            Some(ArmOutcome::Done)
        }
        "bluetooth.toggle" => {
            let changed = match params.get("enabled").and_then(|v| v.as_bool()) {
                Some(on) => bluetooth::set_powered(on),
                None => bluetooth::toggle_power(),
            };
            let mut status = get_bluetooth_status();
            status["ok"] = serde_json::json!(changed);
            let resp = serde_json::json!({ "id": id, "result": status });
            let _ = stream.write_all(format!("{}\n", resp).as_bytes());
            Some(ArmOutcome::Done)
        }
        "bluetooth.scan" => {
            let enable = params
                .get("enabled")
                .and_then(|v| v.as_bool())
                .unwrap_or_else(|| !bluetooth::is_discovering());
            let ok = bluetooth::set_discovery(enable);
            let mut status = get_bluetooth_status();
            status["ok"] = serde_json::json!(ok);
            let resp = serde_json::json!({ "id": id, "result": status });
            let _ = stream.write_all(format!("{}\n", resp).as_bytes());
            Some(ArmOutcome::Done)
        }
        "bluetooth.device" => {
            let address = params
                .get("address")
                .and_then(|value| value.as_str())
                .unwrap_or("");
            let action = params.get("action").and_then(|value| value.as_str());
            let connected = params
                .get("connected")
                .and_then(|value| value.as_bool())
                .unwrap_or(false);
            let ok = match action {
                Some("connect") => bluetooth::set_device_connected(address, true),
                Some("disconnect") => bluetooth::set_device_connected(address, false),
                Some("pair") => bluetooth::pair_device(address),
                Some("trust") => bluetooth::set_device_trusted(address, true),
                Some("untrust") => bluetooth::set_device_trusted(address, false),
                Some("forget") | Some("remove") => bluetooth::remove_device(address),
                Some("info") | Some("refresh") => bluetooth::get_device_info(address).is_some(),
                None => bluetooth::set_device_connected(address, connected),
                Some(_) => false,
            };
            let info = if matches!(action, Some("forget") | Some("remove")) {
                None
            } else {
                bluetooth::get_device_info(address).map(|d| bluetooth_device_json(&d))
            };
            let resp = serde_json::json!({
                "id": id,
                "result": { "ok": ok, "device": info }
            });
            let _ = stream.write_all(format!("{}\n", resp).as_bytes());
            Some(ArmOutcome::Done)
        }
        "bluetooth.audio_profiles" => {
            let cards = bluetooth::list_bt_audio_cards();
            let resp = serde_json::json!({ "id": id, "result": { "cards": cards } });
            let _ = stream.write_all(format!("{}\n", resp).as_bytes());
            Some(ArmOutcome::Done)
        }
        "bluetooth.set_audio_profile" => {
            let card_index = params
                .get("card_index")
                .and_then(|v| v.as_u64())
                .unwrap_or(0) as u32;
            let profile = params.get("profile").and_then(|v| v.as_str()).unwrap_or("");
            let ok = !profile.is_empty() && bluetooth::set_bt_card_profile(card_index, profile);
            let cards = bluetooth::list_bt_audio_cards();
            let resp = serde_json::json!({
                "id": id,
                "result": { "ok": ok, "cards": cards }
            });
            let _ = stream.write_all(format!("{}\n", resp).as_bytes());
            Some(ArmOutcome::Done)
        }
        "network.networks" => {
            let nets = get_wifi_networks();
            let resp = serde_json::json!({
                "id": id,
                "result": nets
            });
            let _ = stream.write_all(format!("{}\n", resp).as_bytes());
            Some(ArmOutcome::Done)
        }
        "network.rescan" => {
            let nets = network::rescan_networks();
            let resp = serde_json::json!({
                "id": id,
                "result": nets
            });
            let _ = stream.write_all(format!("{}\n", resp).as_bytes());
            Some(ArmOutcome::Done)
        }
        "network.profiles" => {
            let profiles = network::list_profiles();
            let addrs = network::rtnetlink_interface_addrs();
            let resp = serde_json::json!({
                "id": id,
                "result": { "profiles": profiles, "addrs": addrs }
            });
            let _ = stream.write_all(format!("{}\n", resp).as_bytes());
            Some(ArmOutcome::Done)
        }
        "network.profile_get" => {
            let uuid = params.get("uuid").and_then(|v| v.as_str()).unwrap_or("");
            let cfg = network::get_profile_config(uuid);
            let resp = serde_json::json!({
                "id": id,
                "result": { "profile": cfg }
            });
            let _ = stream.write_all(format!("{}\n", resp).as_bytes());
            Some(ArmOutcome::Done)
        }
        "network.profile_apply" => {
            let res = match serde_json::from_value::<network::NetworkProfileConfig>(params.clone())
            {
                Ok(cfg) => match network::apply_profile_config(&cfg) {
                    Ok(()) => serde_json::json!({ "ok": true }),
                    Err(e) => serde_json::json!({ "ok": false, "error": e }),
                },
                Err(e) => serde_json::json!({ "ok": false, "error": e.to_string() }),
            };
            broadcast_daemon_event(&subscribers, "network.state", get_network_status());
            let resp = serde_json::json!({ "id": id, "result": res });
            let _ = stream.write_all(format!("{}\n", resp).as_bytes());
            Some(ArmOutcome::Done)
        }
        "network.connect" => {
            let ssid = params.get("ssid").and_then(|v| v.as_str()).unwrap_or("");
            let password = params.get("password").and_then(|v| v.as_str());
            let (success, need_password) = network::connect(ssid, password);
            if success {
                broadcast_daemon_event(&subscribers, "network.state", get_network_status());
            }
            let resp = serde_json::json!({
                "id": id,
                "result": { "success": success, "need_password": need_password }
            });
            let _ = stream.write_all(format!("{}\n", resp).as_bytes());
            Some(ArmOutcome::Done)
        }
        "network.disconnect" => {
            let ssid = params
                .get("ssid")
                .and_then(|value| value.as_str())
                .unwrap_or("");
            let success = network::disconnect(ssid);
            if success {
                broadcast_daemon_event(&subscribers, "network.state", get_network_status());
            }
            let resp = serde_json::json!({ "id": id, "result": { "success": success } });
            let _ = stream.write_all(format!("{}\n", resp).as_bytes());
            Some(ArmOutcome::Done)
        }
        "network.portal" => {
            let ok = app_launch::open_uri("https://nmcheck.gnome.org/").is_ok();
            let resp = serde_json::json!({ "id": id, "result": { "success": ok } });
            let _ = stream.write_all(format!("{}\n", resp).as_bytes());
            Some(ArmOutcome::Done)
        }
        _ => None,
    }
}
