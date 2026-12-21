//! Native GTK4 Network & Wi-Fi Configuration Popout (`↗`).
//! Zero external tools: communicates exclusively with `wiredos-daemon`
//! (`network.profiles`, `network.profile_get`, `network.profile_apply`,
//! `network.rescan`) backed by NetworkManager D-Bus and Linux `rtnetlink`.

use std::cell::RefCell;
use std::rc::Rc;

use gtk4::prelude::*;
use gtk4::{
    Box, Button, Entry, Label, Orientation, ScrolledWindow, Separator, Spinner, Window, gdk, glib,
};

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize, Default)]
#[serde(default)]
struct NetworkProfileSummary {
    uuid: String,
    id: String,
    conn_type: String,
    interface: String,
    active: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize, Default)]
#[serde(default)]
struct NetworkProfileConfig {
    uuid: String,
    id: String,
    conn_type: String,
    ipv4_method: String,
    ipv4_addresses: String,
    ipv4_gateway: String,
    ipv4_dns: String,
    ipv4_routes: String,
    ipv6_method: String,
    ipv6_addresses: String,
    ipv6_gateway: String,
    ipv6_dns: String,
    proxy_mode: String,
    proxy_http: String,
    proxy_https: String,
    proxy_socks: String,
    proxy_pac_url: String,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
struct KernelIfAddr {
    if_index: u32,
    if_name: String,
    family: String,
    address: String,
    prefix: u8,
}

#[derive(Debug, Clone, serde::Deserialize, Default)]
#[serde(default)]
struct ScannedWifiNet {
    active: bool,
    ssid: String,
    bssid: String,
    frequency: u64,
    strength: u64,
    security: String,
}

thread_local! {
    static ACTIVE_NET_POPOUT: RefCell<Option<glib::WeakRef<Window>>> = const { RefCell::new(None) };
}

fn show_toast(toast_box: &Box, toast_lbl: &Label, kind: &str, msg: &str) {
    toast_box.remove_css_class("success");
    toast_box.remove_css_class("error");
    toast_box.remove_css_class("info");
    toast_box.add_css_class(kind);
    toast_lbl.set_text(msg);
    toast_box.set_visible(true);
}

fn set_spinner_active(spinner: &Spinner, active: bool) {
    spinner.set_visible(active);
    if active {
        spinner.start();
    } else {
        spinner.stop();
    }
}

pub fn open() {
    let existing = ACTIVE_NET_POPOUT.with(|cell| cell.borrow().as_ref().and_then(|w| w.upgrade()));
    if let Some(win) = existing {
        win.present();
        return;
    }

    let win = Window::builder()
        .title("Network Configuration")
        .default_width(780)
        .default_height(580)
        .build();
    win.add_css_class("wiredos-popout-window");

    ACTIVE_NET_POPOUT.with(|cell| {
        *cell.borrow_mut() = Some(win.downgrade());
    });

    let root = Box::new(Orientation::Vertical, 12);
    root.set_margin_start(16);
    root.set_margin_end(16);
    root.set_margin_top(16);
    root.set_margin_bottom(16);

    // Header
    let header = Box::new(Orientation::Horizontal, 8);
    let title = Label::new(Some("Network & Wi-Fi Configuration"));
    title.add_css_class("popout-title");
    title.set_hexpand(true);
    title.set_halign(gtk4::Align::Start);
    header.append(&title);

    let spinner = Spinner::new();
    spinner.set_visible(false);
    header.append(&spinner);

    let scan_wifi_btn = Button::with_label("Scan Wi-Fi");
    scan_wifi_btn.add_css_class("popout-header-btn");
    scan_wifi_btn.add_css_class("primary");
    header.append(&scan_wifi_btn);

    let refresh_btn = Button::with_label("Refresh");
    refresh_btn.add_css_class("popout-header-btn");
    header.append(&refresh_btn);

    let close_btn = Button::with_label("Close");
    close_btn.add_css_class("popout-header-btn");
    {
        let w = win.downgrade();
        close_btn.connect_clicked(move |_| {
            if let Some(win) = w.upgrade() {
                win.close();
            }
        });
    }
    header.append(&close_btn);
    root.append(&header);

    // Inline feedback toast/banner
    let toast_box = Box::new(Orientation::Horizontal, 8);
    toast_box.add_css_class("popout-toast");
    toast_box.add_css_class("info");
    toast_box.set_visible(false);
    let toast_lbl = Label::new(None);
    toast_lbl.set_hexpand(true);
    toast_lbl.set_halign(gtk4::Align::Start);
    toast_lbl.set_wrap(true);
    toast_box.append(&toast_lbl);
    root.append(&toast_box);

    root.append(&Separator::new(Orientation::Horizontal));

    let body = Box::new(Orientation::Horizontal, 14);
    body.set_vexpand(true);
    body.set_hexpand(true);

    // Left: Profiles + Kernel rtnetlink addresses + Scanned Wi-Fi
    let left_col = Box::new(Orientation::Vertical, 10);
    left_col.set_size_request(240, -1);

    let prof_hdr = Label::new(Some("Connection Profiles"));
    prof_hdr.add_css_class("popout-section-title");
    prof_hdr.set_halign(gtk4::Align::Start);
    left_col.append(&prof_hdr);

    let prof_scroll = ScrolledWindow::new();
    prof_scroll.set_vexpand(true);
    prof_scroll.set_policy(gtk4::PolicyType::Never, gtk4::PolicyType::Automatic);
    let prof_list = Box::new(Orientation::Vertical, 6);
    prof_scroll.set_child(Some(&prof_list));
    left_col.append(&prof_scroll);

    let wifi_hdr = Label::new(Some("Nearby Wi-Fi Networks"));
    wifi_hdr.add_css_class("popout-section-title");
    wifi_hdr.set_halign(gtk4::Align::Start);
    left_col.append(&wifi_hdr);

    let wifi_scroll = ScrolledWindow::new();
    wifi_scroll.set_min_content_height(120);
    wifi_scroll.set_policy(gtk4::PolicyType::Never, gtk4::PolicyType::Automatic);
    let wifi_list = Box::new(Orientation::Vertical, 4);
    wifi_scroll.set_child(Some(&wifi_list));
    left_col.append(&wifi_scroll);

    let kern_hdr = Label::new(Some("Kernel Interfaces (rtnetlink)"));
    kern_hdr.add_css_class("popout-section-title");
    kern_hdr.set_halign(gtk4::Align::Start);
    left_col.append(&kern_hdr);

    let kern_scroll = ScrolledWindow::new();
    kern_scroll.set_min_content_height(90);
    kern_scroll.set_policy(gtk4::PolicyType::Never, gtk4::PolicyType::Automatic);
    let kern_list = Box::new(Orientation::Vertical, 3);
    kern_scroll.set_child(Some(&kern_list));
    left_col.append(&kern_scroll);

    body.append(&left_col);
    body.append(&Separator::new(Orientation::Vertical));

    // Right: Form
    let form_scroll = ScrolledWindow::new();
    form_scroll.set_hexpand(true);
    form_scroll.set_vexpand(true);
    form_scroll.set_policy(gtk4::PolicyType::Never, gtk4::PolicyType::Automatic);

    let form = Box::new(Orientation::Vertical, 12);
    form.set_hexpand(true);

    let selected_lbl = Label::new(Some("Select a profile on the left"));
    selected_lbl.add_css_class("popout-title");
    selected_lbl.set_halign(gtk4::Align::Start);
    form.append(&selected_lbl);

    // IPv4 section card
    let ip4_card = Box::new(Orientation::Vertical, 8);
    ip4_card.add_css_class("popout-section-card");
    let ip4_hdr = Label::new(Some("IPv4 Configuration"));
    ip4_hdr.add_css_class("popout-section-title");
    ip4_hdr.set_halign(gtk4::Align::Start);
    ip4_card.append(&ip4_hdr);

    let ip4_method = Rc::new(RefCell::new("auto".to_string()));
    let ip4_method_row = Box::new(Orientation::Horizontal, 8);
    let btn_v4_auto = Button::with_label("DHCP (Auto)");
    let btn_v4_manual = Button::with_label("Static / Manual");
    let btn_v4_off = Button::with_label("Disabled");
    for (b, m) in [
        (&btn_v4_auto, "auto"),
        (&btn_v4_manual, "manual"),
        (&btn_v4_off, "disabled"),
    ] {
        b.add_css_class("popout-pill-tab");
        if m == "auto" {
            b.add_css_class("active");
        }
        ip4_method_row.append(b);
    }
    ip4_card.append(&ip4_method_row);

    let e_v4_addr = labeled_entry(&ip4_card, "IPv4 Address / Prefix (CIDR)", "192.168.1.50/24");
    let e_v4_gw = labeled_entry(&ip4_card, "IPv4 Gateway", "192.168.1.1");
    let e_v4_dns = labeled_entry(&ip4_card, "IPv4 DNS Servers", "1.1.1.1, 8.8.8.8");
    let e_v4_routes = labeled_entry(&ip4_card, "Static Routes", "10.0.0.0/8 via 192.168.1.254");
    form.append(&ip4_card);

    // IPv6 section card
    let ip6_card = Box::new(Orientation::Vertical, 8);
    ip6_card.add_css_class("popout-section-card");
    let ip6_hdr = Label::new(Some("IPv6 Configuration"));
    ip6_hdr.add_css_class("popout-section-title");
    ip6_hdr.set_halign(gtk4::Align::Start);
    ip6_card.append(&ip6_hdr);

    let ip6_method = Rc::new(RefCell::new("auto".to_string()));
    let ip6_method_row = Box::new(Orientation::Horizontal, 8);
    let btn_v6_auto = Button::with_label("Auto");
    let btn_v6_manual = Button::with_label("Manual");
    let btn_v6_ignore = Button::with_label("Ignore");
    for (b, m) in [
        (&btn_v6_auto, "auto"),
        (&btn_v6_manual, "manual"),
        (&btn_v6_ignore, "ignore"),
    ] {
        b.add_css_class("popout-pill-tab");
        if m == "auto" {
            b.add_css_class("active");
        }
        ip6_method_row.append(b);
    }
    ip6_card.append(&ip6_method_row);

    let e_v6_addr = labeled_entry(&ip6_card, "IPv6 Address / Prefix", "fd00::10/64");
    let e_v6_gw = labeled_entry(&ip6_card, "IPv6 Gateway", "fd00::1");
    let e_v6_dns = labeled_entry(&ip6_card, "IPv6 DNS Servers", "2606:4700:4700::1111");
    form.append(&ip6_card);

    // Proxy section card
    let proxy_card = Box::new(Orientation::Vertical, 8);
    proxy_card.add_css_class("popout-section-card");
    let proxy_hdr = Label::new(Some("Proxy Configuration"));
    proxy_hdr.add_css_class("popout-section-title");
    proxy_hdr.set_halign(gtk4::Align::Start);
    proxy_card.append(&proxy_hdr);

    let proxy_mode = Rc::new(RefCell::new("none".to_string()));
    let proxy_mode_row = Box::new(Orientation::Horizontal, 8);
    let btn_px_none = Button::with_label("None");
    let btn_px_manual = Button::with_label("Manual");
    let btn_px_pac = Button::with_label("PAC URL");
    for (b, m) in [
        (&btn_px_none, "none"),
        (&btn_px_manual, "manual"),
        (&btn_px_pac, "pac"),
    ] {
        b.add_css_class("popout-pill-tab");
        if m == "none" {
            b.add_css_class("active");
        }
        proxy_mode_row.append(b);
    }
    proxy_card.append(&proxy_mode_row);

    let e_px_http = labeled_entry(&proxy_card, "HTTP Proxy", "http://127.0.0.1:8080");
    let e_px_https = labeled_entry(&proxy_card, "HTTPS Proxy", "http://127.0.0.1:8080");
    let e_px_socks = labeled_entry(&proxy_card, "SOCKS Proxy", "socks5://127.0.0.1:1080");
    let e_px_pac = labeled_entry(&proxy_card, "PAC Script URL", "http://proxy.local/wpad.dat");
    form.append(&proxy_card);

    // Apply button
    let action_row = Box::new(Orientation::Horizontal, 8);
    let spacer = Box::new(Orientation::Horizontal, 0);
    spacer.set_hexpand(true);
    action_row.append(&spacer);
    let apply_btn = Button::with_label("Apply & Reconnect");
    apply_btn.add_css_class("popout-apply-btn");
    action_row.append(&apply_btn);
    form.append(&action_row);

    form_scroll.set_child(Some(&form));
    body.append(&form_scroll);
    root.append(&body);

    let current_cfg: Rc<RefCell<Option<NetworkProfileConfig>>> = Rc::new(RefCell::new(None));
    let selected_uuid: Rc<RefCell<Option<String>>> = Rc::new(RefCell::new(None));
    let profile_btns: Rc<RefCell<Vec<(String, Button)>>> = Rc::new(RefCell::new(Vec::new()));

    let sync_method_btns = |btns: &[(&Button, &str)], active: &str| {
        for (b, tag) in btns {
            b.remove_css_class("active");
            if *tag == active {
                b.add_css_class("active");
            }
        }
    };

    // Wire IPv4 method buttons
    {
        let btns = vec![
            (btn_v4_auto.clone(), "auto"),
            (btn_v4_manual.clone(), "manual"),
            (btn_v4_off.clone(), "disabled"),
        ];
        for (btn, tag) in &btns {
            let m_rc = Rc::clone(&ip4_method);
            let btns_c = btns.clone();
            let tag_s = (*tag).to_string();
            let e_a = e_v4_addr.clone();
            let e_g = e_v4_gw.clone();
            btn.connect_clicked(move |_| {
                *m_rc.borrow_mut() = tag_s.clone();
                for (b, t) in &btns_c {
                    b.remove_css_class("active");
                    if *t == tag_s {
                        b.add_css_class("active");
                    }
                }
                let manual = tag_s == "manual";
                e_a.set_sensitive(manual);
                e_g.set_sensitive(manual);
            });
        }
    }

    // Wire IPv6 method buttons
    {
        let btns = vec![
            (btn_v6_auto.clone(), "auto"),
            (btn_v6_manual.clone(), "manual"),
            (btn_v6_ignore.clone(), "ignore"),
        ];
        for (btn, tag) in &btns {
            let m_rc = Rc::clone(&ip6_method);
            let btns_c = btns.clone();
            let tag_s = (*tag).to_string();
            let e_a = e_v6_addr.clone();
            let e_g = e_v6_gw.clone();
            btn.connect_clicked(move |_| {
                *m_rc.borrow_mut() = tag_s.clone();
                for (b, t) in &btns_c {
                    b.remove_css_class("active");
                    if *t == tag_s {
                        b.add_css_class("active");
                    }
                }
                let manual = tag_s == "manual";
                e_a.set_sensitive(manual);
                e_g.set_sensitive(manual);
            });
        }
    }

    // Wire Proxy mode buttons
    {
        let btns = vec![
            (btn_px_none.clone(), "none"),
            (btn_px_manual.clone(), "manual"),
            (btn_px_pac.clone(), "pac"),
        ];
        for (btn, tag) in &btns {
            let m_rc = Rc::clone(&proxy_mode);
            let btns_c = btns.clone();
            let tag_s = (*tag).to_string();
            let e_h = e_px_http.clone();
            let e_hs = e_px_https.clone();
            let e_s = e_px_socks.clone();
            let e_p = e_px_pac.clone();
            btn.connect_clicked(move |_| {
                *m_rc.borrow_mut() = tag_s.clone();
                for (b, t) in &btns_c {
                    b.remove_css_class("active");
                    if *t == tag_s {
                        b.add_css_class("active");
                    }
                }
                let is_manual = tag_s == "manual";
                let is_pac = tag_s == "pac";
                e_h.set_sensitive(is_manual);
                e_hs.set_sensitive(is_manual);
                e_s.set_sensitive(is_manual);
                e_p.set_sensitive(is_pac);
            });
        }
    }

    let populate_form = Rc::new({
        let selected_lbl = selected_lbl.clone();
        let current_cfg = Rc::clone(&current_cfg);
        let ip4_method = Rc::clone(&ip4_method);
        let ip6_method = Rc::clone(&ip6_method);
        let proxy_mode = Rc::clone(&proxy_mode);
        let btn_v4_auto = btn_v4_auto.clone();
        let btn_v4_manual = btn_v4_manual.clone();
        let btn_v4_off = btn_v4_off.clone();
        let btn_v6_auto = btn_v6_auto.clone();
        let btn_v6_manual = btn_v6_manual.clone();
        let btn_v6_ignore = btn_v6_ignore.clone();
        let btn_px_none = btn_px_none.clone();
        let btn_px_manual = btn_px_manual.clone();
        let btn_px_pac = btn_px_pac.clone();
        let e_v4_addr = e_v4_addr.clone();
        let e_v4_gw = e_v4_gw.clone();
        let e_v4_dns = e_v4_dns.clone();
        let e_v4_routes = e_v4_routes.clone();
        let e_v6_addr = e_v6_addr.clone();
        let e_v6_gw = e_v6_gw.clone();
        let e_v6_dns = e_v6_dns.clone();
        let e_px_http = e_px_http.clone();
        let e_px_https = e_px_https.clone();
        let e_px_socks = e_px_socks.clone();
        let e_px_pac = e_px_pac.clone();
        move |cfg: NetworkProfileConfig| {
            selected_lbl.set_text(&format!("{} ({})", cfg.id, cfg.conn_type));
            *ip4_method.borrow_mut() = cfg.ipv4_method.clone();
            *ip6_method.borrow_mut() = cfg.ipv6_method.clone();
            *proxy_mode.borrow_mut() = cfg.proxy_mode.clone();

            sync_method_btns(
                &[
                    (&btn_v4_auto, "auto"),
                    (&btn_v4_manual, "manual"),
                    (&btn_v4_off, "disabled"),
                ],
                &cfg.ipv4_method,
            );
            sync_method_btns(
                &[
                    (&btn_v6_auto, "auto"),
                    (&btn_v6_manual, "manual"),
                    (&btn_v6_ignore, "ignore"),
                ],
                &cfg.ipv6_method,
            );
            sync_method_btns(
                &[
                    (&btn_px_none, "none"),
                    (&btn_px_manual, "manual"),
                    (&btn_px_pac, "pac"),
                ],
                &cfg.proxy_mode,
            );

            e_v4_addr.set_text(&cfg.ipv4_addresses);
            e_v4_gw.set_text(&cfg.ipv4_gateway);
            e_v4_dns.set_text(&cfg.ipv4_dns);
            e_v4_routes.set_text(&cfg.ipv4_routes);
            e_v4_addr.set_sensitive(cfg.ipv4_method == "manual");
            e_v4_gw.set_sensitive(cfg.ipv4_method == "manual");

            e_v6_addr.set_text(&cfg.ipv6_addresses);
            e_v6_gw.set_text(&cfg.ipv6_gateway);
            e_v6_dns.set_text(&cfg.ipv6_dns);
            e_v6_addr.set_sensitive(cfg.ipv6_method == "manual");
            e_v6_gw.set_sensitive(cfg.ipv6_method == "manual");

            e_px_http.set_text(&cfg.proxy_http);
            e_px_https.set_text(&cfg.proxy_https);
            e_px_socks.set_text(&cfg.proxy_socks);
            e_px_pac.set_text(&cfg.proxy_pac_url);
            e_px_http.set_sensitive(cfg.proxy_mode == "manual");
            e_px_https.set_sensitive(cfg.proxy_mode == "manual");
            e_px_socks.set_sensitive(cfg.proxy_mode == "manual");
            e_px_pac.set_sensitive(cfg.proxy_mode == "pac");

            *current_cfg.borrow_mut() = Some(cfg);
        }
    });

    let load_profile = Rc::new({
        let populate = Rc::clone(&populate_form);
        let sel_uuid = Rc::clone(&selected_uuid);
        let prof_btns = Rc::clone(&profile_btns);
        let sp_w = spinner.downgrade();
        let tb_w = toast_box.downgrade();
        let tl_w = toast_lbl.downgrade();
        move |uuid: String| {
            *sel_uuid.borrow_mut() = Some(uuid.clone());
            for (u, b) in prof_btns.borrow().iter() {
                b.remove_css_class("selected");
                if *u == uuid {
                    b.add_css_class("selected");
                }
            }
            if let Some(sp) = sp_w.upgrade() {
                set_spinner_active(&sp, true);
            }
            let pop = Rc::clone(&populate);
            let sp_w2 = sp_w.clone();
            let tb_w2 = tb_w.clone();
            let tl_w2 = tl_w.clone();
            crate::shell::backend::async_call(
                "network.profile_get",
                serde_json::json!({ "uuid": uuid }),
                move |res| {
                    if let Some(sp) = sp_w2.upgrade() {
                        set_spinner_active(&sp, false);
                    }
                    match res {
                        Ok(val) => {
                            if let Some(p) = val.get("profile").cloned()
                                && let Ok(cfg) = serde_json::from_value::<NetworkProfileConfig>(p)
                            {
                                pop(cfg);
                                return;
                            }
                            if let (Some(tb), Some(tl)) = (tb_w2.upgrade(), tl_w2.upgrade()) {
                                show_toast(&tb, &tl, "error", "Failed to parse profile settings.");
                            }
                        }
                        Err(e) => {
                            if let (Some(tb), Some(tl)) = (tb_w2.upgrade(), tl_w2.upgrade()) {
                                show_toast(&tb, &tl, "error", &format!("D-Bus error: {e}"));
                            }
                        }
                    }
                },
            );
        }
    });

    let render_wifi_list: Rc<dyn Fn(Vec<ScannedWifiNet>)> = {
        let wl_w = wifi_list.downgrade();
        Rc::new(move |nets: Vec<ScannedWifiNet>| {
            let Some(wl) = wl_w.upgrade() else { return };
            while let Some(c) = wl.first_child() {
                wl.remove(&c);
            }
            if nets.is_empty() {
                let empty = Label::new(Some("No Wi-Fi networks yet. Click Scan Wi-Fi."));
                empty.add_css_class("wifi-item-subtitle");
                empty.set_halign(gtk4::Align::Start);
                wl.append(&empty);
                return;
            }
            for net in nets.into_iter().take(12) {
                let row = Box::new(Orientation::Horizontal, 6);
                let dot = Label::new(Some(if net.active { "●" } else { "○" }));
                if net.active {
                    dot.add_css_class("popout-active-dot");
                } else {
                    dot.add_css_class("wifi-item-subtitle");
                }
                row.append(&dot);
                let name = Label::new(Some(&net.ssid));
                name.add_css_class("wifi-item-subtitle");
                name.set_hexpand(true);
                name.set_halign(gtk4::Align::Start);
                name.set_ellipsize(gtk4::pango::EllipsizeMode::End);
                row.append(&name);
                let sig = Label::new(Some(&format!("{}%", net.strength)));
                sig.add_css_class("wifi-item-subtitle");
                row.append(&sig);
                wl.append(&row);
            }
        })
    };

    let scan_wifi: Rc<dyn Fn()> = {
        let sp_w = spinner.downgrade();
        let btn_w = scan_wifi_btn.downgrade();
        let tb_w = toast_box.downgrade();
        let tl_w = toast_lbl.downgrade();
        let render_w = Rc::clone(&render_wifi_list);
        Rc::new(move || {
            if let Some(sp) = sp_w.upgrade() {
                set_spinner_active(&sp, true);
            }
            if let Some(b) = btn_w.upgrade() {
                b.set_sensitive(false);
                b.set_label("Scanning...");
            }
            if let (Some(tb), Some(tl)) = (tb_w.upgrade(), tl_w.upgrade()) {
                show_toast(&tb, &tl, "info", "Scanning nearby Wi-Fi networks...");
            }
            let sp_w2 = sp_w.clone();
            let btn_w2 = btn_w.clone();
            let tb_w2 = tb_w.clone();
            let tl_w2 = tl_w.clone();
            let rw = Rc::clone(&render_w);
            crate::shell::backend::async_call(
                "network.rescan",
                serde_json::json!({}),
                move |res| {
                    if let Some(sp) = sp_w2.upgrade() {
                        set_spinner_active(&sp, false);
                    }
                    if let Some(b) = btn_w2.upgrade() {
                        b.set_sensitive(true);
                        b.set_label("Scan Wi-Fi");
                    }
                    match res {
                        Ok(val) => {
                            let nets: Vec<ScannedWifiNet> =
                                serde_json::from_value(val).unwrap_or_default();
                            let count = nets.len();
                            rw(nets);
                            if let (Some(tb), Some(tl)) = (tb_w2.upgrade(), tl_w2.upgrade()) {
                                show_toast(
                                    &tb,
                                    &tl,
                                    "success",
                                    &format!("Wi-Fi scan complete: {count} networks found."),
                                );
                            }
                        }
                        Err(e) => {
                            if let (Some(tb), Some(tl)) = (tb_w2.upgrade(), tl_w2.upgrade()) {
                                show_toast(&tb, &tl, "error", &format!("Wi-Fi scan failed: {e}"));
                            }
                        }
                    }
                },
            );
        })
    };

    {
        let sw = Rc::clone(&scan_wifi);
        scan_wifi_btn.connect_clicked(move |_| sw());
    }

    let reload_profiles: Rc<dyn Fn(bool)> = {
        let prof_list_w = prof_list.downgrade();
        let kern_list_w = kern_list.downgrade();
        let load_prof = Rc::clone(&load_profile);
        let sel_uuid = Rc::clone(&selected_uuid);
        let prof_btns = Rc::clone(&profile_btns);
        let sp_w = spinner.downgrade();
        let tb_w = toast_box.downgrade();
        let tl_w = toast_lbl.downgrade();
        let render_w = Rc::clone(&render_wifi_list);
        Rc::new(move |show_feedback: bool| {
            if let Some(sp) = sp_w.upgrade() {
                set_spinner_active(&sp, true);
            }
            let pl_w = prof_list_w.clone();
            let kl_w = kern_list_w.clone();
            let lp = Rc::clone(&load_prof);
            let su = Rc::clone(&sel_uuid);
            let pb = Rc::clone(&prof_btns);
            let sp_w2 = sp_w.clone();
            let tb_w2 = tb_w.clone();
            let tl_w2 = tl_w.clone();
            crate::shell::backend::async_call(
                "network.profiles",
                serde_json::json!({}),
                move |res| {
                    if let Some(sp) = sp_w2.upgrade() {
                        set_spinner_active(&sp, false);
                    }
                    let Ok(val) = res else {
                        if let (Some(tb), Some(tl)) = (tb_w2.upgrade(), tl_w2.upgrade()) {
                            show_toast(
                                &tb,
                                &tl,
                                "error",
                                "Failed to load NetworkManager profiles.",
                            );
                        }
                        return;
                    };
                    if let Some(kl) = kl_w.upgrade() {
                        while let Some(c) = kl.first_child() {
                            kl.remove(&c);
                        }
                        if let Some(addrs) = val.get("addrs").and_then(|v| {
                            serde_json::from_value::<Vec<KernelIfAddr>>(v.clone()).ok()
                        }) {
                            for a in addrs {
                                if a.if_name == "lo" {
                                    continue;
                                }
                                let lbl = Label::new(Some(&format!(
                                    "{} ({}): {}/{}",
                                    a.if_name, a.family, a.address, a.prefix
                                )));
                                lbl.add_css_class("wifi-item-subtitle");
                                lbl.set_halign(gtk4::Align::Start);
                                lbl.set_ellipsize(gtk4::pango::EllipsizeMode::End);
                                kl.append(&lbl);
                            }
                        }
                    }
                    if let Some(pl) = pl_w.upgrade() {
                        while let Some(c) = pl.first_child() {
                            pl.remove(&c);
                        }
                        pb.borrow_mut().clear();
                        let profiles: Vec<NetworkProfileSummary> = val
                            .get("profiles")
                            .and_then(|v| serde_json::from_value(v.clone()).ok())
                            .unwrap_or_default();
                        let default_uuid = profiles
                            .iter()
                            .find(|p| p.active)
                            .or_else(|| profiles.first())
                            .map(|p| p.uuid.clone());
                        let active_sel = su.borrow().clone().or(default_uuid);
                        for p in &profiles {
                            let btn = Button::new();
                            btn.add_css_class("popout-profile-btn");
                            if active_sel.as_deref() == Some(p.uuid.as_str()) {
                                btn.add_css_class("selected");
                            }
                            let row = Box::new(Orientation::Horizontal, 8);
                            if p.active {
                                let dot = Label::new(Some("●"));
                                dot.add_css_class("popout-active-dot");
                                row.append(&dot);
                            }
                            let lbl = Label::new(Some(&p.id));
                            lbl.set_hexpand(true);
                            lbl.set_halign(gtk4::Align::Start);
                            lbl.set_ellipsize(gtk4::pango::EllipsizeMode::End);
                            row.append(&lbl);
                            btn.set_child(Some(&row));

                            let lp_c = Rc::clone(&lp);
                            let uuid = p.uuid.clone();
                            btn.connect_clicked(move |_| {
                                lp_c(uuid.clone());
                            });
                            pb.borrow_mut().push((p.uuid.clone(), btn.clone()));
                            pl.append(&btn);
                        }
                        if let Some(u) = active_sel
                            && su.borrow().is_none()
                        {
                            lp(u);
                        }
                        if show_feedback
                            && let (Some(tb), Some(tl)) = (tb_w2.upgrade(), tl_w2.upgrade())
                        {
                            show_toast(
                                &tb,
                                &tl,
                                "info",
                                &format!("Refreshed {} profiles.", profiles.len()),
                            );
                        }
                    }
                },
            );
            let rw = Rc::clone(&render_w);
            crate::shell::backend::async_call(
                "network.networks",
                serde_json::json!({}),
                move |res| {
                    if let Ok(v) = res
                        && let Ok(nets) = serde_json::from_value::<Vec<ScannedWifiNet>>(v)
                    {
                        rw(nets);
                    }
                },
            );
        })
    };

    {
        let r = Rc::clone(&reload_profiles);
        refresh_btn.connect_clicked(move |_| r(true));
    }

    {
        let cur = Rc::clone(&current_cfg);
        let ip4_m = Rc::clone(&ip4_method);
        let ip6_m = Rc::clone(&ip6_method);
        let px_m = Rc::clone(&proxy_mode);
        let e_v4_addr = e_v4_addr.clone();
        let e_v4_gw = e_v4_gw.clone();
        let e_v4_dns = e_v4_dns.clone();
        let e_v4_routes = e_v4_routes.clone();
        let e_v6_addr = e_v6_addr.clone();
        let e_v6_gw = e_v6_gw.clone();
        let e_v6_dns = e_v6_dns.clone();
        let e_px_http = e_px_http.clone();
        let e_px_https = e_px_https.clone();
        let e_px_socks = e_px_socks.clone();
        let e_px_pac = e_px_pac.clone();
        let sp_w = spinner.downgrade();
        let tb_w = toast_box.downgrade();
        let tl_w = toast_lbl.downgrade();
        let ab_w = apply_btn.downgrade();
        let reload_c = Rc::clone(&reload_profiles);
        apply_btn.connect_clicked(move |_| {
            let Some(mut cfg) = cur.borrow().clone() else {
                if let (Some(tb), Some(tl)) = (tb_w.upgrade(), tl_w.upgrade()) {
                    show_toast(&tb, &tl, "error", "Select a network profile first.");
                }
                return;
            };
            cfg.ipv4_method = ip4_m.borrow().clone();
            cfg.ipv4_addresses = e_v4_addr.text().to_string();
            cfg.ipv4_gateway = e_v4_gw.text().to_string();
            cfg.ipv4_dns = e_v4_dns.text().to_string();
            cfg.ipv4_routes = e_v4_routes.text().to_string();
            cfg.ipv6_method = ip6_m.borrow().clone();
            cfg.ipv6_addresses = e_v6_addr.text().to_string();
            cfg.ipv6_gateway = e_v6_gw.text().to_string();
            cfg.ipv6_dns = e_v6_dns.text().to_string();
            cfg.proxy_mode = px_m.borrow().clone();
            cfg.proxy_http = e_px_http.text().to_string();
            cfg.proxy_https = e_px_https.text().to_string();
            cfg.proxy_socks = e_px_socks.text().to_string();
            cfg.proxy_pac_url = e_px_pac.text().to_string();

            if let Some(sp) = sp_w.upgrade() {
                set_spinner_active(&sp, true);
            }
            if let Some(ab) = ab_w.upgrade() {
                ab.set_sensitive(false);
                ab.set_label("Applying...");
            }
            if let (Some(tb), Some(tl)) = (tb_w.upgrade(), tl_w.upgrade()) {
                show_toast(
                    &tb,
                    &tl,
                    "info",
                    &format!("Applying configuration to {}...", cfg.id),
                );
            }
            let sp_w2 = sp_w.clone();
            let tb_w2 = tb_w.clone();
            let tl_w2 = tl_w.clone();
            let ab_w2 = ab_w.clone();
            let reload_c2 = Rc::clone(&reload_c);
            let prof_name = cfg.id.clone();
            let payload = serde_json::to_value(&cfg).unwrap_or_default();
            crate::shell::backend::async_call("network.profile_apply", payload, move |res| {
                if let Some(sp) = sp_w2.upgrade() {
                    set_spinner_active(&sp, false);
                }
                if let Some(ab) = ab_w2.upgrade() {
                    ab.set_sensitive(true);
                    ab.set_label("Apply & Reconnect");
                }
                if let (Some(tb), Some(tl)) = (tb_w2.upgrade(), tl_w2.upgrade()) {
                    match res {
                        Ok(v) if v.get("ok").and_then(|b| b.as_bool()) == Some(true) => {
                            show_toast(
                                &tb,
                                &tl,
                                "success",
                                &format!("Applied IP/DNS/Proxy settings to {prof_name}."),
                            );
                        }
                        Ok(v) => {
                            let err = v
                                .get("error")
                                .and_then(|e| e.as_str())
                                .unwrap_or("D-Bus apply failed");
                            show_toast(&tb, &tl, "error", err);
                        }
                        Err(e) => show_toast(&tb, &tl, "error", &format!("RPC error: {e}")),
                    }
                }
                reload_c2(false);
            });
        });
    }

    let key = gtk4::EventControllerKey::new();
    {
        let w = win.downgrade();
        key.connect_key_pressed(move |_, k, _, _| {
            if k == gdk::Key::Escape {
                if let Some(win) = w.upgrade() {
                    win.close();
                }
                return glib::Propagation::Stop;
            }
            glib::Propagation::Proceed
        });
    }
    win.add_controller(key);
    win.set_child(Some(&root));
    win.present();
    reload_profiles(false);
}

fn labeled_entry(parent: &Box, title: &str, placeholder: &str) -> Entry {
    let row = Box::new(Orientation::Vertical, 4);
    let lbl = Label::new(Some(title));
    lbl.add_css_class("wifi-item-subtitle");
    lbl.set_halign(gtk4::Align::Start);
    row.append(&lbl);
    let entry = Entry::new();
    entry.set_placeholder_text(Some(placeholder));
    entry.add_css_class("popout-entry");
    row.append(&entry);
    parent.append(&row);
    entry
}
