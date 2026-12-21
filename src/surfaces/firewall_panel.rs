//! Dedicated `Firewall` Settings panel (section 10), styled 100% with
//! `StyledRect` and wired to `firewall.status` over
//! daemon IPC (`zbus` / TCP native, zero `Command::new`, 0 Hz idle).

use crate::components::StyledRect;
use crate::shell::backend::async_call;
use crate::shell::icons;
use crate::theme::styling_radius;
use gtk4::prelude::*;
use gtk4::{Align, Box, Button, Label, Orientation, ScrolledWindow};
use serde_json::{Value, json};
use std::rc::Rc;

fn make_card(variant: &str, title: &str, icon: &str) -> (StyledRect, Box, Label) {
    let rect = StyledRect::new(variant);
    rect.set_radius(styling_radius(4));
    rect.overlay.set_hexpand(true);

    let col = Box::new(Orientation::Vertical, 6);
    col.set_margin_start(14);
    col.set_margin_end(14);
    col.set_margin_top(12);
    col.set_margin_bottom(12);

    let head = Box::new(Orientation::Horizontal, 8);
    let ico = Label::new(Some(icon));
    ico.add_css_class("phosphor-icon");
    let ttl = Label::new(Some(title));
    ttl.add_css_class("dash-card-title");
    ttl.set_halign(Align::Start);
    ttl.set_hexpand(true);
    let badge = Label::new(Some("Checking..."));
    badge.add_css_class("dash-card-sub");
    head.append(&ico);
    head.append(&ttl);
    head.append(&badge);

    col.append(&head);
    rect.set_child(&col);
    (rect, col, badge)
}

fn format_firewall_summary(val: &Value) -> (bool, String, String) {
    let available = val
        .get("available")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    if !available {
        return (
            false,
            "Unavailable".to_owned(),
            "firewalld is not active on this local desktop (D-Bus org.fedoraproject.FirewallD1)."
                .to_owned(),
        );
    }
    let zone = val
        .get("default_zone")
        .and_then(Value::as_str)
        .unwrap_or("unknown");
    let version = val.get("version").and_then(Value::as_str).unwrap_or("");
    let zones: Vec<&str> = val
        .get("active_zones")
        .and_then(Value::as_array)
        .map(|arr| arr.iter().filter_map(Value::as_str).collect())
        .unwrap_or_default();
    let active_text = if zones.is_empty() {
        "none".to_owned()
    } else {
        zones.join(", ")
    };
    let ver_part = if version.is_empty() {
        String::new()
    } else {
        format!(" · firewalld {version}")
    };
    (
        true,
        format!("Active ({zone})"),
        format!("Default zone: {zone}{ver_part}\nActive zones: {active_text}"),
    )
}

pub fn build_firewall_panel(max_content_width: i32) -> Box {
    let root = Box::new(Orientation::Vertical, 0);
    root.set_hexpand(true);
    root.set_vexpand(true);

    let scroll = ScrolledWindow::new();
    scroll.set_policy(gtk4::PolicyType::Never, gtk4::PolicyType::Automatic);
    scroll.set_hexpand(true);
    scroll.set_vexpand(true);

    let inner = Box::new(Orientation::Vertical, 12);
    inner.set_margin_start(16);
    inner.set_margin_end(16);
    inner.set_margin_top(12);
    inner.set_margin_bottom(16);
    inner.set_halign(Align::Center);
    inner.set_size_request(max_content_width.min(520), -1);

    // Header row
    let header = Box::new(Orientation::Horizontal, 8);
    let title = Label::new(Some("Firewall"));
    title.add_css_class("dash-card-title");
    title.set_halign(Align::Start);
    title.set_hexpand(true);
    let refresh_btn = Button::with_label("Refresh");
    refresh_btn.add_css_class("popout-pill-tab");
    refresh_btn.set_cursor_from_name(Some("pointer"));
    header.append(&title);
    header.append(&refresh_btn);
    inner.append(&header);

    // Local desktop firewalld card
    let (fw_card, fw_col, fw_badge) =
        make_card("common", "Local Desktop (firewalld)", icons::SHIELD);
    let fw_detail = Label::new(Some("Querying org.fedoraproject.FirewallD1..."));
    fw_detail.add_css_class("dash-card-sub");
    fw_detail.set_halign(Align::Start);
    fw_detail.set_wrap(true);
    fw_detail.set_xalign(0.0);
    fw_col.append(&fw_detail);
    inner.append(&fw_card.overlay);

    scroll.set_child(Some(&inner));
    root.append(&scroll);

    let fw_badge_w = fw_badge.downgrade();
    let fw_detail_w = fw_detail.downgrade();
    let do_refresh: Rc<dyn Fn()> = Rc::new(move || {
        let bw = fw_badge_w.clone();
        let dw = fw_detail_w.clone();
        async_call("firewall.status", json!({}), move |res| {
            let payload = res.unwrap_or_else(|_| json!({ "available": false }));
            let (_ok, badge, detail) = format_firewall_summary(&payload);
            if let Some(b) = bw.upgrade() {
                b.set_text(&badge);
            }
            if let Some(d) = dw.upgrade() {
                d.set_text(&detail);
            }
        });
    });

    let refresh_cb = Rc::clone(&do_refresh);
    refresh_btn.connect_clicked(move |_| {
        refresh_cb();
    });

    // Single on-build load (0 Hz idle afterwards)
    do_refresh();

    root
}
