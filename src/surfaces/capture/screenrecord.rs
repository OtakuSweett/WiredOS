//! Multi-monitor `Layer::Overlay` with exclusive keyboard grab, black 0.4 dimmer
//! (hidden in Screen/Portal modes), window hover highlight, region drag, and
//! bottom-centered 7-item `ActionGrid` (`buttonSize: 48`, `iconSize: 24`, `spacing: 10`).

use crate::shell::animation::Motion;
use crate::shell::config::WiredConfig;
use crate::shell::i18n;
use crate::shell::icons;
use crate::theme::{ThemePalette, parse_hex_rgb};
use gtk4::gdk;
use gtk4::glib;
use gtk4::prelude::*;
use gtk4::{
    Application, ApplicationWindow, Box, Button, DrawingArea, EventControllerKey,
    EventControllerMotion, GestureClick, GestureDrag, Label, Orientation, Overlay,
};
use gtk4_layer_shell::{KeyboardMode, LayerShell};
use std::cell::{Cell, RefCell};
use std::f64::consts::FRAC_PI_2;
use std::rc::Rc;

const BUTTON: f64 = 48.0;
const SPACING: f64 = 10.0;
const SEP_W: f64 = 2.0;
const SEP_H: i32 = 20;
const DEFAULT_MODE_INDEX: usize = 3;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RecordMode {
    Region,
    Window,
    Screen,
    Portal,
}

