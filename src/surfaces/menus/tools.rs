//! Single horizontal row of 48px icon buttons (with dynamic duration label on
//! the Record button while recording), 2x20 theme-colored separators, and an
//! elastic OutSine dual-tracker highlight (`primary` / `error` variants).

use crate::shell::animation::Motion;
use crate::shell::config::WiredConfig;
use crate::shell::i18n;
use crate::shell::icons;
use crate::theme::{ThemePalette, parse_hex_rgb};
use gtk4::gdk;
use gtk4::glib;
use gtk4::prelude::*;
use gtk4::{
    Box, Button, DrawingArea, EventControllerKey, EventControllerMotion, Label, Orientation,
    Overlay, Popover,
};
use std::cell::{Cell, RefCell};
use std::f64::consts::FRAC_PI_2;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

const BUTTON: f64 = 48.0;
const SPACING: f64 = 8.0;
const SEP_W: f64 = 2.0;
const SEP_H: i32 = 20;
const TEXT_SPACING: i32 = 8;

static MIRROR_VISIBLE: AtomicBool = AtomicBool::new(false);

thread_local! {
    static OPEN_SCREENRECORD_HOOK: RefCell<Option<Rc<dyn Fn()>>> = const { RefCell::new(None) };
    static TOGGLE_MIRROR_HOOK: RefCell<Option<Rc<dyn Fn() -> bool>>> = const { RefCell::new(None) };
    static STATE: RefCell<Option<Rc<ToolsState>>> = const { RefCell::new(None) };
}

pub fn register_screenrecord_hook(hook: Rc<dyn Fn()>) {
    OPEN_SCREENRECORD_HOOK.with(|slot| *slot.borrow_mut() = Some(hook));
}

pub fn register_mirror_hook(hook: Rc<dyn Fn() -> bool>) {
    TOGGLE_MIRROR_HOOK.with(|slot| *slot.borrow_mut() = Some(hook));
}

pub fn mirror_visible() -> bool {
    MIRROR_VISIBLE.load(Ordering::Relaxed)
}

pub fn set_mirror_visible(visible: bool) {
    MIRROR_VISIBLE.store(visible, Ordering::Relaxed);
    STATE.with(|s| {
        if let Some(st) = s.borrow().as_ref() {
            st.refresh_mirror_icon();
        }
    });
}

fn trigger_screenrecord_open() {
    let hook = OPEN_SCREENRECORD_HOOK.with(|slot| slot.borrow().clone());
    if let Some(open) = hook {
        open();
    } else {
        let _ = crate::shell::ipc_server::send_ipc_command("screenrecord");
    }
}

