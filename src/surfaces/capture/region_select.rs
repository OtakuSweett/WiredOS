//! Freezes monitors via `screenshot.frame` before display, draws 0.4 black dimmer,
//! window hover contour (`Styling.radius(0)`), single-click window capture (`radius: 10`),
//! `Return`/`Enter` monitor capture, and 8x nearest-neighbor magnifier for `RegionAction::Pick`.

use crate::shell::config::WiredConfig;
use crate::theme::{ThemePalette, parse_hex_rgb};
use gtk4::gdk;
use gtk4::gdk::prelude::GdkCairoContextExt;
use gtk4::gdk_pixbuf::Pixbuf;
use gtk4::glib;
use gtk4::prelude::*;
use gtk4::{
    Application, ApplicationWindow, DrawingArea, EventControllerKey, EventControllerMotion,
    GestureDrag,
};
use gtk4_layer_shell::{Edge, KeyboardMode, Layer, LayerShell};
use image::{RgbaImage, imageops};
use std::cell::{Cell, RefCell};
use std::collections::HashSet;
use std::f64::consts::{FRAC_PI_2, TAU};
use std::path::PathBuf;
use std::rc::Rc;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum RegionAction {
    Screenshot,
    Ocr,
    Barcode,
    Lens,
    Pick,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct WindowRect {
    x: i32,
    y: i32,
    w: i32,
    h: i32,
}

#[derive(Clone, Copy, Default)]
struct Selection {
    start: Option<(f64, f64)>,
    end: (f64, f64),
    dragging: bool,
}

struct Target {
    window: ApplicationWindow,
    area: DrawingArea,
    origin: (i32, i32),
    size: (i32, i32),
    connector: String,
    frozen: RefCell<Option<Pixbuf>>,
}

pub struct RegionSelector {
    targets: Vec<Target>,
    selection: Rc<Cell<Selection>>,
    action: Rc<Cell<Option<RegionAction>>>,
    windows: RefCell<Vec<WindowRect>>,
    hovered_window: Cell<Option<WindowRect>>,
    pointer_global: Cell<Option<(f64, f64)>>,
    primary_rgb: Cell<(f64, f64, f64)>,
    contour_radius: Cell<f64>,
    /// Tanda 1: generation counter. Bumped on every `present`/release so
    /// in-flight `screenshot.frame` callbacks from a previous presentation
    /// are discarded deterministically (repeated Super+S never races).
    r#gen: Cell<u64>,
    /// Focused monitor captured at `present` time (focus oscillates between
    /// monitors on this fork; the value must stay stable for the whole
    /// presentation).
    focused_monitor: RefCell<String>,
}

thread_local! {
    static SELECTOR: RefCell<Option<Rc<RegionSelector>>> = const { RefCell::new(None) };
}

pub fn install(selector: Rc<RegionSelector>) {
    SELECTOR.with(|slot| *slot.borrow_mut() = Some(selector));
}

pub fn begin(action: RegionAction) {
    SELECTOR.with(|slot| {
        if let Some(selector) = slot.borrow().as_ref() {
            selector.present(action);
        }
    });
}

/// Shared fullscreen layer-shell setup for multi-monitor interactive overlays.
pub fn configure_fullscreen_overlay(
    window: &ApplicationWindow,
    monitor: Option<&gdk::Monitor>,
    namespace: &str,
    exclusive_keyboard: bool,
) -> ((i32, i32), (i32, i32)) {
    let geometry = monitor.map(|m| m.geometry());
    let origin = geometry
        .as_ref()
        .map(|g| (g.x(), g.y()))
        .unwrap_or_default();
    let size = geometry
        .as_ref()
        .map(|g| (g.width(), g.height()))
        .unwrap_or((1280, 720));
    window.init_layer_shell();
    window.set_monitor(monitor);
    window.set_namespace(Some(namespace));
    window.set_layer(Layer::Overlay);
    window.set_keyboard_mode(if exclusive_keyboard {
        KeyboardMode::Exclusive
    } else {
        KeyboardMode::None
    });
    window.set_exclusive_zone(-1);
    window.set_default_size(size.0, size.1);
    for edge in [Edge::Top, Edge::Bottom, Edge::Left, Edge::Right] {
        window.set_anchor(edge, true);
        window.set_margin(edge, 0);
    }
    (origin, size)
}

fn geometry_from_points(start: (f64, f64), end: (f64, f64)) -> Option<(i32, i32, u32, u32)> {
    if ![start.0, start.1, end.0, end.1]
        .into_iter()
        .all(f64::is_finite)
    {
        return None;
    }
    let left = start.0.min(end.0).floor();
    let top = start.1.min(end.1).floor();
    let right = start.0.max(end.0).ceil();
    let bottom = start.1.max(end.1).ceil();
    if left < f64::from(i32::MIN)
        || top < f64::from(i32::MIN)
        || right > f64::from(i32::MAX)
        || bottom > f64::from(i32::MAX)
    {
        return None;
    }
    let x = left as i32;
    let y = top as i32;
    let width = u32::try_from((right as i64) - i64::from(x)).ok()?;
    let height = u32::try_from((bottom as i64) - i64::from(y)).ok()?;
    (width > 0 && height > 0).then_some((x, y, width, height))
}

fn filter_active_windows(monitors_raw: &str, clients_raw: &str) -> Vec<WindowRect> {
    let mut active_ws = HashSet::new();
    if let Ok(mons) = serde_json::from_str::<Vec<serde_json::Value>>(monitors_raw) {
        for m in mons {
            if let Some(id) = m
                .get("activeWorkspace")
                .and_then(|w| w.get("id"))
                .and_then(|v| v.as_i64())
            {
                active_ws.insert(id);
            }
        }
    }
    let Ok(clients) = serde_json::from_str::<Vec<serde_json::Value>>(clients_raw) else {
        return Vec::new();
    };
    clients
        .into_iter()
        .filter_map(|c| {
            // `workspace: c.workspace || { id: c.workspace_id }` (top-level
            // fallback) and keep `pinned || (activeIds non-empty && includes)`.
            // are not filtered here either (strict 1:1).
            let pinned = c.get("pinned").and_then(|v| v.as_bool()).unwrap_or(false);
            let ws_id = c
                .get("workspace")
                .and_then(|w| w.get("id"))
                .and_then(|v| v.as_i64())
                .or_else(|| c.get("workspace_id").and_then(|v| v.as_i64()))
                .unwrap_or(-1);
            if !pinned && !active_ws.is_empty() && !active_ws.contains(&ws_id) {
                return None;
            }
            let at = c.get("at")?.as_array()?;
            let size = c.get("size")?.as_array()?;
            let x = at.first()?.as_i64()? as i32;
            let y = at.get(1)?.as_i64()? as i32;
            let w = size.first()?.as_i64()? as i32;
            let h = size.get(1)?.as_i64()? as i32;
            (w > 0 && h > 0).then_some(WindowRect { x, y, w, h })
        })
        .collect()
}

fn fetch_active_windows_and_focus() -> (Vec<WindowRect>, String) {
    let Some(ipc) = crate::shared::hypr_ipc::HyprIpc::new() else {
        return (Vec::new(), String::new());
    };
    let mons_raw = ipc.query_json("j/monitors").unwrap_or_default();
    let clients_raw = ipc.query_json("j/clients").unwrap_or_default();
    let focused = ipc
        .focused_monitor()
        .ok()
        .flatten()
        .and_then(|m| m.get("name").and_then(|v| v.as_str()).map(str::to_owned))
        .unwrap_or_default();
    (filter_active_windows(&mons_raw, &clients_raw), focused)
}

fn sample_pixbuf_rgb(pb: &Pixbuf, px: i32, py: i32) -> (u8, u8, u8) {
    let px = px.clamp(0, pb.width().saturating_sub(1));
    let py = py.clamp(0, pb.height().saturating_sub(1));
    let n_ch = pb.n_channels() as usize;
    let rowstride = pb.rowstride() as usize;
    let offset = py as usize * rowstride + px as usize * n_ch;
    // SAFETY: reading pixel bytes inside verified `(px, py)` bounds without mutating.
    let bytes = unsafe { pb.pixels() };
    if offset + 2 < bytes.len() {
        (bytes[offset], bytes[offset + 1], bytes[offset + 2])
    } else {
        (0, 0, 0)
    }
}

fn map_point_to_pixbuf(
    local_x: f64,
    local_y: f64,
    logical_w: i32,
    logical_h: i32,
    pb: &Pixbuf,
) -> (i32, i32) {
    if logical_w <= 0 || logical_h <= 0 {
        return (0, 0);
    }
    let px = ((local_x / f64::from(logical_w)) * f64::from(pb.width())).floor() as i32;
    let py = ((local_y / f64::from(logical_h)) * f64::from(pb.height())).floor() as i32;
    (
        px.clamp(0, pb.width().saturating_sub(1)),
        py.clamp(0, pb.height().saturating_sub(1)),
    )
}

fn rounded_rect_path(cr: &gtk4::cairo::Context, x: f64, y: f64, w: f64, h: f64, radius: f64) {
    let r = radius.min(w / 2.0).min(h / 2.0).max(0.0);
    cr.new_sub_path();
    cr.arc(x + w - r, y + r, r, -FRAC_PI_2, 0.0);
    cr.arc(x + w - r, y + h - r, r, 0.0, FRAC_PI_2);
    cr.arc(x + r, y + h - r, r, FRAC_PI_2, 2.0 * FRAC_PI_2);
    cr.arc(x + r, y + r, r, 2.0 * FRAC_PI_2, 3.0 * FRAC_PI_2);
    cr.close_path();
}

fn draw_magnifier_loupe(
    cr: &gtk4::cairo::Context,
    pb: &Pixbuf,
    local_x: f64,
    local_y: f64,
    width: i32,
    height: i32,
    primary_rgb: (f64, f64, f64),
) {
    const CELL: f64 = 8.0;
    const HALF_CELLS: i32 = 6; // 13x13 grid -> 104px diameter
    let loupe_r = (f64::from(HALF_CELLS * 2 + 1) * CELL) / 2.0;
    let (px, py) = map_point_to_pixbuf(local_x, local_y, width, height, pb);
    let (cr_r, cr_g, cr_b) = sample_pixbuf_rgb(pb, px, py);
    let hex = format!("#{cr_r:02x}{cr_g:02x}{cr_b:02x}");

    let mut cx = local_x;
    let mut cy = local_y - loupe_r - 22.0;
    if cy - loupe_r < 8.0 {
        cy = local_y + loupe_r + 22.0;
    }
    cx = cx.clamp(
        loupe_r + 8.0,
        (f64::from(width) - loupe_r - 8.0).max(loupe_r + 8.0),
    );

    let _ = cr.save();
    cr.arc(cx, cy, loupe_r, 0.0, TAU);
    cr.clip();

    for dy in -HALF_CELLS..=HALF_CELLS {
        for dx in -HALF_CELLS..=HALF_CELLS {
            let (r, g, b) = sample_pixbuf_rgb(pb, px + dx, py + dy);
            cr.set_source_rgb(
                f64::from(r) / 255.0,
                f64::from(g) / 255.0,
                f64::from(b) / 255.0,
            );
            let rx = cx + (f64::from(dx) - 0.5) * CELL;
            let ry = cy + (f64::from(dy) - 0.5) * CELL;
            cr.rectangle(rx, ry, CELL + 0.5, CELL + 0.5);
            let _ = cr.fill();
        }
    }
    let _ = cr.restore();

    // Center pixel reticle
    cr.rectangle(cx - CELL * 0.5, cy - CELL * 0.5, CELL, CELL);
    cr.set_source_rgba(1.0, 1.0, 1.0, 0.9);
    cr.set_line_width(1.2);
    let _ = cr.stroke();

    // Outer ring
    cr.arc(cx, cy, loupe_r, 0.0, TAU);
    cr.set_source_rgb(primary_rgb.0, primary_rgb.1, primary_rgb.2);
    cr.set_line_width(2.0);
    let _ = cr.stroke();

    // Hex pill badge
    let pill_w = 78.0;
    let pill_h = 22.0;
    let pill_x = cx - pill_w / 2.0;
    let pill_y = cy + loupe_r + 6.0;
    rounded_rect_path(cr, pill_x, pill_y, pill_w, pill_h, 6.0);
    cr.set_source_rgba(0.06, 0.05, 0.07, 0.92);
    let _ = cr.fill_preserve();
    cr.set_source_rgb(primary_rgb.0, primary_rgb.1, primary_rgb.2);
    cr.set_line_width(1.0);
    let _ = cr.stroke();

    cr.set_source_rgb(1.0, 1.0, 1.0);
    cr.select_font_face(
        "Monospace",
        gtk4::cairo::FontSlant::Normal,
        gtk4::cairo::FontWeight::Bold,
    );
    cr.set_font_size(11.5);
    if let Ok(ext) = cr.text_extents(&hex) {
        cr.move_to(cx - ext.width() / 2.0, pill_y + 15.0);
        let _ = cr.show_text(&hex);
    }
}

impl RegionSelector {
    pub fn new(app: &Application, monitors: &[Option<gdk::Monitor>]) -> Rc<Self> {
        let selection = Rc::new(Cell::new(Selection::default()));
        let action = Rc::new(Cell::new(None));
        let palette = ThemePalette::load();
        let roundness = WiredConfig::qml_theme_integer("roundness", 16);

        let selector = Rc::new(Self {
            targets: Vec::new(),
            selection: Rc::clone(&selection),
            action: Rc::clone(&action),
            windows: RefCell::new(Vec::new()),
            hovered_window: Cell::new(None),
            pointer_global: Cell::new(None),
            primary_rgb: Cell::new(parse_hex_rgb(&palette.primary)),
            contour_radius: Cell::new(if roundness > 0 {
                f64::from(roundness)
            } else {
                0.0
            }),
            r#gen: Cell::new(0),
            focused_monitor: RefCell::new(String::new()),
        });

        let mut targets = Vec::with_capacity(monitors.len());
        for (index, monitor) in monitors.iter().enumerate() {
            let window = ApplicationWindow::builder()
                .application(app)
                .title("WiredOS Region Selector")
                .build();
            let (origin, size) = configure_fullscreen_overlay(
                &window,
                monitor.as_ref(),
                "wiredos-region-selector",
                index == 0,
            );
            let connector = monitor
                .as_ref()
                .and_then(|m| m.connector())
                .map(|c| c.to_string())
                .unwrap_or_default();

            let area = DrawingArea::new();
            area.set_hexpand(true);
            area.set_vexpand(true);
            if let Some(cursor) = gdk::Cursor::from_name("crosshair", None) {
                area.set_cursor(Some(&cursor));
            }

            let sel_draw = Rc::downgrade(&selector);
            let (monitor_x, monitor_y) = origin;
            area.set_draw_func(move |_, cr, width, height| {
                let Some(st) = sel_draw.upgrade() else { return };
                let Some(target) = st
                    .targets
                    .iter()
                    .find(|t| t.origin == (monitor_x, monitor_y))
                else {
                    return;
                };

                if let Some(ref pb) = *target.frozen.borrow()
                    && pb.width() > 0
                    && pb.height() > 0
                {
                    let _ = cr.save();
                    cr.scale(
                        f64::from(width) / f64::from(pb.width()),
                        f64::from(height) / f64::from(pb.height()),
                    );
                    cr.set_source_pixbuf(pb, 0.0, 0.0);
                    let _ = cr.paint();
                    let _ = cr.restore();
                }

                let act = st.action.get();
                let rgb = st.primary_rgb.get();

                // 2. Dimmer (0.4 black; omitted for Pick so color sampling stays true)
                if act != Some(RegionAction::Pick) {
                    cr.set_source_rgba(0.0, 0.0, 0.0, 0.4);
                    let _ = cr.paint();
                }

                let current = st.selection.get();

                // 3. Window hover contour when not dragging
                if act != Some(RegionAction::Pick)
                    && !current.dragging
                    && let Some(hw) = st.hovered_window.get()
                {
                    let wx = f64::from(hw.x - monitor_x);
                    let wy = f64::from(hw.y - monitor_y);
                    rounded_rect_path(
                        cr,
                        wx,
                        wy,
                        f64::from(hw.w),
                        f64::from(hw.h),
                        st.contour_radius.get(),
                    );
                    cr.set_source_rgba(rgb.0, rgb.1, rgb.2, 0.12);
                    let _ = cr.fill_preserve();
                    cr.set_source_rgb(rgb.0, rgb.1, rgb.2);
                    cr.set_line_width(2.0);
                    let _ = cr.stroke();
                }

                // 4. Active drag selection rect
                if current.dragging
                    && let Some((start_x, start_y)) = current.start
                {
                    let left = start_x.min(current.end.0);
                    let top = start_y.min(current.end.1);
                    let right = start_x.max(current.end.0);
                    let bottom = start_y.max(current.end.1);
                    let x = (left - f64::from(monitor_x)).clamp(0.0, f64::from(width));
                    let y = (top - f64::from(monitor_y)).clamp(0.0, f64::from(height));
                    let far_x = (right - f64::from(monitor_x)).clamp(0.0, f64::from(width));
                    let far_y = (bottom - f64::from(monitor_y)).clamp(0.0, f64::from(height));
                    if far_x > x && far_y > y {
                        cr.rectangle(x, y, far_x - x, far_y - y);
                        cr.set_source_rgba(rgb.0, rgb.1, rgb.2, 0.2);
                        let _ = cr.fill_preserve();
                        cr.set_source_rgb(rgb.0, rgb.1, rgb.2);
                        cr.set_line_width(2.0);
                        let _ = cr.stroke();
                    }
                }

                // 5. Color Picker 8x magnifier loupe
                if act == Some(RegionAction::Pick)
                    && let (Some((gx, gy)), Some(pb)) =
                        (st.pointer_global.get(), &*target.frozen.borrow())
                {
                    let lx = gx - f64::from(monitor_x);
                    let ly = gy - f64::from(monitor_y);
                    if lx >= 0.0 && lx < f64::from(width) && ly >= 0.0 && ly < f64::from(height) {
                        draw_magnifier_loupe(cr, pb, lx, ly, width, height, rgb);
                    }
                }
            });
            window.set_child(Some(&area));

            let motion = EventControllerMotion::new();
            let sel_m = Rc::downgrade(&selector);
            motion.connect_motion(move |_, x, y| {
                let Some(st) = sel_m.upgrade() else { return };
                let gx = f64::from(monitor_x) + x;
                let gy = f64::from(monitor_y) + y;
                st.pointer_global.set(Some((gx, gy)));
                if !st.selection.get().dragging && st.action.get() != Some(RegionAction::Pick) {
                    let gxi = gx.round() as i32;
                    let gyi = gy.round() as i32;
                    let found =
                        st.windows.borrow().iter().copied().find(|w| {
                            gxi >= w.x && gxi <= w.x + w.w && gyi >= w.y && gyi <= w.y + w.h
                        });
                    st.hovered_window.set(found);
                } else {
                    st.hovered_window.set(None);
                }
                st.redraw_all();
            });
            area.add_controller(motion);

            let drag = GestureDrag::new();
            let sel_b = Rc::downgrade(&selector);
            drag.connect_drag_begin(move |_, x, y| {
                let Some(st) = sel_b.upgrade() else { return };
                let point = (f64::from(monitor_x) + x, f64::from(monitor_y) + y);
                st.selection.set(Selection {
                    start: Some(point),
                    end: point,
                    dragging: st.action.get() != Some(RegionAction::Pick),
                });
                st.hovered_window.set(None);
                st.redraw_all();
            });

            let sel_u = Rc::downgrade(&selector);
            drag.connect_drag_update(move |_, dx, dy| {
                let Some(st) = sel_u.upgrade() else { return };
                let mut current = st.selection.get();
                if let Some((start_x, start_y)) = current.start {
                    current.end = (start_x + dx, start_y + dy);
                    st.selection.set(current);
                    st.pointer_global.set(Some(current.end));
                    st.redraw_all();
                }
            });

            let sel_e = Rc::downgrade(&selector);
            drag.connect_drag_end(move |_, dx, dy| {
                let Some(st) = sel_e.upgrade() else { return };
                let mut selected = st.selection.get();
                let Some((start_x, start_y)) = selected.start else {
                    return;
                };
                selected.end = (start_x + dx, start_y + dy);
                let pending_action = st.action.replace(None);
                let pick_hex = if pending_action == Some(RegionAction::Pick) {
                    st.sample_frozen_hex_at(
                        monitor_x,
                        monitor_y,
                        start_x - f64::from(monitor_x),
                        start_y - f64::from(monitor_y),
                    )
                } else {
                    None
                };
                let hovered = st.find_window_at(start_x, start_y);
                // Tanda 1: resolve the shot geometry BEFORE releasing, then
                // crop straight out of the frozen buffers (never re-capture
                // the live screen after the overlay hides).
                let w_drag = (selected.end.0 - start_x).abs();
                let h_drag = (selected.end.1 - start_y).abs();
                let shot = if pending_action == Some(RegionAction::Screenshot) {
                    if w_drag > 5.0 && h_drag > 5.0 {
                        geometry_from_points((start_x, start_y), selected.end)
                            .map(|(x, y, width, height)| (x, y, width, height, 0u32))
                    } else {
                        hovered.map(|win| (win.x, win.y, win.w as u32, win.h as u32, 10u32))
                    }
                } else {
                    None
                };
                let frozen = shot
                    .as_ref()
                    .and_then(|(x, y, w, h, _)| st.crop_frozen(Some((*x, *y, *w, *h)), None));
                st.hide_and_release();

                match pending_action {
                    Some(RegionAction::Pick) => {
                        if let Some(hex) = pick_hex {
                            crate::shell::backend::async_call(
                                "clipboard.setText",
                                serde_json::json!({ "text": hex }),
                                |_| {},
                            );
                        } else {
                            dispatch_region(
                                RegionAction::Pick,
                                start_x.floor() as i32,
                                start_y.floor() as i32,
                                1,
                                1,
                                0,
                            );
                        }
                    }
                    Some(RegionAction::Screenshot) => {
                        if let Some((x, y, width, height, radius)) = shot {
                            match frozen {
                                Some(rgba) => st.save_frozen_capture(rgba, radius, true, (x, y)),
                                None => {
                                    // Frozen buffers unavailable: conservative
                                    // live fallback via the daemon.
                                    dispatch_region(
                                        RegionAction::Screenshot,
                                        x,
                                        y,
                                        width,
                                        height,
                                        radius,
                                    );
                                }
                            }
                        }
                    }
                    Some(act) => {
                        if w_drag > 5.0 && h_drag > 5.0 {
                            if let Some((x, y, width, height)) =
                                geometry_from_points((start_x, start_y), selected.end)
                            {
                                dispatch_region(act, x, y, width, height, 0);
                            }
                        } else if let Some(win) = hovered {
                            dispatch_region(act, win.x, win.y, win.w as u32, win.h as u32, 10);
                        }
                    }
                    None => {}
                }
            });
            area.add_controller(drag);

            let key = EventControllerKey::new();
            let sel_k = Rc::downgrade(&selector);
            key.connect_key_pressed(move |_, keyval, _, _| {
                let Some(st) = sel_k.upgrade() else {
                    return glib::Propagation::Proceed;
                };
                if keyval == gdk::Key::Escape {
                    st.action.set(None);
                    st.hide_and_release();
                    glib::Propagation::Stop
                } else if matches!(keyval, gdk::Key::Return | gdk::Key::KP_Enter)
                    && st.action.get() == Some(RegionAction::Screenshot)
                {
                    st.action.set(None);
                    st.capture_focused_output();
                    glib::Propagation::Stop
                } else {
                    glib::Propagation::Proceed
                }
            });
            window.add_controller(key);

            targets.push(Target {
                window,
                area,
                origin,
                size,
                connector,
                frozen: RefCell::new(None),
            });
        }

        // SAFETY: `targets` is populated once at construction before returning `Rc<Self>`.
        let ptr = Rc::as_ptr(&selector) as *mut Self;
        unsafe {
            (*ptr).targets = targets;
        }
        selector
    }

    fn redraw_all(&self) {
        for t in &self.targets {
            t.area.queue_draw();
        }
    }

    fn hide_and_release(&self) {
        // Tanda 1: bump the generation so any in-flight `screenshot.frame`
        // callback from this presentation is discarded deterministically
        // (repeated Super+S never races a stale freeze into the next run).
        self.r#gen.set(self.r#gen.get().wrapping_add(1));
        self.selection.set(Selection::default());
        self.hovered_window.set(None);
        self.pointer_global.set(None);
        for t in &self.targets {
            t.window.set_visible(false);
            *t.frozen.borrow_mut() = None;
            gtk4::prelude::WidgetExt::unrealize(&t.window);
        }
        crate::shell::backend::async_call("screenshot.release", serde_json::json!({}), |_| {});
        crate::shell::memory::trim_heap_soon(std::time::Duration::from_millis(300));
    }

    fn find_window_at(&self, gx: f64, gy: f64) -> Option<WindowRect> {
        let gxi = gx.round() as i32;
        let gyi = gy.round() as i32;
        self.windows
            .borrow()
            .iter()
            .copied()
            .find(|w| gxi >= w.x && gxi <= w.x + w.w && gyi >= w.y && gyi <= w.y + w.h)
    }

    fn sample_frozen_hex_at(
        &self,
        mon_x: i32,
        mon_y: i32,
        local_x: f64,
        local_y: f64,
    ) -> Option<String> {
        let target = self.targets.iter().find(|t| t.origin == (mon_x, mon_y))?;
        let pb_ref = target.frozen.borrow();
        let pb = pb_ref.as_ref()?;
        let (px, py) = map_point_to_pixbuf(local_x, local_y, target.size.0, target.size.1, pb);
        let (r, g, b) = sample_pixbuf_rgb(pb, px, py);
        Some(format!("#{r:02x}{g:02x}{b:02x}"))
    }

    /// Tanda 1: convert a frozen screencopy pixbuf (RGB or RGBA, arbitrary
    /// rowstride) into an owned `RgbaImage` so the crop/encode can move to a
    /// worker thread (pixbufs are not `Send`).
    fn pixbuf_to_rgba(pb: &Pixbuf) -> Option<RgbaImage> {
        let (w, h) = (pb.width(), pb.height());
        if w == 0 || h == 0 {
            return None;
        }
        let nch = pb.n_channels() as usize;
        if nch != 3 && nch != 4 {
            return None;
        }
        let rowstride = pb.rowstride() as usize;
        // SAFETY: read-only access inside the pixbuf's own allocation; bounds
        // verified against the highest byte index the loop below touches
        // (rowstride may exceed w*nch, and the GLib buffer is exactly
        // (h-1)*rowstride + w*nch bytes for freshly created pixbufs).
        let src = unsafe { pb.pixels() };
        if src.len() < (h as usize - 1) * rowstride + w as usize * nch {
            return None;
        }
        let mut out = Vec::with_capacity(w as usize * h as usize * 4);
        for y in 0..h as usize {
            let row = &src[y * rowstride..y * rowstride + w as usize * nch];
            for chunk in row.chunks_exact(nch) {
                let a = if nch == 4 { chunk[3] } else { 255 };
                out.extend_from_slice(&[chunk[0], chunk[1], chunk[2], a]);
            }
        }
        RgbaImage::from_raw(w as u32, h as u32, out)
    }

    /// Tanda 1: crop straight out of the frozen RGBA buffers — never re-captures
    /// the live screen after the overlay was hidden (DECISIONS D1). `region`
    /// is in global logical coordinates; `output` selects a whole-monitor crop
    /// by connector name.
    fn crop_frozen(
        &self,
        region: Option<(i32, i32, u32, u32)>,
        output: Option<&str>,
    ) -> Option<RgbaImage> {
        if let Some(name) = output {
            let target = self.targets.iter().find(|t| t.connector == name)?;
            let pb = target.frozen.borrow();
            let pb = pb.as_ref()?;
            return Self::pixbuf_to_rgba(pb);
        }
        let (rx, ry, rw, rh) = region?;
        if rw == 0 || rh == 0 || self.targets.is_empty() {
            return None;
        }
        // Every monitor must have a frozen buffer; otherwise the caller falls
        // back to the daemon capture path.
        let mut images = Vec::with_capacity(self.targets.len());
        for target in &self.targets {
            let pb = target.frozen.borrow();
            let pb = pb.as_ref()?;
            images.push((target, Self::pixbuf_to_rgba(pb)?));
        }
        // Uniform-scale fast path: exact physical-resolution crop (HiDPI-safe,
        // fractional scale respected via the physical/logical ratio).
        let scale = f64::from(images[0].1.width()) / f64::from(images[0].0.size.0.max(1));
        let uniform = images.iter().all(|(t, img)| {
            let s = f64::from(img.width()) / f64::from(t.size.0.max(1));
            (s - scale).abs() <= 1e-3
        });
        if uniform {
            let canvas_w = ((f64::from(rw)) * scale).ceil().max(1.0) as u32;
            let canvas_h = ((f64::from(rh)) * scale).ceil().max(1.0) as u32;
            let mut canvas = RgbaImage::new(canvas_w, canvas_h);
            let mut touched = false;
            for (target, img) in &images {
                let mon = (
                    target.origin.0,
                    target.origin.1,
                    target.size.0,
                    target.size.1,
                );
                let Some((cx, cy, cw, ch)) = crate::shared::wayland_screenshot::physical_crop_rect(
                    (rx, ry, rw, rh),
                    mon,
                    (img.width(), img.height()),
                ) else {
                    continue; // this monitor is not under the region
                };
                let cropped = imageops::crop_imm(img, cx, cy, cw, ch).to_image();
                let ix0 = rx.max(mon.0);
                let iy0 = ry.max(mon.1);
                let ox = ((ix0 - rx) as f64 * scale).floor() as i64;
                let oy = ((iy0 - ry) as f64 * scale).floor() as i64;
                imageops::overlay(&mut canvas, &cropped, ox, oy);
                touched = true;
            }
            if touched {
                return Some(canvas);
            }
            return None;
        }
        // Mixed-scale fallback (rare): compose at logical resolution like the
        // daemon's `capture_all`, then crop the region. Documented deviation.
        let mut canvas = RgbaImage::new(rw, rh);
        let mut touched = false;
        for (target, img) in &images {
            let ox = i64::from(target.origin.0) - i64::from(rx);
            let oy = i64::from(target.origin.1) - i64::from(ry);
            if ox + i64::from(target.size.0) <= 0
                || oy + i64::from(target.size.1) <= 0
                || ox >= i64::from(rw)
                || oy >= i64::from(rh)
            {
                continue;
            }
            let logical = imageops::resize(
                img,
                target.size.0.max(1) as u32,
                target.size.1.max(1) as u32,
                imageops::FilterType::Lanczos3,
            );
            imageops::overlay(&mut canvas, &logical, ox, oy);
            touched = true;
        }
        if touched { Some(canvas) } else { None }
    }

    /// Instant preview from the in-memory RGBA buffer (< 50ms) while PNG
    /// encoding, temp write, and `screenshot.finalize` (disk + clipboard) run
    /// asynchronously in a worker thread without blocking GTK.
    fn save_frozen_capture(
        &self,
        rgba: RgbaImage,
        radius: u32,
        clipboard: bool,
        preview_at: (i32, i32),
    ) {
        let mut img = rgba;
        if radius > 0 {
            crate::shared::wayland_screenshot::apply_corner_radius(&mut img, radius);
        }
        crate::surfaces::capture::screenshot_preview::show_rgba(preview_at.0, preview_at.1, &img);

        let (sender, receiver) = std::sync::mpsc::channel::<Result<PathBuf, String>>();
        std::thread::spawn(move || {
            let stamp = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0);
            let path = std::env::temp_dir().join(format!(
                "wiredos_shot_{}_{}.png",
                std::process::id(),
                stamp
            ));
            let result = img.save(&path).map(|_| path).map_err(|e| e.to_string());
            let _ = sender.send(result);
        });
        glib::timeout_add_local(std::time::Duration::from_millis(25), move || {
            let result = match receiver.try_recv() {
                Ok(result) => result,
                Err(std::sync::mpsc::TryRecvError::Empty) => {
                    return glib::ControlFlow::Continue;
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    eprintln!("[Screenshot] Frozen-crop worker exited before returning a path.");
                    return glib::ControlFlow::Break;
                }
            };
            let path = match result {
                Ok(path) => path,
                Err(error) => {
                    eprintln!("[Screenshot] Frozen-crop encode failed: {error}");
                    return glib::ControlFlow::Break;
                }
            };
            crate::shell::backend::async_call(
                "screenshot.finalize",
                serde_json::json!({
                    "path": path.to_string_lossy(),
                    "clipboard": clipboard,
                }),
                move |response| {
                    let result = match response {
                        Ok(value) => value,
                        Err(error) => {
                            eprintln!(
                                "[Screenshot] screenshot.finalize failed; capture kept in temp: {error}"
                            );
                            return;
                        }
                    };
                    if clipboard
                        && !result
                            .get("clipboard_copied")
                            .and_then(serde_json::Value::as_bool)
                            .unwrap_or(false)
                    {
                        let error = result
                            .get("clipboard_error")
                            .and_then(serde_json::Value::as_str)
                            .unwrap_or("clipboard provider did not confirm the image");
                        eprintln!("[Screenshot] Saved but not copied: {error}");
                    }
                    if let Some(path) = result
                        .get("path")
                        .and_then(serde_json::Value::as_str)
                        .map(str::to_owned)
                    {
                        crate::surfaces::capture::screenshot_preview::update_path(path.into());
                    }
                },
            );
            glib::ControlFlow::Break
        });
    }

    fn capture_focused_output(&self) {
        // Use the focus snapshot taken at `present` time (stable for the whole
        // presentation; the live focus oscillates between monitors here).
        let focused_name = self.focused_monitor.borrow().clone();
        let target = self
            .targets
            .iter()
            .find(|t| !focused_name.is_empty() && t.connector == focused_name)
            .or_else(|| self.targets.first());
        let Some(target) = target else {
            self.hide_and_release();
            return;
        };
        let (mx, my) = target.origin;
        let output = target.connector.clone();
        // Tanda 1: crop the frozen buffer of the focused monitor BEFORE
        // releasing it (never re-capture the live screen).
        let frozen = self.crop_frozen(None, Some(&output));
        self.hide_and_release();
        if let Some(rgba) = frozen {
            self.save_frozen_capture(rgba, 0, true, (mx, my));
            return;
        }
        // Conservative fallback: frozen buffers unavailable (daemon capture
        // failed), use the daemon live-capture path.
        glib::timeout_add_local_once(std::time::Duration::from_millis(50), move || {
            crate::shell::backend::async_call(
                "screenshot.capture",
                serde_json::json!({
                    "mode": "output",
                    "output": output,
                    "clipboard": true,
                }),
                move |response| {
                    let result = match response {
                        Ok(value) => value,
                        Err(error) => {
                            eprintln!(
                                "[Screenshot] Screen capture failed before a file was returned: {error}"
                            );
                            return;
                        }
                    };
                    if !result
                        .get("clipboard_copied")
                        .and_then(serde_json::Value::as_bool)
                        .unwrap_or(false)
                    {
                        let error = result
                            .get("clipboard_error")
                            .and_then(serde_json::Value::as_str)
                            .unwrap_or("clipboard provider did not confirm the image");
                        eprintln!("[Screenshot] Screen was saved but not copied: {error}");
                    }
                    let Some(path) = result
                        .get("path")
                        .and_then(serde_json::Value::as_str)
                        .map(str::to_owned)
                    else {
                        eprintln!("[Screenshot] Screen capture returned no file path.");
                        return;
                    };
                    crate::surfaces::capture::screenshot_preview::show(mx, my, path.into());
                },
            );
        });
    }

    fn present(self: &Rc<Self>, action: RegionAction) {
        let palette = ThemePalette::load();
        self.primary_rgb.set(parse_hex_rgb(&palette.primary));
        let roundness = WiredConfig::qml_theme_integer("roundness", 16);
        self.contour_radius.set(if roundness > 0 {
            f64::from(roundness)
        } else {
            0.0
        });
        self.action.set(Some(action));
        self.selection.set(Selection::default());
        self.hovered_window.set(None);
        self.pointer_global.set(None);

        let (windows, focused_name) = fetch_active_windows_and_focus();
        *self.windows.borrow_mut() = windows;
        // Focus oscillates between monitors on this fork; snapshot it once so
        // the whole presentation (and Return capture) stays consistent.
        *self.focused_monitor.borrow_mut() = focused_name;

        // Freeze every monitor BEFORE presenting the overlay so pixels match
        // 1:1 (a frame captured with the overlay visible would include the
        // dimmer). The IPC is asynchronous so the GTK main loop never blocks
        // (Tanda 1 / DECISIONS D2): the overlay appears as soon as every
        // frame has arrived or failed.
        self.request_frozen_frames();
    }

    fn request_frozen_frames(self: &Rc<Self>) {
        if self.targets.is_empty() {
            self.present_windows();
            return;
        }
        let r#gen = self.r#gen.get().wrapping_add(1);
        self.r#gen.set(r#gen);
        let pending = Rc::new(Cell::new(self.targets.len() as i32));
        for target in &self.targets {
            let me = Rc::clone(self);
            let pend = Rc::clone(&pending);
            let connector = target.connector.clone();
            crate::shell::backend::async_call(
                "screenshot.frame",
                serde_json::json!({ "output": connector.clone() }),
                move |response| {
                    // Stale generation (superseded present/release): discard.
                    if me.r#gen.get() != r#gen {
                        return;
                    }
                    if let Ok(res) = response {
                        let path = res
                            .get("path")
                            .and_then(serde_json::Value::as_str)
                            .map(str::to_owned);
                        if let Some(pb) = path.and_then(|p| {
                            crate::surfaces::dashboard::load_pixbuf_any_format(
                                std::path::Path::new(&p),
                            )
                        }) && let Some(t) = me.targets.iter().find(|t| t.connector == connector)
                        {
                            *t.frozen.borrow_mut() = Some(pb);
                        }
                    }
                    let left = pend.get().saturating_sub(1);
                    pend.set(left);
                    if left == 0 {
                        me.present_windows();
                    }
                },
            );
        }
    }

    fn present_windows(&self) {
        let focused_name = self.focused_monitor.borrow();
        let active_idx = self
            .targets
            .iter()
            .position(|t| !focused_name.is_empty() && t.connector == *focused_name)
            .unwrap_or(0);
        for (i, target) in self.targets.iter().enumerate() {
            target.window.set_keyboard_mode(if i == active_idx {
                KeyboardMode::Exclusive
            } else {
                KeyboardMode::None
            });
            target.area.queue_draw();
            target.window.present();
        }
    }
}

