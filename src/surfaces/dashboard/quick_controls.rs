//! toggles de Wi-Fi/BT/nightlight, parseo de eventos del servicio y
//! cambios de comportamiento.
use super::*;
/// Mutual exclusion between Calendar and the expanded QuickControls panel
/// (Wi-Fi = 0, Bluetooth = 1, none = -1): expanding either panel cleanly
/// replaces the Calendar block without stacking or deforming the Dashboard.
pub fn qc_panel_visibility(active_panel: i8) -> (bool, bool) {
    let show_panel = active_panel == 0 || active_panel == 1;
    (!show_panel, show_panel)
}

pub fn quick_toggle_spec(index: usize) -> Option<(&'static str, &'static str)> {
    match index {
        2 => Some(("nightlight.toggle", "active")),
        3 => Some(("caffeine.toggle", "inhibit")),
        4 => Some(("gamemode.toggle", "enabled")),
        5 => Some(("ai-mode.toggle", "enabled")),
        _ => None,
    }
}

pub fn parse_service_bool_event(
    service: &str,
    expected_service: &str,
    field: &str,
    data: &serde_json::Value,
) -> Option<bool> {
    if service != expected_service {
        return None;
    }
    Some(data.get(field).and_then(serde_json::Value::as_bool) == Some(true))
}

pub fn parse_rpc_bool_field(result: &serde_json::Value, field: &str) -> Option<bool> {
    result.get(field).and_then(serde_json::Value::as_bool)
}

pub fn qc_variant(active: bool, hover: bool) -> &'static str {
    match (active, hover) {
        (true, true) => "primaryfocus",
        (true, false) => "primary",
        (false, true) => "focus",
        (false, false) => "pane",
    }
}

pub fn qc_wifi_icon(enabled: bool, connected: bool, strength: u64) -> &'static str {
    if !enabled {
        return icons::WIFI_OFF;
    }
    if strength == 0 && !connected || strength < 25 {
        icons::WIFI_NONE
    } else if strength < 50 {
        icons::WIFI_LOW
    } else if strength < 75 {
        icons::WIFI_MEDIUM
    } else {
        icons::WIFI_HIGH
    }
}

pub fn qc_bt_icon(enabled: bool, connected: bool) -> &'static str {
    if !enabled {
        icons::BLUETOOTH_OFF
    } else if connected {
        icons::BLUETOOTH_CONNECTED
    } else {
        icons::BLUETOOTH
    }
}

/// Extracts (enabled, connected, strength, name) from a `network.status`
/// payload (`network.rs:108-115`; the `network.state` broadcast reuses the
/// same builder, so both feed this parser).
pub fn qc_network_fields(status: &serde_json::Value) -> (bool, bool, u64, String) {
    let enabled = status
        .get("wifi_enabled")
        .and_then(serde_json::Value::as_bool)
        .unwrap_or(false);
    let connected = status
        .get("wifi_status")
        .and_then(serde_json::Value::as_str)
        == Some("connected");
    let strength = status
        .get("strength")
        .and_then(serde_json::Value::as_u64)
        .unwrap_or(0);
    let name = status
        .get("network_name")
        .and_then(serde_json::Value::as_str)
        .unwrap_or("")
        .to_string();
    (enabled, connected, strength, name)
}

/// Shared quick-controls state (the `NetworkService` + `BluetoothService`
/// properties read by the six `ControlButton`s; night/caffeine/game/AI se
/// sincronizan por sus propios appliers).
#[derive(Default)]
pub struct QcStates {
    pub wifi_enabled: bool,
    pub wifi_connected: bool,
    pub wifi_strength: u64,
    pub wifi_name: String,
    pub bt_enabled: bool,
    pub bt_connected: bool,
}

/// Shared callback slot type (`onClicked` / `onRightClicked` /
/// `onPressAndHold` handlers wired after construction).
pub type QcHandler = Rc<RefCell<Option<Rc<dyn Fn()>>>>;

/// pane/focus/primary/primaryfocus variants, left/right click and 1000 ms
/// press-and-hold.
pub struct QuickControl {
    pub rect: crate::components::StyledRect,
    pub area: DrawingArea,
    pub active: Rc<Cell<bool>>,
    pub hover: Rc<Cell<bool>>,
    pub glyph: Rc<RefCell<String>>,
    pub icon_hex: Rc<RefCell<String>>,
    pub tooltip: Rc<RefCell<String>>,
    pub click: QcHandler,
    pub right: QcHandler,
    pub long: QcHandler,
}

