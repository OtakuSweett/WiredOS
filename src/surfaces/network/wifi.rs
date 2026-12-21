//! action buttons, enable toggle).
//!
//! Backend: daemon RPC `network.status` / `network.networks` /
//! `network.enable` / `network.connect` / `network.disconnect` /
//! `network.portal` over the existing `crate::backend` bridge (`nmrs` on the
//! daemon side; no third-party CLI in the shell runtime). The only external
//! app is `nm-connection-editor`, user-initiated from the titlebar
//! precedent in the mixer panel.

use crate::shared::network::WifiAccessPoint;
use crate::shell::animation::{AnimTrack, EasingCurve, Motion};
use crate::shell::icons;
use crate::theme::{ThemePalette, parse_hex_rgb, styling_radius};
use gtk4::gdk;
use gtk4::glib;
use gtk4::pango;
use gtk4::prelude::*;
use gtk4::{Box, DrawingArea, Entry, Label, Orientation, Revealer, ScrolledWindow};
use std::cell::{Cell, RefCell};
use std::collections::HashSet;
use std::rc::Rc;
use std::time::Duration;

/// returns `wifiNone` for everything `<= 30` (no `wifiOff` branch; that only
/// exists in `NetworkService.wifiIconForStrength`).
pub fn item_signal_icon(strength: u64) -> &'static str {
    if strength > 80 {
        icons::WIFI_HIGH
    } else if strength > 55 {
        icons::WIFI_MEDIUM
    } else if strength > 30 {
        icons::WIFI_LOW
    } else {
        icons::WIFI_NONE
    }
}

/// then descending strength.
pub fn sort_friendly(networks: &mut [WifiAccessPoint]) {
    networks.sort_by(|a, b| {
        b.active
            .cmp(&a.active)
            .then_with(|| b.strength.cmp(&a.strength))
    });
}

pub fn status_text_key(connecting: bool, status: &str) -> &'static str {
    if connecting {
        "wifi.connecting"
    } else if status == "limited" {
        "wifi.limited"
    } else {
        ""
    }
}

pub fn empty_state_key(enabled: bool) -> &'static str {
    if enabled {
        "wifi.no_networks"
    } else {
        "wifi.disabled"
    }
}

pub fn network_subtitle_key(active: bool, secure: bool) -> &'static str {
    if active {
        "wifi.connected"
    } else if secure {
        "wifi.secured"
    } else {
        "wifi.open"
    }
}

/// Shared panel state — the Rust counterpart of the `NetworkService`
#[derive(Default)]
struct WifiUi {
    /// `NetworkService.wifiEnabled`
    enabled: bool,
    /// `NetworkService.wifiStatus` ("disabled"/"connected"/"connecting"/
    /// "disconnected"; "limited" reserved for captive-portal detection)
    status: String,
    /// `NetworkService.isUpdating`
    updating: bool,
    /// Sorted `NetworkService.friendlyWifiNetworks`
    networks: Vec<WifiAccessPoint>,
    /// Per-SSID `WifiAccessPoint.askingPassword`
    asking: HashSet<String>,
    /// `syncNetworks` refreshes, so expansion survives list updates.
    expanded: HashSet<String>,
}

/// Long-lived handles shared by the render function and every async callback.
struct PanelHandles {
    ui: Rc<RefCell<WifiUi>>,
    list: Box,
    status_label: Label,
    toggle: Rc<ToggleSwitch>,
    portal: Rc<ActionButton>,
    rescan: Rc<ActionButton>,
}

/// variant, `radius(-4)`, 14px icon; colour `overprimary` while loading /
/// `overBackground` when enabled / `outline` when disabled; infinite 360°
/// rotation (1000ms per turn) while loading; `StyledToolTip` on hover.
/// Shared with `bluetooth/panel.rs` (`BluetoothPanel` titlebar actions).
pub(crate) struct ActionButton {
    pub(crate) rect: crate::components::StyledRect,
    area: DrawingArea,
    pub(crate) enabled: Rc<Cell<bool>>,
    pub(crate) loading: Rc<Cell<bool>>,
    angle: Rc<Cell<f64>>,
    tick: Rc<RefCell<Option<glib::SourceId>>>,
}

