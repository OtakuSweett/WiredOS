//! Pipeline interno de notificaciones: canal `NotificationCommand`,
//! `notify_internal` / `notify_internal_with_icon`, modo silencioso e
//! decodificación de `image-data` de D-Bus.

use super::*;

pub(super) const DEFAULT_TIMEOUT_MS: u64 = 5000;
pub(super) const MAX_VISIBLE_NOTIFICATIONS: usize = 5;
pub(super) static NOTIFICATIONS_SILENT: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);
pub(super) type InternalActionCallback = Arc<dyn Fn(&str) + Send + Sync>;

pub struct InternalNotificationRequest<'a> {
    pub app_name: &'a str,
    pub summary: &'a str,
    pub body: &'a str,
    pub urgency: u8,
    pub history_priority: i32,
    pub expire_timeout: i32,
    pub replace_key: &'a str,
    pub actions: &'a [(&'a str, &'a str)],
    pub on_action: InternalActionCallback,
}

pub(super) static NOTIFICATION_COMMANDS: OnceLock<
    tokio::sync::mpsc::UnboundedSender<NotificationCommand>,
> = OnceLock::new();
pub(super) static NOTIFICATION_EVENT_TX: OnceLock<Sender<NotificationEvent>> = OnceLock::new();
pub(super) static INTERNAL_NEXT_ID: AtomicU32 = AtomicU32::new(1_000_000);
pub(super) static INTERNAL_REPLACE_IDS: OnceLock<Mutex<HashMap<String, u32>>> = OnceLock::new();
pub(super) static INTERNAL_ACTION_HANDLERS: OnceLock<Mutex<HashMap<u32, InternalActionCallback>>> =
    OnceLock::new();

pub(super) enum NotificationCommand {
    ActionInvoked(u32, String),
    Closed(u32, u32),
}

pub(super) type MemAvatarMap = Mutex<HashMap<String, (i32, i32, Vec<u8>)>>;
pub(super) static MEM_AVATARS: OnceLock<MemAvatarMap> = OnceLock::new();

pub(super) fn mem_avatars() -> &'static MemAvatarMap {
    MEM_AVATARS.get_or_init(|| Mutex::new(HashMap::new()))
}

pub(super) fn release_mem_avatar(id: u32) {
    let key = format!("notif-mem://{id}");
    if let Ok(mut map) = mem_avatars().lock() {
        map.remove(&key);
    }
}

/// Decodes D-Bus `image-data` / `image_data` / `icon_data` `(iiibiiay)` hint
/// into a compact 96x96 RGBA8 in-memory avatar keyed by `notif-mem://{id}`.
#[allow(clippy::too_many_arguments)]
pub fn decode_dbus_image_data_hint(
    width: i32,
    height: i32,
    rowstride: i32,
    has_alpha: bool,
    bits_per_sample: i32,
    channels: i32,
    data: &[u8],
    id: u32,
) -> Option<String> {
    if width <= 0 || height <= 0 || rowstride <= 0 || bits_per_sample != 8 {
        return None;
    }
    if channels != 3 && channels != 4 {
        return None;
    }
    let min_len = (height as usize - 1)
        .checked_mul(rowstride as usize)?
        .checked_add((width as usize).checked_mul(channels as usize)?)?;
    if data.len() < min_len {
        return None;
    }
    // Convert to tightly packed RGBA8 and cap at 48x48 to bound RAM during bursts.
    let w_u = width as u32;
    let h_u = height as u32;
    let mut rgba = Vec::with_capacity((w_u as usize) * (h_u as usize) * 4);
    for y in 0..height as usize {
        let row_start = y * (rowstride as usize);
        for x in 0..width as usize {
            let px = row_start + x * (channels as usize);
            rgba.push(data[px]);
            rgba.push(data[px + 1]);
            rgba.push(data[px + 2]);
            rgba.push(if has_alpha && channels == 4 {
                data[px + 3]
            } else {
                255
            });
        }
    }
    let img = image::RgbaImage::from_raw(w_u, h_u, rgba)?;
    let max_dim = w_u.max(h_u);
    let final_img = if max_dim > 48 {
        let scale = 48.0 / f64::from(max_dim);
        let nw = (f64::from(w_u) * scale).round().max(1.0) as u32;
        let nh = (f64::from(h_u) * scale).round().max(1.0) as u32;
        image::imageops::resize(&img, nw, nh, image::imageops::FilterType::Triangle)
    } else {
        img
    };
    let key = format!("notif-mem://{id}");
    if let Ok(mut map) = mem_avatars().lock() {
        if map.len() >= 16
            && let Some(first_k) = map.keys().next().cloned()
        {
            map.remove(&first_k);
        }
        map.insert(
            key.clone(),
            (
                final_img.width() as i32,
                final_img.height() as i32,
                final_img.into_raw(),
            ),
        );
    }
    Some(key)
}