impl RecordMode {
    fn as_str(self) -> &'static str {
        match self {
            Self::Region => "region",
            Self::Window => "window",
            Self::Screen => "screen",
            Self::Portal => "portal",
        }
    }

    fn from_grid_index(idx: usize) -> Option<Self> {
        match idx {
            3 => Some(Self::Region),
            4 => Some(Self::Window),
            5 => Some(Self::Screen),
            6 => Some(Self::Portal),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct WindowRect {
    x: i32,
    y: i32,
    w: i32,
    h: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ItemKind {
    Audio,
    Mic,
    Separator,
    Mode(RecordMode),
}

const ITEMS: [ItemKind; 7] = [
    ItemKind::Audio,
    ItemKind::Mic,
    ItemKind::Separator,
    ItemKind::Mode(RecordMode::Region),
    ItemKind::Mode(RecordMode::Window),
    ItemKind::Mode(RecordMode::Screen),
    ItemKind::Mode(RecordMode::Portal),
];

#[derive(Clone, Copy, Default)]
struct Selection {
    start: Option<(f64, f64)>,
    end: (f64, f64),
    dragging: bool,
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
    focus_rgb: (f64, f64, f64),
}

struct MonitorTarget {
    window: ApplicationWindow,
    canvas: DrawingArea,
    origin: (i32, i32),
    monitor_name: String,
    controls_bar: Box,
}

struct ControlsUi {
    hl_area: DrawingArea,
    hl: Rc<RefCell<Hl>>,
    buttons: Vec<Option<(Button, Label)>>,
}

struct ScreenrecordState {
    targets: Vec<MonitorTarget>,
    controls: RefCell<Option<ControlsUi>>,
    mode: Cell<RecordMode>,
    current_index: Cell<usize>,
    audio_out: Cell<bool>,
    audio_in: Cell<bool>,
    windows: RefCell<Vec<WindowRect>>,
    hovered_window: Cell<Option<usize>>,
    selection: Cell<Selection>,
    primary_rgb: Cell<(f64, f64, f64)>,
    xs: [f64; 7],
}

thread_local! {
    static OVERLAY: RefCell<Option<Rc<ScreenrecordState>>> = const { RefCell::new(None) };
}

pub fn install(app: &Application, monitors: &[Option<gdk::Monitor>]) {
    let state = ScreenrecordState::new(app, monitors);
    OVERLAY.with(|slot| *slot.borrow_mut() = Some(state));
}

pub fn open() {
    OVERLAY.with(|slot| {
        if let Some(state) = slot.borrow().as_ref() {
            state.open();
        }
    });
}

pub fn trigger_shortcut() {
    crate::shell::backend::async_call("recorder.status", serde_json::json!({}), |status| {
        let recording = status
            .ok()
            .and_then(|s| s.get("recording").and_then(serde_json::Value::as_bool))
            .unwrap_or(false);
        if recording {
            crate::shell::backend::async_call("recorder.stop", serde_json::json!({}), |_| {});
        } else {
            open();
        }
    });
}

pub fn format_region_str(x: i32, y: i32, w: i32, h: i32) -> String {
    format!("{w}x{h}+{x}+{y}")
}

fn compute_xs() -> ([f64; 7], f64) {
    let mut xs = [0.0; 7];
    let mut x = 0.0;
    for (i, kind) in ITEMS.iter().enumerate() {
        xs[i] = x;
        let w = if matches!(kind, ItemKind::Separator) {
            SEP_W
        } else {
            BUTTON
        };
        x += w + if i + 1 < ITEMS.len() { SPACING } else { 0.0 };
    }
    (xs, x)
}

fn hl_radius() -> f64 {
    let roundness = WiredConfig::qml_theme_integer("roundness", 16);
    if roundness > 0 {
        (roundness + 4).max(0) as f64
    } else {
        0.0
    }
}

fn out_sine(t: f64) -> f64 {
    (t * FRAC_PI_2).sin()
}

fn next_valid(current: usize, step: i32) -> usize {
    let n = ITEMS.len() as i32;
    let mut next = current as i32;
    for _ in 0..n {
        next = (next + step + n) % n;
        if !matches!(ITEMS[next as usize], ItemKind::Separator) {
            return next as usize;
        }
    }
    current
}

/// workspace is one of the active workspace ids (computed across ALL monitors
fn client_matches_active(client: &serde_json::Value, active_ids: &[i32]) -> bool {
    let pinned = client
        .get("pinned")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    if pinned {
        return true;
    }
    let ws_id = client
        .get("workspace")
        .and_then(|w| w.get("id"))
        .and_then(|v| v.as_i64())
        .or_else(|| client.get("workspace_id").and_then(|v| v.as_i64()))
        .unwrap_or(0) as i32;
    active_ids.contains(&ws_id)
}

fn parse_clients_json(raw: &str, active_ids: &[i32]) -> Vec<WindowRect> {
    let Ok(list) = serde_json::from_str::<Vec<serde_json::Value>>(raw) else {
        return Vec::new();
    };
    parse_clients_json_list(&list, active_ids)
}

/// first (to collect every `activeWorkspace.id`, ≡ `_activeWorkspaceIds`),
/// then clients filtered by `pinned || active workspace`. Both queries hit the
/// native Hyprland IPC socket (≡ `hyprctl monitors -j` / `clients -j`) instead
/// of spawning processes.
fn fetch_windows() -> Vec<WindowRect> {
    let Some(ipc) = crate::shared::hypr_ipc::HyprIpc::new() else {
        return Vec::new();
    };
    let active_ids: Vec<i32> = ipc
        .query_monitors()
        .unwrap_or_default()
        .iter()
        .filter_map(|m| m.get("activeWorkspace")?.get("id")?.as_i64())
        .map(|id| id as i32)
        .collect();
    ipc.query_json("j/clients")
        .map(|raw| parse_clients_json(&raw, &active_ids))
        .unwrap_or_default()
}

fn parse_clients_json_list(list: &[serde_json::Value], active_ids: &[i32]) -> Vec<WindowRect> {
    list.iter()
        .filter(|w| client_matches_active(w, active_ids))
        .filter_map(|w| {
            // (they are normalized but kept); strict 1:1 keeps them here too.
            let at = w.get("at")?.as_array()?;
            let size = w.get("size")?.as_array()?;
            let x = at.first()?.as_i64()? as i32;
            let y = at.get(1)?.as_i64()? as i32;
            let width = size.first()?.as_i64()? as i32;
            let height = size.get(1)?.as_i64()? as i32;
            (width > 0 && height > 0).then_some(WindowRect {
                x,
                y,
                w: width,
                h: height,
            })
        })
        .collect()
}

fn focused_monitor_name() -> String {
    crate::shared::hypr_ipc::HyprIpc::new()
        .and_then(|ipc| ipc.focused_monitor().ok())
        .flatten()
        .and_then(|m| {
            m.get("name")
                .and_then(serde_json::Value::as_str)
                .map(str::to_owned)
        })
        .or_else(|| {
            let niri = crate::shared::niri_ipc::NiriIpc::new()?;
            let raw_o = niri.outputs();
            let raw_w = niri.workspaces();
            crate::shared::niri_ipc::NiriIpc::normalize_outputs(&raw_o, &raw_w)
                .into_iter()
                .find(|m| {
                    m.get("focused")
                        .and_then(serde_json::Value::as_bool)
                        .unwrap_or(false)
                })
                .and_then(|m| {
                    m.get("name")
                        .and_then(serde_json::Value::as_str)
                        .map(str::to_owned)
                })
        })
        .unwrap_or_else(|| "DP-1".to_owned())
}

impl ScreenrecordState {
    fn new(app: &Application, monitors: &[Option<gdk::Monitor>]) -> Rc<Self> {
        let palette = ThemePalette::load();
        let primary_rgb = parse_hex_rgb(&palette.primary);
        let focus_rgb = parse_hex_rgb(&palette.surface_bright);
        let (xs, total_w) = compute_xs();

        let state = Rc::new(Self {
            targets: Vec::new(),
            controls: RefCell::new(None),
            mode: Cell::new(RecordMode::Region),
            current_index: Cell::new(DEFAULT_MODE_INDEX),
            audio_out: Cell::new(false),
            audio_in: Cell::new(false),
            windows: RefCell::new(Vec::new()),
            hovered_window: Cell::new(None),
            selection: Cell::new(Selection::default()),
            primary_rgb: Cell::new(primary_rgb),
            xs,
        });

        let mut targets = Vec::with_capacity(monitors.len());
        for (idx, monitor) in monitors.iter().enumerate() {
            let window = ApplicationWindow::builder()
                .application(app)
                .title("WiredOS Screen Recorder")
                .build();
            let (origin, _) = super::region_select::configure_fullscreen_overlay(
                &window,
                monitor.as_ref(),
                "wiredos-screenrecord",
                idx == 0,
            );
            let monitor_name = monitor
                .as_ref()
                .and_then(|m| m.connector())
                .map(|c| c.to_string())
                .unwrap_or_else(|| "DP-2".to_owned());

            let canvas = DrawingArea::new();
            canvas.set_hexpand(true);
            canvas.set_vexpand(true);

            let st_draw = Rc::downgrade(&state);
            let (mon_x, mon_y) = origin;
            canvas.set_draw_func(move |_, cr, width, height| {
                let Some(st) = st_draw.upgrade() else { return };
                let mode = st.mode.get();
                let rgb = st.primary_rgb.get();

                // Dimmer: black 0.4, hidden in Screen and Portal modes.
                if mode != RecordMode::Screen && mode != RecordMode::Portal {
                    cr.set_source_rgba(0.0, 0.0, 0.0, 0.4);
                    let _ = cr.paint();
                }

                if mode == RecordMode::Window {
                    let hovered = st.hovered_window.get();
                    for (w_idx, win) in st.windows.borrow().iter().enumerate() {
                        if hovered != Some(w_idx) {
                            continue;
                        }
                        let wx = f64::from(win.x - mon_x);
                        let wy = f64::from(win.y - mon_y);
                        let ww = f64::from(win.w);
                        let wh = f64::from(win.h);
                        cr.rectangle(wx, wy, ww, wh);
                        cr.set_source_rgba(rgb.0, rgb.1, rgb.2, 0.2);
                        let _ = cr.fill_preserve();
                        cr.set_source_rgb(rgb.0, rgb.1, rgb.2);
                        cr.set_line_width(2.0);
                        let _ = cr.stroke();
                    }
                } else if mode == RecordMode::Region {
                    let sel = st.selection.get();
                    if let Some((sx, sy)) = sel.start {
                        let left = sx.min(sel.end.0).clamp(0.0, f64::from(width));
                        let top = sy.min(sel.end.1).clamp(0.0, f64::from(height));
                        let right = sx.max(sel.end.0).clamp(0.0, f64::from(width));
                        let bottom = sy.max(sel.end.1).clamp(0.0, f64::from(height));
                        if right > left && bottom > top {
                            cr.rectangle(left, top, right - left, bottom - top);
                            cr.set_source_rgba(rgb.0, rgb.1, rgb.2, 0.2);
                            let _ = cr.fill_preserve();
                            cr.set_source_rgb(rgb.0, rgb.1, rgb.2);
                            cr.set_line_width(2.0);
                            let _ = cr.stroke();
                        }
                    }
                }
            });

            // Pointer hover for Window mode
            let motion = EventControllerMotion::new();
            let st_hover = Rc::downgrade(&state);
            motion.connect_motion(move |_, x, y| {
                let Some(st) = st_hover.upgrade() else { return };
                if st.mode.get() != RecordMode::Window {
                    return;
                }
                let gx = mon_x + x.round() as i32;
                let gy = mon_y + y.round() as i32;
                let found = st
                    .windows
                    .borrow()
                    .iter()
                    .position(|w| gx >= w.x && gx <= w.x + w.w && gy >= w.y && gy <= w.y + w.h);
                if st.hovered_window.get() != found {
                    st.hovered_window.set(found);
                    st.redraw_all();
                }
            });
            canvas.add_controller(motion);

            // Drag for Region mode
            let drag = GestureDrag::new();
            let st_b = Rc::downgrade(&state);
            drag.connect_drag_begin(move |_, x, y| {
                let Some(st) = st_b.upgrade() else { return };
                if st.mode.get() != RecordMode::Region {
                    return;
                }
                st.selection.set(Selection {
                    start: Some((x, y)),
                    end: (x, y),
                    dragging: true,
                });
                st.redraw_all();
            });
            let st_u = Rc::downgrade(&state);
            drag.connect_drag_update(move |_, dx, dy| {
                let Some(st) = st_u.upgrade() else { return };
                if st.mode.get() != RecordMode::Region {
                    return;
                }
                let mut sel = st.selection.get();
                if let Some((sx, sy)) = sel.start {
                    sel.end = (sx + dx, sy + dy);
                    st.selection.set(sel);
                    st.redraw_all();
                }
            });
            let st_e = Rc::downgrade(&state);
            let mon_for_drag = monitor_name.clone();
            drag.connect_drag_end(move |_, dx, dy| {
                let Some(st) = st_e.upgrade() else { return };
                if st.mode.get() != RecordMode::Region {
                    return;
                }
                let mut sel = st.selection.get();
                let Some((sx, sy)) = sel.start else { return };
                sel.end = (sx + dx, sy + dy);
                sel.dragging = false;
                st.selection.set(sel);
                let x = sx.min(sel.end.0).round() as i32 + mon_x;
                let y = sy.min(sel.end.1).round() as i32 + mon_y;
                let w = (sx - sel.end.0).abs().round() as i32;
                let h = (sy - sel.end.1).abs().round() as i32;
                if w > 5 && h > 5 {
                    let region = format_region_str(x, y, w, h);
                    st.start_recording(RecordMode::Region, &region, &mon_for_drag);
                }
            });
            canvas.add_controller(drag);

            // Click for Window, Screen, Portal modes
            let click = GestureClick::new();
            let st_c = Rc::downgrade(&state);
            let mon_for_click = monitor_name.clone();
            click.connect_released(move |_, _, x, y| {
                let Some(st) = st_c.upgrade() else { return };
                match st.mode.get() {
                    RecordMode::Window => {
                        let gx = mon_x + x.round() as i32;
                        let gy = mon_y + y.round() as i32;
                        let win =
                            st.windows.borrow().iter().copied().find(|w| {
                                gx >= w.x && gx <= w.x + w.w && gy >= w.y && gy <= w.y + w.h
                            });
                        if let Some(w) = win {
                            let region = format_region_str(w.x, w.y, w.w, w.h);
                            st.start_recording(RecordMode::Region, &region, "");
                        }
                    }
                    RecordMode::Screen => {
                        st.start_recording(RecordMode::Screen, "", &mon_for_click);
                    }
                    RecordMode::Portal => {
                        st.start_recording(RecordMode::Portal, "", &mon_for_click);
                    }
                    RecordMode::Region => {}
                }
            });
            canvas.add_controller(click);

            let root_overlay = Overlay::new();
            root_overlay.set_child(Some(&canvas));

            // Bottom-centered controlsBar (shown on focused monitor; built once in idx 0 and reparented or built on demand).
            let controls_bar = Box::new(Orientation::Horizontal, 0);
            controls_bar.set_halign(gtk4::Align::Center);
            controls_bar.set_valign(gtk4::Align::End);
            controls_bar.set_margin_bottom(50);
            controls_bar.set_visible(false);
            root_overlay.add_overlay(&controls_bar);

            if idx == 0 {
                let (bar_child, controls_ui) =
                    build_controls_bar(&state, xs, total_w, primary_rgb, focus_rgb);
                controls_bar.append(&bar_child);
                *state.controls.borrow_mut() = Some(controls_ui);
            }

            let keys = EventControllerKey::new();
            let st_k = Rc::downgrade(&state);
            keys.connect_key_pressed(move |_, keyval, _, _| {
                let Some(st) = st_k.upgrade() else {
                    return glib::Propagation::Proceed;
                };
                if st.handle_key(keyval) {
                    glib::Propagation::Stop
                } else {
                    glib::Propagation::Proceed
                }
            });
            window.add_controller(keys);
            window.set_child(Some(&root_overlay));

            targets.push(MonitorTarget {
                window,
                canvas,
                origin,
                monitor_name,
                controls_bar,
            });
        }

        // SAFETY: `targets` is empty until populated here, before any `open()` happens.
        let ptr = Rc::as_ptr(&state) as *mut Self;
        unsafe {
            (*ptr).targets = targets;
        }
        state
    }

    fn redraw_all(&self) {
        for target in &self.targets {
            target.canvas.queue_draw();
        }
    }

    fn update_cursor(&self) {
        let cursor = if self.mode.get() == RecordMode::Region {
            gdk::Cursor::from_name("crosshair", None)
        } else {
            None
        };
        for target in &self.targets {
            target.canvas.set_cursor(cursor.as_ref());
        }
    }

    fn open(self: &Rc<Self>) {
        let palette = ThemePalette::load();
        self.primary_rgb.set(parse_hex_rgb(&palette.primary));
        self.mode.set(RecordMode::Region);
        self.audio_out.set(false);
        self.audio_in.set(false);
        self.hovered_window.set(None);
        self.selection.set(Selection::default());
        *self.windows.borrow_mut() = fetch_windows();

        if let Some(ctrl) = self.controls.borrow().as_ref() {
            let mut h = ctrl.hl.borrow_mut();
            h.primary_rgb = parse_hex_rgb(&palette.primary);
            h.focus_rgb = parse_hex_rgb(&palette.surface_bright);
            h.radius = hl_radius();
            h.r#gen += 1;
            h.x1 = self.xs[DEFAULT_MODE_INDEX];
            h.x2 = self.xs[DEFAULT_MODE_INDEX];
            h.to = self.xs[DEFAULT_MODE_INDEX];
            h.t0 = -1;
        }
        self.current_index.set(DEFAULT_MODE_INDEX);
        self.refresh_controls_ui();
        self.update_cursor();

        let focused = focused_monitor_name();
        let active_idx = self
            .targets
            .iter()
            .position(|t| t.monitor_name == focused)
            .unwrap_or(0);
        if let Some(ctrl) = self.controls.borrow().as_ref()
            && let Some(bar_widget) = ctrl.hl_area.parent().and_then(|p| p.parent())
        {
            for (i, target) in self.targets.iter().enumerate() {
                if i == active_idx {
                    if bar_widget.parent().as_ref() != Some(target.controls_bar.upcast_ref()) {
                        if let Some(old_parent) =
                            bar_widget.parent().and_then(|p| p.downcast::<Box>().ok())
                        {
                            old_parent.remove(&bar_widget);
                        }
                        target.controls_bar.append(&bar_widget);
                    }
                    target.controls_bar.set_visible(true);
                } else {
                    target.controls_bar.set_visible(false);
                }
            }
        }

        for (i, target) in self.targets.iter().enumerate() {
            target.window.set_keyboard_mode(if i == active_idx {
                KeyboardMode::Exclusive
            } else {
                KeyboardMode::None
            });
            target.canvas.queue_draw();
            target.window.present();
        }
    }

    fn close(&self) {
        self.selection.set(Selection::default());
        self.hovered_window.set(None);
        for target in &self.targets {
            target.window.set_visible(false);
        }
    }

    fn start_recording(&self, mode: RecordMode, region: &str, output: &str) {
        let mode_str = mode.as_str();
        let mut params = serde_json::json!({
            "mode": mode_str,
            "output": output,
            "audioOut": self.audio_out.get(),
            "audioIn": self.audio_in.get(),
            "framerate": 60,
        });
        if mode == RecordMode::Region && !region.is_empty() {
            params["region"] = serde_json::Value::String(region.to_owned());
        }
        self.close();
        crate::shell::backend::async_call("recorder.start", params, |_| {});
    }

    fn execute_capture(&self) {
        let focused = focused_monitor_name();
        match self.mode.get() {
            RecordMode::Screen => self.start_recording(RecordMode::Screen, "", &focused),
            RecordMode::Portal => self.start_recording(RecordMode::Portal, "", &focused),
            RecordMode::Region => {
                let sel = self.selection.get();
                let Some((sx, sy)) = sel.start else { return };
                let w = (sx - sel.end.0).abs().round() as i32;
                let h = (sy - sel.end.1).abs().round() as i32;
                if w > 0 && h > 0 {
                    let mon_origin = self
                        .targets
                        .iter()
                        .find(|t| t.monitor_name == focused)
                        .map(|t| t.origin)
                        .unwrap_or_default();
                    let x = sx.min(sel.end.0).round() as i32 + mon_origin.0;
                    let y = sy.min(sel.end.1).round() as i32 + mon_origin.1;
                    self.start_recording(
                        RecordMode::Region,
                        &format_region_str(x, y, w, h),
                        &focused,
                    );
                }
            }
            RecordMode::Window => {}
        }
    }

    fn set_current_index(self: &Rc<Self>, idx: usize) {
        if idx >= ITEMS.len() || matches!(ITEMS[idx], ItemKind::Separator) {
            return;
        }
        let changed = idx != self.current_index.get();
        self.current_index.set(idx);
        if let Some(mode) = RecordMode::from_grid_index(idx)
            && self.mode.get() != mode
        {
            self.mode.set(mode);
            self.update_cursor();
            self.redraw_all();
        }
        self.refresh_controls_ui();
        if !changed {
            return;
        }

        let Some(ctrl) = self
            .controls
            .borrow()
            .as_ref()
            .map(|c| (c.hl_area.clone(), Rc::clone(&c.hl)))
        else {
            return;
        };
        let (hl_area, hl) = ctrl;
        let target_x = self.xs[idx];
        let duration_ms = Motion::load().duration_ms;
        if duration_ms == 0 {
            let mut h = hl.borrow_mut();
            h.r#gen += 1;
            h.x1 = target_x;
            h.x2 = target_x;
            h.to = target_x;
            h.t0 = -1;
            drop(h);
            hl_area.queue_draw();
            return;
        }

        let fast_us = duration_ms as f64 * 1000.0 / 3.0;
        let slow_us = duration_ms as f64 * 1000.0;
        let r#gen = {
            let mut h = hl.borrow_mut();
            h.r#gen += 1;
            h.from1 = h.x1;
            h.from2 = h.x2;
            h.to = target_x;
            h.t0 = -1;
            h.r#gen
        };
        let hl_weak = Rc::downgrade(&hl);
        let area_weak = hl_area.downgrade();
        hl_area.add_tick_callback(move |_, clock| {
            let (Some(hl), Some(area)) = (hl_weak.upgrade(), area_weak.upgrade()) else {
                return glib::ControlFlow::Break;
            };
            let now = clock.frame_time();
            let mut h = hl.borrow_mut();
            if h.r#gen != r#gen {
                return glib::ControlFlow::Break;
            }
            if h.t0 < 0 {
                h.t0 = now;
            }
            let el = (now - h.t0) as f64;
            let p1 = out_sine((el / fast_us).clamp(0.0, 1.0));
            let p2 = out_sine((el / slow_us).clamp(0.0, 1.0));
            h.x1 = h.from1 + (h.to - h.from1) * p1;
            h.x2 = h.from2 + (h.to - h.from2) * p2;
            let finished = el >= slow_us;
            if finished {
                h.t0 = -1;
            }
            drop(h);
            area.queue_draw();
            if finished {
                glib::ControlFlow::Break
            } else {
                glib::ControlFlow::Continue
            }
        });
    }

    fn trigger_grid_item(self: &Rc<Self>, idx: usize) {
        match ITEMS.get(idx) {
            Some(ItemKind::Audio) => {
                self.audio_out.set(!self.audio_out.get());
                self.refresh_controls_ui();
            }
            Some(ItemKind::Mic) => {
                self.audio_in.set(!self.audio_in.get());
                self.refresh_controls_ui();
            }
            Some(ItemKind::Mode(mode)) => {
                self.mode.set(*mode);
                self.execute_capture();
            }
            _ => {}
        }
    }

    fn refresh_controls_ui(&self) {
        let cur = self.current_index.get();
        let audio = self.audio_out.get();
        let mic = self.audio_in.get();
        let lang = i18n::resolve_language();
        if let Some(ctrl) = self.controls.borrow().as_ref() {
            for (idx, kind) in ITEMS.iter().enumerate() {
                let Some(Some((btn, lbl))) = ctrl.buttons.get(idx) else {
                    continue;
                };
                let (icon, tip_key, is_focus_variant) = match kind {
                    ItemKind::Audio => (
                        if audio {
                            icons::SPEAKER_HIGH
                        } else {
                            icons::SPEAKER_SLASH
                        },
                        "tools.toggle_audio",
                        !audio,
                    ),
                    ItemKind::Mic => (
                        if mic { icons::MIC } else { icons::MIC_SLASH },
                        "tools.toggle_mic",
                        !mic,
                    ),
                    ItemKind::Mode(RecordMode::Region) => {
                        (icons::REGION_SCREENSHOT, "tools.screenrecord_region", false)
                    }
                    ItemKind::Mode(RecordMode::Window) => {
                        (icons::WINDOW_SCREENSHOT, "tools.screenrecord_window", false)
                    }
                    ItemKind::Mode(RecordMode::Screen) => {
                        (icons::FULL_SCREENSHOT, "tools.screenrecord_screen", false)
                    }
                    ItemKind::Mode(RecordMode::Portal) => {
                        (icons::APERTURE, "tools.screenrecord_portal", false)
                    }
                    ItemKind::Separator => continue,
                };
                lbl.set_text(icon);
                btn.set_tooltip_text(Some(&i18n::t_for_lang(&lang, tip_key)));
                for cls in ["sel", "sel-focus"] {
                    lbl.remove_css_class(cls);
                }
                if idx == cur {
                    lbl.add_css_class(if is_focus_variant { "sel-focus" } else { "sel" });
                }
            }
            ctrl.hl_area.queue_draw();
        }
    }

    fn handle_key(self: &Rc<Self>, key: gdk::Key) -> bool {
        if key == gdk::Key::Escape {
            self.close();
            return true;
        }
        let cur = self.current_index.get();
        match key {
            gdk::Key::Right | gdk::Key::Down => {
                self.set_current_index(next_valid(cur, 1));
                true
            }
            gdk::Key::Left | gdk::Key::Up => {
                self.set_current_index(next_valid(cur, -1));
                true
            }
            gdk::Key::Return | gdk::Key::KP_Enter | gdk::Key::space => {
                self.trigger_grid_item(cur);
                true
            }
            _ => false,
        }
    }
}

fn build_controls_bar(
    state: &Rc<ScreenrecordState>,
    xs: [f64; 7],
    total_w: f64,
    primary_rgb: (f64, f64, f64),
    focus_rgb: (f64, f64, f64),
) -> (Box, ControlsUi) {
    let hl = Rc::new(RefCell::new(Hl {
        x1: xs[DEFAULT_MODE_INDEX],
        x2: xs[DEFAULT_MODE_INDEX],
        from1: xs[DEFAULT_MODE_INDEX],
        from2: xs[DEFAULT_MODE_INDEX],
        to: xs[DEFAULT_MODE_INDEX],
        t0: -1,
        r#gen: 0,
        radius: hl_radius(),
        primary_rgb,
        focus_rgb,
    }));

    let hl_area = DrawingArea::new();
    hl_area.set_size_request(total_w.ceil() as i32, BUTTON as i32);
    hl_area.set_valign(gtk4::Align::Center);
    hl_area.set_halign(gtk4::Align::Center);

    let hl_weak = Rc::downgrade(&hl);
    let st_draw = Rc::downgrade(state);
    hl_area.set_draw_func(move |_, cr, _w, h| {
        let (Some(hl), Some(st)) = (hl_weak.upgrade(), st_draw.upgrade()) else {
            return;
        };
        let s = hl.borrow();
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
        let cur = st.current_index.get();
        let use_focus = matches!(
            (ITEMS.get(cur), st.audio_out.get(), st.audio_in.get()),
            (Some(ItemKind::Audio), false, _) | (Some(ItemKind::Mic), _, false)
        );
        let rgb = if use_focus {
            s.focus_rgb
        } else {
            s.primary_rgb
        };
        cr.set_source_rgb(rgb.0, rgb.1, rgb.2);
        let _ = cr.fill();
    });

    let row = Box::new(Orientation::Horizontal, SPACING as i32);
    let mut buttons: Vec<Option<(Button, Label)>> = Vec::with_capacity(ITEMS.len());

    for (idx, kind) in ITEMS.iter().enumerate() {
        if matches!(kind, ItemKind::Separator) {
            let wrap = Box::new(Orientation::Vertical, 0);
            wrap.set_size_request(SEP_W as i32, BUTTON as i32);
            let sep = Box::new(Orientation::Vertical, 0);
            sep.add_css_class("qml-sep");
            sep.set_size_request(SEP_W as i32, SEP_H);
            sep.set_valign(gtk4::Align::Center);
            sep.set_vexpand(true);
            wrap.append(&sep);
            row.append(&wrap);
            buttons.push(None);
            continue;
        }

        let btn = Button::new();
        btn.add_css_class("qml-action-btn");
        btn.set_size_request(BUTTON as i32, BUTTON as i32);
        btn.set_focusable(false);
        let lbl = Label::new(None);
        lbl.add_css_class("qml-action-icon");
        lbl.add_css_class("lg");
        btn.set_child(Some(&lbl));
        row.append(&btn);

        let st_enter = Rc::downgrade(state);
        let motion = EventControllerMotion::new();
        motion.connect_enter(move |_, _, _| {
            if let Some(st) = st_enter.upgrade() {
                st.set_current_index(idx);
            }
        });
        btn.add_controller(motion);

        let st_click = Rc::downgrade(state);
        btn.connect_clicked(move |_| {
            if let Some(st) = st_click.upgrade() {
                st.trigger_grid_item(idx);
            }
        });

        buttons.push(Some((btn, lbl)));
    }

    let grid_overlay = Overlay::new();
    grid_overlay.set_child(Some(&hl_area));
    grid_overlay.add_overlay(&row);
    grid_overlay.set_measure_overlay(&row, true);

    let bar = Box::new(Orientation::Horizontal, 0);
    bar.add_css_class("screenrecord-controls-bar");
    bar.append(&grid_overlay);

    (
        bar,
        ControlsUi {
            hl_area,
            hl,
            buttons,
        },
    )
}

#[cfg(test)]
#[path = "../../../test/surfaces/capture/screenrecord/tests.rs"]
mod tests;
