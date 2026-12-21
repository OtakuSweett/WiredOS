use crate::shell::config::WiredConfig;
use crate::shell::i18n;
use crate::shell::icons;
use crate::theme::{ThemePalette, parse_hex_rgb};
use gtk4::gdk;
use gtk4::glib;
use gtk4::prelude::*;
use gtk4::{
    Box, Button, DrawingArea, EventControllerKey, EventControllerMotion, Label, Orientation,
    Overlay,
};
use std::cell::{Cell, RefCell};
use std::f64::consts::FRAC_PI_2;
use std::rc::Rc;

const BUTTON: f64 = 48.0;
const SPACING: f64 = 8.0;

/// runs `Config.animDuration / 3` and the slow (follow) tracker the full
/// `Config.animDuration`, both `Easing.OutSine`. Returns the two durations in
/// microseconds (GLib `frame_time` is µs). A 0 duration (game mode /
/// `animDuration == 0`) disables the Behavior → instant jump.
fn highlight_durations_us() -> (f64, f64) {
    let m = crate::shell::animation::Motion::load();
    let fast = m.duration(1.0 / 3.0) as f64 * 1000.0;
    let slow = m.duration(1.0) as f64 * 1000.0;
    (fast, slow)
}

struct PowerItem {
    icon: &'static str,
    tooltip_key: &'static str,
    action: &'static str,
}

fn items() -> Vec<PowerItem> {
    vec![
        PowerItem {
            icon: icons::LOCK,
            tooltip_key: "powermenu.lock_session",
            action: "lock",
        },
        PowerItem {
            icon: icons::SUSPEND,
            tooltip_key: "powermenu.suspend",
            action: "suspend",
        },
        PowerItem {
            icon: icons::HIBERNATE,
            tooltip_key: "powermenu.hibernate",
            action: "hibernate",
        },
        PowerItem {
            icon: icons::LOGOUT,
            tooltip_key: "powermenu.exit_wiredos",
            action: "exit",
        },
        PowerItem {
            icon: icons::REBOOT,
            tooltip_key: "powermenu.reboot",
            action: "reboot",
        },
        PowerItem {
            icon: icons::SHUTDOWN,
            tooltip_key: "powermenu.power_off",
            action: "shutdown",
        },
    ]
}

fn hl_radius() -> f64 {
    let roundness = WiredConfig::qml_theme_integer("roundness", 16);
    if roundness > 0 {
        f64::from(roundness + 4)
    } else {
        0.0
    }
}

fn out_sine(t: f64) -> f64 {
    (t * FRAC_PI_2).sin()
}

struct Hl {
    x1: f64,
    x2: f64,
    from1: f64,
    from2: f64,
    to: f64,
    t0: i64,
    r#gen: u64,
    radius: f64,
    primary_rgb: (f64, f64, f64),
    fast_us: f64,
    slow_us: f64,
}

struct PowerState {
    items: Vec<PowerItem>,
    current: Cell<usize>,
    hl: Rc<RefCell<Hl>>,
    area: DrawingArea,
    buttons: Vec<Button>,
    labels: Vec<Label>,
}

thread_local! {
    static STATE: RefCell<Option<Rc<PowerState>>> = const { RefCell::new(None) };
}

pub struct PowerMenuSurface {
    pub window: gtk4::ApplicationWindow,
}

impl PowerState {
    fn apply_selection_classes(&self, cur: usize) {
        for (idx, lbl) in self.labels.iter().enumerate() {
            if idx == cur {
                lbl.add_css_class("sel");
            } else {
                lbl.remove_css_class("sel");
            }
        }
    }

