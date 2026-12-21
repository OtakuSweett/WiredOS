//! expansión/espaciado e historial agrupado + contexto de drag.

use super::*;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NotificationGroupData {
    pub app_name: String,
    pub app_icon: String,
    pub time_ms: i64,
    pub history_priority: i32,
    pub notifications: Vec<NotificationPopupItem>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NotificationSummaryGroup {
    pub summary: String,
    pub notifications: Vec<NotificationPopupItem>,
}

pub fn notification_group_valid_items(
    notifications: &[NotificationPopupItem],
) -> Vec<NotificationPopupItem> {
    notifications.to_vec()
}

/// and caps each summary group at max 5 notifications.
pub fn notification_group_by_summary(
    notifications: &[NotificationPopupItem],
) -> Vec<NotificationSummaryGroup> {
    let mut sorted = notifications.to_vec();
    sorted.sort_by_key(|b| std::cmp::Reverse(b.timestamp_ms));
    let mut groups: Vec<(String, Vec<NotificationPopupItem>)> = Vec::new();
    for notif in sorted {
        if let Some((_, list)) = groups.iter_mut().find(|(s, _)| s == &notif.summary) {
            list.push(notif);
        } else {
            groups.push((notif.summary.clone(), vec![notif]));
        }
    }
    groups
        .into_iter()
        .map(|(summary, mut list)| {
            list.truncate(5);
            NotificationSummaryGroup {
                summary,
                notifications: list,
            }
        })
        .collect()
}

pub fn notification_group_drag_x_offset(
    parent_drag_index: i32,
    index: i32,
    parent_drag_distance: f64,
    drag_confirm_threshold: f64,
) -> f64 {
    let diff = (parent_drag_index - index).abs();
    if diff == 0 {
        parent_drag_distance.max(0.0)
    } else if parent_drag_distance > drag_confirm_threshold {
        0.0
    } else if diff == 1 {
        (parent_drag_distance * 0.3).max(0.0)
    } else if diff == 2 {
        (parent_drag_distance * 0.1).max(0.0)
    } else {
        0.0
    }
}

pub fn notification_group_toggle_expanded(multiple_notifications: bool, expanded: bool) -> bool {
    if multiple_notifications {
        !expanded
    } else {
        expanded
    }
}

pub fn notification_group_inner_spacing(notification_count: usize, expanded: bool) -> i32 {
    if notification_count == 1 {
        0
    } else if expanded {
        8
    } else {
        4
    }
}

pub fn notification_group_list_spacing(expanded: bool) -> i32 {
    if expanded { 16 } else { 0 }
}

/// Groups history/popup items by `appName`, ordered by `historyPriority` descending and then
pub fn notification_history_groups(items: &[NotificationPopupItem]) -> Vec<NotificationGroupData> {
    let mut grouped: Vec<(String, i64, i32, String, Vec<NotificationPopupItem>)> = Vec::new();
    for item in items {
        let app_name = if item.app_name.is_empty() {
            "Sistema".to_string()
        } else {
            item.app_name.clone()
        };
        if let Some((_, max_ts, max_priority, icon, list)) = grouped
            .iter_mut()
            .find(|(name, _, _, _, _)| name == &app_name)
        {
            if item.timestamp_ms > *max_ts {
                *max_ts = item.timestamp_ms;
            }
            if item.history_priority > *max_priority {
                *max_priority = item.history_priority;
            }
            if icon.is_empty() && !item.app_icon.is_empty() {
                *icon = item.app_icon.clone();
            }
            list.push(item.clone());
        } else {
            grouped.push((
                app_name,
                item.timestamp_ms,
                item.history_priority,
                item.app_icon.clone(),
                vec![item.clone()],
            ));
        }
    }
    grouped.sort_by(|a, b| b.2.cmp(&a.2).then_with(|| b.1.cmp(&a.1)));
    grouped
        .into_iter()
        .map(
            |(app_name, time_ms, history_priority, app_icon, notifications)| {
                NotificationGroupData {
                    app_name,
                    app_icon,
                    time_ms,
                    history_priority,
                    notifications,
                }
            },
        )
        .collect()
}

/// Shared drag state (`dragIndex`, `dragDistance`, `resetDrag`) for neighbor wave ripple
pub struct NotificationGroupDragContext {
    drag_index: Cell<i32>,
    drag_distance: Cell<f64>,
    observers: RefCell<Vec<Weak<dyn Fn()>>>,
}

impl NotificationGroupDragContext {
    pub fn new() -> Rc<Self> {
        Rc::new(Self {
            drag_index: Cell::new(-1),
            drag_distance: Cell::new(0.0),
            observers: RefCell::new(Vec::new()),
        })
    }

    pub fn drag_index(&self) -> i32 {
        self.drag_index.get()
    }

    pub fn drag_distance(&self) -> f64 {
        self.drag_distance.get()
    }

    pub fn set_drag(self: &Rc<Self>, index: i32, distance: f64) {
        self.drag_index.set(index);
        self.drag_distance.set(distance);
        self.notify();
    }

    pub fn reset_drag(self: &Rc<Self>) {
        if self.drag_index.get() == -1 && self.drag_distance.get() == 0.0 {
            return;
        }
        self.set_drag(-1, 0.0);
    }

    pub fn subscribe(&self, cb: &Rc<dyn Fn()>) {
        self.observers.borrow_mut().push(Rc::downgrade(cb));
    }

    fn notify(&self) {
        let mut live = Vec::new();
        let mut expired = false;
        for w in self.observers.borrow().iter() {
            if let Some(cb) = w.upgrade() {
                live.push(cb);
            } else {
                expired = true;
            }
        }
        if expired {
            self.observers.borrow_mut().retain(|w| w.strong_count() > 0);
        }
        for cb in live {
            cb();
        }
    }
}