/// Pure M3 Expressive radius helper for 48x48 QuickControl buttons:
/// - Square presets (`base_radius <= 0.01`, e.g. Dotsquared) stay square (0.0).
/// - Rounded presets morph between squircle (`base_radius`, active) and
///   perfect circle (`24.0`, inactive).
pub fn quick_control_target_radius(active: bool, base_radius: f64) -> f64 {
    if base_radius <= 0.01 {
        0.0
    } else if active {
        base_radius
    } else {
        24.0
    }
}

impl QuickControl {
    /// Syncs variant, radius, icon color, tooltip and glyph
    pub fn sync(&self) {
        let active = self.active.get();
        self.rect.set_variant(qc_variant(active, self.hover.get()));
        let base_r = crate::theme::styling_radius(0);
        self.rect
            .set_radius(quick_control_target_radius(active, base_r));
        *self.icon_hex.borrow_mut() = self.rect.item_color();
        self.area
            .set_tooltip_text(Some(self.tooltip.borrow().as_str()));
        self.area.queue_draw();
    }

    pub fn set_click(&self, f: Rc<dyn Fn()>) {
        *self.click.borrow_mut() = Some(f);
    }

    /// `onRightClicked` handler.
    pub fn set_right(&self, f: Rc<dyn Fn()>) {
        *self.right.borrow_mut() = Some(f);
    }

    pub fn set_long(&self, f: Rc<dyn Fn()>) {
        *self.long.borrow_mut() = Some(f);
    }
}

/// `set_click` / `set_right` / `set_long` after construction.
pub fn control_button(glyph: &str, tooltip: &str) -> Rc<QuickControl> {
    let rect = crate::components::StyledRect::new("pane");
    rect.overlay.set_size_request(48, 48);
    let ctrl = Rc::new(QuickControl {
        rect,
        area: DrawingArea::new(),
        active: Rc::new(Cell::new(false)),
        hover: Rc::new(Cell::new(false)),
        glyph: Rc::new(RefCell::new(glyph.to_string())),
        icon_hex: Rc::new(RefCell::new(String::new())),
        tooltip: Rc::new(RefCell::new(tooltip.to_string())),
        click: Rc::new(RefCell::new(None)),
        right: Rc::new(RefCell::new(None)),
        long: Rc::new(RefCell::new(None)),
    });
    {
        let glyph = Rc::clone(&ctrl.glyph);
        let rect = ctrl.rect.clone();
        let active_ref = Rc::clone(&ctrl.active);
        let last_epoch = Cell::new(crate::theme::current_theme_epoch());
        ctrl.area.set_content_width(48);
        ctrl.area.set_content_height(48);
        ctrl.area.set_can_target(true);
        ctrl.area.set_cursor_from_name(Some("pointer"));
        ctrl.area.set_draw_func(move |_, cr, w, h| {
            let cur_epoch = crate::theme::current_theme_epoch();
            if last_epoch.get() != cur_epoch {
                last_epoch.set(cur_epoch);
                let target_r =
                    quick_control_target_radius(active_ref.get(), crate::theme::styling_radius(0));
                rect.set_radius(target_r);
            }
            let hex = rect.item_color();
            let rgb = parse_hex_rgb(&hex);
            crate::components::draw_phosphor_icon(
                cr,
                f64::from(w) / 2.0,
                f64::from(h) / 2.0,
                &glyph.borrow(),
                26.0,
                0.0,
                1.0,
                rgb,
            );
        });
    }
    ctrl.rect.set_child(&ctrl.area);
    // Sync initial shape/radius immediately (and again on map) so buttons never
    // appear square before the first hover event.
    ctrl.sync();
    {
        let ctrl_map = Rc::clone(&ctrl);
        ctrl.rect.overlay.connect_map(move |_| {
            ctrl_map.sync();
        });
    }
    {
        let motion = gtk4::EventControllerMotion::new();
        {
            let hover = Rc::clone(&ctrl.hover);
            let ctrl_c = Rc::clone(&ctrl);
            motion.connect_enter(move |_, _, _| {
                hover.set(true);
                ctrl_c.sync();
            });
        }
        {
            let hover = Rc::clone(&ctrl.hover);
            let ctrl_c = Rc::clone(&ctrl);
            motion.connect_leave(move |_| {
                hover.set(false);
                ctrl_c.sync();
            });
        }
        ctrl.rect.overlay.add_controller(motion);
    }
    {
        let gesture = gtk4::GestureClick::new();
        let timer: Rc<RefCell<Option<glib::SourceId>>> = Rc::new(RefCell::new(None));
        let long_fired = Rc::new(Cell::new(false));
        {
            let timer_c = Rc::clone(&timer);
            let fired = Rc::clone(&long_fired);
            let ctrl_c = Rc::clone(&ctrl);
            gesture.connect_pressed(move |_, _, _, _| {
                fired.set(false);
                let fired_t = Rc::clone(&fired);
                let ctrl_t = Rc::clone(&ctrl_c);
                let timer_t = Rc::clone(&timer_c);
                let id = glib::timeout_add_local_once(Duration::from_millis(1000), move || {
                    *timer_t.borrow_mut() = None;
                    fired_t.set(true);
                    if let Some(f) = ctrl_t.long.borrow().as_ref() {
                        f();
                    }
                });
                *timer_c.borrow_mut() = Some(id);
            });
        }
        {
            let timer_c = Rc::clone(&timer);
            let fired = Rc::clone(&long_fired);
            let ctrl_c = Rc::clone(&ctrl);
            gesture.connect_released(move |g, _, _, _| {
                if let Some(id) = timer_c.borrow_mut().take() {
                    id.remove();
                }
                if fired.get() {
                    return;
                }
                if g.current_button() == gdk::BUTTON_SECONDARY {
                    if let Some(f) = ctrl_c.right.borrow().as_ref() {
                        f();
                    }
                } else if let Some(f) = ctrl_c.click.borrow().as_ref() {
                    f();
                }
            });
        }
        ctrl.rect.overlay.add_controller(gesture);
    }
    ctrl.sync();
    ctrl
}

