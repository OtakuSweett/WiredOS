//! orden y render de la tarjeta.

use super::*;

/// Exact port of `notification_utils.js:1-46` (`getFriendlyNotifTimeString`).
pub fn friendly_notif_time_string(timestamp_ms: i64, now_ms: i64) -> String {
    if timestamp_ms <= 0 {
        return String::new();
    }
    let diff_ms = now_ms.saturating_sub(timestamp_ms);
    if diff_ms < 60_000 {
        return crate::shell::i18n::t("notifications.now");
    }
    let diff_days = diff_ms / 86_400_000;
    if diff_days >= 1 {
        if diff_days == 1 {
            return crate::shell::i18n::t("notifications.yesterday");
        }
        return format!("{diff_days}d");
    }
    let diff_hours = diff_ms / 3_600_000;
    if diff_hours > 0 {
        format!("{diff_hours}h")
    } else {
        let diff_mins = (diff_ms / 60_000).max(1);
        format!("{diff_mins}m")
    }
}

pub struct NotificationDelegateSpec<'a> {
    pub notification_object: Option<&'a NotificationPopupItem>,
    pub notifications: &'a [NotificationPopupItem],
    pub summary_override: &'a str,
    pub expanded: bool,
    pub only_notification: bool,
    pub app_name_already_shown: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NotificationDelegateMetrics {
    pub padding: i32,
    pub column_spacing: i32,
    pub critical_margin_tb: i32,
    pub critical_margin_lr: i32,
    pub icon_size: i32,
    pub actions_height: i32,
}

pub fn notification_delegate_sorted(
    notifications: &[NotificationPopupItem],
) -> Vec<NotificationPopupItem> {
    let mut sorted = notifications.to_vec();
    sorted.sort_by_key(|n| n.timestamp_ms);
    sorted
}

pub fn notification_delegate_is_valid(latest: Option<&NotificationPopupItem>) -> bool {
    latest.is_some_and(|n| !n.summary.is_empty() || !n.body.is_empty())
}

pub fn notification_delegate_layout_metrics(
    only_notification: bool,
    expanded: bool,
    latest: Option<&NotificationPopupItem>,
) -> NotificationDelegateMetrics {
    let open = only_notification || expanded;
    let is_critical = latest.is_some_and(|n| n.urgency == 2);
    let crit_tb = if open && is_critical { 16 } else { 0 };
    let crit_lr = if crit_tb > 0 { 8 } else { 0 };
    let actions_len = latest.map_or(0, |n| n.actions.len());
    let is_cached = latest.is_none_or(|n| n.is_cached);
    NotificationDelegateMetrics {
        padding: if open { 8 } else { 0 },
        column_spacing: if open { 8 } else { 0 },
        critical_margin_tb: crit_tb,
        critical_margin_lr: crit_lr,
        icon_size: if open { 48 } else { 32 },
        actions_height: notification_action_buttons_height(open && !is_cached, actions_len),
    }
}

