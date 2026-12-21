//! Servidor D-Bus `org.freedesktop.Notifications` (notificaciones
//! externas) + persistencia del historial (`notification_history`).

use super::*;

pub(super) struct NotificationsDbusServer {
    next_id: Arc<AtomicU32>,
    tx: Sender<NotificationEvent>,
}

#[interface(name = "org.freedesktop.Notifications")]
impl NotificationsDbusServer {
    async fn get_capabilities(&self) -> Vec<String> {
        vec![
            "body".to_string(),
            "body-markup".to_string(),
            "persistence".to_string(),
            "actions".to_string(),
        ]
    }

    #[allow(clippy::too_many_arguments)]
    async fn notify(
        &self,
        app_name: &str,
        replaces_id: u32,
        app_icon: &str,
        summary: &str,
        body: &str,
        actions: Vec<String>,
        hints: HashMap<String, OwnedValue>,
        expire_timeout: i32,
    ) -> u32 {
        let id = if replaces_id != 0 {
            replaces_id
        } else {
            self.next_id.fetch_add(1, Ordering::Relaxed)
        };

        let urgency = hints
            .get("urgency")
            .and_then(|v| u8::try_from(v.clone()).ok())
            .unwrap_or(1);

        let image = extract_image_data_from_hints(&hints, id).unwrap_or_else(|| {
            hints
                .get("image-path")
                .or_else(|| hints.get("image_path"))
                .and_then(|v| String::try_from(v.clone()).ok())
                .unwrap_or_default()
        });

        let payload = NotificationPayload {
            id,
            replaces_id,
            app_name: app_name.to_string(),
            app_icon: app_icon.to_string(),
            image,
            summary: summary.to_string(),
            body: body.to_string(),
            actions,
            expire_timeout,
            urgency,
            history_priority: 0,
        };

        let _ = self.tx.send(NotificationEvent::Notify(payload));
        id
    }

    async fn close_notification(&self, id: u32) {
        let _ = self.tx.send(NotificationEvent::Close(id, 3));
    }

    async fn get_server_information(&self) -> (String, String, String, String) {
        (
            "WiredOS-Shell".to_string(),
            "CoplandOS".to_string(),
            "0.1.0".to_string(),
            "1.2".to_string(),
        )
    }

    #[zbus(signal)]
    async fn notification_closed(
        emitter: &SignalEmitter<'_>,
        id: u32,
        reason: u32,
    ) -> zbus::Result<()>;

    #[zbus(signal)]
    async fn action_invoked(
        emitter: &SignalEmitter<'_>,
        id: u32,
        action_key: &str,
    ) -> zbus::Result<()>;
}

/// Spawns a background Tokio thread hosting the `org.freedesktop.Notifications` D-Bus service
/// and returns an `mpsc::Receiver<NotificationEvent>` for the GTK4 main loop.
pub(super) fn notification_history_path() -> PathBuf {
    let home = crate::shared::paths::home_dir()
        .to_string_lossy()
        .into_owned();
    PathBuf::from(home).join(".cache/wiredos/notifications.bin")
}

fn legacy_notification_history_json_path() -> PathBuf {
    let home = crate::shared::paths::home_dir()
        .to_string_lossy()
        .into_owned();
    PathBuf::from(home).join(".cache/wiredos/notifications.json")
}

pub(super) const MAX_NOTIFICATION_HISTORY_ITEMS: usize = 64;
pub(super) const NOTIFICATION_HISTORY_FLUSH_DEBOUNCE_MS: u64 = 4000;
pub(super) const NOTIFICATION_OBSERVER_COALESCE_MS: u64 = 100;

const HIST_MAGIC: &[u8; 4] = b"WNTF";
const HIST_VERSION: u16 = 1;

fn fnv1a_64(bytes: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for &b in bytes {
        hash ^= u64::from(b);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    hash
}

fn push_str(out: &mut Vec<u8>, s: &str) {
    let len = s.len().min(u32::MAX as usize) as u32;
    out.extend_from_slice(&len.to_le_bytes());
    out.extend_from_slice(&s.as_bytes()[..len as usize]);
}

fn read_str<'a>(buf: &'a [u8], pos: &mut usize) -> Option<String> {
    let end_len = pos.checked_add(4)?;
    let len_bytes: [u8; 4] = buf.get(*pos..end_len)?.try_into().ok()?;
    let len = u32::from_le_bytes(len_bytes) as usize;
    *pos = end_len;
    let end_str = pos.checked_add(len)?;
    let slice: &'a [u8] = buf.get(*pos..end_str)?;
    *pos = end_str;
    Some(String::from_utf8_lossy(slice).into_owned())
}

