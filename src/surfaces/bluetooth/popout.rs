//! Native GTK4 Bluetooth & Audio Codec Manager Popout (`↗`).
//! Zero external tools: communicates exclusively with `wiredos-daemon`
//! (`bluetooth.status`, `bluetooth.toggle`, `bluetooth.scan`, `bluetooth.device`,
//! `bluetooth.audio_profiles`, `bluetooth.set_audio_profile`) backed by BlueZ D-Bus
//! and PipeWire/libpulse-binding.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use gtk4::prelude::*;
use gtk4::{
    Box, Button, Label, Orientation, ScrolledWindow, Separator, Spinner, Window, gdk, glib,
};

#[derive(Debug, Clone, serde::Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct BtDevice {
    name: String,
    address: String,
    paired: bool,
    trusted: bool,
    connected: bool,
    battery: i64,
    battery_available: bool,
}

impl BtDevice {
    fn from_ipc_value(val: &serde_json::Value) -> Self {
        serde_json::from_value(val.clone()).unwrap_or_default()
    }
}

#[derive(Debug, Clone, serde::Deserialize, Default)]
#[serde(default)]
struct BtAudioProfile {
    name: String,
    description: String,
    available: bool,
    active: bool,
}

#[derive(Debug, Clone, serde::Deserialize, Default)]
#[serde(default)]
struct BtAudioCard {
    index: u32,
    mac: String,
    profiles: Vec<BtAudioProfile>,
}

fn codec_label_from_profile_name(profile: &str) -> &'static str {
    let p = profile.to_ascii_lowercase();
    if p.contains("ldac") {
        "LDAC"
    } else if p.contains("aptx_hd") || p.contains("aptx-hd") {
        "aptX HD"
    } else if p.contains("aptx_adaptive") || p.contains("aptx-adaptive") {
        "aptX Adaptive"
    } else if p.contains("aptx") {
        "aptX"
    } else if p.contains("aac") {
        "AAC"
    } else if p.contains("sbc_xq") || p.contains("sbc-xq") {
        "SBC-XQ"
    } else if p.contains("sbc") || p.starts_with("a2dp-sink") {
        "SBC (A2DP)"
    } else if p.contains("headset-head-unit") || p.contains("hfp") || p.contains("hsp") {
        "HFP/HSP (Call)"
    } else if p == "off" {
        "Off"
    } else {
        "Audio"
    }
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

thread_local! {
    static ACTIVE_BT_POPOUT: RefCell<Option<glib::WeakRef<Window>>> = const { RefCell::new(None) };
}

