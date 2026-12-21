//! Brazos IPC del dominio secure: brazos `keystore.*` y `vault.*` (secretos y bóveda).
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
    let keystore = context.keystore.clone();
    match method {
        "keystore.list" => {
            let entries = keystore.lock().map(|ks| ks.list()).unwrap_or_default();
            let resp = serde_json::json!({ "id": id, "result": entries });
            let _ = stream.write_all(format!("{}\n", resp).as_bytes());
            Some(ArmOutcome::Done)
        }
        "keystore.set" => {
            let provider = params
                .get("provider")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            let api_key = params.get("api_key").and_then(|v| v.as_str()).unwrap_or("");
            let endpoint = params
                .get("endpoint")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            let custom_curl = params
                .get("custom_curl")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            let res = keystore
                .lock()
                .map_err(|_| std::io::Error::other("keystore lock poisoned"))
                .and_then(|mut ks| ks.set_key(provider, api_key, endpoint, custom_curl));
            let resp = match res {
                Ok(()) => {
                    broadcast_daemon_event(
                        &subscribers,
                        "keystore.changed",
                        serde_json::json!({ "provider": provider }),
                    );
                    serde_json::json!({ "id": id, "result": { "success": true } })
                }
                Err(err) => {
                    serde_json::json!({ "id": id, "result": { "error": err.to_string() } })
                }
            };
            let _ = stream.write_all(format!("{}\n", resp).as_bytes());
            Some(ArmOutcome::Done)
        }
        "keystore.delete" => {
            let provider = params
                .get("provider")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            let res = keystore
                .lock()
                .map_err(|_| std::io::Error::other("keystore lock poisoned"))
                .and_then(|mut ks| ks.delete_key(provider));
            let resp = match res {
                Ok(deleted) => {
                    broadcast_daemon_event(
                        &subscribers,
                        "keystore.changed",
                        serde_json::json!({ "provider": provider }),
                    );
                    serde_json::json!({ "id": id, "result": { "success": true, "deleted": deleted } })
                }
                Err(err) => {
                    serde_json::json!({ "id": id, "result": { "error": err.to_string() } })
                }
            };
            let _ = stream.write_all(format!("{}\n", resp).as_bytes());
            Some(ArmOutcome::Done)
        }
        "vault.status" => {
            let status = vault::status();
            let resp = serde_json::json!({
                "id": id,
                "result": status
            });
            let _ = stream.write_all(format!("{}\n", resp).as_bytes());
            Some(ArmOutcome::Done)
        }
        "vault.unlock" => {
            let res = vault::unlock().unwrap_or_else(|e| serde_json::json!({"error": e}));
            let resp = serde_json::json!({
                "id": id,
                "result": res
            });
            let _ = stream.write_all(format!("{}\n", resp).as_bytes());
            Some(ArmOutcome::Done)
        }
        "vault.lock" => {
            let res = vault::lock().unwrap_or_else(|e| serde_json::json!({"error": e}));
            let resp = serde_json::json!({
                "id": id,
                "result": res
            });
            let _ = stream.write_all(format!("{}\n", resp).as_bytes());
            Some(ArmOutcome::Done)
        }
        "vault.sync" => {
            let res = vault::sync().unwrap_or_else(|e| serde_json::json!({"error": e}));
            let resp = serde_json::json!({
                "id": id,
                "result": res
            });
            let _ = stream.write_all(format!("{}\n", resp).as_bytes());
            Some(ArmOutcome::Done)
        }
        "vault.acl.list" => {
            let resp = serde_json::json!({
                "id": id,
                "result": vault::acl_list()
            });
            let _ = stream.write_all(format!("{}\n", resp).as_bytes());
            Some(ArmOutcome::Done)
        }
        "vault.acl.check" => {
            let pid = params.get("pid").and_then(|v| v.as_u64()).map(|v| v as u32);
            let app_id = params.get("app_id").and_then(|v| v.as_str());
            let client_name = params.get("client_name").and_then(|v| v.as_str());
            let collection = params
                .get("collection")
                .and_then(|v| v.as_str())
                .unwrap_or("Passwords");
            let item = params.get("item").and_then(|v| v.as_str()).unwrap_or("");
            let resp = serde_json::json!({
                "id": id,
                "result": vault::acl_check(pid, app_id, client_name, collection, item)
            });
            let _ = stream.write_all(format!("{}\n", resp).as_bytes());
            Some(ArmOutcome::Done)
        }
        "vault.acl.grant" => {
            let pid = params.get("pid").and_then(|v| v.as_u64()).map(|v| v as u32);
            let app_id = params.get("app_id").and_then(|v| v.as_str());
            let client_name = params.get("client_name").and_then(|v| v.as_str());
            let collection = params
                .get("collection")
                .and_then(|v| v.as_str())
                .unwrap_or("*");
            let item = params.get("item").and_then(|v| v.as_str());
            let allow_all = params
                .get("allow_all")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            let res = vault::acl_grant(pid, app_id, client_name, collection, item, allow_all)
                .unwrap_or_else(|e| serde_json::json!({"error": e}));
            let resp = serde_json::json!({
                "id": id,
                "result": res
            });
            let _ = stream.write_all(format!("{}\n", resp).as_bytes());
            Some(ArmOutcome::Done)
        }
        "vault.acl.revoke" => {
            let stable_id = params
                .get("stable_id")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            let res =
                vault::acl_revoke(stable_id).unwrap_or_else(|e| serde_json::json!({"error": e}));
            let resp = serde_json::json!({
                "id": id,
                "result": res
            });
            let _ = stream.write_all(format!("{}\n", resp).as_bytes());
            Some(ArmOutcome::Done)
        }
        "vault.prompt.resolve" => {
            let request_id = params
                .get("request_id")
                .and_then(|v| v.as_u64())
                .unwrap_or(0);
            let decision_raw = params
                .get("decision")
                .and_then(|v| v.as_str())
                .unwrap_or("deny");
            let res = match vault::PromptDecision::parse(decision_raw) {
                Some(decision) => vault::resolve_prompt(request_id, decision)
                    .unwrap_or_else(|e| serde_json::json!({"error": e})),
                None => serde_json::json!({"error": "invalid decision"}),
            };
            let resp = serde_json::json!({
                "id": id,
                "result": res
            });
            let _ = stream.write_all(format!("{}\n", resp).as_bytes());
            Some(ArmOutcome::Done)
        }
        _ => None,
    }
}