fn dispatch_region(action: RegionAction, x: i32, y: i32, width: u32, height: u32, radius: u32) {
    let params = serde_json::json!({
        "mode": "region",
        "x": x,
        "y": y,
        "width": width,
        "height": height,
        "radius": radius,
        "clipboard": action == RegionAction::Screenshot,
    });
    let delay_ms = if action == RegionAction::Lens {
        120
    } else {
        50
    };
    glib::timeout_add_local_once(
        std::time::Duration::from_millis(delay_ms),
        move || match action {
            RegionAction::Screenshot => {
                crate::shell::backend::async_call("screenshot.capture", params, move |response| {
                    let result = match response {
                        Ok(value) => value,
                        Err(error) => {
                            eprintln!(
                                "[Screenshot] Region capture failed before a file was returned: {error}"
                            );
                            return;
                        }
                    };
                    if !result
                        .get("clipboard_copied")
                        .and_then(serde_json::Value::as_bool)
                        .unwrap_or(false)
                    {
                        let error = result
                            .get("clipboard_error")
                            .and_then(serde_json::Value::as_str)
                            .unwrap_or("clipboard provider did not confirm the image");
                        eprintln!("[Screenshot] Region was saved but not copied: {error}");
                    }
                    let Some(path) = result
                        .get("path")
                        .and_then(serde_json::Value::as_str)
                        .map(str::to_owned)
                    else {
                        eprintln!("[Screenshot] Region capture returned no file path.");
                        return;
                    };
                    crate::surfaces::capture::screenshot_preview::show(x, y, path.into());
                });
            }
            RegionAction::Ocr => {
                crate::shell::backend::async_call("ocr.text", params, |_| {});
            }
            RegionAction::Barcode => {
                crate::shell::backend::async_call("ocr.barcode", params, |_| {});
            }
            RegionAction::Pick => {
                crate::shell::backend::async_call(
                    "color.pick",
                    serde_json::json!({"x": x, "y": y}),
                    |_| {},
                );
            }
            RegionAction::Lens => {
                crate::shell::backend::async_call(
                    "lens.upload",
                    serde_json::json!({"x": x, "y": y, "width": width, "height": height}),
                    |_| {},
                );
            }
        },
    );
}

#[cfg(test)]
#[path = "../../../test/surfaces/capture/region_select/tests.rs"]
mod tests;
