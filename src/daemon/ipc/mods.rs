//! Brazos IPC del dominio mods: brazos `mods.*` (gestión de módulos del shell).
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
    let mods_manager = context.mods_manager.clone();
    match method {
        "mods.status" => {
            let st = mods_manager.lock().map(|m| m.status()).unwrap_or_default();
            let resp = serde_json::json!({ "id": id, "result": st });
            let _ = stream.write_all(format!("{}\n", resp).as_bytes());
            Some(ArmOutcome::Done)
        }
        "mods.install" => {
            let source = params.get("source").and_then(|v| v.as_str()).unwrap_or("");
            let res = mods_manager
                .lock()
                .map_err(|_| "mods lock poisoned".to_string())
                .and_then(|mut m| m.install(source));
            let resp = match res {
                Ok(st) => serde_json::json!({ "id": id, "result": st }),
                Err(err) => serde_json::json!({ "id": id, "error": err }),
            };
            let _ = stream.write_all(format!("{}\n", resp).as_bytes());
            Some(ArmOutcome::Done)
        }
        "mods.installDependencies" => {
            let mod_id = params.get("id").and_then(|v| v.as_str()).unwrap_or("");
            let res = mods_manager
                .lock()
                .map_err(|_| "mods lock poisoned".to_string())
                .and_then(|mut m| m.install_dependencies(mod_id));
            let resp = match res {
                Ok(st) => serde_json::json!({ "id": id, "result": st }),
                Err(err) => serde_json::json!({ "id": id, "error": err }),
            };
            let _ = stream.write_all(format!("{}\n", resp).as_bytes());
            Some(ArmOutcome::Done)
        }
        "mods.setEnabled" => {
            let mod_id = params.get("id").and_then(|v| v.as_str()).unwrap_or("");
            let enabled = params
                .get("enabled")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            let res = mods_manager
                .lock()
                .map_err(|_| "mods lock poisoned".to_string())
                .and_then(|mut m| m.set_enabled(mod_id, enabled));
            let resp = match res {
                Ok(st) => serde_json::json!({ "id": id, "result": st }),
                Err(err) => serde_json::json!({ "id": id, "error": err }),
            };
            let _ = stream.write_all(format!("{}\n", resp).as_bytes());
            Some(ArmOutcome::Done)
        }
        "mods.update" => {
            let mod_id = params.get("id").and_then(|v| v.as_str()).unwrap_or("");
            let res = mods_manager
                .lock()
                .map_err(|_| "mods lock poisoned".to_string())
                .and_then(|mut m| m.update(mod_id));
            let resp = match res {
                Ok(st) => serde_json::json!({ "id": id, "result": st }),
                Err(err) => serde_json::json!({ "id": id, "error": err }),
            };
            let _ = stream.write_all(format!("{}\n", resp).as_bytes());
            Some(ArmOutcome::Done)
        }
        "mods.remove" => {
            let mod_id = params.get("id").and_then(|v| v.as_str()).unwrap_or("");
            let res = mods_manager
                .lock()
                .map_err(|_| "mods lock poisoned".to_string())
                .and_then(|mut m| m.remove(mod_id));
            let resp = match res {
                Ok(st) => serde_json::json!({ "id": id, "result": st }),
                Err(err) => serde_json::json!({ "id": id, "error": err }),
            };
            let _ = stream.write_all(format!("{}\n", resp).as_bytes());
            Some(ArmOutcome::Done)
        }
        "mods.move" => {
            let mod_id = params.get("id").and_then(|v| v.as_str()).unwrap_or("");
            let direction = params.get("direction").and_then(|v| v.as_str());
            let position = params
                .get("position")
                .and_then(|v| v.as_u64())
                .map(|n| n as usize);
            let res = mods_manager
                .lock()
                .map_err(|_| "mods lock poisoned".to_string())
                .and_then(|mut m| m.move_mod(mod_id, direction, position));
            let resp = match res {
                Ok(st) => serde_json::json!({ "id": id, "result": st }),
                Err(err) => serde_json::json!({ "id": id, "error": err }),
            };
            let _ = stream.write_all(format!("{}\n", resp).as_bytes());
            Some(ArmOutcome::Done)
        }
        "mods.rebuild" => {
            let res = mods_manager
                .lock()
                .map_err(|_| "mods lock poisoned".to_string())
                .and_then(|mut m| m.rebuild());
            let resp = match res {
                Ok(st) => serde_json::json!({ "id": id, "result": st }),
                Err(err) => serde_json::json!({ "id": id, "error": err }),
            };
            let _ = stream.write_all(format!("{}\n", resp).as_bytes());
            Some(ArmOutcome::Done)
        }
        "mods.setBypassVersionCheck" => {
            let enabled = params
                .get("enabled")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            let res = mods_manager
                .lock()
                .map_err(|_| "mods lock poisoned".to_string())
                .and_then(|mut m| m.set_bypass_version_check(enabled));
            let resp = match res {
                Ok(st) => serde_json::json!({ "id": id, "result": st }),
                Err(err) => serde_json::json!({ "id": id, "error": err }),
            };
            let _ = stream.write_all(format!("{}\n", resp).as_bytes());
            Some(ArmOutcome::Done)
        }
        "mods.setModsEnabled" => {
            let enabled = params
                .get("enabled")
                .and_then(|v| v.as_bool())
                .unwrap_or(true);
            let res = mods_manager
                .lock()
                .map_err(|_| "mods lock poisoned".to_string())
                .and_then(|mut m| m.set_mods_enabled(enabled));
            let resp = match res {
                Ok(st) => serde_json::json!({ "id": id, "result": st }),
                Err(err) => serde_json::json!({ "id": id, "error": err }),
            };
            let _ = stream.write_all(format!("{}\n", resp).as_bytes());
            Some(ArmOutcome::Done)
        }
        "mods.rollback" => {
            let res = mods_manager
                .lock()
                .map_err(|_| "mods lock poisoned".to_string())
                .and_then(|mut m| m.rollback());
            let resp = match res {
                Ok(st) => serde_json::json!({ "id": id, "result": st }),
                Err(err) => serde_json::json!({ "id": id, "error": err }),
            };
            let _ = stream.write_all(format!("{}\n", resp).as_bytes());
            Some(ArmOutcome::Done)
        }
        "mods.settings" => {
            let mod_id = params.get("id").and_then(|v| v.as_str()).unwrap_or("");
            let res = mods_manager
                .lock()
                .map_err(|_| "mods lock poisoned".to_string())
                .and_then(|m| m.settings(mod_id));
            let resp = match res {
                Ok(val) => serde_json::json!({ "id": id, "result": val }),
                Err(err) => serde_json::json!({ "id": id, "error": err }),
            };
            let _ = stream.write_all(format!("{}\n", resp).as_bytes());
            Some(ArmOutcome::Done)
        }
        "mods.setSetting" => {
            let mod_id = params.get("id").and_then(|v| v.as_str()).unwrap_or("");
            let key = params.get("key").and_then(|v| v.as_str()).unwrap_or("");
            let value = params
                .get("value")
                .cloned()
                .unwrap_or(serde_json::Value::Null);
            let res = mods_manager
                .lock()
                .map_err(|_| "mods lock poisoned".to_string())
                .and_then(|mut m| m.set_setting(mod_id, key, value));
            let resp = match res {
                Ok(val) => serde_json::json!({ "id": id, "result": val }),
                Err(err) => serde_json::json!({ "id": id, "error": err }),
            };
            let _ = stream.write_all(format!("{}\n", resp).as_bytes());
            Some(ArmOutcome::Done)
        }
        "mods.restart" => {
            let res = mods_manager
                .lock()
                .map_err(|_| "mods lock poisoned".to_string())
                .and_then(|mut m| m.clear_restart_required());
            notify_shell_ipc("reload");
            let resp = match res {
                Ok(st) => serde_json::json!({ "id": id, "result": st }),
                Err(err) => serde_json::json!({ "id": id, "error": err }),
            };
            let _ = stream.write_all(format!("{}\n", resp).as_bytes());
            Some(ArmOutcome::Done)
        }
        _ => None,
    }
}