impl ActionButton {
    pub(crate) fn new(icon: &str, tooltip: &str, on_click: Rc<dyn Fn()>) -> Rc<Self> {
        let rect = crate::components::StyledRect::new("common");
        rect.overlay.set_size_request(28, 28);
        rect.set_radius(14.0);
        let area = DrawingArea::new();
        area.set_content_width(28);
        area.set_content_height(28);
        area.set_tooltip_text(Some(&crate::shell::i18n::t(tooltip)));
        let glyph = icon.to_string();
        let enabled = Rc::new(Cell::new(true));
        let loading = Rc::new(Cell::new(false));
        let angle = Rc::new(Cell::new(0.0f64));
        {
            let g = glyph.clone();
            let en = Rc::clone(&enabled);
            let lo = Rc::clone(&loading);
            let ang = Rc::clone(&angle);
            area.set_draw_func(move |_widget, cairo_ctx, width, height| {
                let pal = ThemePalette::load();
                let hex = if lo.get() {
                    pal.sr_item("overprimary")
                } else if en.get() {
                    pal.over_background.clone()
                } else {
                    pal.outline.clone()
                };
                let rgb = parse_hex_rgb(&hex);
                crate::components::draw_phosphor_icon(
                    cairo_ctx,
                    f64::from(width) / 2.0,
                    f64::from(height) / 2.0,
                    &g,
                    14.0,
                    ang.get(),
                    1.0,
                    rgb,
                );
            });
        }
        rect.set_child(&area);
        {
            let rect_c = rect.clone();
            let hover = Rc::new(Cell::new(false));
            let sync: Rc<dyn Fn()> = {
                let hover_c = Rc::clone(&hover);
                Rc::new(move || {
                    rect_c.set_variant(if hover_c.get() { "focus" } else { "common" });
                    rect_c.set_radius(14.0);
                })
            };
            add_motion_hover(&rect, &hover, &sync);
        }
        {
            let gesture = gtk4::GestureClick::new();
            gesture.connect_released(move |g, _, _, _| {
                if g.current_button() == gdk::BUTTON_PRIMARY {
                    on_click();
                }
            });
            rect.overlay.add_controller(gesture);
        }
        Rc::new(Self {
            rect,
            area,
            enabled,
            loading,
            angle,
            tick: Rc::new(RefCell::new(None)),
        })
    }

    /// `RotationAnimation` (running only while `isLoading`).
    pub(crate) fn sync(&self) {
        let enabled = self.enabled.get();
        let loading = self.loading.get();
        self.rect.overlay.set_sensitive(enabled && !loading);
        if loading {
            self.start_tick();
        } else {
            self.stop_tick();
        }
        self.area.queue_draw();
    }

    /// 16ms tick advancing the glyph 360°/1000ms; stops itself when the
    /// button is no longer loading (0 Hz at rest).
    fn start_tick(&self) {
        if self.tick.borrow().is_some() {
            return;
        }
        let angle = Rc::clone(&self.angle);
        let area = self.area.clone();
        let loading = Rc::clone(&self.loading);
        let tick = Rc::clone(&self.tick);
        let id = glib::timeout_add_local(Duration::from_millis(16), move || {
            if !loading.get() {
                *tick.borrow_mut() = None;
                angle.set(0.0);
                area.queue_draw();
                return glib::ControlFlow::Break;
            }
            angle.set((angle.get() + 5.76) % 360.0);
            area.queue_draw();
            glib::ControlFlow::Continue
        });
        *self.tick.borrow_mut() = Some(id);
    }

    fn stop_tick(&self) {
        if let Some(id) = self.tick.borrow_mut().take() {
            id.remove();
        }
        self.angle.set(0.0);
    }
}

pub(crate) fn add_motion_hover(
    rect: &crate::components::StyledRect,
    hover: &Rc<Cell<bool>>,
    sync: &Rc<dyn Fn()>,
) {
    let motion = gtk4::EventControllerMotion::new();
    {
        let hover = Rc::clone(hover);
        let sync = Rc::clone(sync);
        motion.connect_enter(move |_, _, _| {
            hover.set(true);
            sync();
        });
    }
    {
        let hover = Rc::clone(hover);
        let sync = Rc::clone(sync);
        motion.connect_leave(move |_| {
            hover.set(false);
            sync();
        });
    }
    rect.overlay.add_controller(motion);
}

/// `overprimary` (checked) / `surfaceBright` (off) with matching 1px border,
/// 16×16 knob at `x = 2` (off) or `width - height - 2` (on) coloured
/// `background` (on) / `overSurfaceVariant` (off). Knob position animates
/// `animDuration/2` `OutCubic`; colours animate `animDuration/2` linear
/// (`Behavior on color`).
type ToggleCallback = Rc<dyn Fn(bool)>;

/// Shared with `bluetooth/panel.rs` (`BluetoothPanel` enable toggle).
pub(crate) struct ToggleSwitch {
    pub(crate) area: DrawingArea,
    pub(crate) checked: Rc<Cell<bool>>,
    pos: Rc<RefCell<AnimTrack>>,
    col: Rc<RefCell<AnimTrack>>,
    tick: Rc<RefCell<Option<glib::SourceId>>>,
    pub(crate) on_change: Rc<RefCell<Option<ToggleCallback>>>,
}