fn toggle_mirror_visibility() -> bool {
    let hook = TOGGLE_MIRROR_HOOK.with(|slot| slot.borrow().clone());
    let visible = if let Some(toggle) = hook {
        toggle()
    } else {
        !MIRROR_VISIBLE.load(Ordering::Relaxed)
    };
    MIRROR_VISIBLE.store(visible, Ordering::Relaxed);
    visible
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Action {
    Screenshot,
    ScreenshotsDir,
    Record,
    RecordingsDir,
    ColorPicker,
    Ocr,
    Qr,
    Lens,
    Mirror,
    Vault,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum HighlightVariant {
    Primary,
    Error,
}

struct ItemSpec {
    icon: &'static str,
    tooltip_key: &'static str,
    tooltip_literal: Option<&'static str>,
    action: Option<Action>,
}

fn item_specs() -> Vec<ItemSpec> {
    vec![
        ItemSpec {
            icon: icons::CAMERA,
            tooltip_key: "tools.screenshot",
            tooltip_literal: None,
            action: Some(Action::Screenshot),
        },
        ItemSpec {
            icon: icons::SCREENSHOTS,
            tooltip_key: "tools.screenshot_directory",
            tooltip_literal: None,
            action: Some(Action::ScreenshotsDir),
        },
        ItemSpec {
            icon: "",
            tooltip_key: "",
            tooltip_literal: None,
            action: None,
        },
        ItemSpec {
            icon: icons::RECORD_SCREEN,
            tooltip_key: "tools.screenrecord_start",
            tooltip_literal: None,
            action: Some(Action::Record),
        },
        ItemSpec {
            icon: icons::RECORDINGS,
            tooltip_key: "tools.screenrecord_directory",
            tooltip_literal: None,
            action: Some(Action::RecordingsDir),
        },
        ItemSpec {
            icon: "",
            tooltip_key: "",
            tooltip_literal: None,
            action: None,
        },
        ItemSpec {
            icon: icons::PICKER,
            tooltip_key: "tools.color_picker",
            tooltip_literal: None,
            action: Some(Action::ColorPicker),
        },
        ItemSpec {
            icon: icons::TEXT_T,
            tooltip_key: "tools.ocr",
            tooltip_literal: None,
            action: Some(Action::Ocr),
        },
        ItemSpec {
            icon: icons::QR_CODE,
            tooltip_key: "tools.qr",
            tooltip_literal: None,
            action: Some(Action::Qr),
        },
        ItemSpec {
            icon: icons::GOOGLE,
            tooltip_key: "tools.google_lens",
            tooltip_literal: None,
            action: Some(Action::Lens),
        },
        ItemSpec {
            icon: icons::WEBCAM,
            tooltip_key: "tools.mirror",
            tooltip_literal: None,
            action: Some(Action::Mirror),
        },
        ItemSpec {
            icon: "",
            tooltip_key: "",
            tooltip_literal: None,
            action: None,
        },
        ItemSpec {
            icon: icons::SHIELD_CHECK,
            tooltip_key: "",
            tooltip_literal: Some("KeePass Vault"),
            action: Some(Action::Vault),
        },
    ]
}

fn resolve_tooltip(spec: &ItemSpec, recording: bool, lang: &str) -> String {
    if let Some(lit) = spec.tooltip_literal {
        return lit.to_owned();
    }
    if spec.action == Some(Action::Record) && recording {
        return i18n::t_for_lang(lang, "tools.screenrecord_stop");
    }
    if spec.tooltip_key.is_empty() {
        String::new()
    } else {
        i18n::t_for_lang(lang, spec.tooltip_key)
    }
}

pub fn format_duration(elapsed_ms: u64) -> String {
    let elapsed = elapsed_ms / 1000;
    let h = elapsed / 3600;
    let m = (elapsed % 3600) / 60;
    let s = elapsed % 60;
    if h > 0 {
        format!("{h:02}:{m:02}:{s:02}")
    } else {
        format!("{m:02}:{s:02}")
    }
}

fn hl_radius() -> f64 {
    let roundness = WiredConfig::qml_theme_integer("roundness", 16);
    if roundness > 0 {
        (roundness + 4).max(0) as f64
    } else {
        0.0
    }
}

fn highlight_variant_for(items: &[ItemSpec], idx: usize, is_recording: bool) -> HighlightVariant {
    if items.get(idx).and_then(|i| i.action) == Some(Action::Record) && is_recording {
        HighlightVariant::Error
    } else {
        HighlightVariant::Primary
    }
}

fn out_sine(t: f64) -> f64 {
    (t * FRAC_PI_2).sin()
}

#[derive(Clone, Copy, Default)]
struct Rect4 {
    x: f64,
    w: f64,
}

struct Hl {
    t1: Rect4,
    t2: Rect4,
    from1: Rect4,
    from2: Rect4,
    to: Rect4,
    t0: i64,
    r#gen: u64,
    variant: HighlightVariant,
    radius: f64,
    primary_rgb: (f64, f64, f64),
    error_rgb: (f64, f64, f64),
}

struct ButtonWidgets {
    button: Button,
    icon_label: Label,
    text_label: Option<Label>,
    tooltip: Popover,
    tooltip_label: Label,
    tooltip_hovered: Rc<Cell<bool>>,
    tooltip_timeout: Rc<RefCell<Option<glib::SourceId>>>,
}

/// Per-button wiring payload collected at build time so the wiring loop
/// keeps the handles directly and never re-indexes `state.widgets`
/// (no unwrap, no duplicate lookups).
struct ActionButtonRef {
    idx: usize,
    button: Button,
    tooltip: glib::WeakRef<Popover>,
    tooltip_hovered: Rc<Cell<bool>>,
    tooltip_timeout: Rc<RefCell<Option<glib::SourceId>>>,
}

struct ToolsState {
    items: Vec<ItemSpec>,
    xs: RefCell<Vec<f64>>,
    widths: RefCell<Vec<f64>>,
    current: Cell<usize>,
    is_recording: Cell<bool>,
    record_started_at: RefCell<Option<Instant>>,
    hl: Rc<RefCell<Hl>>,
    area: DrawingArea,
    widgets: Vec<Option<ButtonWidgets>>,
}

pub struct ToolsSurface {
    pub window: gtk4::ApplicationWindow,
}

fn next_valid(items: &[ItemSpec], current: usize, step: i32) -> usize {
    let n = items.len() as i32;
    let mut next = current as i32;
    for _ in 0..n {
        next = (next + step + n) % n;
        if items[next as usize].action.is_some() {
            return next as usize;
        }
    }
    current
}

impl ToolsState {
    fn apply_selection_classes(&self) {
        let cur = self.current.get();
        let recording = self.is_recording.get();
        for (idx, entry) in self.widgets.iter().enumerate() {
            let Some(w) = entry else { continue };
            for cls in ["sel", "sel-err"] {
                w.icon_label.remove_css_class(cls);
                if let Some(tl) = &w.text_label {
                    tl.remove_css_class(cls);
                }
            }
            if idx == cur {
                let cls = match highlight_variant_for(&self.items, idx, recording) {
                    HighlightVariant::Error => "sel-err",
                    HighlightVariant::Primary => "sel",
                };
                w.icon_label.add_css_class(cls);
                if let Some(tl) = &w.text_label {
                    tl.add_css_class(cls);
                }
            }
        }
    }

    fn recompute_geometry(&self) {
        let mut xs = Vec::with_capacity(self.items.len());
        let mut widths = Vec::with_capacity(self.items.len());
        let mut x = 0.0;
        for (i, it) in self.items.iter().enumerate() {
            let w = if it.action.is_some() {
                if let Some(Some(bw)) = self.widgets.get(i) {
                    let (_, nat) = bw.button.preferred_size();
                    (nat.width() as f64).max(BUTTON)
                } else {
                    BUTTON
                }
            } else {
                SEP_W
            };
            xs.push(x);
            widths.push(w);
            x += w + if i + 1 < self.items.len() {
                SPACING
            } else {
                0.0
            };
        }
        let cur = self.current.get();
        let target = Rect4 {
            x: xs[cur],
            w: widths[cur],
        };
        *self.xs.borrow_mut() = xs;
        *self.widths.borrow_mut() = widths;
        self.area.set_size_request(x.ceil() as i32, BUTTON as i32);
        {
            let mut h = self.hl.borrow_mut();
            h.to = target;
            if h.t0 < 0 {
                h.t1 = target;
                h.t2 = target;
            }
        }
        self.area.queue_draw();
    }

    fn refresh_palette_and_tooltips(&self) {
        let palette = ThemePalette::load();
        let p_rgb = parse_hex_rgb(&palette.primary);
        let e_rgb = parse_hex_rgb(&palette.error);
        let radius = hl_radius();
        let lang = i18n::resolve_language();
        let recording = self.is_recording.get();

        {
            let mut h = self.hl.borrow_mut();
            h.primary_rgb = p_rgb;
            h.error_rgb = e_rgb;
            h.radius = radius;
            h.variant = highlight_variant_for(&self.items, self.current.get(), recording);
        }

        for (idx, spec) in self.items.iter().enumerate() {
            if let Some(Some(bw)) = self.widgets.get(idx) {
                let tip = resolve_tooltip(spec, recording, &lang);
                bw.tooltip_label.set_text(&tip);
            }
        }
    }

    fn refresh_mirror_icon(&self) {
        let visible = mirror_visible();
        for (idx, spec) in self.items.iter().enumerate() {
            if spec.action == Some(Action::Mirror)
                && let Some(Some(bw)) = self.widgets.get(idx)
            {
                bw.icon_label.set_text(if visible {
                    icons::WEBCAM_SLASH
                } else {
                    icons::WEBCAM
                });
            }
        }
    }

    fn apply_recording_state(&self, recording: bool, elapsed_ms: u64) {
        let prev = self.is_recording.replace(recording);
        if recording {
            let started = Instant::now() - Duration::from_millis(elapsed_ms);
            *self.record_started_at.borrow_mut() = Some(started);
        } else {
            *self.record_started_at.borrow_mut() = None;
        }

        let lang = i18n::resolve_language();
        for (idx, spec) in self.items.iter().enumerate() {
            if spec.action == Some(Action::Record)
                && let Some(Some(bw)) = self.widgets.get(idx)
            {
                bw.icon_label.set_text(if recording {
                    icons::STOP
                } else {
                    icons::RECORD_SCREEN
                });
                if let Some(tl) = &bw.text_label {
                    if recording {
                        tl.set_text(&format_duration(elapsed_ms));
                        tl.set_visible(true);
                        bw.button.set_size_request(-1, BUTTON as i32);
                    } else {
                        tl.set_text("");
                        tl.set_visible(false);
                        bw.button.set_size_request(BUTTON as i32, BUTTON as i32);
                    }
                }
                let tip = resolve_tooltip(spec, recording, &lang);
                bw.tooltip_label.set_text(&tip);
            }
        }

        self.hl.borrow_mut().variant =
            highlight_variant_for(&self.items, self.current.get(), recording);
        self.apply_selection_classes();
        if prev != recording || recording {
            self.recompute_geometry();
        }
    }

    fn tick_recording_duration(&self) {
        if !self.is_recording.get() {
            return;
        }
        let elapsed_ms = self
            .record_started_at
            .borrow()
            .map(|t| t.elapsed().as_millis() as u64)
            .unwrap_or(0);
        for (idx, spec) in self.items.iter().enumerate() {
            if spec.action == Some(Action::Record)
                && let Some(Some(bw)) = self.widgets.get(idx)
                && let Some(tl) = &bw.text_label
            {
                tl.set_text(&format_duration(elapsed_ms));
            }
        }
        self.recompute_geometry();
    }

    fn sync_from_daemon(&self) {
        if let Ok(status) = crate::shell::backend::call("recorder.status", serde_json::json!({})) {
            let recording = status
                .get("recording")
                .and_then(serde_json::Value::as_bool)
                .unwrap_or(false);
            let elapsed_ms = status
                .get("elapsedMs")
                .and_then(serde_json::Value::as_u64)
                .unwrap_or(0);
            self.apply_recording_state(recording, elapsed_ms);
        } else {
            self.apply_recording_state(false, 0);
        }
    }

    fn set_current(self: &Rc<Self>, idx: usize) {
        if idx == self.current.get() || self.items[idx].action.is_none() {
            return;
        }
        self.current.set(idx);
        let variant = highlight_variant_for(&self.items, idx, self.is_recording.get());
        self.apply_selection_classes();

        let target = {
            let xs = self.xs.borrow();
            let widths = self.widths.borrow();
            Rect4 {
                x: xs[idx],
                w: widths[idx],
            }
        };

        let duration_ms = Motion::load().duration_ms;
        if duration_ms == 0 {
            let mut h = self.hl.borrow_mut();
            h.r#gen += 1;
            h.t1 = target;
            h.t2 = target;
            h.to = target;
            h.t0 = -1;
            h.variant = variant;
            drop(h);
            self.area.queue_draw();
            return;
        }

        let fast_us = duration_ms as f64 * 1000.0 / 3.0;
        let slow_us = duration_ms as f64 * 1000.0;
        let r#gen = {
            let mut h = self.hl.borrow_mut();
            h.r#gen += 1;
            h.from1 = h.t1;
            h.from2 = h.t2;
            h.to = target;
            h.t0 = -1;
            h.variant = variant;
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
            if h.t0 < 0 {
                h.t0 = now;
            }
            let el = (now - h.t0) as f64;
            let p1 = out_sine((el / fast_us).clamp(0.0, 1.0));
            let p2 = out_sine((el / slow_us).clamp(0.0, 1.0));
            h.t1 = Rect4 {
                x: h.from1.x + (h.to.x - h.from1.x) * p1,
                w: h.from1.w + (h.to.w - h.from1.w) * p1,
            };
            h.t2 = Rect4 {
                x: h.from2.x + (h.to.x - h.from2.x) * p2,
                w: h.from2.w + (h.to.w - h.from2.w) * p2,
            };
            let finished = el >= slow_us;
            if finished {
                h.t0 = -1;
            }
            drop(h);
            me.area.queue_draw();
            if finished {
                glib::ControlFlow::Break
            } else {
                glib::ControlFlow::Continue
            }
        });
    }

    fn dismiss_all_tooltips(&self) {
        for entry in &self.widgets {
            let Some(bw) = entry else { continue };
            bw.tooltip_hovered.set(false);
            if let Some(source) = bw.tooltip_timeout.borrow_mut().take() {
                crate::shell::animation::safe_remove_source(source);
            }
            bw.tooltip.popdown();
        }
    }

    fn trigger(&self, idx: usize) {
        let Some(action) = self.items[idx].action else {
            return;
        };
        self.dismiss_all_tooltips();
        crate::surfaces::effects::morph::request_close();

        if action == Action::Mirror {
            let visible = toggle_mirror_visibility();
            MIRROR_VISIBLE.store(visible, Ordering::Relaxed);
            self.refresh_mirror_icon();
            return;
        }

        let home = crate::shared::paths::home_dir()
            .to_string_lossy()
            .into_owned();
        glib::timeout_add_local_once(Duration::from_millis(50), move || match action {
            Action::Screenshot => {
                crate::surfaces::capture::region_select::begin(
                    crate::surfaces::capture::region_select::RegionAction::Screenshot,
                );
            }
            Action::ScreenshotsDir => {
                let uri =
                    crate::shared::app_launch::file_uri(&format!("{home}/Pictures/Screenshots"));
                let _ = crate::shared::app_launch::open_uri(&uri);
            }
            Action::Record => {
                crate::shell::backend::async_call(
                    "recorder.status",
                    serde_json::json!({}),
                    |status| {
                        let recording = status
                            .ok()
                            .and_then(|s| s.get("recording").and_then(serde_json::Value::as_bool))
                            .unwrap_or(false);
                        if recording {
                            crate::shell::backend::async_call(
                                "recorder.stop",
                                serde_json::json!({}),
                                |_| {},
                            );
                        } else {
                            trigger_screenrecord_open();
                        }
                    },
                );
            }
            Action::RecordingsDir => {
                let uri = crate::shared::app_launch::file_uri(&format!("{home}/Videos/Recordings"));
                let _ = crate::shared::app_launch::open_uri(&uri);
            }
            Action::ColorPicker => crate::surfaces::capture::region_select::begin(
                crate::surfaces::capture::region_select::RegionAction::Pick,
            ),
            Action::Ocr => crate::surfaces::capture::region_select::begin(
                crate::surfaces::capture::region_select::RegionAction::Ocr,
            ),
            Action::Qr => crate::surfaces::capture::region_select::begin(
                crate::surfaces::capture::region_select::RegionAction::Barcode,
            ),
            Action::Lens => crate::surfaces::capture::region_select::begin(
                crate::surfaces::capture::region_select::RegionAction::Lens,
            ),
            Action::Mirror => {}
            Action::Vault => {
                crate::shell::backend::async_call(
                    "vault.status",
                    serde_json::json!({}),
                    |status| {
                        let method = if status
                            .ok()
                            .and_then(|state| {
                                state.get("unlocked").and_then(serde_json::Value::as_bool)
                            })
                            .unwrap_or(false)
                        {
                            "vault.lock"
                        } else {
                            "vault.unlock"
                        };
                        crate::shell::backend::async_call(method, serde_json::json!({}), |_| {});
                    },
                );
            }
        });
    }
}

