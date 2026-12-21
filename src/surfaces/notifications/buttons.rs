//! fila de acciones).

use super::*;

#[cfg_attr(not(test), allow(dead_code))]
/// critical (`2`) uses `Colors.criticalRed` (`"critical"` CSS class).
pub fn notification_dismiss_button_variant(
    urgency: u8,
    pressed: bool,
    hovered: bool,
) -> &'static str {
    if urgency == 2 {
        "critical"
    } else if pressed {
        "error"
    } else if hovered {
        "focus"
    } else {
        "common"
    }
}

/// `"error"`/`"focus"`/`"common"` or critical `#FF0028` / `#FF4C68`).
pub fn build_notification_dismiss_button<F: Fn() + 'static>(
    visible_when: bool,
    urgency: u8,
    on_clicked: F,
) -> Button {
    let btn = Button::with_label(crate::shell::icons::CANCEL);
    btn.add_css_class("notch-notif-dismiss");
    if urgency == 2 {
        btn.add_css_class("critical");
    }
    btn.set_size_request(24, 24);
    btn.set_valign(Align::Start);
    btn.set_visible(visible_when);
    btn.connect_clicked(move |_| on_clicked());
    btn
}

pub fn notification_action_buttons_height(show_when: bool, actions_len: usize) -> i32 {
    if show_when && actions_len > 0 { 32 } else { 0 }
}

#[cfg_attr(not(test), allow(dead_code))]
/// critical urgency (`2`) uses `Colors.criticalRed` (`"critical"` CSS class).
pub fn notification_action_variant(urgency: u8, pressed: bool, hovered: bool) -> &'static str {
    if urgency == 2 {
        "critical"
    } else if pressed {
        "primary"
    } else if hovered {
        "focus"
    } else {
        "common"
    }
}

/// `Text.ElideRight`, bold `Config.theme.font`, `Styling.radius(4)`, `attemptInvokeAction`).
pub fn build_notification_action_buttons(
    notification_id: u32,
    actions: &[(String, String)],
    show_when: bool,
    urgency: u8,
    surface: &Rc<NotificationsSurface>,
) -> Option<GtkBox> {
    let row_h = notification_action_buttons_height(show_when, actions.len());
    if row_h <= 0 {
        return None;
    }

    let row = GtkBox::new(Orientation::Horizontal, 4);
    row.set_hexpand(true);
    row.set_homogeneous(true);
    let is_critical = urgency == 2;

    for (key, label) in actions {
        let btn = Button::new();
        let text = Label::new(Some(label));
        text.set_ellipsize(gtk4::pango::EllipsizeMode::End);
        text.set_xalign(0.5);
        text.set_valign(Align::Center);
        btn.set_child(Some(&text));
        btn.add_css_class("notch-notif-action");
        if is_critical {
            btn.add_css_class("critical");
        }
        btn.set_hexpand(true);
        btn.set_size_request(-1, row_h);

        let surface_w = Rc::downgrade(surface);
        let action_key = key.clone();
        btn.connect_clicked(move |_| {
            if let Some(s) = surface_w.upgrade() {
                s.attempt_invoke_action(notification_id, &action_key);
            }
        });
        row.append(&btn);
    }

    if row.first_child().is_some() {
        Some(row)
    } else {
        None
    }
}