impl ToggleSwitch {
    pub(crate) fn new() -> Rc<Self> {
        let area = DrawingArea::new();
        area.set_content_width(40);
        area.set_content_height(20);
        area.set_cursor_from_name(Some("pointer"));
        let checked = Rc::new(Cell::new(false));
        let pos = Rc::new(RefCell::new(AnimTrack::new(0.0, EasingCurve::OutCubic)));
        let col = Rc::new(RefCell::new(AnimTrack::new(0.0, EasingCurve::Linear)));
        {
            let ps = Rc::clone(&pos);
            let cl = Rc::clone(&col);
            area.set_draw_func(move |_widget, cairo_ctx, width, height| {
                let pal = ThemePalette::load();
                let p = ps.borrow().current;
                let c = cl.borrow().current;
                let track = lerp_rgb(
                    parse_hex_rgb(&pal.surface_bright),
                    parse_hex_rgb(&pal.sr_item("overprimary")),
                    c,
                );
                // `outline` → `overprimary` with the checked state.
                let border = lerp_rgb(
                    parse_hex_rgb(&pal.outline),
                    parse_hex_rgb(&pal.sr_item("overprimary")),
                    c,
                );
                let knob = lerp_rgb(
                    parse_hex_rgb(&pal.over_surface_variant),
                    parse_hex_rgb(&pal.background),
                    c,
                );
                let wf = f64::from(width);
                let hf = f64::from(height);
                let radius = hf / 2.0;
                let _ = cairo_ctx.save();
                rounded_rect(cairo_ctx, 0.5, 0.5, wf - 1.0, hf - 1.0, radius);
                cairo_ctx.set_source_rgb(track.0, track.1, track.2);
                let _ = cairo_ctx.fill_preserve();
                cairo_ctx.set_line_width(1.0);
                cairo_ctx.set_source_rgb(border.0, border.1, border.2);
                let _ = cairo_ctx.stroke();
                let _ = cairo_ctx.restore();
                let knob_d = hf - 4.0;
                let knob_x = 2.0 + (wf - knob_d - 4.0) * p;
                let _ = cairo_ctx.save();
                cairo_ctx.arc(
                    knob_x + knob_d / 2.0,
                    hf / 2.0,
                    knob_d / 2.0,
                    0.0,
                    std::f64::consts::TAU,
                );
                cairo_ctx.set_source_rgb(knob.0, knob.1, knob.2);
                let _ = cairo_ctx.fill();
                let _ = cairo_ctx.restore();
            });
        }
        let switch = Rc::new(Self {
            area,
            checked,
            pos,
            col,
            tick: Rc::new(RefCell::new(None)),
            on_change: Rc::new(RefCell::new(None)),
        });
        {
            // The gesture holds STRONG refs to the shared parts (not a Weak to
            // the struct): `Rc<ToggleSwitch>` is often a local (e.g.
            // `compositor_panel::toggle_row`) and drops on return — a weak ref
            // made every later click a silent no-op (parity FAIL, fixed
            // 2026-12-10).
            let checked = Rc::clone(&switch.checked);
            let pos = Rc::clone(&switch.pos);
            let col = Rc::clone(&switch.col);
            let tick = Rc::clone(&switch.tick);
            let area = switch.area.clone();
            let on_change = Rc::clone(&switch.on_change);
            let gesture = gtk4::GestureClick::new();
            gesture.connect_released(move |g, _, _, _| {
                if g.current_button() != gdk::BUTTON_PRIMARY {
                    return;
                }
                let next = !checked.get();
                toggle_set_checked(&checked, &pos, &col, &tick, &area, next, true);
                let cb = on_change.borrow().clone();
                if let Some(cb) = cb {
                    cb(next);
                }
            });
            switch.area.add_controller(gesture);
        }
        switch
    }

    /// Sets the checked state; `animate` drives the two `animDuration/2`
    /// `Behavior`s.
    pub(crate) fn set_checked(&self, checked: bool, animate: bool) {
        toggle_set_checked(
            &self.checked,
            &self.pos,
            &self.col,
            &self.tick,
            &self.area,
            checked,
            animate,
        );
    }
}

