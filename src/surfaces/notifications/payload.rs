//! Tipos de datos: `NotificationPayload` (entrada D-Bus),
//! `NotificationPopupItem` (UI), `NotificationEvent`, `NotificationCard`,
//! observadores y la struct `NotificationsSurface`.

use super::*;

#[derive(Debug, Clone)]
pub struct NotificationPayload {
    pub id: u32,
    pub replaces_id: u32,
    pub app_name: String,
    pub app_icon: String,
    pub image: String,
    pub summary: String,
    pub body: String,
    pub actions: Vec<String>,
    pub expire_timeout: i32,
    pub urgency: u8,
    pub history_priority: i32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NotificationPopupItem {
    pub id: u32,
    pub app_name: String,
    pub app_icon: String,
    pub image: String,
    pub summary: String,
    pub body: String,
    pub actions: Vec<(String, String)>,
    pub urgency: u8,
    pub history_priority: i32,
    pub timestamp_ms: i64,
    pub expire_timeout: i32,
    pub is_cached: bool,
}

#[derive(Debug, Clone)]
pub enum NotificationEvent {
    Notify(NotificationPayload),
    Close(u32, u32),
}

pub(super) struct NotificationCard {
    pub(super) root: GtkBox,
    pub(super) app_name: String,
    pub(super) dismiss_ticket: Rc<Cell<u64>>,
    pub(super) expire_timeout: i32,
}

pub(super) type PopupObserver = Weak<dyn Fn()>;
pub(super) type TimeoutObserver = Weak<dyn Fn(u32)>;

pub struct NotificationsSurface {
    pub window: gtk4::ApplicationWindow,
    pub container: GtkBox,
    pub(super) cards: Rc<RefCell<HashMap<u32, NotificationCard>>>,
    pub(super) order: Rc<RefCell<Vec<u32>>>,
    pub(super) popups: Rc<RefCell<Vec<NotificationPopupItem>>>,
    pub(super) history: Rc<RefCell<Vec<NotificationPopupItem>>>,
    pub(super) popup_observers: Rc<RefCell<Vec<PopupObserver>>>,
    pub(super) timeout_observers: Rc<RefCell<Vec<TimeoutObserver>>>,
    pub(super) timers_paused: Rc<Cell<bool>>,
    pub(super) history_dirty: Rc<Cell<bool>>,
    pub(super) history_flush_source: Rc<RefCell<Option<glib::SourceId>>>,
    pub(super) observer_coalesce_source: Rc<RefCell<Option<glib::SourceId>>>,
}

pub(super) fn now_epoch_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

pub(super) fn parse_action_pairs(actions: &[String]) -> Vec<(String, String)> {
    actions
        .as_chunks::<2>()
        .0
        .iter()
        .filter(|pair| !pair[1].is_empty())
        .map(|pair| (pair[0].clone(), pair[1].clone()))
        .collect()
}

pub(super) fn timeout_ms_for(expire_timeout: i32) -> u64 {
    if expire_timeout <= 0 {
        3000
    } else {
        (expire_timeout as u64).min(6000)
    }
}