/// and grouped (`expanded` / collapsed) notification items, middle-click dismiss, `DiagonalStripePattern`,
/// `NotificationAppIcon`, `NotificationDismissButton`, and `NotificationActionButtons`.
pub fn build_notification_delegate<F: Fn() + 'static>(
    spec: &NotificationDelegateSpec<'_>,
    surface: &Rc<NotificationsSurface>,
    on_dismiss: F,
) -> GtkBox {
    let sorted = notification_delegate_sorted(spec.notifications);
    let latest_owned = sorted
        .last()
        .cloned()
        .or_else(|| spec.notification_object.cloned());
    let latest = latest_owned.as_ref();
    let metrics =
        notification_delegate_layout_metrics(spec.only_notification, spec.expanded, latest);
    let is_valid = notification_delegate_is_valid(latest);
    let is_critical = latest.is_some_and(|n| n.urgency == 2);

    let root = GtkBox::new(Orientation::Vertical, metrics.column_spacing);
    root.set_hexpand(true);
    root.set_visible(is_valid);

    let on_dismiss_rc: Rc<dyn Fn()> = Rc::new(on_dismiss);
    let mid_click = gtk4::GestureClick::new();
    mid_click.set_button(2);
    let dismiss_mid_w = Rc::downgrade(&on_dismiss_rc);
    mid_click.connect_pressed(move |_, _, _, _| {
        if let Some(cb) = dismiss_mid_w.upgrade() {
            cb();
        }
    });
    root.add_controller(mid_click);

    let Some(latest_item) = latest else {
        return root;
    };

    let bg_overlay = Overlay::new();
    bg_overlay.set_hexpand(true);
    bg_overlay.set_overflow(gtk4::Overflow::Hidden);
    if is_critical {
        let stripes = crate::components::DiagonalStripePattern::new(
            crate::components::DiagonalStripePatternConfig {
                animation_running: true,
                ..Default::default()
            },
        );
        stripes.area.add_css_class("r4");
        bg_overlay.set_child(Some(&stripes.area));
    }

    let content_col = GtkBox::new(Orientation::Vertical, metrics.column_spacing);
    content_col.set_margin_top(metrics.critical_margin_tb);
    content_col.set_margin_bottom(metrics.critical_margin_tb);
    content_col.set_margin_start(metrics.critical_margin_lr);
    content_col.set_margin_end(metrics.critical_margin_lr);
    content_col.set_hexpand(true);

    let icon_w = build_notification_app_icon(&NotificationAppIconSpec {
        app_icon: latest_item.app_icon.clone(),
        app_name: latest_item.app_name.clone(),
        summary: latest_item.summary.clone(),
        urgency: latest_item.urgency,
        image: latest_item.image.clone(),
        scale: f64::from(metrics.icon_size) / 48.0,
        border_radius_p4: true,
        ..Default::default()
    });

    let now_ms = now_epoch_ms();
    let time_str = friendly_notif_time_string(latest_item.timestamp_ms, now_ms);

    let make_dismiss_btn = || {
        let dismiss_w = Rc::downgrade(&on_dismiss_rc);
        build_notification_dismiss_button(true, latest_item.urgency, move || {
            if let Some(cb) = dismiss_w.upgrade() {
                cb();
            }
        })
    };

    let main_row = GtkBox::new(Orientation::Horizontal, 8);
    main_row.set_hexpand(true);
    main_row.append(&icon_w);

    if spec.only_notification {
        let text_col = GtkBox::new(Orientation::Vertical, 4);
        text_col.set_hexpand(true);
        text_col.set_valign(Align::Center);

        let header = GtkBox::new(Orientation::Horizontal, 4);
        header.set_hexpand(true);

        let sum_lbl = Label::new(Some(&latest_item.summary));
        sum_lbl.add_css_class("notch-notif-summary");
        if is_critical {
            sum_lbl.add_css_class("critical-hover");
        }
        sum_lbl.set_ellipsize(pango::EllipsizeMode::End);
        sum_lbl.set_lines(1);
        sum_lbl.set_width_chars(1);
        sum_lbl.set_max_width_chars(18);
        sum_lbl.set_halign(Align::Fill);
        sum_lbl.set_xalign(0.0);
        header.append(&sum_lbl);

        // !appNameAlreadyShown`; `text` is `"• " + appName` so it is never
        // empty: an empty app name still shows the bare bullet.
        if !spec.app_name_already_shown {
            let app_lbl = Label::new(Some(&format!("• {}", latest_item.app_name)));
            app_lbl.add_css_class("notif-delegate-app-name");
            if is_critical {
                app_lbl.add_css_class("critical");
            }
            app_lbl.set_ellipsize(pango::EllipsizeMode::End);
            app_lbl.set_lines(1);
            app_lbl.set_width_chars(1);
            app_lbl.set_max_width_chars(10);
            app_lbl.set_halign(Align::Start);
            app_lbl.set_xalign(0.0);
            sum_lbl.set_hexpand(true);
            header.append(&app_lbl);
        } else {
            sum_lbl.set_hexpand(true);
        }

        if !time_str.is_empty() {
            let t_lbl = Label::new(Some(&time_str));
            t_lbl.add_css_class("notch-notif-meta");
            if is_critical {
                t_lbl.add_css_class("critical");
            }
            t_lbl.set_valign(Align::Center);
            header.append(&t_lbl);
        }
        text_col.append(&header);

        let processed = process_notification_body(&latest_item.body, &latest_item.app_name, false);
        let body_lbl = Label::new(None);
        body_lbl.set_markup(&processed);
        body_lbl.add_css_class("notch-notif-body");
        if is_critical {
            body_lbl.add_css_class("critical");
        }
        body_lbl.set_wrap(true);
        body_lbl.set_wrap_mode(pango::WrapMode::WordChar);
        body_lbl.set_lines(3);
        body_lbl.set_width_chars(1);
        body_lbl.set_max_width_chars(24);
        body_lbl.set_ellipsize(pango::EllipsizeMode::End);
        body_lbl.set_xalign(0.0);
        text_col.append(&body_lbl);

        main_row.append(&text_col);
        main_row.append(&make_dismiss_btn());
    } else if spec.expanded {
        let text_col = GtkBox::new(Orientation::Vertical, 4);
        text_col.set_hexpand(true);

        let header = GtkBox::new(Orientation::Horizontal, 4);
        header.set_hexpand(true);
        let title = if spec.summary_override.is_empty() {
            &latest_item.summary
        } else {
            spec.summary_override
        };
        let sum_lbl = Label::new(Some(title));
        sum_lbl.add_css_class("notch-notif-summary");
        if is_critical {
            sum_lbl.add_css_class("critical-hover");
        }
        sum_lbl.set_ellipsize(pango::EllipsizeMode::End);
        sum_lbl.set_lines(1);
        sum_lbl.set_width_chars(1);
        sum_lbl.set_max_width_chars(18);
        sum_lbl.set_hexpand(true);
        sum_lbl.set_xalign(0.0);
        header.append(&sum_lbl);

        if !time_str.is_empty() {
            let t_lbl = Label::new(Some(&time_str));
            t_lbl.add_css_class("notch-notif-meta");
            if is_critical {
                t_lbl.add_css_class("critical");
            }
            t_lbl.set_halign(Align::End);
            t_lbl.set_valign(Align::Center);
            header.append(&t_lbl);
        }
        text_col.append(&header);

        let bodies_col = GtkBox::new(Orientation::Vertical, 4);
        for notif in &sorted {
            let processed = process_notification_body(&notif.body, &notif.app_name, false);
            if processed.is_empty() {
                continue;
            }
            let b_lbl = Label::new(None);
            b_lbl.set_markup(&processed);
            b_lbl.add_css_class("notch-notif-body");
            if notif.urgency == 2 {
                b_lbl.add_css_class("critical");
            }
            b_lbl.set_wrap(true);
            b_lbl.set_wrap_mode(pango::WrapMode::WordChar);
            b_lbl.set_lines(3);
            b_lbl.set_width_chars(1);
            b_lbl.set_max_width_chars(24);
            b_lbl.set_ellipsize(pango::EllipsizeMode::End);
            b_lbl.set_xalign(0.0);
            bodies_col.append(&b_lbl);
        }
        text_col.append(&bodies_col);
        main_row.append(&text_col);
        main_row.append(&make_dismiss_btn());
    } else {
        let collapsed_row = GtkBox::new(Orientation::Horizontal, 4);
        collapsed_row.set_hexpand(true);
        collapsed_row.set_valign(Align::Center);

        let title = if spec.summary_override.is_empty() {
            &latest_item.summary
        } else {
            spec.summary_override
        };
        let sum_lbl = Label::new(Some(title));
        sum_lbl.add_css_class("notch-notif-summary");
        if is_critical {
            sum_lbl.add_css_class("critical");
        }
        sum_lbl.set_ellipsize(pango::EllipsizeMode::End);
        sum_lbl.set_lines(1);
        sum_lbl.set_width_chars(1);
        sum_lbl.set_max_width_chars(16);
        sum_lbl.set_xalign(0.0);
        collapsed_row.append(&sum_lbl);

        let body_flat = process_notification_body(&latest_item.body, &latest_item.app_name, true);
        if !body_flat.is_empty() {
            let dot = Label::new(Some("•"));
            dot.add_css_class("notch-notif-meta");
            if is_critical {
                dot.add_css_class("critical");
            }
            collapsed_row.append(&dot);

            let b_lbl = Label::new(None);
            b_lbl.set_markup(&body_flat);
            b_lbl.add_css_class("notch-notif-body");
            if is_critical {
                b_lbl.add_css_class("critical");
            }
            b_lbl.set_ellipsize(pango::EllipsizeMode::End);
            b_lbl.set_lines(1);
            b_lbl.set_width_chars(1);
            b_lbl.set_max_width_chars(16);
            b_lbl.set_hexpand(true);
            b_lbl.set_xalign(0.0);
            collapsed_row.append(&b_lbl);
        }
        main_row.append(&collapsed_row);
    }

    content_col.append(&main_row);
    if is_critical {
        bg_overlay.add_overlay(&content_col);
        bg_overlay.set_measure_overlay(&content_col, true);
    } else {
        bg_overlay.set_child(Some(&content_col));
    }
    root.append(&bg_overlay);

    if let Some(actions_row) = build_notification_action_buttons(
        latest_item.id,
        &latest_item.actions,
        metrics.actions_height > 0,
        latest_item.urgency,
        surface,
    ) {
        root.append(&actions_row);
    }

    // Retain the dismiss callback for the lifetime of `root` so the `×` button
    // and middle-click weak refs remain valid after `build_notification_delegate` returns.
    root.connect_destroy(move |_| {
        let _ = &on_dismiss_rc;
    });

    root
}