/// State machine shared by [`ToggleSwitch`] and its click gesture, so the
/// gesture keeps working even when the owning `Rc<ToggleSwitch>` is dropped.
fn toggle_set_checked(
    checked: &Cell<bool>,
    pos: &Rc<RefCell<AnimTrack>>,
    col: &Rc<RefCell<AnimTrack>>,
    tick: &Rc<RefCell<Option<glib::SourceId>>>,
    area: &DrawingArea,
    next: bool,
    animate: bool,
) {
    if checked.get() == next {
        return;
    }
    checked.set(next);
    let target = if next { 1.0 } else { 0.0 };
    let dur = Motion::load().duration(0.5);
    let now = glib::monotonic_time();
    let mut p = pos.borrow_mut();
    let mut c = col.borrow_mut();
    let needs = if animate {
        let a = p.set_target(target, dur, now);
        let b = c.set_target(target, dur, now);
        a || b
    } else {
        p.current = target;
        p.active = false;
        c.current = target;
        c.active = false;
        false
    };
    drop(p);
    drop(c);
    if needs {
        toggle_start_tick(pos, col, tick, area);
    }
    area.queue_draw();
}

fn toggle_start_tick(
    pos: &Rc<RefCell<AnimTrack>>,
    col: &Rc<RefCell<AnimTrack>>,
    tick: &Rc<RefCell<Option<glib::SourceId>>>,
    area: &DrawingArea,
) {
    if tick.borrow().is_some() {
        return;
    }
    let pos = Rc::clone(pos);
    let col = Rc::clone(col);
    let area = area.clone();
    let tick_c = Rc::clone(tick);
    let id = glib::timeout_add_local(Duration::from_millis(16), move || {
        let now = glib::monotonic_time();
        let mut p = pos.borrow_mut();
        let mut c = col.borrow_mut();
        let running = p.advance(now) | c.advance(now);
        drop(p);
        drop(c);
        area.queue_draw();
        if !running {
            *tick_c.borrow_mut() = None;
            return glib::ControlFlow::Break;
        }
        glib::ControlFlow::Continue
    });
    *tick.borrow_mut() = Some(id);
}

pub(crate) fn lerp_rgb(from: (f64, f64, f64), to: (f64, f64, f64), amount: f64) -> (f64, f64, f64) {
    (
        from.0 + (to.0 - from.0) * amount,
        from.1 + (to.1 - from.1) * amount,
        from.2 + (to.2 - from.2) * amount,
    )
}

pub(crate) fn rounded_rect(cr: &gtk4::cairo::Context, x: f64, y: f64, w: f64, h: f64, radius: f64) {
    let radius = radius.min(w / 2.0).min(h / 2.0);
    cr.new_sub_path();
    cr.arc(
        x + w - radius,
        y + radius,
        radius,
        -std::f64::consts::FRAC_PI_2,
        0.0,
    );
    cr.arc(
        x + w - radius,
        y + h - radius,
        radius,
        0.0,
        std::f64::consts::FRAC_PI_2,
    );
    cr.arc(
        x + radius,
        y + h - radius,
        radius,
        std::f64::consts::FRAC_PI_2,
        std::f64::consts::PI,
    );
    cr.arc(
        x + radius,
        y + radius,
        radius,
        std::f64::consts::PI,
        1.5 * std::f64::consts::PI,
    );
    cr.close_path();
}

/// Applies a `network.status` / `network.state` payload (`NetworkService.applyState`,
/// limited fields the panel binds to).
fn apply_state(ui: &mut WifiUi, state: &serde_json::Value) {
    ui.enabled = state
        .get("wifi_enabled")
        .and_then(serde_json::Value::as_bool)
        .unwrap_or(false);
    ui.status = state
        .get("wifi_status")
        .and_then(serde_json::Value::as_str)
        .unwrap_or("disconnected")
        .to_string();
}

/// `NetworkService.connectToWifiNetwork` + `changePassword` +
/// `disconnectWifiNetwork` + `enableWifi` shared post-action refresh.
fn refresh_after_action(p: &Rc<PanelHandles>) {
    fetch_networks(p);
}

fn fetch_status(p: &Rc<PanelHandles>) {
    let p = Rc::clone(p);
    crate::shell::backend::async_call("network.status", serde_json::json!({}), move |result| {
        if let Ok(state) = result {
            apply_state(&mut p.ui.borrow_mut(), &state);
            render(&p);
        }
    });
}

/// `NetworkService.requestNetworks` — list refresh (the daemon throttles the
/// underlying NM scan to once per 10s, `network.rs:17`).
fn fetch_networks(p: &Rc<PanelHandles>) {
    let p = Rc::clone(p);
    crate::shell::backend::async_call("network.networks", serde_json::json!({}), move |result| {
        if let Ok(networks) = result {
            let mut parsed: Vec<WifiAccessPoint> = networks
                .as_array()
                .map(|arr| arr.iter().map(WifiAccessPoint::from_ipc_value).collect())
                .unwrap_or_default();
            sort_friendly(&mut parsed);
            p.ui.borrow_mut().networks = parsed;
            render(&p);
        }
    });
}