    fn set_current(self: &Rc<Self>, idx: usize) {
        if idx >= self.items.len() || idx == self.current.get() {
            return;
        }
        self.current.set(idx);
        self.apply_selection_classes(idx);

        let target_x = idx as f64 * (BUTTON + SPACING);
        let (fast_us, slow_us) = highlight_durations_us();
        let r#gen = {
            let mut h = self.hl.borrow_mut();
            h.r#gen += 1;
            h.from1 = h.x1;
            h.from2 = h.x2;
            h.to = target_x;
            h.t0 = -1;
            h.fast_us = fast_us;
            h.slow_us = slow_us;
            // `animDuration == 0` (game mode): the Behavior is disabled and the
            // highlight jumps instantly to the target.
            if slow_us <= 0.0 {
                h.x1 = target_x;
                h.x2 = target_x;
            }
            h.r#gen
        };
        let weak = Rc::downgrade(self);
        self.area.add_tick_callback(move |_, clock| {
            let Some(me) = weak.upgrade() else {
                return glib::ControlFlow::Break;
            };
            let now = clock.frame_time();
            let mut h = me.hl.borrow_mut();
            if h.r#gen != r#gen {
                return glib::ControlFlow::Break;
            }
            let slow_us = h.slow_us;
            if slow_us <= 0.0 {
                return glib::ControlFlow::Break;
            }
            if h.t0 < 0 {
                h.t0 = now;
            }
            let el = (now - h.t0) as f64;
            let p1 = out_sine((el / h.fast_us).clamp(0.0, 1.0));
            let p2 = out_sine((el / slow_us).clamp(0.0, 1.0));
            h.x1 = h.from1 + (h.to - h.from1) * p1;
            h.x2 = h.from2 + (h.to - h.from2) * p2;
            drop(h);
            me.area.queue_draw();
            if el >= slow_us {
                glib::ControlFlow::Break
            } else {
                glib::ControlFlow::Continue
            }
        });
    }

    fn trigger(&self, idx: usize) {
        let Some(it) = self.items.get(idx) else {
            return;
        };
        let action = it.action;
        crate::surfaces::effects::morph::request_close();
        glib::timeout_add_local_once(std::time::Duration::from_millis(50), move || {
            crate::shell::backend::async_call(
                "power.action",
                serde_json::json!({ "action": action }),
                |_| {},
            );
        });
    }
}

