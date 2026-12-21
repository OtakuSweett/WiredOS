//! semantics (friendly sort, 5 s poll, 15 s auto-stop discovery).
//!
//! Backend: daemon RPC `bluetooth.status` / `bluetooth.toggle` /
//! `bluetooth.scan` / `bluetooth.device` over the existing `crate::backend`
//! bridge (bluez via zbus on the daemon side; no third-party CLI in the shell
//! runtime). The only external app is `blueman-manager`, user-initiated from
//! the pavucontrol / nm-connection-editor precedents.
//!
//! Shared titlebar controls (`ActionButton`, `ToggleSwitch`,
//! `add_motion_hover`) are reused from `super::wifi` (extreme DRY).

use crate::shell::animation::Motion;
use crate::shell::icons;
use crate::surfaces::network::wifi::{ActionButton, ToggleSwitch, add_motion_hover};
use crate::theme::styling_radius;
use gtk4::gdk;
use gtk4::glib;
use gtk4::pango;
use gtk4::prelude::*;
use gtk4::{Box, Label, Orientation, Revealer, ScrolledWindow};
use std::cell::{Cell, RefCell};
use std::collections::HashSet;
use std::rc::Rc;
use std::time::Duration;

pub fn device_icon(icon: &str) -> &'static str {
    if icon.contains("audio-headset") || icon.contains("headphone") {
        icons::HEADPHONES
    } else if icon.contains("input-keyboard") {
        icons::KEYBOARD
    } else if icon.contains("input-mouse") {
        icons::MOUSE
    } else if icon.contains("phone") {
        icons::PHONE
    } else if icon.contains("watch") {
        icons::WATCH
    } else if icon.contains("input-gaming") || icon.contains("gamepad") {
        icons::GAMEPAD
    } else if icon.contains("printer") {
        icons::PRINTER
    } else if icon.contains("camera") {
        icons::CAMERA
    } else if icon.contains("audio-speakers") || icon.contains("speaker") {
        icons::SPEAKER
    } else {
        icons::BLUETOOTH
    }
}

pub fn battery_icon(battery: i32) -> &'static str {
    if battery > 80 {
        icons::BATTERY_FULL
    } else if battery > 60 {
        icons::BATTERY_HIGH
    } else if battery > 40 {
        icons::BATTERY_MEDIUM
    } else if battery > 20 {
        icons::BATTERY_LOW
    } else {
        icons::BATTERY_EMPTY
    }
}

pub fn battery_color_key(battery: i32) -> &'static str {
    if battery > 60 {
        "green"
    } else if battery > 40 {
        "yellow"
    } else if battery > 20 {
        "red"
    } else {
        "error"
    }
}

pub fn status_text_key(connected: bool, paired: bool) -> &'static str {
    if connected {
        "bluetooth.connected"
    } else if paired {
        "bluetooth.paired"
    } else {
        "bluetooth.not_paired"
    }
}

pub fn empty_state_key(enabled: bool) -> &'static str {
    if enabled {
        "bluetooth.no_devices"
    } else {
        "bluetooth.disabled"
    }
}

/// One `BluetoothDevice` row as delivered by the daemon
/// (`bluetooth_device_json`, `daemon_main.rs:193`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
// The four booleans mirror the daemon `bluetooth_device_json` payload 1:1.
#[allow(clippy::struct_excessive_bools)]
struct BtDevice {
    address: String,
    name: String,
    icon: String,
    paired: bool,
    connected: bool,
    trusted: bool,
    battery: i32,
    battery_available: bool,
}

impl BtDevice {
    /// Parses one entry of the daemon `devices` array.
    fn from_ipc_value(value: &serde_json::Value) -> Self {
        let int_field = |key: &str| {
            value
                .get(key)
                .and_then(serde_json::Value::as_i64)
                .and_then(|number| i32::try_from(number).ok())
                .unwrap_or_default()
        };
        Self {
            address: value
                .get("address")
                .and_then(serde_json::Value::as_str)
                .unwrap_or_default()
                .to_string(),
            name: value
                .get("name")
                .and_then(serde_json::Value::as_str)
                .unwrap_or_default()
                .to_string(),
            icon: value
                .get("icon")
                .and_then(serde_json::Value::as_str)
                .unwrap_or("bluetooth")
                .to_string(),
            paired: value
                .get("paired")
                .and_then(serde_json::Value::as_bool)
                .unwrap_or(false),
            connected: value
                .get("connected")
                .and_then(serde_json::Value::as_bool)
                .unwrap_or(false),
            trusted: value
                .get("trusted")
                .and_then(serde_json::Value::as_bool)
                .unwrap_or(false),
            battery: int_field("battery"),
            battery_available: value
                .get("batteryAvailable")
                .and_then(serde_json::Value::as_bool)
                .unwrap_or(false),
        }
    }
}