fn schedule_initial_scan(p: &Rc<PanelHandles>) {
    let p_weak = Rc::downgrade(p);
    glib::timeout_add_local_once(Duration::from_millis(300), move || {
        if let Some(p) = p_weak.upgrade() {
            fetch_status(&p);
            fetch_networks(&p);
        }
    });
}

/// `NetworkService.bindWatcher` — `network.state` subscription; ignored while
fn subscribe_state(p: &Rc<PanelHandles>) -> crate::shell::backend::SubscriptionHandle {
    let p_weak = Rc::downgrade(p);
    crate::shell::backend::add_subscription(vec!["network".to_string()], move |svc, data| {
        if svc != "network.state" {
            return;
        }
        let Some(p) = p_weak.upgrade() else {
            return;
        };
        if p.ui.borrow().updating {
            return;
        }
        apply_state(&mut p.ui.borrow_mut(), &data);
        render(&p);
    })
}

/// Explicit user-initiated Wi-Fi rescan: forces `network.rescan` and spins
/// the rescan action button while scanning.
fn rescan_networks(p: &Rc<PanelHandles>) {
    p.ui.borrow_mut().updating = true;
    render(p);
    let p = Rc::clone(p);
    crate::shell::backend::async_call("network.rescan", serde_json::json!({}), move |result| {
        if let Ok(networks) = result {
            let mut parsed: Vec<WifiAccessPoint> = networks
                .as_array()
                .map(|arr| arr.iter().map(WifiAccessPoint::from_ipc_value).collect())
                .unwrap_or_default();
            sort_friendly(&mut parsed);
            p.ui.borrow_mut().networks = parsed;
        }
        p.ui.borrow_mut().updating = false;
        render(&p);
    });
}

fn enable_wifi(p: &Rc<PanelHandles>, enabled: bool) {
    {
        let mut ui = p.ui.borrow_mut();
        ui.updating = true;
        ui.enabled = enabled;
        ui.status = if enabled {
            "disconnected".to_string()
        } else {
            "disabled".to_string()
        };
    }
    render(p);
    let p = Rc::clone(p);
    crate::shell::backend::async_call(
        "network.enable",
        serde_json::json!({ "enabled": enabled }),
        move |result| {
            if let Ok(state) = result {
                apply_state(&mut p.ui.borrow_mut(), &state);
            }
            p.ui.borrow_mut().updating = false;
            render(&p);
            if enabled {
                fetch_networks(&p);
            }
        },
    );
}

/// `NetworkService.connectToWifiNetwork` — connect without credentials; on
/// `need_password`/error the row starts asking for the password.
fn connect_network(p: &Rc<PanelHandles>, ssid: &str) {
    let ssid = ssid.to_string();
    p.ui.borrow_mut().updating = true;
    render(p);
    let p = Rc::clone(p);
    crate::shell::backend::async_call(
        "network.connect",
        serde_json::json!({ "ssid": ssid }),
        move |result| {
            let need_password = result
                .as_ref()
                .ok()
                .and_then(|value| value.get("need_password"))
                .and_then(serde_json::Value::as_bool)
                .unwrap_or(false);
            if result.is_err() || need_password {
                p.ui.borrow_mut().asking.insert(ssid.clone());
            }
            p.ui.borrow_mut().updating = false;
            refresh_after_action(&p);
        },
    );
}

/// `NetworkService.disconnectWifiNetwork`.
fn disconnect_network(p: &Rc<PanelHandles>, ssid: &str) {
    let ssid = ssid.to_string();
    p.ui.borrow_mut().updating = true;
    render(p);
    let p = Rc::clone(p);
    crate::shell::backend::async_call(
        "network.disconnect",
        serde_json::json!({ "ssid": ssid }),
        move |_result| {
            p.ui.borrow_mut().updating = false;
            refresh_after_action(&p);
        },
    );
}

/// `NetworkService.changePassword` — reconnect with the supplied PSK.
fn change_password(p: &Rc<PanelHandles>, ssid: &str, password: &str) {
    let ssid = ssid.to_string();
    let password = password.to_string();
    p.ui.borrow_mut().asking.remove(&ssid);
    p.ui.borrow_mut().updating = true;
    render(p);
    let p = Rc::clone(p);
    crate::shell::backend::async_call(
        "network.connect",
        serde_json::json!({ "ssid": ssid, "password": password }),
        move |_result| {
            p.ui.borrow_mut().updating = false;
            refresh_after_action(&p);
        },
    );
}