impl PowerMenuSurface {
    pub fn new(app: &gtk4::Application) -> Self {
        let window = gtk4::ApplicationWindow::new(app);
        let palette = ThemePalette::load();
        let primary_rgb = parse_hex_rgb(&palette.primary);
        let list = items();
        let total_w = list.len() as f64 * BUTTON + (list.len().saturating_sub(1)) as f64 * SPACING;

        let hl = Rc::new(RefCell::new(Hl {
            x1: 0.0,
            x2: 0.0,
            from1: 0.0,
            from2: 0.0,
            to: 0.0,
            t0: -1,
            r#gen: 0,
            radius: hl_radius(),
            primary_rgb,
            fast_us: 0.0,
            slow_us: 0.0,
        }));

        let area = DrawingArea::new();
        area.set_size_request(total_w.ceil() as i32, BUTTON as i32);
        area.set_valign(gtk4::Align::Center);
        area.set_halign(gtk4::Align::Center);
        let hl_weak = Rc::downgrade(&hl);
        area.set_draw_func(move |_, cr, _w, h| {
            let Some(hl_rc) = hl_weak.upgrade() else {
                return;
            };
            let s = hl_rc.borrow();
            let x0 = s.x1.min(s.x2);
            let x1 = s.x1.max(s.x2) + BUTTON;
            let (w, hh) = (x1 - x0, h as f64);
            let r = s.radius.min(w / 2.0).min(hh / 2.0);
            cr.new_sub_path();
            cr.arc(x0 + w - r, r, r, -FRAC_PI_2, 0.0);
            cr.arc(x0 + w - r, hh - r, r, 0.0, FRAC_PI_2);
            cr.arc(x0 + r, hh - r, r, FRAC_PI_2, 2.0 * FRAC_PI_2);
            cr.arc(x0 + r, r, r, 2.0 * FRAC_PI_2, 3.0 * FRAC_PI_2);
            cr.close_path();
            cr.set_source_rgb(s.primary_rgb.0, s.primary_rgb.1, s.primary_rgb.2);
            let _ = cr.fill();
        });

        let row = Box::new(Orientation::Horizontal, SPACING as i32);
        row.set_halign(gtk4::Align::Center);
        row.set_valign(gtk4::Align::Center);
        let mut labels = Vec::new();
        let mut btns = Vec::new();
        for it in &list {
            let btn = Button::new();
            btn.add_css_class("qml-action-btn");
            btn.set_size_request(BUTTON as i32, BUTTON as i32);
            btn.set_halign(gtk4::Align::Center);
            btn.set_valign(gtk4::Align::Center);
            btn.set_focusable(false);
            btn.set_tooltip_text(Some(&i18n::t(it.tooltip_key)));
            let lbl = Label::new(Some(it.icon));
            lbl.add_css_class("qml-action-icon");
            lbl.set_size_request(BUTTON as i32, BUTTON as i32);
            lbl.set_halign(gtk4::Align::Center);
            lbl.set_valign(gtk4::Align::Center);
            lbl.set_xalign(0.5);
            lbl.set_yalign(0.5);
            btn.set_child(Some(&lbl));
            row.append(&btn);
            labels.push(lbl);
            btns.push(btn);
        }
        if let Some(l) = labels.first() {
            l.add_css_class("sel");
        }

        let state = Rc::new(PowerState {
            items: list,
            current: Cell::new(0),
            hl,
            area: area.clone(),
            buttons: btns.clone(),
            labels,
        });

        for (idx, btn) in btns.into_iter().enumerate() {
            let st_hover = Rc::downgrade(&state);
            let motion = EventControllerMotion::new();
            motion.connect_enter(move |_, _, _| {
                if let Some(st) = st_hover.upgrade() {
                    st.set_current(idx);
                }
            });
            btn.add_controller(motion);

            let st_click = Rc::downgrade(&state);
            btn.connect_clicked(move |_| {
                if let Some(st) = st_click.upgrade() {
                    st.trigger(idx);
                }
            });
        }

        let overlay = Overlay::new();
        overlay.set_valign(gtk4::Align::Center);
        overlay.set_vexpand(false);
        overlay.set_child(Some(&area));
        overlay.add_overlay(&row);
        overlay.set_measure_overlay(&row, true);

        let keys = EventControllerKey::new();
        keys.connect_key_pressed(|_, key, _, _| {
            if handle_key(key) {
                glib::Propagation::Stop
            } else {
                glib::Propagation::Proceed
            }
        });
        window.add_controller(keys);
        window.set_child(Some(&overlay));
        STATE.with(|s| *s.borrow_mut() = Some(state));
        Self { window }
    }
}

pub fn prepare() {
    let st = STATE.with(|s| s.borrow().clone());
    let Some(st) = st else { return };
    let palette = ThemePalette::load();
    st.current.set(0);
    st.apply_selection_classes(0);
    for (it, btn) in st.items.iter().zip(st.buttons.iter()) {
        btn.set_tooltip_text(Some(&i18n::t(it.tooltip_key)));
    }
    {
        let mut h = st.hl.borrow_mut();
        h.r#gen += 1;
        h.x1 = 0.0;
        h.x2 = 0.0;
        h.from1 = 0.0;
        h.from2 = 0.0;
        h.to = 0.0;
        h.t0 = -1;
        h.radius = hl_radius();
        h.primary_rgb = parse_hex_rgb(&palette.primary);
        let (fast_us, slow_us) = highlight_durations_us();
        h.fast_us = fast_us;
        h.slow_us = slow_us;
    }
    st.area.queue_draw();
}

pub fn handle_key(key: gdk::Key) -> bool {
    if key == gdk::Key::Escape {
        crate::surfaces::effects::morph::request_close();
        return true;
    }
    let st = STATE.with(|s| s.borrow().clone());
    let Some(st) = st else { return false };
    let cur = st.current.get();
    let n = st.items.len();
    match key {
        gdk::Key::Right | gdk::Key::Down => {
            st.set_current((cur + 1) % n);
            true
        }
        gdk::Key::Left | gdk::Key::Up => {
            st.set_current((cur + n - 1) % n);
            true
        }
        gdk::Key::Return | gdk::Key::KP_Enter | gdk::Key::space => {
            st.trigger(cur);
            true
        }
        _ => false,
    }
}

#[cfg(test)]
#[path = "../../../test/surfaces/menus/powermenu/tests.rs"]
mod tests;
