use super::*;

pub const NOTIFICATION_LIST_VIEW_SPACING: i32 = 8;

#[cfg_attr(not(test), allow(dead_code))]
pub fn notification_list_view_items(
    popup: bool,
    popup_list: &[NotificationPopupItem],
    history_list: &[NotificationPopupItem],
) -> Vec<NotificationPopupItem> {
    if popup {
        popup_list.to_vec()
    } else {
        history_list.to_vec()
    }
}