/// password-prompt state survive via the per-SSID sets.
fn render(p: &Rc<PanelHandles>) {
    let ui = p.ui.borrow();
    let connecting = ui.updating && ui.status == "connecting";
    let key = status_text_key(connecting, &ui.status);
    let status_text = crate::shell::i18n::t(key);
    p.status_label.set_text(&status_text);
    p.status_label.set_visible(!key.is_empty());
    if ui.status == "limited" {
        p.status_label.add_css_class("limited");
    } else {
        p.status_label.remove_css_class("limited");
    }
    // on the first render before any status arrived, animate afterwards
    p.toggle
        .set_checked(ui.status != "disabled", !ui.status.is_empty());
    p.portal.enabled.set(ui.status == "limited");
    p.rescan.enabled.set(ui.enabled);
    p.rescan.loading.set(ui.updating);
    p.portal.sync();
    p.rescan.sync();

    while let Some(child) = p.list.first_child() {
        p.list.remove(&child);
    }
    let networks = ui.networks.clone();
    let asking = ui.asking.clone();
    let expanded = ui.expanded.clone();
    drop(ui);
    if networks.is_empty() {
        let enabled = p.ui.borrow().enabled;
        let empty = Label::new(Some(&crate::shell::i18n::t(empty_state_key(enabled))));
        empty.add_css_class("wifi-panel-empty");
        empty.set_halign(gtk4::Align::Center);
        empty.set_valign(gtk4::Align::Center);
        empty.set_vexpand(true);
        p.list.append(&empty);
        return;
    }
    for ap in &networks {
        let card = build_card(p, ap, &asking, &expanded);
        p.list.append(&card.overlay);
    }
}

/// 24×24 + secure lock, name/status column, 5GHz badge.
fn card_main_row(ap: &WifiAccessPoint, ssid: &str, expanded: &HashSet<String>) -> Box {
    let active = ap.active;
    let secure = ap.is_secure();
    let row = Box::new(Orientation::Horizontal, 12);
    row.set_height_request(32);

    let signal_overlay = gtk4::Overlay::new();
    signal_overlay.set_size_request(24, 24);
    let signal = Label::new(Some(item_signal_icon(ap.strength)));
    signal.add_css_class("phosphor-icon");
    signal.add_css_class("wifi-item-signal");
    if active {
        signal.add_css_class("active");
    }
    signal.set_halign(gtk4::Align::Center);
    signal.set_valign(gtk4::Align::Center);
    signal_overlay.set_child(Some(&signal));
    if secure {
        let lock = Label::new(Some(icons::LOCK));
        lock.add_css_class("phosphor-icon");
        lock.add_css_class("wifi-item-lock");
        lock.set_halign(gtk4::Align::End);
        lock.set_valign(gtk4::Align::End);
        signal_overlay.add_overlay(&lock);
    }
    row.append(&signal_overlay);

    let details = Box::new(Orientation::Vertical, 0);
    details.set_hexpand(true);
    let name = Label::new(Some(if ssid.is_empty() { "Unknown" } else { ssid }));
    name.add_css_class("wifi-item-ssid");
    name.set_halign(gtk4::Align::Start);
    name.set_ellipsize(pango::EllipsizeMode::End);
    details.append(&name);

    let subtitle = Label::new(Some(&crate::shell::i18n::t(network_subtitle_key(
        active, secure,
    ))));
    subtitle.add_css_class("wifi-item-subtitle");
    subtitle.set_halign(gtk4::Align::Start);
    subtitle.set_ellipsize(pango::EllipsizeMode::End);
    let subtitle_revealer = Revealer::new();
    subtitle_revealer.set_transition_type(gtk4::RevealerTransitionType::Crossfade);
    subtitle_revealer.set_transition_duration(Motion::load().duration(0.5));
    subtitle_revealer.set_reveal_child(active || expanded.contains(ssid));
    subtitle_revealer.set_child(Some(&subtitle));
    details.append(&subtitle_revealer);
    row.append(&details);

    if ap.is_5ghz() {
        let badge_rect = crate::components::StyledRect::new("common");
        badge_rect.set_radius(styling_radius(-4));
        badge_rect.overlay.set_size_request(32, 18);
        let band = Label::new(Some(&crate::shell::i18n::t("wifi.band_5g")));
        band.add_css_class("wifi-band-text");
        band.set_halign(gtk4::Align::Center);
        band.set_valign(gtk4::Align::Center);
        badge_rect.overlay.add_overlay(&band);
        row.append(&badge_rect.overlay);
    }
    row
}

