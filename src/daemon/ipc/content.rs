//! Brazos IPC del dominio content: brazos `input.type`, `emoji.*`, `notes.*`, `apps.*` y `desktop.*`.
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
    let app_manager = context.app_manager.clone();
    let desktop_manager = context.desktop_manager.clone();
    let emoji_engine = context.emoji_engine.clone();
    let notes_manager = context.notes_manager.clone();
    match method {
        "input.type" => {
            let text = params
                .get("text")
                .and_then(serde_json::Value::as_str)
                .unwrap_or("");
            if text.is_empty()
                || text.len() > 64
                || text.chars().any(|c| matches!(c, '\n' | '\r' | '\0'))
            {
                let resp = serde_json::json!({ "id": id, "error": "invalid text input" });
                let _ = stream.write_all(format!("{}\n", resp).as_bytes());
                return Some(ArmOutcome::Continue);
            }
            let typed = virtual_keyboard::type_text(text).is_ok();
            let pasted = !typed
                && HyprIpc::new()
                    .and_then(|ipc| ipc.dispatch("sendshortcut CTRL V").ok())
                    .is_some_and(|reply| !reply.to_ascii_lowercase().contains("error"));
            let resp = serde_json::json!({
                "id": id,
                "result": { "typed": typed, "pasted": pasted }
            });
            let _ = stream.write_all(format!("{}\n", resp).as_bytes());
            Some(ArmOutcome::Done)
        }
        "emoji.list" => {
            let offset = params.get("offset").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
            let limit = params.get("limit").and_then(|v| v.as_u64()).unwrap_or(50) as usize;
            let items = emoji_engine.list(offset, limit);
            let resp = serde_json::json!({
                "id": id,
                "result": items
            });
            let _ = stream.write_all(format!("{}\n", resp).as_bytes());
            Some(ArmOutcome::Done)
        }
        "emoji.search" => {
            let q = params.get("query").and_then(|v| v.as_str()).unwrap_or("");
            let limit = params.get("limit").and_then(|v| v.as_u64()).unwrap_or(60) as usize;
            let results = emoji_engine.search(q, limit);
            let resp = serde_json::json!({
                "id": id,
                "result": results
            });
            let _ = stream.write_all(format!("{}\n", resp).as_bytes());
            Some(ArmOutcome::Done)
        }
        "notes.list" => {
            let n_mgr = lock_recover(&notes_manager);
            let items = n_mgr.list();
            let resp = serde_json::json!({
                "id": id,
                "result": items
            });
            let _ = stream.write_all(format!("{}\n", resp).as_bytes());
            Some(ArmOutcome::Done)
        }
        "notes.get" => {
            let note_id = params.get("id").and_then(|v| v.as_str()).unwrap_or("");
            let n_mgr = lock_recover(&notes_manager);
            let note = n_mgr.get(note_id);
            let resp = serde_json::json!({
                "id": id,
                "result": note
            });
            let _ = stream.write_all(format!("{}\n", resp).as_bytes());
            Some(ArmOutcome::Done)
        }
        "notes.save" => {
            let note_id = params.get("id").and_then(|v| v.as_str()).unwrap_or("");
            let title = params.get("title").and_then(|v| v.as_str()).unwrap_or("");
            let content = params.get("content").and_then(|v| v.as_str()).unwrap_or("");
            let n_mgr = lock_recover(&notes_manager);
            let res = n_mgr.save(note_id, title, content);
            let resp = serde_json::json!({
                "id": id,
                "result": { "success": res.is_ok() }
            });
            let _ = stream.write_all(format!("{}\n", resp).as_bytes());
            Some(ArmOutcome::Done)
        }
        "notes.delete" => {
            let note_id = params.get("id").and_then(|v| v.as_str()).unwrap_or("");
            let n_mgr = lock_recover(&notes_manager);
            let res = n_mgr.delete(note_id);
            let resp = serde_json::json!({
                "id": id,
                "result": { "success": res.is_ok() }
            });
            let _ = stream.write_all(format!("{}\n", resp).as_bytes());
            Some(ArmOutcome::Done)
        }
        "apps.list" => {
            let app_mgr = lock_recover(&app_manager);
            let apps = app_mgr.list();
            let resp = serde_json::json!({
                "id": id,
                "result": apps
            });
            let _ = stream.write_all(format!("{}\n", resp).as_bytes());
            Some(ArmOutcome::Done)
        }
        "apps.search" => {
            let q = params.get("query").and_then(|v| v.as_str()).unwrap_or("");
            let app_mgr = lock_recover(&app_manager);
            let results = app_mgr.search(q);
            let resp = serde_json::json!({
                "id": id,
                "result": results
            });
            let _ = stream.write_all(format!("{}\n", resp).as_bytes());
            Some(ArmOutcome::Done)
        }
        "apps.guessIcon" => {
            let name = params.get("name").and_then(|v| v.as_str()).unwrap_or("");
            let validate = params
                .get("validate")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            let app_mgr = lock_recover(&app_manager);
            let guessed = apps::guess_icon_with(app_mgr.list(), name, |candidate| {
                Path::new(candidate).is_file()
            });
            let icon = if validate {
                apps::validate_icon_with(&guessed, |candidate| Path::new(candidate).is_file())
            } else {
                guessed
            };
            let resp = serde_json::json!({
                "id": id,
                "result": { "icon": icon }
            });
            let _ = stream.write_all(format!("{}\n", resp).as_bytes());
            Some(ArmOutcome::Done)
        }
        "apps.launch" => {
            let app_id = params.get("id").and_then(|v| v.as_str()).unwrap_or("");
            let exec = params.get("exec").and_then(|v| v.as_str());
            let mut app_mgr = lock_recover(&app_manager);
            let resp = match app_mgr.launch(app_id, exec) {
                Ok(()) => serde_json::json!({
                    "id": id,
                    "result": { "success": true }
                }),
                Err(err) => {
                    let msg = err.to_string();
                    let body = if msg.is_empty() {
                        "The desktop application could not be started.".to_string()
                    } else {
                        msg.clone()
                    };
                    send_notification(
                        "WiredOS",
                        "application-x-executable",
                        "Unable to launch application",
                        &body,
                        2,
                    );
                    serde_json::json!({
                        "id": id,
                        "result": { "success": false, "error": msg },
                        "error": msg
                    })
                }
            };
            let _ = stream.write_all(format!("{}\n", resp).as_bytes());
            Some(ArmOutcome::Done)
        }
        "apps.record_usage" => {
            let app_id = params.get("id").and_then(|v| v.as_str()).unwrap_or("");
            let mut app_mgr = lock_recover(&app_manager);
            app_mgr.record_usage(app_id);
            let resp = serde_json::json!({
                "id": id,
                "result": "ok"
            });
            let _ = stream.write_all(format!("{}\n", resp).as_bytes());
            Some(ArmOutcome::Done)
        }
        "apps.top" => {
            let limit = params.get("limit").and_then(|v| v.as_u64()).unwrap_or(10) as usize;
            let app_mgr = lock_recover(&app_manager);
            let top = app_mgr.top_apps(limit.max(1));
            let resp = serde_json::json!({
                "id": id,
                "result": top
            });
            let _ = stream.write_all(format!("{}\n", resp).as_bytes());
            Some(ArmOutcome::Done)
        }
        "apps.prune" => {
            let mut app_mgr = lock_recover(&app_manager);
            let pruned = app_mgr.prune_old_entries();
            let resp = serde_json::json!({
                "id": id,
                "result": { "changed": pruned }
            });
            let _ = stream.write_all(format!("{}\n", resp).as_bytes());
            Some(ArmOutcome::Done)
        }
        "apps.rescan" => {
            let mut app_mgr = lock_recover(&app_manager);
            app_mgr.rescan();
            let resp = serde_json::json!({
                "id": id,
                "result": "ok"
            });
            let _ = stream.write_all(format!("{}\n", resp).as_bytes());
            Some(ArmOutcome::Done)
        }
        "desktop.scan" => {
            let max_rows = params.get("maxRows").and_then(|v| v.as_u64()).unwrap_or(15) as usize;
            let d_mgr = lock_recover(&desktop_manager);
            let items = d_mgr.scan_items(max_rows);
            let resp = serde_json::json!({
                "id": id,
                "result": items
            });
            let _ = stream.write_all(format!("{}\n", resp).as_bytes());
            Some(ArmOutcome::Done)
        }
        "desktop.get_positions" => {
            let d_mgr = lock_recover(&desktop_manager);
            let pos = d_mgr.get_positions();
            let resp = serde_json::json!({
                "id": id,
                "result": pos
            });
            let _ = stream.write_all(format!("{}\n", resp).as_bytes());
            Some(ArmOutcome::Done)
        }
        "desktop.save_positions" => {
            if let Some(pos_val) = params.get("positions")
                && let Ok(pos_map) = serde_json::from_value::<
                    std::collections::HashMap<String, desktop::DesktopPosition>,
                >(pos_val.clone())
            {
                let mut d_mgr = lock_recover(&desktop_manager);
                d_mgr.update_positions_map(pos_map);
            }
            let resp = serde_json::json!({
                "id": id,
                "result": "ok"
            });
            let _ = stream.write_all(format!("{}\n", resp).as_bytes());
            Some(ArmOutcome::Done)
        }
        "desktop.open" => {
            let path = params.get("path").and_then(|v| v.as_str()).unwrap_or("");
            let res = if path.ends_with(".desktop") {
                desktop::DesktopManager::execute_desktop_file(path)
            } else {
                desktop::DesktopManager::open_file(path)
            };
            let resp = serde_json::json!({
                "id": id,
                "result": { "success": res.is_ok() }
            });
            let _ = stream.write_all(format!("{}\n", resp).as_bytes());
            Some(ArmOutcome::Done)
        }
        "desktop.thumbnails" => {
            let desktop_dir = lock_recover(&desktop_manager).desktop_dir().to_path_buf();
            thread::spawn(move || {
                let cache_dir = desktop::DesktopManager::default_thumbnails_cache_dir();
                desktop::DesktopManager::generate_thumbnails_in(&desktop_dir, &cache_dir);
            });
            let resp = serde_json::json!({ "id": id, "result": { "started": true } });
            let _ = stream.write_all(format!("{}\n", resp).as_bytes());
            Some(ArmOutcome::Done)
        }
        "desktop.create_shortcut" => {
            let name = params.get("name").and_then(|v| v.as_str()).unwrap_or("App");
            let exec = params.get("exec").and_then(|v| v.as_str()).unwrap_or("");
            let icon = params.get("icon").and_then(|v| v.as_str()).unwrap_or("");
            let comment = params.get("comment").and_then(|v| v.as_str()).unwrap_or("");
            let terminal = params
                .get("terminal")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            let desktop_dir = std::env::var("XDG_DESKTOP_DIR")
                .ok()
                .filter(|v| !v.is_empty())
                .unwrap_or_else(|| {
                    format!("{}/Desktop", std::env::var("HOME").unwrap_or_default())
                });
            let ts = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_millis())
                .unwrap_or(0);
            let safe_name: String = name
                .chars()
                .filter(|c| c.is_alphanumeric() || *c == '_' || *c == '-')
                .collect();
            let file_path = format!("{}/{}-{}.desktop", desktop_dir, safe_name, ts);
            let content = format!(
                "[Desktop Entry]\nVersion=1.0\nType=Application\nName={}\nExec={}\nIcon={}\nComment={}\nTerminal={}\n",
                name,
                exec,
                icon,
                comment,
                if terminal { "true" } else { "false" }
            );
            let ok = fs::write(&file_path, content).is_ok();
            if ok {
                use std::os::unix::fs::PermissionsExt;
                let _ = fs::set_permissions(&file_path, fs::Permissions::from_mode(0o755));
            }
            let resp =
                serde_json::json!({ "id": id, "result": { "success": ok, "path": file_path } });
            let _ = stream.write_all(format!("{}\n", resp).as_bytes());
            Some(ArmOutcome::Done)
        }
        "desktop.trash" => {
            let path = params.get("path").and_then(|v| v.as_str()).unwrap_or("");
            let res = desktop::DesktopManager::trash_file(path);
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