fn encode_notification_history_bin(items: &[NotificationPopupItem]) -> Vec<u8> {
    let limited = limit_notifications_per_summary(items);
    let mut payload = Vec::with_capacity(limited.len() * 96);
    for item in &limited {
        payload.extend_from_slice(&item.id.to_le_bytes());
        payload.push(item.urgency);
        payload.extend_from_slice(&item.history_priority.to_le_bytes());
        payload.extend_from_slice(&item.timestamp_ms.to_le_bytes());
        push_str(&mut payload, &item.app_name);
        push_str(&mut payload, &item.app_icon);
        push_str(&mut payload, &item.image);
        push_str(&mut payload, &item.summary);
        push_str(&mut payload, &item.body);
    }
    let hash = fnv1a_64(&payload);
    let mut out = Vec::with_capacity(18 + payload.len());
    out.extend_from_slice(HIST_MAGIC);
    out.extend_from_slice(&HIST_VERSION.to_le_bytes());
    out.extend_from_slice(&(limited.len() as u32).to_le_bytes());
    out.extend_from_slice(&hash.to_le_bytes());
    out.extend_from_slice(&payload);
    out
}

fn decode_notification_history_bin(raw: &[u8]) -> Option<Vec<NotificationPopupItem>> {
    if raw.len() < 18 || &raw[0..4] != HIST_MAGIC {
        return None;
    }
    let version = u16::from_le_bytes(raw[4..6].try_into().ok()?);
    if version != HIST_VERSION {
        return None;
    }
    let count = u32::from_le_bytes(raw[6..10].try_into().ok()?) as usize;
    let expected_hash = u64::from_le_bytes(raw[10..18].try_into().ok()?);
    let payload = &raw[18..];
    if fnv1a_64(payload) != expected_hash {
        return None;
    }
    let capped = count.min(MAX_NOTIFICATION_HISTORY_ITEMS);
    let mut out = Vec::with_capacity(capped);
    let mut pos = 0usize;
    for _ in 0..capped {
        let id = u32::from_le_bytes(payload.get(pos..pos.checked_add(4)?)?.try_into().ok()?);
        pos += 4;
        let urgency = *payload.get(pos)?;
        pos += 1;
        let history_priority =
            i32::from_le_bytes(payload.get(pos..pos.checked_add(4)?)?.try_into().ok()?);
        pos += 4;
        let timestamp_ms =
            i64::from_le_bytes(payload.get(pos..pos.checked_add(8)?)?.try_into().ok()?);
        pos += 8;
        let app_name = read_str(payload, &mut pos)?;
        let app_icon = read_str(payload, &mut pos)?;
        let image = read_str(payload, &mut pos)?;
        let summary = read_str(payload, &mut pos)?;
        let body = read_str(payload, &mut pos)?;
        if summary.is_empty() && body.is_empty() {
            continue;
        }
        out.push(NotificationPopupItem {
            id,
            app_name,
            app_icon,
            image,
            summary,
            body,
            actions: Vec::new(),
            urgency,
            history_priority,
            timestamp_ms,
            expire_timeout: -1,
            is_cached: true,
        });
    }
    Some(out)
}

pub(super) fn save_notification_history(items: &[NotificationPopupItem]) {
    let path = notification_history_path();
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let bin = encode_notification_history_bin(items);
    let tmp = path.with_extension("bin.tmp");
    if std::fs::write(&tmp, &bin).is_ok() {
        if std::fs::rename(&tmp, &path).is_err() {
            let _ = std::fs::remove_file(&tmp);
            let _ = std::fs::write(&path, &bin);
        }
    } else {
        let _ = std::fs::write(&path, &bin);
    }
}

/// and caps total retained history at `MAX_NOTIFICATION_HISTORY_ITEMS` to bound RAM during bursts.
pub fn limit_notifications_per_summary(
    items: &[NotificationPopupItem],
) -> Vec<NotificationPopupItem> {
    let mut groups: Vec<(String, String, Vec<NotificationPopupItem>)> = Vec::new();
    for item in items {
        if let Some((_, _, list)) = groups
            .iter_mut()
            .find(|(app, sum, _)| app == &item.app_name && sum == &item.summary)
        {
            list.push(item.clone());
        } else {
            groups.push((
                item.app_name.clone(),
                item.summary.clone(),
                vec![item.clone()],
            ));
        }
    }
    let mut out = Vec::new();
    for (_, _, mut list) in groups {
        list.sort_by_key(|b| std::cmp::Reverse(b.timestamp_ms));
        list.truncate(5);
        out.extend(list);
    }
    out.sort_by_key(|b| std::cmp::Reverse(b.timestamp_ms));
    out.truncate(MAX_NOTIFICATION_HISTORY_ITEMS);
    out
}