/// (`SearchInput` password mode) + connect/disconnect action row.
fn card_expanded_content(
    p: &Rc<PanelHandles>,
    ap: &WifiAccessPoint,
    ssid: &str,
    asking: &HashSet<String>,
    expanded: &HashSet<String>,
) -> Revealer {
    let active = ap.active;
    let expanded_box = Box::new(Orientation::Vertical, 8);
    expanded_box.set_margin_top(8);

    let password = Entry::new();
    password.add_css_class("wifi-password-entry");
    password.set_placeholder_text(Some(&crate::shell::i18n::t("wifi.password")));
    password.set_visibility(false);
    password.set_height_request(40);
    password.set_visible(asking.contains(ssid));
    {
        let p = Rc::clone(p);
        let ssid_c = ssid.to_string();
        password.connect_activate(move |entry| {
            let value = entry.text().to_string();
            if value.is_empty() {
                return;
            }
            entry.set_text("");
            change_password(&p, &ssid_c, &value);
        });
    }
    expanded_box.append(&password);

    let actions = Box::new(Orientation::Horizontal, 8);
    let spacer = Box::new(Orientation::Horizontal, 0);
    spacer.set_hexpand(true);
    actions.append(&spacer);
    let action = gtk4::Button::with_label(&crate::shell::i18n::t(if active {
        "wifi.disconnect"
    } else {
        "wifi.connect"
    }));
    action.add_css_class("wifi-item-action");
    action.add_css_class(if active { "disconnect" } else { "connect" });
    action.set_size_request(100, 32);
    {
        let p = Rc::clone(p);
        let ssid_c = ssid.to_string();
        action.connect_clicked(move |_| {
            if active {
                disconnect_network(&p, &ssid_c);
            } else {
                connect_network(&p, &ssid_c);
            }
        });
    }
    actions.append(&action);
    expanded_box.append(&actions);

    let revealer = Revealer::new();
    revealer.set_transition_type(gtk4::RevealerTransitionType::SlideDown);
    revealer.set_transition_duration(Motion::load().duration(1.0));
    revealer.set_reveal_child(expanded.contains(ssid));
    revealer.set_child(Some(&expanded_box));
    revealer
}

fn build_card(
    p: &Rc<PanelHandles>,
    ap: &WifiAccessPoint,
    asking: &HashSet<String>,
    expanded: &HashSet<String>,
) -> crate::components::StyledRect {
    let ssid = ap.ssid.clone();

    let rect = crate::components::StyledRect::new("common");
    rect.set_radius(styling_radius(4));
    // column; the scroller caps at `max_content_width` (no fixed 480 min,
    // which would force the settings Stack wide and clip right-edge controls).
    rect.overlay.set_hexpand(true);

    // the collapsed Revealer adds zero dead vertical space below the main row.
    let col = Box::new(Orientation::Vertical, 0);
    col.set_margin_start(12);
    col.set_margin_end(12);
    col.set_margin_top(8);
    col.set_margin_bottom(8);

    col.append(&card_main_row(ap, &ssid, expanded));
    col.append(&card_expanded_content(p, ap, &ssid, asking, expanded));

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

    // subtitle when expanded (`visible: active || expanded`).
    {
        let p = Rc::clone(p);
        let ssid_c = ssid.clone();
        let gesture = gtk4::GestureClick::new();
        gesture.connect_released(move |g, _, _, _| {
            if g.current_button() != gdk::BUTTON_PRIMARY {
                return;
            }
            let mut ui = p.ui.borrow_mut();
            let next = !ui.expanded.contains(&ssid_c);
            if next {
                ui.expanded.insert(ssid_c.clone());
            } else {
                ui.expanded.remove(&ssid_c);
            }
            drop(ui);
            render(&p);
        });
        rect.overlay.add_controller(gesture);
    }

    rect
}

