//! Brazos IPC del dominio clipboard: brazos `clipboard.*` (historial y operaciones de portapapeles).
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
    let clipboard_store = context.clipboard_store.clone();
    match method {
        "clipboard.search" => {
            let query = params
                .get("query")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_lowercase();
            let clip = lock_recover(&clipboard_store);
            let matched: Vec<serde_json::Value> = clip
                .items
                .iter()
                .filter(|item| {
                    if query.is_empty() {
                        return true;
                    }
                    item.preview.to_lowercase().contains(&query)
                        || item.alias.to_lowercase().contains(&query)
                })
                .map(|item| {
                    let is_file = item.mime_type == "text/uri-list";
                    let is_img = item.is_image == 1;
                    let preview = if is_img {
                        "[Image]".to_string()
                    } else {
                        item.preview.clone()
                    };
                    let created_at_ms = if item.created_at < 10000000000 {
                        item.created_at * 1000
                    } else {
                        item.created_at
                    };
                    let icon = if is_img {
                        "image"
                    } else if is_file {
                        "file"
                    } else if item.preview.starts_with("http://")
                        || item.preview.starts_with("https://")
                    {
                        "link"
                    } else {
                        "clip"
                    };
                    serde_json::json!({
                        "id": item.id.to_string(),
                        "preview": preview,
                        "fullContent": item.preview,
                        "isImage": is_img,
                        "isFile": is_file,
                        "icon": icon,
                        "mimeType": item.mime_type,
                        "pinned": item.pinned == 1,
                        "alias": item.alias,
                        "createdAt": created_at_ms,
                        "displayIndex": item.display_index
                    })
                })
                .collect();
            let resp = serde_json::json!({ "id": id, "result": matched });
            let _ = stream.write_all(format!("{}\n", resp).as_bytes());
            Some(ArmOutcome::Done)
        }
        "clipboard.list" => {
            let clip = lock_recover(&clipboard_store);
            let items_json: Vec<serde_json::Value> = clip
                .items
                .iter()
                .map(|item| {
                    let is_file = item.mime_type == "text/uri-list";
                    let is_img = item.is_image == 1;
                    let preview = if is_img {
                        "[Image]".to_string()
                    } else {
                        item.preview.clone()
                    };
                    let created_at_ms = if item.created_at < 10000000000 {
                        item.created_at * 1000
                    } else {
                        item.created_at
                    };
                    serde_json::json!({
                        "id": item.id.to_string(),
                        "preview": preview,
                        "fullContent": item.preview,
                        "mime": item.mime_type,
                        "isImage": is_img,
                        "isFile": is_file,
                        "binaryPath": "",
                        "hash": item.content_hash,
                        "size": item.size,
                        "createdAt": created_at_ms,
                        "pinned": item.pinned == 1,
                        "alias": item.alias,
                        "displayIndex": item.display_index
                    })
                })
                .collect();
            let resp = serde_json::json!({
                "id": id,
                "result": items_json
            });
            let _ = stream.write_all(format!("{}\n", resp).as_bytes());
            Some(ArmOutcome::Done)
        }
        "clipboard.getContent" => {
            let item_id = params.get("id").and_then(|v| v.as_str()).unwrap_or("");
            let clip = lock_recover(&clipboard_store);
            let content = clip
                .items
                .iter()
                .find(|it| it.id.to_string() == item_id)
                .map(|it| it.content.clone())
                .unwrap_or_default();
            let resp = serde_json::json!({
                "id": id,
                "result": { "content": content }
            });
            let _ = stream.write_all(format!("{}\n", resp).as_bytes());
            Some(ArmOutcome::Done)
        }
        "clipboard.setText" => {
            let text = params.get("text").and_then(|v| v.as_str()).unwrap_or("");
            let success = !text.is_empty() && copy_clipboard_text(text).is_ok();
            let resp = serde_json::json!({
                "id": id,
                "result": { "success": success }
            });
            let _ = stream.write_all(format!("{}\n", resp).as_bytes());
            Some(ArmOutcome::Done)
        }
        "clipboard.setImagePath" => {
            let path = params.get("path").and_then(|v| v.as_str()).unwrap_or("");
            let mime = params
                .get("mime")
                .and_then(|v| v.as_str())
                .unwrap_or("image/png");
            let success = !path.is_empty()
                && fs::read(path).is_ok_and(|bytes| copy_clipboard(bytes, mime).is_ok());
            let resp = serde_json::json!({
                "id": id,
                "result": { "success": success }
            });
            let _ = stream.write_all(format!("{}\n", resp).as_bytes());
            Some(ArmOutcome::Done)
        }
        "clipboard.copy" => {
            let item_id = params.get("id").and_then(|v| v.as_str()).unwrap_or("");
            let selected = {
                let clip = lock_recover(&clipboard_store);
                clip.items
                    .iter()
                    .find(|i| i.id.to_string() == item_id)
                    .map(|it| (it.content.clone(), it.is_image == 1, it.mime_type.clone()))
            };
            if let Some((text, is_img, mime)) = selected {
                if is_img {
                    // Offload disk read for large images so IPC stays instant.
                    thread::spawn(move || {
                        if let Ok(bytes) = fs::read(&text) {
                            let _ = copy_clipboard(bytes, &mime);
                        }
                    });
                } else {
                    // Text copy with foreground(false) completes in ~1ms and
                    // avoids any race between selector dismissal and Ctrl+V.
                    let _ = copy_clipboard_text(&text);
                }
            }
            let resp = serde_json::json!({ "id": id, "result": "ok" });
            let _ = stream.write_all(format!("{}\n", resp).as_bytes());
            Some(ArmOutcome::Done)
        }
        "clipboard.emojiType" => {
            let emoji = params.get("emoji").and_then(|v| v.as_str()).unwrap_or("");
            if emoji.is_empty()
                || emoji.len() > 64
                || emoji.chars().any(|c| matches!(c, '\n' | '\r' | '\0'))
            {
                let resp = serde_json::json!({ "id": id, "error": "invalid emoji text" });
                let _ = stream.write_all(format!("{}\n", resp).as_bytes());
                return Some(ArmOutcome::Continue);
            }
            let emoji_owned = emoji.to_string();
            let (tx, rx) = std::sync::mpsc::channel();
            thread::spawn(move || {
                // `copy_clipboard_text` returns once wl-clipboard-rs
                // has set the selection (foreground=false), so the
                // signal can carry the real outcome instead of a
                // readiness guess sent before the copy happened.
                let _ = tx.send(copy_clipboard_text(&emoji_owned).is_ok());
            });
            let copied = rx.recv().unwrap_or(false);
            if copied {
                thread::sleep(Duration::from_millis(30));
            }
            let defer = params
                .get("defer")
                .and_then(serde_json::Value::as_bool)
                .unwrap_or(false);
            let typed = copied
                && !defer
                && (virtual_keyboard::send_ctrl_v().is_ok()
                    || HyprIpc::new()
                        .and_then(|ipc| ipc.dispatch("sendshortcut CTRL V").ok())
                        .is_some_and(|reply| !reply.to_ascii_lowercase().contains("error")));
            let resp = serde_json::json!({
                "id": id,
                "result": { "copied": copied, "typed": typed }
            });
            let _ = stream.write_all(format!("{}\n", resp).as_bytes());
            Some(ArmOutcome::Done)
        }
        "clipboard.dataUrl" => {
            let item_id = params.get("id").and_then(|v| v.as_str()).unwrap_or("");
            let clip = lock_recover(&clipboard_store);
            let (is_image, content, mime) = clip
                .items
                .iter()
                .find(|it| it.id.to_string() == item_id)
                .map(|it| (it.is_image == 1, it.content.clone(), it.mime_type.clone()))
                .unwrap_or((false, String::new(), String::new()));
            drop(clip);

            let data_url = if is_image {
                if let Ok(bytes) = fs::read(&content) {
                    let mime_type = if mime.is_empty() { "image/png" } else { &mime };
                    format!("data:{};base64,{}", mime_type, to_base64(&bytes))
                } else {
                    String::new()
                }
            } else {
                String::new()
            };

            let resp = serde_json::json!({
                "id": id,
                "result": { "data_url": data_url }
            });
            let _ = stream.write_all(format!("{}\n", resp).as_bytes());
            Some(ArmOutcome::Done)
        }
        "clipboard.imagePath" => {
            let item_id = params.get("id").and_then(|v| v.as_str()).unwrap_or("");
            let clip = lock_recover(&clipboard_store);
            let path = clip
                .items
                .iter()
                .find(|it| it.id.to_string() == item_id)
                .map(|it| it.content.clone())
                .unwrap_or_default();
            drop(clip);

            let resp = serde_json::json!({
                "id": id,
                "result": { "path": path }
            });
            let _ = stream.write_all(format!("{}\n", resp).as_bytes());
            Some(ArmOutcome::Done)
        }
        "clipboard.addImage" => {
            let path = params.get("path").and_then(|v| v.as_str()).unwrap_or("");
            let mime = params
                .get("mime")
                .and_then(|v| v.as_str())
                .unwrap_or("image/png");
            let hash = params.get("hash").and_then(|v| v.as_str()).unwrap_or("");
            let size = params.get("size").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
            if !path.is_empty() && !hash.is_empty() {
                let mut clip = lock_recover(&clipboard_store);
                let changed = clip.add_image(path, mime, size, hash);
                drop(clip);
                if changed {
                    let ref_msg = serde_json::json!({
                        "id": 1,
                        "result": {
                            "service": "clipboard.refresh",
                            "data": {}
                        }
                    });
                    let line = ref_msg.to_string() + "\n";
                    let mut subs = lock_recover(&subscribers);
                    subs.retain_mut(|s| s.write_all(line.as_bytes()).is_ok());
                }
            }
            let resp = serde_json::json!({ "id": id, "result": "ok" });
            let _ = stream.write_all(format!("{}\n", resp).as_bytes());
            Some(ArmOutcome::Done)
        }
        "clipboard.check" => {
            let resp = serde_json::json!({ "id": id, "result": "ok" });
            let _ = stream.write_all(format!("{}\n", resp).as_bytes());
            Some(ArmOutcome::Done)
        }
        "clipboard.delete" => {
            let item_id = params.get("id").and_then(|v| v.as_str()).unwrap_or("");
            let mut clip = lock_recover(&clipboard_store);
            clip.items.retain(|it| it.id.to_string() != item_id);
            clip.save();
            drop(clip);

            let ref_msg = serde_json::json!({
                "id": 1,
                "result": {
                    "service": "clipboard.refresh",
                    "data": {}
                }
            });
            let line = ref_msg.to_string() + "\n";
            let mut subs = lock_recover(&subscribers);
            subs.retain_mut(|s| s.write_all(line.as_bytes()).is_ok());

            let resp = serde_json::json!({ "id": id, "result": "ok" });
            let _ = stream.write_all(format!("{}\n", resp).as_bytes());
            Some(ArmOutcome::Done)
        }
        "clipboard.clear" => {
            let mut clip = lock_recover(&clipboard_store);
            clip.items.retain(|it| it.pinned == 1);
            clip.save();
            drop(clip);

            let ref_msg = serde_json::json!({
                "id": 1,
                "result": {
                    "service": "clipboard.refresh",
                    "data": {}
                }
            });
            let line = ref_msg.to_string() + "\n";
            let mut subs = lock_recover(&subscribers);
            subs.retain_mut(|s| s.write_all(line.as_bytes()).is_ok());

            let resp = serde_json::json!({ "id": id, "result": "ok" });
            let _ = stream.write_all(format!("{}\n", resp).as_bytes());
            Some(ArmOutcome::Done)
        }
        "clipboard.clearIfMatches" => {
            let hash = params.get("hash").and_then(|v| v.as_str()).unwrap_or("");
            let cleared = !hash.is_empty() && clear_clipboard_if_matches(hash);
            let resp = serde_json::json!({ "id": id, "result": { "cleared": cleared } });
            let _ = stream.write_all(format!("{}\n", resp).as_bytes());
            Some(ArmOutcome::Done)
        }
        "clipboard.togglePin" => {
            let item_id = params.get("id").and_then(|v| v.as_str()).unwrap_or("");
            let mut clip = lock_recover(&clipboard_store);
            if let Some(it) = clip.items.iter_mut().find(|i| i.id.to_string() == item_id) {
                it.pinned = if it.pinned == 1 { 0 } else { 1 };
                clip.save();
            }
            let resp = serde_json::json!({ "id": id, "result": "ok" });
            let _ = stream.write_all(format!("{}\n", resp).as_bytes());
            Some(ArmOutcome::Done)
        }
        "clipboard.setAlias" => {
            let item_id = params.get("id").and_then(|v| v.as_str()).unwrap_or("");
            let alias = params.get("alias").and_then(|v| v.as_str()).unwrap_or("");
            let mut clip = lock_recover(&clipboard_store);
            let ok = clip.set_alias(item_id, alias);
            let resp = serde_json::json!({ "id": id, "result": { "ok": ok } });
            let _ = stream.write_all(format!("{}\n", resp).as_bytes());
            Some(ArmOutcome::Done)
        }
        "clipboard.reorder" => {
            let item_id = params.get("id").and_then(|v| v.as_str()).unwrap_or("");
            let new_index = params
                .get("new_index")
                .and_then(|v| v.as_i64())
                .unwrap_or(0)
                .max(0) as usize;
            let mut clip = lock_recover(&clipboard_store);
            let ok = clip.reorder(item_id, new_index);
            let resp = serde_json::json!({ "id": id, "result": { "ok": ok } });
            let _ = stream.write_all(format!("{}\n", resp).as_bytes());
            Some(ArmOutcome::Done)
        }
        "clipboard.swap" => {
            let id1 = params.get("id1").and_then(|v| v.as_str()).unwrap_or("");
            let id2 = params.get("id2").and_then(|v| v.as_str()).unwrap_or("");
            let mut clip = lock_recover(&clipboard_store);
            let ok = clip.swap_positions(id1, id2);
            let resp = serde_json::json!({ "id": id, "result": { "ok": ok } });
            let _ = stream.write_all(format!("{}\n", resp).as_bytes());
            Some(ArmOutcome::Done)
        }
        "clipboard.add" => {
            let content = params.get("content").and_then(|v| v.as_str()).unwrap_or("");
            if !content.trim().is_empty() {
                let mut clip = lock_recover(&clipboard_store);
                let changed = clip.add(content);
                drop(clip);
                if changed {
                    let ref_msg = serde_json::json!({
                        "id": 1,
                        "result": {
                            "service": "clipboard.refresh",
                            "data": {}
                        }
                    });
                    let line = ref_msg.to_string() + "\n";
                    let mut subs = lock_recover(&subscribers);
                    subs.retain_mut(|s| s.write_all(line.as_bytes()).is_ok());
                }
            }
            let resp = serde_json::json!({ "id": id, "result": "ok" });
            let _ = stream.write_all(format!("{}\n", resp).as_bytes());
            Some(ArmOutcome::Done)
        }
        _ => None,
    }
}