pub(super) fn extract_image_data_from_hints(
    hints: &HashMap<String, OwnedValue>,
    id: u32,
) -> Option<String> {
    let val = hints
        .get("image-data")
        .or_else(|| hints.get("image_data"))
        .or_else(|| hints.get("icon_data"))?;
    let (w, h, rowstride, has_alpha, bps, channels, data) =
        <(i32, i32, i32, bool, i32, i32, Vec<u8>)>::try_from(val.clone()).ok()?;
    decode_dbus_image_data_hint(w, h, rowstride, has_alpha, bps, channels, &data, id)
}

pub(super) fn send_notification_command(command: NotificationCommand) {
    if let Some(tx) = NOTIFICATION_COMMANDS.get() {
        let _ = tx.send(command);
    }
}

pub(super) fn emit_action_invoked(id: u32, key: &str) {
    let handler = INTERNAL_ACTION_HANDLERS
        .get()
        .and_then(|map| map.lock().ok().and_then(|m| m.get(&id).cloned()));
    if let Some(cb) = handler {
        cb(key);
        return;
    }
    send_notification_command(NotificationCommand::ActionInvoked(id, key.to_owned()));
}

pub fn notify_internal(req: InternalNotificationRequest<'_>) {
    notify_internal_with_icon(req, "");
}

pub fn notify_internal_with_icon(req: InternalNotificationRequest<'_>, app_icon: &str) {
    let replace_map = INTERNAL_REPLACE_IDS.get_or_init(|| Mutex::new(HashMap::new()));
    let id = {
        let mut map = replace_map.lock().unwrap_or_else(|e| e.into_inner());
        if !req.replace_key.is_empty() {
            if let Some(&existing) = map.get(req.replace_key) {
                existing
            } else {
                let fresh = INTERNAL_NEXT_ID.fetch_add(1, Ordering::Relaxed);
                map.insert(req.replace_key.to_owned(), fresh);
                fresh
            }
        } else {
            INTERNAL_NEXT_ID.fetch_add(1, Ordering::Relaxed)
        }
    };
    let handlers = INTERNAL_ACTION_HANDLERS.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(mut map) = handlers.lock() {
        if map.len() > 64 {
            map.clear();
        }
        map.insert(id, req.on_action);
    }
    let mut flat_actions = Vec::with_capacity(req.actions.len() * 2);
    for (k, label) in req.actions {
        flat_actions.push((*k).to_owned());
        flat_actions.push((*label).to_owned());
    }
    // empty app name to "WiredOS".
    let internal_app_name = if req.app_name.is_empty() {
        "WiredOS".to_owned()
    } else {
        req.app_name.to_owned()
    };
    if let Some(tx) = NOTIFICATION_EVENT_TX.get() {
        let _ = tx.send(NotificationEvent::Notify(NotificationPayload {
            id,
            replaces_id: id,
            app_name: internal_app_name,
            app_icon: app_icon.to_owned(),
            image: String::new(),
            summary: req.summary.to_owned(),
            body: req.body.to_owned(),
            actions: flat_actions,
            expire_timeout: req.expire_timeout,
            urgency: req.urgency,
            history_priority: req.history_priority,
        }));
    }
}

pub fn has_notification_in_history(app_name: &str) -> bool {
    !app_name.is_empty()
        && load_notification_history()
            .into_iter()
            .any(|item| item.app_name == app_name)
}

thread_local! {
    static SILENT_OBSERVERS: RefCell<Vec<Weak<dyn Fn()>>> = const { RefCell::new(Vec::new()) };
}

pub fn subscribe_silent(cb: &Rc<dyn Fn()>) {
    SILENT_OBSERVERS.with(|cell| {
        let mut list = cell.borrow_mut();
        list.retain(|w| w.strong_count() > 0);
        list.push(Rc::downgrade(cb));
    });
}

pub fn set_silent(silent: bool) {
    NOTIFICATIONS_SILENT.store(silent, Ordering::Relaxed);
    let cbs: Vec<Rc<dyn Fn()>> = SILENT_OBSERVERS.with(|cell| {
        let mut list = cell.borrow_mut();
        list.retain(|w| w.strong_count() > 0);
        list.iter().filter_map(|w| w.upgrade()).collect()
    });
    for cb in cbs {
        cb();
    }
}

pub fn is_silent() -> bool {
    NOTIFICATIONS_SILENT.load(Ordering::Relaxed)
}