/// `QuickControls` overrides it with the loader width).
pub fn build_wifi_panel(max_content_width: i32) -> Box {
    let root = Box::new(Orientation::Vertical, 0);
    root.set_hexpand(true);
    root.set_vexpand(true);

    let ui: Rc<RefCell<WifiUi>> = Rc::new(RefCell::new(WifiUi::default()));

    let titlebar = Box::new(Orientation::Horizontal, 8);
    // scroller), it is NOT a fixed 480 minimum. Forcing a 480 min here made
    // the settings `Stack` request 480 (max of all pages' natural widths),
    // overflowing the ~421px content area and clipping right-edge controls
    // (toggles). Fill + let the scroller cap at `max_content_width`.
    titlebar.set_size_request(-1, 36);
    titlebar.set_hexpand(true);

    let title = Label::new(Some(&crate::shell::i18n::t("wifi.title")));
    title.add_css_class("wifi-panel-title");
    titlebar.append(&title);

    let status_label = Label::new(None);
    status_label.add_css_class("wifi-panel-status");
    status_label.set_visible(false);
    titlebar.append(&status_label);

    let spacer = Box::new(Orientation::Horizontal, 0);
    spacer.set_hexpand(true);
    titlebar.append(&spacer);

    let handles_cell: Rc<RefCell<Option<Rc<PanelHandles>>>> = Rc::new(RefCell::new(None));

    // "limited" status → daemon opens https://nmcheck.gnome.org/).
    let portal = ActionButton::new(
        icons::GLOBE,
        "wifi.open_portal",
        Rc::new(|| {
            crate::shell::backend::async_call("network.portal", serde_json::json!({}), |_| {});
        }),
    );
    portal.rect.overlay.set_halign(gtk4::Align::Center);
    portal.rect.overlay.set_valign(gtk4::Align::Center);
    titlebar.append(&portal.rect.overlay);

    let settings_btn = ActionButton::new(
        icons::POP_OPEN,
        "wifi.network_settings",
        Rc::new(|| {
            crate::surfaces::network::network_popout::open();
        }),
    );
    settings_btn.rect.overlay.set_halign(gtk4::Align::Center);
    settings_btn.rect.overlay.set_valign(gtk4::Align::Center);
    titlebar.append(&settings_btn.rect.overlay);

    let rescan = {
        let cell = Rc::clone(&handles_cell);
        ActionButton::new(
            icons::SYNC,
            "wifi.rescan",
            Rc::new(move || {
                if let Some(h) = cell.borrow().as_ref() {
                    rescan_networks(h);
                }
            }),
        )
    };
    rescan.rect.overlay.set_halign(gtk4::Align::Center);
    rescan.rect.overlay.set_valign(gtk4::Align::Center);
    titlebar.append(&rescan.rect.overlay);

    let toggle = ToggleSwitch::new();
    {
        let cell = Rc::clone(&handles_cell);
        let cb: Rc<dyn Fn(bool)> = Rc::new(move |checked| {
            if let Some(h) = cell.borrow().as_ref() {
                enable_wifi(h, checked);
            }
        });
        *toggle.on_change.borrow_mut() = Some(cb);
    }
    toggle.area.set_halign(gtk4::Align::Center);
    toggle.area.set_valign(gtk4::Align::Center);
    titlebar.append(&toggle.area);

    let scroller = ScrolledWindow::new();
    scroller.set_policy(gtk4::PolicyType::Never, gtk4::PolicyType::Automatic);
    scroller.set_hexpand(true);
    scroller.set_vexpand(true);
    scroller.set_max_content_width(max_content_width);
    let list = Box::new(Orientation::Vertical, 4);
    // cards stretch to it (`WifiNetworkItem` width = contentWidth), so the
    // column expands inside the 480-capped scroller instead of keeping the
    // entries' natural width. Centering happens on the header (the scroller
    // child), not here: `halign: Center` would clamp the list to its
    // natural width and never reach `contentWidth`.
    list.set_hexpand(true);
    list.set_vexpand(true);
    // scrolls with the list, header slot height `titlebar.height + 8` (:44).
    // `render()` only manages `list`, so the titlebar stays a permanent
    // sibling (header) inside the scroller and is never cleared. Moving it
    // `width: root.contentWidth`) instead of stretching to the full panel.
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
    // (sección de red; solo lectura, consulta única `firewall.status`,
    // degrada a «no disponible» si firewalld no está en el bus).
    header.append(&crate::surfaces::network::firewall_panel::build_firewall_card().overlay);
    scroller.set_child(Some(&header));
    root.append(&scroller);

    let handles = Rc::new(PanelHandles {
        ui,
        list: list.clone(),
        status_label: status_label.clone(),
        toggle: Rc::clone(&toggle),
        portal: Rc::clone(&portal),
        rescan: Rc::clone(&rescan),
    });
    *handles_cell.borrow_mut() = Some(Rc::clone(&handles));

    // Keep the `network.state` subscription alive with the panel; stop it on
    // destroy (`NetworkService.bindWatcher`).
    let sub = subscribe_state(&handles);
    let sub_cell: Rc<RefCell<Option<crate::shell::backend::SubscriptionHandle>>> =
        Rc::new(RefCell::new(Some(sub)));
    {
        let cell = Rc::clone(&sub_cell);
        root.connect_destroy(move |_widget| {
            cell.borrow_mut().take();
        });
    }

    schedule_initial_scan(&handles);
    render(&handles);
    root
}

#[cfg(test)]
#[path = "../../../test/surfaces/network/wifi/tests.rs"]
mod tests;