impl ToolsSurface {
    pub fn new(app: &gtk4::Application) -> Self {
        let window = gtk4::ApplicationWindow::new(app);
        let palette = ThemePalette::load();
        let primary_rgb = parse_hex_rgb(&palette.primary);
        let error_rgb = parse_hex_rgb(&palette.error);
        let lang = i18n::resolve_language();

        let list = item_specs();
        let mut xs = Vec::with_capacity(list.len());
        let mut widths = Vec::with_capacity(list.len());
        let mut x = 0.0;
        for (i, it) in list.iter().enumerate() {
            let w = if it.action.is_some() { BUTTON } else { SEP_W };
            xs.push(x);
            widths.push(w);
            x += w + if i + 1 < list.len() { SPACING } else { 0.0 };
        }
        let total_w = x;

        let hl = Rc::new(RefCell::new(Hl {
            t1: Rect4 {
                x: xs[0],
                w: widths[0],
            },
            t2: Rect4 {
                x: xs[0],
                w: widths[0],
            },
            from1: Rect4::default(),
            from2: Rect4::default(),
            to: Rect4 {
                x: xs[0],
                w: widths[0],
            },
            t0: -1,
            r#gen: 0,
            variant: HighlightVariant::Primary,
            radius: hl_radius(),
            primary_rgb,
            error_rgb,
        }));

        let area = DrawingArea::new();
        area.set_size_request(total_w.ceil() as i32, BUTTON as i32);
        area.set_valign(gtk4::Align::Center);
        area.set_halign(gtk4::Align::Center);
        let hl_weak = Rc::downgrade(&hl);
        area.set_draw_func(move |_, cr, _w, h| {
            let Some(hl) = hl_weak.upgrade() else { return };
            let s = hl.borrow();
            let x0 = s.t1.x.min(s.t2.x);
            let x1 = (s.t1.x + s.t1.w).max(s.t2.x + s.t2.w);
            let (w, hh) = (x1 - x0, h as f64);
            let r = s.radius.min(w / 2.0).min(hh / 2.0);
            cr.new_sub_path();
            cr.arc(x0 + w - r, r, r, -FRAC_PI_2, 0.0);
            cr.arc(x0 + w - r, hh - r, r, 0.0, FRAC_PI_2);
            cr.arc(x0 + r, hh - r, r, FRAC_PI_2, 2.0 * FRAC_PI_2);
            cr.arc(x0 + r, r, r, 2.0 * FRAC_PI_2, 3.0 * FRAC_PI_2);
            cr.close_path();
            let rgb = match s.variant {
                HighlightVariant::Error => s.error_rgb,
                HighlightVariant::Primary => s.primary_rgb,
            };
            cr.set_source_rgb(rgb.0, rgb.1, rgb.2);
            let _ = cr.fill();
        });

        let row = Box::new(Orientation::Horizontal, SPACING as i32);
        row.set_halign(gtk4::Align::Center);
        row.set_valign(gtk4::Align::Center);
        let mut widgets: Vec<Option<ButtonWidgets>> = Vec::with_capacity(list.len());
        // Carries everything the wiring loop below needs per button, so it
        // never has to re-index `state.widgets` (no unwrap, no duplicate lookups).
        let mut action_buttons: Vec<ActionButtonRef> = Vec::new();

        for (idx, it) in list.iter().enumerate() {
            if it.action.is_none() {
                let wrap = Box::new(Orientation::Vertical, 0);
                wrap.set_size_request(SEP_W as i32, BUTTON as i32);
                let sep = Box::new(Orientation::Vertical, 0);
                sep.add_css_class("qml-sep");
                sep.set_size_request(SEP_W as i32, SEP_H);
                sep.set_valign(gtk4::Align::Center);
                sep.set_vexpand(true);
                wrap.append(&sep);
                row.append(&wrap);
                widgets.push(None);
                continue;
            }

            let btn = Button::new();
            btn.add_css_class("qml-action-btn");
            btn.set_size_request(BUTTON as i32, BUTTON as i32);
            btn.set_focusable(false);
            let tip = resolve_tooltip(it, false, &lang);

            let tooltip = Popover::new();
            tooltip.set_parent(&btn);
            tooltip.set_has_arrow(false);
            tooltip.set_autohide(false);
            tooltip.set_position(gtk4::PositionType::Bottom);
            tooltip.set_offset(0, 4);
            tooltip.add_css_class("styled-tooltip");
            let tooltip_label = Label::new(Some(&tip));
            tooltip_label.add_css_class("styled-tooltip-title");
            tooltip.set_child(Some(&tooltip_label));

            let inner = Box::new(Orientation::Horizontal, 0);
            inner.set_halign(gtk4::Align::Center);
            inner.set_valign(gtk4::Align::Center);
            let icon_lbl = Label::new(Some(it.icon));
            icon_lbl.add_css_class("qml-action-icon");
            icon_lbl.set_size_request(BUTTON as i32, BUTTON as i32);
            icon_lbl.set_halign(gtk4::Align::Center);
            icon_lbl.set_valign(gtk4::Align::Center);
            icon_lbl.set_xalign(0.5);
            icon_lbl.set_yalign(0.5);
            inner.append(&icon_lbl);

            let text_label = if it.action == Some(Action::Record) {
                let tl = Label::new(None);
                tl.add_css_class("qml-action-text");
                tl.set_margin_end(TEXT_SPACING);
                tl.set_valign(gtk4::Align::Center);
                tl.set_visible(false);
                inner.append(&tl);
                Some(tl)
            } else {
                None
            };

            btn.set_child(Some(&inner));
            row.append(&btn);
            let tooltip_hovered = Rc::new(Cell::new(false));
            let tooltip_timeout = Rc::new(RefCell::new(None));
            action_buttons.push(ActionButtonRef {
                idx,
                button: btn.clone(),
                tooltip: tooltip.downgrade(),
                tooltip_hovered: Rc::clone(&tooltip_hovered),
                tooltip_timeout: Rc::clone(&tooltip_timeout),
            });
            widgets.push(Some(ButtonWidgets {
                button: btn,
                icon_label: icon_lbl,
                text_label,
                tooltip,
                tooltip_label,
                tooltip_hovered,
                tooltip_timeout,
            }));
        }

        let state = Rc::new(ToolsState {
            items: list,
            xs: RefCell::new(xs),
            widths: RefCell::new(widths),
            current: Cell::new(0),
            is_recording: Cell::new(false),
            record_started_at: RefCell::new(None),
            hl,
            area: area.clone(),
            widgets,
        });
        state.apply_selection_classes();

        for ab in action_buttons {
            let ActionButtonRef {
                idx,
                button: btn,
                tooltip,
                tooltip_hovered,
                tooltip_timeout,
            } = ab;
            let st_weak = Rc::downgrade(&state);
            // The enter closure moves these in; the leave closure gets clones.
            let leave_tooltip = tooltip.clone();
            let leave_hovered = Rc::clone(&tooltip_hovered);
            let leave_timeout = Rc::clone(&tooltip_timeout);
            let motion = EventControllerMotion::new();
            motion.connect_enter(move |_, _, _| {
                if let Some(st) = st_weak.upgrade() {
                    st.set_current(idx);
                }
                tooltip_hovered.set(true);
                if let Some(source) = tooltip_timeout.borrow_mut().take() {
                    crate::shell::animation::safe_remove_source(source);
                }
                let tip_weak = tooltip.clone();
                let is_hovered = Rc::clone(&tooltip_hovered);
                let pending = Rc::clone(&tooltip_timeout);
                let source = glib::timeout_add_local_once(Duration::from_millis(500), move || {
                    pending.borrow_mut().take();
                    if is_hovered.get()
                        && let Some(tip) = tip_weak.upgrade()
                        && tip.parent().is_some_and(|p| p.is_mapped())
                    {
                        tip.popup();
                    }
                });
                *tooltip_timeout.borrow_mut() = Some(source);
            });
            motion.connect_leave(move |_| {
                leave_hovered.set(false);
                if let Some(source) = leave_timeout.borrow_mut().take() {
                    crate::shell::animation::safe_remove_source(source);
                }
                if let Some(tip) = leave_tooltip.upgrade() {
                    tip.popdown();
                }
            });
            btn.add_controller(motion);

            let st_weak = Rc::downgrade(&state);
            btn.connect_clicked(move |_| {
                if let Some(st) = st_weak.upgrade() {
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

        let st_unmap = Rc::downgrade(&state);
        row.connect_unmap(move |_| {
            if let Some(st) = st_unmap.upgrade() {
                st.dismiss_all_tooltips();
            }
        });

        let st_weak = Rc::downgrade(&state);
        let overlay_weak = overlay.downgrade();
        glib::timeout_add_local(Duration::from_millis(1000), move || {
            let Some(st) = st_weak.upgrade() else {
                return glib::ControlFlow::Break;
            };
            let Some(ov) = overlay_weak.upgrade() else {
                return glib::ControlFlow::Break;
            };
            if ov.is_mapped() && st.is_recording.get() {
                st.tick_recording_duration();
            }
            glib::ControlFlow::Continue
        });

        let key_controller = EventControllerKey::new();
        key_controller.connect_key_pressed(|_, key, _, _| {
            if handle_key(key) {
                glib::Propagation::Stop
            } else {
                glib::Propagation::Proceed
            }
        });
        window.add_controller(key_controller);

        window.set_child(Some(&overlay));
        STATE.with(|s| *s.borrow_mut() = Some(Rc::clone(&state)));
        Self { window }
    }
}

pub fn prepare() {
    let st = STATE.with(|s| s.borrow().clone());
    if let Some(st) = st {
        st.refresh_palette_and_tooltips();
        st.refresh_mirror_icon();
        st.sync_from_daemon();
    }
}

/// `ActionGrid.Keys.onPressed`: arrows move the highlight, Enter/Space trigger, Esc closes.
pub fn handle_key(key: gdk::Key) -> bool {
    if key == gdk::Key::Escape {
        crate::surfaces::effects::morph::request_close();
        return true;
    }
    let st = STATE.with(|s| s.borrow().clone());
    let Some(st) = st else { return false };
    let cur = st.current.get();
    match key {
        gdk::Key::Right | gdk::Key::Down => {
            let next = next_valid(&st.items, cur, 1);
            st.set_current(next);
            true
        }
        gdk::Key::Left | gdk::Key::Up => {
            let next = next_valid(&st.items, cur, -1);
            st.set_current(next);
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
#[path = "../../../test/surfaces/menus/tools/tests.rs"]
mod tests;