/// Shared panel state — the Rust counterpart of the `BluetoothService`
#[derive(Default)]
struct BtUi {
    /// `BluetoothService.enabled`
    enabled: bool,
    /// `BluetoothService.discovering`
    discovering: bool,
    /// `BluetoothService.isUpdating`
    updating: bool,
    /// Sorted `BluetoothService.friendlyDeviceList`
    devices: Vec<BtDevice>,
    /// Per-address `BluetoothDeviceItem.expanded`
    expanded: HashSet<String>,
}

/// Long-lived handles shared by the render function and every async callback.
struct PanelHandles {
    ui: Rc<RefCell<BtUi>>,
    list: Box,
    toggle: Rc<ToggleSwitch>,
    scan: Rc<ActionButton>,
    /// `BluetoothService.updateTimer` — 5 s poll while enabled (0 Hz at rest).
    poll: Rc<RefCell<Option<glib::SourceId>>>,
    /// `BluetoothService.scanTimer` — 15 s one-shot auto-stop discovery.
    scan_stop: Rc<RefCell<Option<glib::SourceId>>>,
}

/// `BluetoothService.updateFriendlyList` — connected devices first, then
/// paired devices, then by name (`localeCompare` ≈ case-insensitive order).
fn sort_friendly(devices: &mut [BtDevice]) {
    devices.sort_by(|a, b| {
        b.connected
            .cmp(&a.connected)
            .then_with(|| b.paired.cmp(&a.paired))
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
}

/// Applies a `bluetooth.status` / `bluetooth.toggle` / `bluetooth.scan`
/// response payload (`BluetoothService.updateStatus` fields the panel binds
/// to).
fn apply_state(ui: &mut BtUi, state: &serde_json::Value) {
    ui.enabled = state
        .get("enabled")
        .and_then(serde_json::Value::as_bool)
        .unwrap_or(false);
    ui.discovering = state
        .get("discovering")
        .and_then(serde_json::Value::as_bool)
        .unwrap_or(false);
    let mut devices: Vec<BtDevice> = state
        .get("devices")
        .and_then(serde_json::Value::as_array)
        .map(|arr| arr.iter().map(BtDevice::from_ipc_value).collect())
        .unwrap_or_default();
    sort_friendly(&mut devices);
    ui.devices = devices;
}

/// carries the full device list, including battery percentages).
fn fetch_status(p: &Rc<PanelHandles>) {
    let p = Rc::clone(p);
    crate::shell::backend::async_call("bluetooth.status", serde_json::json!({}), move |result| {
        if let Ok(state) = result {
            apply_state(&mut p.ui.borrow_mut(), &state);
            render(&p);
        }
    });
}

/// `BluetoothService.startDiscovery` — scan on + 15 s auto-stop timer.
fn start_discovery(p: &Rc<PanelHandles>) {
    if !p.ui.borrow().enabled {
        return;
    }
    p.ui.borrow_mut().discovering = true;
    render(p);
    let p_cb = Rc::clone(p);
    crate::shell::backend::async_call(
        "bluetooth.scan",
        serde_json::json!({ "enabled": true }),
        move |result| {
            if let Ok(state) = result {
                apply_state(&mut p_cb.ui.borrow_mut(), &state);
            }
            render(&p_cb);
        },
    );
    // `BluetoothService.scanTimer` (15 s) → stopDiscovery.
    if p.scan_stop.borrow().is_none() {
        let p2 = Rc::clone(p);
        let id = glib::timeout_add_local_once(Duration::from_secs(15), move || {
            *p2.scan_stop.borrow_mut() = None;
            stop_discovery(&p2);
        });
        *p.scan_stop.borrow_mut() = Some(id);
    }
}

/// `BluetoothService.stopDiscovery` — scan off.
fn stop_discovery(p: &Rc<PanelHandles>) {
    p.ui.borrow_mut().discovering = false;
    render(p);
    crate::shell::backend::async_call(
        "bluetooth.scan",
        serde_json::json!({ "enabled": false }),
        |_| {},
    );
}

/// turning on; stops the 5 s poll when turning off.
fn set_powered(p: &Rc<PanelHandles>, enabled: bool) {
    {
        let mut ui = p.ui.borrow_mut();
        ui.updating = true;
        ui.enabled = enabled;
    }
    render(p);
    let p = Rc::clone(p);
    crate::shell::backend::async_call(
        "bluetooth.toggle",
        serde_json::json!({ "enabled": enabled }),
        move |result| {
            if let Ok(state) = result {
                apply_state(&mut p.ui.borrow_mut(), &state);
            }
            p.ui.borrow_mut().updating = false;
            render(&p);
            if enabled {
                start_discovery(&p);
            } else if let Some(id) = p.poll.borrow_mut().take() {
                id.remove();
            }
        },
    );
}

/// `BluetoothDevice.connect` — trust first for untrusted devices, then
/// connect; refresh the list afterwards.
fn connect_device(p: &Rc<PanelHandles>, device: &BtDevice) {
    let address = device.address.clone();
    p.ui.borrow_mut().updating = true;
    render(p);
    let trusted = device.trusted;
    let p = Rc::clone(p);
    let finish = move |p: &Rc<PanelHandles>| {
        p.ui.borrow_mut().updating = false;
        render(p);
        fetch_status(p);
    };
    if trusted {
        crate::shell::backend::async_call(
            "bluetooth.device",
            serde_json::json!({ "address": address, "action": "connect" }),
            move |_| finish(&p),
        );
    } else {
        crate::shell::backend::async_call(
            "bluetooth.device",
            serde_json::json!({ "address": address, "action": "trust" }),
            move |_| {
                crate::shell::backend::async_call(
                    "bluetooth.device",
                    serde_json::json!({ "address": address.clone(), "action": "connect" }),
                    move |_| finish(&p),
                );
            },
        );
    }
}

/// `BluetoothDevice.disconnect`.
fn disconnect_device(p: &Rc<PanelHandles>, address: &str) {
    let address = address.to_string();
    p.ui.borrow_mut().updating = true;
    render(p);
    let p = Rc::clone(p);
    crate::shell::backend::async_call(
        "bluetooth.device",
        serde_json::json!({ "address": address, "action": "disconnect" }),
        move |_| {
            p.ui.borrow_mut().updating = false;
            render(&p);
            fetch_status(&p);
        },
    );
}

/// `BluetoothDevice.forget` (`BluetoothService.removeDevice`).
fn forget_device(p: &Rc<PanelHandles>, address: &str) {
    let address = address.to_string();
    p.ui.borrow_mut().updating = true;
    render(p);
    let p = Rc::clone(p);
    crate::shell::backend::async_call(
        "bluetooth.device",
        serde_json::json!({ "address": address, "action": "forget" }),
        move |_| {
            p.ui.borrow_mut().expanded.remove(&address);
            p.ui.borrow_mut().updating = false;
            render(&p);
            fetch_status(&p);
        },
    );
}

/// `BluetoothService.updateTimer` — re-poll every 5 s while enabled; the
/// callback re-arms itself, so the poll is 0 Hz while the adapter is off.
fn start_poll(p: &Rc<PanelHandles>) {
    if p.poll.borrow().is_some() {
        return;
    }
    let p2 = Rc::clone(p);
    let id = glib::timeout_add_local(Duration::from_secs(5), move || {
        if !p2.ui.borrow().enabled {
            *p2.poll.borrow_mut() = None;
            return glib::ControlFlow::Break;
        }
        fetch_status(&p2);
        glib::ControlFlow::Continue
    });
    *p.poll.borrow_mut() = Some(id);
}

fn render(p: &Rc<PanelHandles>) {
    let ui = p.ui.borrow();
    // afterwards — same contract as the wifi panel toggle).
    p.toggle.set_checked(ui.enabled, true);
    p.scan.enabled.set(ui.enabled);
    p.scan.loading.set(ui.discovering || ui.updating);
    p.scan.sync();
    // Keep the poll alive while enabled (0 Hz at rest otherwise).
    let enabled = ui.enabled;
    drop(ui);
    if enabled {
        start_poll(p);
    }

    while let Some(child) = p.list.first_child() {
        p.list.remove(&child);
    }
    let devices = p.ui.borrow().devices.clone();
    let expanded = p.ui.borrow().expanded.clone();
    if devices.is_empty() {
        let is_enabled = p.ui.borrow().enabled;
        let discovering = p.ui.borrow().discovering;
        if !discovering {
            let empty = Label::new(Some(&crate::shell::i18n::t(empty_state_key(is_enabled))));
            empty.add_css_class("bt-panel-empty");
            empty.set_halign(gtk4::Align::Center);
            empty.set_valign(gtk4::Align::Center);
            empty.set_vexpand(true);
            p.list.append(&empty);
        }
        return;
    }
    for device in &devices {
        let card = build_card(p, device, &expanded);
        p.list.append(&card);
    }
}

fn build_card(
    p: &Rc<PanelHandles>,
    device: &BtDevice,
    expanded: &HashSet<String>,
) -> gtk4::Overlay {
    let rect = crate::components::StyledRect::new("common");
    rect.set_radius(styling_radius(4));
    // column; the scroller caps at `max_content_width` (no fixed 480 min,
    // which would force the settings Stack wide and clip right-edge controls).
    rect.overlay.set_hexpand(true);

    // spacing 0 so the collapsed Revealer adds zero dead vertical space.
    let col = Box::new(Orientation::Vertical, 0);
    col.set_margin_start(12);
    col.set_margin_end(12);
    col.set_margin_top(8);
    col.set_margin_bottom(8);

    col.append(&card_main_row(device, expanded.contains(&device.address)));
    col.append(&card_expanded_content(p, device, expanded));

    rect.set_child(&col);

    {
        let rect_c = rect.clone();
        let hover = Rc::new(Cell::new(false));
        let sync: Rc<dyn Fn()> = {
            let hover_c = Rc::clone(&hover);
            Rc::new(move || {
                rect_c.set_variant(if hover_c.get() { "focus" } else { "common" });
                rect_c.set_radius(styling_radius(4));
            })
        };
        add_motion_hover(&rect, &hover, &sync);
    }

    {
        let p = Rc::clone(p);
        let address = device.address.clone();
        let gesture = gtk4::GestureClick::new();
        gesture.connect_released(move |g, _, _, _| {
            if g.current_button() != gdk::BUTTON_PRIMARY {
                return;
            }
            let mut ui = p.ui.borrow_mut();
            if ui.expanded.contains(&address) {
                ui.expanded.remove(&address);
            } else {
                ui.expanded.insert(address.clone());
            }
            drop(ui);
            render(&p);
        });
        rect.overlay.add_controller(gesture);
    }

    rect.overlay
}

/// icon, name/status column, battery indicator.
fn card_main_row(device: &BtDevice, is_expanded: bool) -> Box {
    let row = Box::new(Orientation::Horizontal, 12);
    row.set_height_request(32);

    let icon = Label::new(Some(device_icon(&device.icon)));
    icon.add_css_class("phosphor-icon");
    icon.add_css_class("bt-item-icon");
    if device.connected {
        icon.add_css_class("connected");
    }
    icon.set_halign(gtk4::Align::Center);
    icon.set_valign(gtk4::Align::Center);
    row.append(&icon);

    let details = Box::new(Orientation::Vertical, 0);
    details.set_hexpand(true);
    let name = Label::new(Some(if device.name.is_empty() {
        "Unknown device"
    } else {
        &device.name
    }));
    name.add_css_class("bt-item-name");
    name.set_halign(gtk4::Align::Start);
    name.set_xalign(0.0);
    name.set_ellipsize(pango::EllipsizeMode::End);
    name.set_max_width_chars(18);
    details.append(&name);

    // Status line visible when connected/paired/expanded
    // expanded` — hidden for an unpaired device while collapsed).
    let status = Label::new(Some(&device_status_text(device)));
    status.add_css_class("bt-item-subtitle");
    status.set_halign(gtk4::Align::Start);
    status.set_xalign(0.0);
    status.set_ellipsize(pango::EllipsizeMode::End);
    status.set_max_width_chars(20);
    status.set_visible(device.connected || device.paired || is_expanded);
    details.append(&status);
    row.append(&details);

    if device.battery_available {
        let battery = Label::new(Some(battery_icon(device.battery)));
        battery.add_css_class("phosphor-icon");
        battery.add_css_class("bt-battery");
        battery.add_css_class(battery_color_key(device.battery));
        battery.set_halign(gtk4::Align::Center);
        battery.set_valign(gtk4::Align::Center);
        row.append(&battery);
    }
    row
}

/// percentage suffix.
fn device_status_text(device: &BtDevice) -> String {
    let mut text = crate::shell::i18n::t(status_text_key(device.connected, device.paired));
    if device.battery_available {
        text.push_str(" - ");
        text.push_str(&device.battery.to_string());
        text.push('%');
    }
    text
}

/// only) + connect/disconnect action row.
fn card_expanded_content(
    p: &Rc<PanelHandles>,
    device: &BtDevice,
    expanded: &HashSet<String>,
) -> Revealer {
    let box_row = Box::new(Orientation::Horizontal, 8);
    box_row.set_margin_top(8);

    if device.paired {
        let forget = gtk4::Button::with_label(&crate::shell::i18n::t("bluetooth.forget"));
        forget.add_css_class("bt-item-forget");
        forget.set_size_request(80, 32);
        {
            let p = Rc::clone(p);
            let address = device.address.clone();
            forget.connect_clicked(move |_| forget_device(&p, &address));
        }
        box_row.append(&forget);
    }

    let spacer = Box::new(Orientation::Horizontal, 0);
    spacer.set_hexpand(true);
    box_row.append(&spacer);

    let action = gtk4::Button::with_label(&crate::shell::i18n::t(if device.connected {
        "bluetooth.disconnect"
    } else {
        "bluetooth.connect"
    }));
    action.add_css_class("bt-item-action");
    action.add_css_class(if device.connected {
        "disconnect"
    } else {
        "connect"
    });
    action.set_size_request(100, 32);
    {
        let p = Rc::clone(p);
        let address = device.address.clone();
        let connected = device.connected;
        let device = device.clone();
        action.connect_clicked(move |_| {
            if connected {
                disconnect_device(&p, &address);
            } else {
                connect_device(&p, &device);
            }
        });
    }
    box_row.append(&action);

    let revealer = Revealer::new();
    revealer.set_transition_type(gtk4::RevealerTransitionType::SlideDown);
    revealer.set_transition_duration(Motion::load().duration(1.0));
    revealer.set_reveal_child(expanded.contains(&device.address));
    revealer.set_child(Some(&box_row));
    revealer
}

/// settings; `QuickControls` overrides it with the loader width).
pub fn build_bluetooth_panel(max_content_width: i32) -> Box {
    let root = Box::new(Orientation::Vertical, 0);
    root.set_hexpand(true);
    root.set_vexpand(true);
    root.set_overflow(gtk4::Overflow::Hidden);

    let ui: Rc<RefCell<BtUi>> = Rc::new(RefCell::new(BtUi::default()));

    let titlebar = Box::new(Orientation::Horizontal, 6);
    // Fills `contentWidth` (capped by scroller); not a fixed 480 min (which
    // would force the settings Stack wide and clip right-edge controls).
    titlebar.set_size_request(-1, -1);
    titlebar.set_hexpand(true);

    let title = Label::new(Some(&crate::shell::i18n::t("settings.bluetooth")));
    title.add_css_class("bt-panel-title");
    title.set_halign(gtk4::Align::Start);
    title.set_xalign(0.0);
    title.set_ellipsize(pango::EllipsizeMode::End);
    title.set_max_width_chars(14);
    titlebar.append(&title);

    let spacer = Box::new(Orientation::Horizontal, 0);
    spacer.set_hexpand(true);
    titlebar.append(&spacer);

    let handles_cell: Rc<RefCell<Option<Rc<PanelHandles>>>> = Rc::new(RefCell::new(None));

    // `blueman-manager`, mirroring the pavucontrol precedent).
    // Action 1: native Bluetooth & audio codec manager popout (zero external tools).
    let manager = ActionButton::new(
        icons::POP_OPEN,
        "bluetooth.open_manager",
        Rc::new(|| {
            crate::surfaces::bluetooth::popout::open();
        }),
    );
    titlebar.append(&manager.rect.overlay);

    // adapter is on, toggles discovery + refreshes devices).
    let scan = {
        let cell = Rc::clone(&handles_cell);
        ActionButton::new(
            icons::SYNC,
            "bluetooth.scan",
            Rc::new(move || {
                if let Some(h) = cell.borrow().as_ref() {
                    if h.ui.borrow().discovering {
                        stop_discovery(h);
                    } else {
                        start_discovery(h);
                    }
                }
            }),
        )
    };
    titlebar.append(&scan.rect.overlay);

    let toggle = ToggleSwitch::new();
    {
        let cell = Rc::clone(&handles_cell);
        let cb: Rc<dyn Fn(bool)> = Rc::new(move |checked| {
            if let Some(h) = cell.borrow().as_ref() {
                set_powered(h, checked);
            }
        });
        *toggle.on_change.borrow_mut() = Some(cb);
    }
    titlebar.append(&toggle.area);

    let scroller = ScrolledWindow::new();
    scroller.set_policy(gtk4::PolicyType::Never, gtk4::PolicyType::Automatic);
    scroller.set_propagate_natural_width(false);
    scroller.set_hexpand(true);
    scroller.set_vexpand(true);
    scroller.set_max_content_width(max_content_width);
    scroller.set_min_content_width(max_content_width.min(248));
    let list = Box::new(Orientation::Vertical, 4);
    list.set_hexpand(true);
    list.set_vexpand(true);
    // titlebar, so it scrolls with the device list instead of being pinned, and
    // it is capped/centered by the same `contentWidth` as the delegates. The
    // header slot height is `titlebar.height + 8` (:52). `render()` only manages
    // `list`, so the titlebar stays a permanent sibling (header) inside the
    // scroller and is never cleared.
    let header = Box::new(Orientation::Vertical, 0);
    header.set_hexpand(true);
    header.set_vexpand(true);
    header.set_halign(if max_content_width >= 400 {
        gtk4::Align::Center
    } else {
        gtk4::Align::Fill
    });
    if max_content_width >= 400 {
        header.set_size_request(max_content_width, -1);
    }
    titlebar.set_margin_bottom(8);
    header.append(&titlebar);
    header.append(&list);
    scroller.set_child(Some(&header));
    root.append(&scroller);

    let handles = Rc::new(PanelHandles {
        ui,
        list: list.clone(),
        toggle: Rc::clone(&toggle),
        scan: Rc::clone(&scan),
        poll: Rc::new(RefCell::new(None)),
        scan_stop: Rc::new(RefCell::new(None)),
    });
    *handles_cell.borrow_mut() = Some(Rc::clone(&handles));

    let bt_sub = {
        let p_weak = Rc::downgrade(&handles);
        Rc::new(RefCell::new(Some(crate::shell::backend::add_subscription(
            vec!["bluetooth".to_string()],
            move |svc, data| {
                if svc != "bluetooth.state" {
                    return;
                }
                if let Some(p) = p_weak.upgrade() {
                    if p.ui.borrow().updating {
                        return;
                    }
                    apply_state(&mut p.ui.borrow_mut(), &data);
                    render(&p);
                }
            },
        ))))
    };
    {
        let cell = Rc::clone(&handles_cell);
        let sub_cell = Rc::clone(&bt_sub);
        root.connect_destroy(move |_widget| {
            *sub_cell.borrow_mut() = None;
            if let Some(h) = cell.borrow().as_ref() {
                if let Some(id) = h.poll.borrow_mut().take() {
                    id.remove();
                }
                if let Some(id) = h.scan_stop.borrow_mut().take() {
                    id.remove();
                }
                crate::shell::backend::async_call(
                    "bluetooth.scan",
                    serde_json::json!({ "enabled": false }),
                    |_| {},
                );
            }
            cell.borrow_mut().take();
        });
    }

    {
        let p_weak = Rc::downgrade(&handles);
        glib::timeout_add_local_once(Duration::from_millis(300), move || {
            if let Some(p) = p_weak.upgrade() {
                fetch_status(&p);
            }
        });
    }

    render(&handles);
    root
}

#[cfg(test)]
#[path = "../../../test/surfaces/bluetooth/panel/tests.rs"]
mod tests;