/// Applies a boolean state to a night/caffeine/game-mode control: active
pub fn quick_toggle_applier(
    ctrl: &Rc<QuickControl>,
    on_key: &'static str,
    off_key: &'static str,
    extra: Option<fn(bool)>,
) -> Rc<dyn Fn(bool)> {
    let ctrl = Rc::clone(ctrl);
    Rc::new(move |active: bool| {
        ctrl.active.set(active);
        *ctrl.tooltip.borrow_mut() = crate::shell::i18n::t(if active { on_key } else { off_key });
        if let Some(hook) = extra {
            hook(active);
        }
        ctrl.sync();
    })
}

/// `onClicked` for a quick toggle: optimistic flip + server confirmation
pub fn quick_toggle_click(
    index: usize,
    ctrl: &Rc<QuickControl>,
    applier: &Rc<dyn Fn(bool)>,
) -> Rc<dyn Fn()> {
    let ctrl = Rc::clone(ctrl);
    let applier = Rc::clone(applier);
    Rc::new(move || {
        let Some((method, field)) = quick_toggle_spec(index) else {
            return;
        };
        applier(!ctrl.active.get());
        let applier_c = Rc::clone(&applier);
        crate::shell::backend::async_call(method, serde_json::json!({}), move |result| {
            if let Some(active) = result
                .ok()
                .and_then(|state| parse_rpc_bool_field(&state, field))
            {
                applier_c(active);
            }
        });
    })
}

/// Initial fetch + live broadcast binding for a boolean quick state
/// (night light / caffeine / game mode clients). The subscription handle is
/// kept alive by the control and released on destroy.
pub fn bind_quick_state(
    ctrl: &Rc<QuickControl>,
    get_method: &'static str,
    topic: &'static str,
    event_service: &'static str,
    field: &'static str,
    apply: Rc<dyn Fn(bool)>,
) {
    let init_apply = Rc::clone(&apply);
    crate::shell::backend::async_call(get_method, serde_json::json!({}), move |result| {
        if let Some(active) = result
            .ok()
            .and_then(|state| parse_rpc_bool_field(&state, field))
        {
            init_apply(active);
        }
    });
    let sub_apply = Rc::clone(&apply);
    let handle =
        crate::shell::backend::add_subscription(vec![topic.to_string()], move |svc, data| {
            if let Some(active) = parse_service_bool_event(&svc, event_service, field, &data) {
                sub_apply(active);
            }
        });
    let holder = Rc::new(RefCell::new(Some(handle)));
    ctrl.rect.overlay.connect_destroy(move |_| {
        holder.borrow_mut().take();
    });
}