pub(super) fn load_notification_history() -> Vec<NotificationPopupItem> {
    let bin_path = notification_history_path();
    if let Ok(bytes) = std::fs::read(&bin_path)
        && let Some(items) = decode_notification_history_bin(&bytes)
    {
        return items;
    }
    // One-time migration from legacy `notifications.json`.
    let legacy = legacy_notification_history_json_path();
    let items = std::fs::read_to_string(&legacy)
        .ok()
        .map(|s| parse_notification_history_json(&s))
        .unwrap_or_default();
    if !items.is_empty() {
        save_notification_history(&items);
    }
    items
}

pub fn parse_notification_history_json(raw: &str) -> Vec<NotificationPopupItem> {
    let Ok(arr) = serde_json::from_str::<Vec<serde_json::Value>>(raw) else {
        return Vec::new();
    };
    arr.into_iter()
        .enumerate()
        .filter_map(|(idx, val)| {
            let obj = val.as_object()?;
            let summary = obj
                .get("summary")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let body = obj
                .get("body")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            if summary.is_empty() && body.is_empty() {
                return None;
            }
            Some(NotificationPopupItem {
                id: obj
                    .get("id")
                    .and_then(|v| v.as_u64())
                    .map(|v| v as u32)
                    .unwrap_or_else(|| 2_000_000 + idx as u32),
                app_name: obj
                    .get("app_name")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string(),
                app_icon: obj
                    .get("app_icon")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string(),
                image: obj
                    .get("image")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string(),
                summary,
                body,
                actions: Vec::new(),
                urgency: obj
                    .get("urgency")
                    .and_then(|v| v.as_u64())
                    .map(|v| v as u8)
                    .unwrap_or(1),
                history_priority: obj
                    .get("history_priority")
                    .and_then(|v| v.as_i64())
                    .and_then(|v| i32::try_from(v).ok())
                    .unwrap_or(0),
                timestamp_ms: obj
                    .get("timestamp_ms")
                    .and_then(|v| v.as_i64())
                    .unwrap_or(0),
                expire_timeout: 0,
                is_cached: true,
            })
        })
        .take(50)
        .collect()
}

pub fn start_dbus_server() -> Receiver<NotificationEvent> {
    let (tx, rx) = channel();
    let _ = NOTIFICATION_EVENT_TX.set(tx.clone());
    let (command_tx, mut command_rx) = tokio::sync::mpsc::unbounded_channel();
    let _ = NOTIFICATION_COMMANDS.set(command_tx);

    let _ = thread::Builder::new()
        .name("wiredos-notif".into())
        .stack_size(512 * 1024)
        .spawn(move || {
            let rt = match tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
            {
                Ok(rt) => rt,
                Err(e) => {
                    eprintln!(
                        "[WiredOS] Failed to build notifications tokio runtime: {}",
                        e
                    );
                    return;
                }
            };

            rt.block_on(async move {
                let server = NotificationsDbusServer {
                    next_id: Arc::new(AtomicU32::new(1)),
                    tx,
                };

                let conn = match zbus::connection::Builder::session() {
                    Ok(builder) => builder
                        .name("org.freedesktop.Notifications")
                        .and_then(|b| b.serve_at("/org/freedesktop/Notifications", server)),
                    Err(e) => {
                        eprintln!("[WiredOS] D-Bus session builder error: {}", e);
                        return;
                    }
                };

                match conn {
                    Ok(builder) => match builder.build().await {
                        Ok(connection) => {
                            println!("[WiredOS] org.freedesktop.Notifications D-Bus server active");
                            let signal_connection = connection.clone();
                            tokio::spawn(async move {
                                while let Some(command) = command_rx.recv().await {
                                    let Ok(emitter) = SignalEmitter::new(
                                        &signal_connection,
                                        "/org/freedesktop/Notifications",
                                    ) else {
                                        continue;
                                    };
                                    match command {
                                        NotificationCommand::ActionInvoked(id, key) => {
                                            let _ = NotificationsDbusServer::action_invoked(
                                                &emitter, id, &key,
                                            )
                                            .await;
                                        }
                                        NotificationCommand::Closed(id, reason) => {
                                            let _ = NotificationsDbusServer::notification_closed(
                                                &emitter, id, reason,
                                            )
                                            .await;
                                        }
                                    }
                                }
                            });
                            std::future::pending::<()>().await;
                        }
                        Err(e) => {
                            eprintln!(
                                "[WiredOS] Failed to start notifications D-Bus server: {}",
                                e
                            );
                        }
                    },
                    Err(e) => {
                        eprintln!(
                            "[WiredOS] Failed to register notifications D-Bus interface: {}",
                            e
                        );
                    }
                }
            });
        });

    rx
}