pub fn open() {
    let existing = ACTIVE_BT_POPOUT.with(|cell| cell.borrow().as_ref().and_then(|w| w.upgrade()));
    if let Some(win) = existing {
        win.present();
        return;
    }

    let win = Window::builder()
        .title("Bluetooth & Audio Codecs")
        .default_width(680)
        .default_height(520)
        .build();
    win.add_css_class("wiredos-popout-window");

    ACTIVE_BT_POPOUT.with(|cell| {
        *cell.borrow_mut() = Some(win.downgrade());
    });

    let root = Box::new(Orientation::Vertical, 12);
    root.set_margin_start(16);
    root.set_margin_end(16);
    root.set_margin_top(16);
    root.set_margin_bottom(16);

    // Header
    let header = Box::new(Orientation::Horizontal, 8);
    let title = Label::new(Some("Bluetooth Devices & Audio Profiles"));
    title.add_css_class("popout-title");
    title.set_hexpand(true);
    title.set_halign(gtk4::Align::Start);
    header.append(&title);

    let spinner = Spinner::new();
    spinner.set_visible(false);
    header.append(&spinner);

    let power_btn = Button::with_label("Power: ...");
    power_btn.add_css_class("popout-header-btn");
    header.append(&power_btn);

    let scan_btn = Button::with_label("Scan");
    scan_btn.add_css_class("popout-header-btn");
    header.append(&scan_btn);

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

    let scroller = ScrolledWindow::new();
    scroller.set_vexpand(true);
    scroller.set_hexpand(true);
    scroller.set_policy(gtk4::PolicyType::Never, gtk4::PolicyType::Automatic);
    let list = Box::new(Orientation::Vertical, 10);
    scroller.set_child(Some(&list));
    root.append(&scroller);

    let adapter_enabled = Rc::new(RefCell::new(false));
    let adapter_discovering = Rc::new(RefCell::new(false));

    type ReloadCb = Rc<RefCell<Option<Rc<dyn Fn()>>>>;
    let reload: ReloadCb = Rc::new(RefCell::new(None));

    let apply_status: Rc<dyn Fn(&serde_json::Value)> = {
        let list_w = list.downgrade();
        let pwr_w = power_btn.downgrade();
        let scn_w = scan_btn.downgrade();
        let sp_w = spinner.downgrade();
        let tb_w = toast_box.downgrade();
        let tl_w = toast_lbl.downgrade();
        let en_rc = Rc::clone(&adapter_enabled);
        let disc_rc = Rc::clone(&adapter_discovering);
        let reload_cell = Rc::clone(&reload);
        Rc::new(move |st: &serde_json::Value| {
            let service_available = st
                .get("service_available")
                .and_then(|v| v.as_bool())
                .unwrap_or(true);
            let enabled = st.get("enabled").and_then(|v| v.as_bool()).unwrap_or(false);
            let discovering = st
                .get("discovering")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            *en_rc.borrow_mut() = enabled;
            *disc_rc.borrow_mut() = discovering;

            if let Some(sp) = sp_w.upgrade() {
                set_spinner_active(&sp, discovering);
            }
            if let Some(pb) = pwr_w.upgrade() {
                pb.set_label(if enabled { "Turn Off" } else { "Turn On" });
                pb.remove_css_class("primary");
                if enabled {
                    pb.add_css_class("primary");
                }
                pb.set_sensitive(service_available);
            }
            if let Some(sb) = scn_w.upgrade() {
                sb.set_label(if discovering { "Scanning..." } else { "Scan" });
                sb.set_sensitive(service_available && enabled);
                sb.remove_css_class("primary");
                if discovering {
                    sb.add_css_class("primary");
                }
            }
            if let Some(err) = st.get("error").and_then(|v| v.as_str())
                && let (Some(tb), Some(tl)) = (tb_w.upgrade(), tl_w.upgrade())
            {
                show_toast(&tb, &tl, "error", err);
            }

            let devices: Vec<BtDevice> = st
                .get("devices")
                .and_then(|v| v.as_array())
                .map(|arr| arr.iter().map(BtDevice::from_ipc_value).collect())
                .unwrap_or_default();

            let list_w2 = list_w.clone();
            let reload_c = Rc::clone(&reload_cell);
            let tb_w2 = tb_w.clone();
            let tl_w2 = tl_w.clone();
            let sp_w2 = sp_w.clone();
            crate::shell::backend::async_call(
                "bluetooth.audio_profiles",
                serde_json::json!({}),
                move |ap_res| {
                    let cards: Vec<BtAudioCard> = ap_res
                        .ok()
                        .and_then(|v| v.get("cards").cloned())
                        .and_then(|v| serde_json::from_value(v).ok())
                        .unwrap_or_default();
                    let card_by_mac: HashMap<String, BtAudioCard> = cards
                        .into_iter()
                        .map(|c| (c.mac.to_ascii_uppercase(), c))
                        .collect();

                    let Some(l) = list_w2.upgrade() else { return };
                    while let Some(c) = l.first_child() {
                        l.remove(&c);
                    }

                    if devices.is_empty() {
                        let empty = Label::new(Some(if !service_available {
                            "BlueZ daemon (bluetooth.service) is inactive."
                        } else if enabled {
                            "No Bluetooth devices found. Click Scan to discover."
                        } else {
                            "Bluetooth is off."
                        }));
                        empty.add_css_class("bt-panel-empty");
                        empty.set_halign(gtk4::Align::Center);
                        l.append(&empty);
                        return;
                    }

                    for dev in devices {
                        let card_box = Box::new(Orientation::Vertical, 8);
                        card_box.add_css_class("popout-device-card");

                        let top = Box::new(Orientation::Horizontal, 8);

                        let info = Box::new(Orientation::Vertical, 2);
                        info.set_hexpand(true);
                        let name_lbl = Label::new(Some(&dev.name));
                        name_lbl.add_css_class("bt-item-name");
                        name_lbl.set_halign(gtk4::Align::Start);
                        info.append(&name_lbl);

                        let mut meta_parts = vec![dev.address.clone()];
                        if dev.connected {
                            meta_parts.push("Connected".into());
                        } else if dev.paired {
                            meta_parts.push("Paired".into());
                        }
                        if dev.trusted {
                            meta_parts.push("Trusted".into());
                        }
                        if dev.battery_available {
                            meta_parts.push(format!("{}%", dev.battery));
                        }
                        let sub_lbl = Label::new(Some(&meta_parts.join(" · ")));
                        sub_lbl.add_css_class("bt-item-subtitle");
                        sub_lbl.set_halign(gtk4::Align::Start);
                        info.append(&sub_lbl);
                        top.append(&info);

                        let btns = Box::new(Orientation::Horizontal, 6);
                        if !dev.paired {
                            let pair_b = Button::with_label("Pair");
                            pair_b.add_css_class("bt-item-action");
                            pair_b.add_css_class("connect");
                            let addr = dev.address.clone();
                            let dname = dev.name.clone();
                            let rc = Rc::clone(&reload_c);
                            let tb_w3 = tb_w2.clone();
                            let tl_w3 = tl_w2.clone();
                            let sp_w3 = sp_w2.clone();
                            pair_b.connect_clicked(move |_| {
                                if let Some(sp) = sp_w3.upgrade() {
                                    set_spinner_active(&sp, true);
                                }
                                if let (Some(tb), Some(tl)) = (tb_w3.upgrade(), tl_w3.upgrade()) {
                                    show_toast(&tb, &tl, "info", &format!("Pairing {dname}..."));
                                }
                                let rc2 = Rc::clone(&rc);
                                let tb_w4 = tb_w3.clone();
                                let tl_w4 = tl_w3.clone();
                                let sp_w4 = sp_w3.clone();
                                crate::shell::backend::async_call(
                                    "bluetooth.device",
                                    serde_json::json!({ "address": addr, "action": "pair" }),
                                    move |res| {
                                        if let Some(sp) = sp_w4.upgrade() {
                                            set_spinner_active(&sp, false);
                                        }
                                        let ok = res
                                            .as_ref()
                                            .ok()
                                            .and_then(|v| v.get("ok"))
                                            .and_then(|b| b.as_bool())
                                            .unwrap_or(false);
                                        if let (Some(tb), Some(tl)) =
                                            (tb_w4.upgrade(), tl_w4.upgrade())
                                        {
                                            if ok {
                                                show_toast(&tb, &tl, "success", "Paired device.");
                                            } else {
                                                show_toast(
                                                    &tb,
                                                    &tl,
                                                    "error",
                                                    "Failed to pair device.",
                                                );
                                            }
                                        }
                                        if let Some(f) = rc2.borrow().as_ref() {
                                            f();
                                        }
                                    },
                                );
                            });
                            btns.append(&pair_b);
                        }

                        let trust_b =
                            Button::with_label(if dev.trusted { "Untrust" } else { "Trust" });
                        trust_b.add_css_class("bt-item-action");
                        trust_b.add_css_class("disconnect");
                        {
                            let addr = dev.address.clone();
                            let act = if dev.trusted { "untrust" } else { "trust" };
                            let rc = Rc::clone(&reload_c);
                            trust_b.connect_clicked(move |_| {
                                let rc2 = Rc::clone(&rc);
                                crate::shell::backend::async_call(
                                    "bluetooth.device",
                                    serde_json::json!({ "address": addr, "action": act }),
                                    move |_| {
                                        if let Some(f) = rc2.borrow().as_ref() {
                                            f();
                                        }
                                    },
                                );
                            });
                        }
                        btns.append(&trust_b);

                        let conn_b = Button::with_label(if dev.connected {
                            "Disconnect"
                        } else {
                            "Connect"
                        });
                        conn_b.add_css_class("bt-item-action");
                        conn_b.add_css_class(if dev.connected {
                            "disconnect"
                        } else {
                            "connect"
                        });
                        {
                            let addr = dev.address.clone();
                            let dname = dev.name.clone();
                            let act = if dev.connected {
                                "disconnect"
                            } else {
                                "connect"
                            };
                            let rc = Rc::clone(&reload_c);
                            let tb_w3 = tb_w2.clone();
                            let tl_w3 = tl_w2.clone();
                            let sp_w3 = sp_w2.clone();
                            conn_b.connect_clicked(move |_| {
                                if let Some(sp) = sp_w3.upgrade() {
                                    set_spinner_active(&sp, true);
                                }
                                if let (Some(tb), Some(tl)) = (tb_w3.upgrade(), tl_w3.upgrade()) {
                                    show_toast(&tb, &tl, "info", &format!("{act}: {dname}..."));
                                }
                                let rc2 = Rc::clone(&rc);
                                let tb_w4 = tb_w3.clone();
                                let tl_w4 = tl_w3.clone();
                                let sp_w4 = sp_w3.clone();
                                crate::shell::backend::async_call(
                                    "bluetooth.device",
                                    serde_json::json!({ "address": addr, "action": act }),
                                    move |res| {
                                        if let Some(sp) = sp_w4.upgrade() {
                                            set_spinner_active(&sp, false);
                                        }
                                        let ok = res
                                            .as_ref()
                                            .ok()
                                            .and_then(|v| v.get("ok"))
                                            .and_then(|b| b.as_bool())
                                            .unwrap_or(false);
                                        if let (Some(tb), Some(tl)) =
                                            (tb_w4.upgrade(), tl_w4.upgrade())
                                        {
                                            if ok {
                                                show_toast(
                                                    &tb,
                                                    &tl,
                                                    "success",
                                                    &format!("{act} succeeded."),
                                                );
                                            } else {
                                                show_toast(
                                                    &tb,
                                                    &tl,
                                                    "error",
                                                    &format!("{act} failed."),
                                                );
                                            }
                                        }
                                        if let Some(f) = rc2.borrow().as_ref() {
                                            f();
                                        }
                                    },
                                );
                            });
                        }
                        btns.append(&conn_b);

                        if dev.paired {
                            let rem_b = Button::with_label("Remove");
                            rem_b.add_css_class("bt-item-forget");
                            let addr = dev.address.clone();
                            let rc = Rc::clone(&reload_c);
                            rem_b.connect_clicked(move |_| {
                                let rc2 = Rc::clone(&rc);
                                crate::shell::backend::async_call(
                                    "bluetooth.device",
                                    serde_json::json!({ "address": addr, "action": "forget" }),
                                    move |_| {
                                        if let Some(f) = rc2.borrow().as_ref() {
                                            f();
                                        }
                                    },
                                );
                            });
                            btns.append(&rem_b);
                        }

                        top.append(&btns);
                        card_box.append(&top);

                        if let Some(audio_card) = card_by_mac.get(&dev.address.to_ascii_uppercase())
                        {
                            let codec_row = Box::new(Orientation::Horizontal, 6);

                            let clbl = Label::new(Some("Audio Codec:"));
                            clbl.add_css_class("bt-item-subtitle");
                            codec_row.append(&clbl);

                            for prof in &audio_card.profiles {
                                if !prof.available && !prof.active {
                                    continue;
                                }
                                let short = codec_label_from_profile_name(&prof.name);
                                let pb = Button::with_label(short);
                                pb.set_tooltip_text(Some(&prof.description));
                                pb.add_css_class("popout-pill-tab");
                                if prof.active {
                                    pb.add_css_class("active");
                                }
                                let idx = audio_card.index;
                                let pname = prof.name.clone();
                                let rc = Rc::clone(&reload_c);
                                let tb_w3 = tb_w2.clone();
                                let tl_w3 = tl_w2.clone();
                                pb.connect_clicked(move |_| {
                                    let rc2 = Rc::clone(&rc);
                                    let tb_w4 = tb_w3.clone();
                                    let tl_w4 = tl_w3.clone();
                                    crate::shell::backend::async_call(
                                        "bluetooth.set_audio_profile",
                                        serde_json::json!({
                                            "card_index": idx,
                                            "profile": pname
                                        }),
                                        move |res| {
                                            let ok = res
                                                .as_ref()
                                                .ok()
                                                .and_then(|v| v.get("ok"))
                                                .and_then(|b| b.as_bool())
                                                .unwrap_or(false);
                                            if let (Some(tb), Some(tl)) =
                                                (tb_w4.upgrade(), tl_w4.upgrade())
                                            {
                                                if ok {
                                                    show_toast(
                                                        &tb,
                                                        &tl,
                                                        "success",
                                                        &format!(
                                                            "Audio profile switched to {short}."
                                                        ),
                                                    );
                                                } else {
                                                    show_toast(
                                                        &tb,
                                                        &tl,
                                                        "error",
                                                        "Failed to switch audio profile.",
                                                    );
                                                }
                                            }
                                            if let Some(f) = rc2.borrow().as_ref() {
                                                f();
                                            }
                                        },
                                    );
                                });
                                codec_row.append(&pb);
                            }
                            card_box.append(&codec_row);
                        }

                        l.append(&card_box);
                    }
                },
            );
        })
    };

    let render_fn: Rc<dyn Fn()> = {
        let apply = Rc::clone(&apply_status);
        let sp_w = spinner.downgrade();
        Rc::new(move || {
            if let Some(sp) = sp_w.upgrade() {
                set_spinner_active(&sp, true);
            }
            let ap = Rc::clone(&apply);
            let sp_w2 = sp_w.clone();
            crate::shell::backend::async_call(
                "bluetooth.status",
                serde_json::json!({}),
                move |st_res| {
                    if let Some(sp) = sp_w2.upgrade() {
                        set_spinner_active(&sp, false);
                    }
                    if let Ok(st) = st_res {
                        ap(&st);
                    }
                },
            );
        })
    };

    *reload.borrow_mut() = Some(Rc::clone(&render_fn));

    // Real-time BlueZ discovery subscription
    let sub_handle = {
        let apply = Rc::clone(&apply_status);
        crate::shell::backend::add_subscription(vec!["bluetooth".to_string()], move |svc, data| {
            if svc == "bluetooth.state" {
                apply(&data);
            }
        })
    };
    let sub_cell = Rc::new(RefCell::new(Some(sub_handle)));
    win.connect_close_request({
        let sub_cell = Rc::clone(&sub_cell);
        move |_| {
            *sub_cell.borrow_mut() = None;
            glib::Propagation::Proceed
        }
    });

    {
        let en = Rc::clone(&adapter_enabled);
        let apply = Rc::clone(&apply_status);
        let tb_w = toast_box.downgrade();
        let tl_w = toast_lbl.downgrade();
        let sp_w = spinner.downgrade();
        power_btn.connect_clicked(move |_| {
            let next = !*en.borrow();
            if let Some(sp) = sp_w.upgrade() {
                set_spinner_active(&sp, true);
            }
            let ap = Rc::clone(&apply);
            let tb_w2 = tb_w.clone();
            let tl_w2 = tl_w.clone();
            let sp_w2 = sp_w.clone();
            crate::shell::backend::async_call(
                "bluetooth.toggle",
                serde_json::json!({ "enabled": next }),
                move |res| {
                    if let Some(sp) = sp_w2.upgrade() {
                        set_spinner_active(&sp, false);
                    }
                    if let Ok(st) = res {
                        let ok = st.get("ok").and_then(|v| v.as_bool()).unwrap_or(false);
                        if !ok && let (Some(tb), Some(tl)) = (tb_w2.upgrade(), tl_w2.upgrade()) {
                            let err = st
                                .get("error")
                                .and_then(|v| v.as_str())
                                .unwrap_or("Failed to toggle Bluetooth adapter.");
                            show_toast(&tb, &tl, "error", err);
                        }
                        ap(&st);
                    }
                },
            );
        });
    }

    {
        let disc = Rc::clone(&adapter_discovering);
        let apply = Rc::clone(&apply_status);
        let tb_w = toast_box.downgrade();
        let tl_w = toast_lbl.downgrade();
        let sp_w = spinner.downgrade();
        scan_btn.connect_clicked(move |_| {
            let next = !*disc.borrow();
            if let Some(sp) = sp_w.upgrade() {
                set_spinner_active(&sp, true);
            }
            if let (Some(tb), Some(tl)) = (tb_w.upgrade(), tl_w.upgrade()) {
                show_toast(
                    &tb,
                    &tl,
                    "info",
                    if next {
                        "Starting BlueZ device discovery..."
                    } else {
                        "Stopping discovery..."
                    },
                );
            }
            let ap = Rc::clone(&apply);
            let tb_w2 = tb_w.clone();
            let tl_w2 = tl_w.clone();
            let sp_w2 = sp_w.clone();
            crate::shell::backend::async_call(
                "bluetooth.scan",
                serde_json::json!({ "enabled": next }),
                move |res| {
                    if let Some(sp) = sp_w2.upgrade() {
                        set_spinner_active(&sp, false);
                    }
                    if let Ok(st) = res {
                        let ok = st.get("ok").and_then(|v| v.as_bool()).unwrap_or(false);
                        if !ok && let (Some(tb), Some(tl)) = (tb_w2.upgrade(), tl_w2.upgrade()) {
                            let err = st
                                .get("error")
                                .and_then(|v| v.as_str())
                                .unwrap_or("StartDiscovery failed (BlueZ adapter unavailable).");
                            show_toast(&tb, &tl, "error", err);
                        }
                        ap(&st);
                    }
                },
            );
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
    render_fn();
}
