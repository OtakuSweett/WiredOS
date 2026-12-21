//! `Layer::Overlay` click-through outside the container, `radius: Styling.radius(8)`,
//! default `300x300` (or `480x300` wide), horizontally flipped by default, draggable,
//! 4 corner resize handles (min width 150), hover controls fade (200ms), native
//! GStreamer camera feed delegated to ephemeral `wiredos-helper camera-feed`.

use crate::shell::config::WiredConfig;
use crate::shell::icons;
use crate::theme::{ThemePalette, parse_hex_rgb};
use gtk4::cairo;
use gtk4::gdk;
use gtk4::glib;
use gtk4::prelude::*;
use gtk4::{
    Application, ApplicationWindow, Box, Button, DrawingArea, EventControllerMotion, Fixed,
    GestureDrag, Label, Orientation, Overlay,
};
use gtk4_layer_shell::{Edge, KeyboardMode, Layer, LayerShell};
use std::cell::{Cell, RefCell};
use std::f64::consts::{FRAC_PI_2, PI};
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use std::time::Duration;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MirrorRect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ResizeCorner {
    BottomRight = 0,
    BottomLeft = 1,
    TopRight = 2,
    TopLeft = 3,
}

#[derive(Clone)]
struct FrameBuffer {
    width: i32,
    height: i32,
    stride: i32,
    bgrx: Vec<u8>,
}

struct CameraFeed {
    child: std::process::Child,
    latest: Arc<Mutex<Option<FrameBuffer>>>,
}

impl CameraFeed {
    fn start() -> Option<Self> {
        use std::io::Read;
        let mut child = std::process::Command::new(crate::shared::paths::helper_binary())
            .arg("camera-feed")
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::null())
            .spawn()
            .ok()?;
        let mut stdout = child.stdout.take()?;
        let latest: Arc<Mutex<Option<FrameBuffer>>> = Arc::new(Mutex::new(None));
        let slot = Arc::clone(&latest);
        std::thread::Builder::new()
            .name("mirror-reader".to_owned())
            .spawn(move || {
                let mut hdr = [0u8; 12];
                while stdout.read_exact(&mut hdr).is_ok() {
                    let w = u32::from_le_bytes([hdr[0], hdr[1], hdr[2], hdr[3]]) as i32;
                    let h = u32::from_le_bytes([hdr[4], hdr[5], hdr[6], hdr[7]]) as i32;
                    let len = u32::from_le_bytes([hdr[8], hdr[9], hdr[10], hdr[11]]) as usize;
                    if w <= 0 || h <= 0 || len == 0 || len > 32 * 1024 * 1024 {
                        break;
                    }
                    let mut buf = vec![0u8; len];
                    if stdout.read_exact(&mut buf).is_err() {
                        break;
                    }
                    if let Ok(mut guard) = slot.lock() {
                        *guard = Some(FrameBuffer {
                            width: w,
                            height: h,
                            stride: w * 4,
                            bgrx: buf,
                        });
                    }
                }
            })
            .ok()?;
        Some(Self { child, latest })
    }

    fn stop(mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

pub fn apply_resize(
    corner: u8,
    start: MirrorRect,
    dx: f64,
    dy: f64,
    is_square: bool,
) -> MirrorRect {
    let _ = dy;
    let mut new_w = match corner {
        0 | 2 => (start.w + dx).max(150.0),
        _ => (start.w - dx).max(150.0),
    };
    let mut new_h = if is_square {
        new_w
    } else if start.h > 0.0 {
        new_w / (start.w / start.h)
    } else {
        start.h
    };
    new_w = new_w.round();
    new_h = new_h.round();
    let new_x = match corner {
        1 | 3 => start.x + (start.w - new_w),
        _ => start.x,
    };
    let new_y = match corner {
        2 | 3 => start.y + (start.h - new_h),
        _ => start.y,
    };
    MirrorRect {
        x: new_x,
        y: new_y,
        w: new_w,
        h: new_h,
    }
}

fn container_radius() -> f64 {
    let roundness = WiredConfig::qml_theme_integer("roundness", 16);
    if roundness > 0 {
        f64::from(roundness + 8)
    } else {
        0.0
    }
}

struct MirrorState {
    window: ApplicationWindow,
    fixed: Fixed,
    container: Overlay,
    video_area: DrawingArea,
    controls: Box,
    ratio_icon: Label,
    handles: Vec<DrawingArea>,
    rect: Cell<MirrorRect>,
    screen_size: Cell<(i32, i32)>,
    is_square: Cell<bool>,
    is_flipped: Cell<bool>,
    hovered: Cell<bool>,
    interacting: Cell<bool>,
    controls_opacity: Cell<f64>,
    controls_gen: Cell<u64>,
    primary_rgb: Cell<(f64, f64, f64)>,
    feed: RefCell<Option<CameraFeed>>,
    frame_timer: RefCell<Option<glib::SourceId>>,
}

thread_local! {
    static MIRROR: RefCell<Option<Rc<MirrorState>>> = const { RefCell::new(None) };
}

pub fn install(app: &Application) {
    let state = MirrorState::new(app);
    MIRROR.with(|slot| *slot.borrow_mut() = Some(state));
}

pub fn toggle() -> bool {
    MIRROR.with(|slot| {
        if let Some(st) = slot.borrow().clone() {
            let next = !st.window.is_visible();
            if next {
                st.show();
            } else {
                st.hide();
            }
            next
        } else {
            false
        }
    })
}

fn rounded_clip(cr: &cairo::Context, w: f64, h: f64, radius: f64) {
    let r = radius.min(w / 2.0).min(h / 2.0).max(0.0);
    cr.new_sub_path();
    cr.arc(w - r, r, r, -FRAC_PI_2, 0.0);
    cr.arc(w - r, h - r, r, 0.0, FRAC_PI_2);
    cr.arc(r, h - r, r, FRAC_PI_2, PI);
    cr.arc(r, r, r, PI, 3.0 * FRAC_PI_2);
    cr.close_path();
}

impl MirrorState {
    fn new(app: &Application) -> Rc<Self> {
        let window = ApplicationWindow::builder()
            .application(app)
            .title("WiredOS Mirror")
            .build();
        window.init_layer_shell();
        window.set_namespace(Some("wiredos-mirror"));
        window.set_layer(Layer::Overlay);
        window.set_keyboard_mode(KeyboardMode::None);
        window.set_exclusive_zone(-1);
        for edge in [Edge::Top, Edge::Bottom, Edge::Left, Edge::Right] {
            window.set_anchor(edge, true);
            window.set_margin(edge, 0);
        }

        let palette = ThemePalette::load();
        // `Styling.srItem("overprimary")` (dynamic `srOverPrimary.itemColor`,
        // falling back to `primary`), so resolve it the same way instead of
        // pinning the raw `primary` token.
        let primary_rgb = parse_hex_rgb(&palette.sr_item("overprimary"));

        let fixed = Fixed::new();
        let container = Overlay::new();
        container.set_size_request(300, 300);

        let video_area = DrawingArea::new();
        video_area.set_size_request(300, 300);
        video_area.set_hexpand(true);
        video_area.set_vexpand(true);
        container.set_child(Some(&video_area));

        // Hover controls row (40x40 circular buttons, spacing 16, bottomMargin 20)
        let controls = Box::new(Orientation::Horizontal, 16);
        controls.set_halign(gtk4::Align::Center);
        controls.set_valign(gtk4::Align::End);
        controls.set_margin_bottom(20);
        controls.set_opacity(0.0);

        let ratio_btn = Button::new();
        ratio_btn.add_css_class("mirror-btn");
        ratio_btn.set_size_request(40, 40);
        let ratio_icon = Label::new(Some(icons::ARROWS_OUT));
        ratio_btn.set_child(Some(&ratio_icon));

        let flip_btn = Button::new();
        flip_btn.add_css_class("mirror-btn");
        flip_btn.set_size_request(40, 40);
        flip_btn.set_child(Some(&Label::new(Some(icons::FLIP_X))));

        let close_btn = Button::new();
        close_btn.add_css_class("mirror-btn-close");
        close_btn.set_size_request(40, 40);
        let close_label = Label::new(Some(icons::CANCEL));
        close_btn.set_child(Some(&close_label));
        // (the dynamic `srError.itemColor`, falling back to `overError`), not a
        // fixed token. The shared `.mirror-btn-close label` CSS pins `over_error`,
        // so override it with the resolved color via Pango markup foreground (the
        // convention used across the port, e.g. color_button.rs / dashboard.rs),
        // matching the dynamic `sr_item("error")` convention.
        let error_color = ThemePalette::load().sr_item("error");
        close_label.set_markup(&format!(
            "<span foreground=\"{error_color}\">{}</span>",
            icons::CANCEL
        ));

        controls.append(&ratio_btn);
        controls.append(&flip_btn);
        controls.append(&close_btn);
        container.add_overlay(&controls);

        // 4 Resize handles (20x20 corners)
        let corners = [
            (
                ResizeCorner::BottomRight,
                gtk4::Align::End,
                gtk4::Align::End,
                "nwse-resize",
            ),
            (
                ResizeCorner::BottomLeft,
                gtk4::Align::Start,
                gtk4::Align::End,
                "nesw-resize",
            ),
            (
                ResizeCorner::TopRight,
                gtk4::Align::End,
                gtk4::Align::Start,
                "nesw-resize",
            ),
            (
                ResizeCorner::TopLeft,
                gtk4::Align::Start,
                gtk4::Align::Start,
                "nwse-resize",
            ),
        ];
        let mut handles = Vec::with_capacity(4);
        for (_, halign, valign, cursor_name) in corners {
            let handle = DrawingArea::new();
            handle.set_size_request(20, 20);
            handle.set_halign(halign);
            handle.set_valign(valign);
            if let Some(c) = gdk::Cursor::from_name(cursor_name, None) {
                handle.set_cursor(Some(&c));
            }
            container.add_overlay(&handle);
            handles.push(handle);
        }

        fixed.put(&container, 100.0, 100.0);
        window.set_child(Some(&fixed));
        window.set_visible(false);

        let state = Rc::new(Self {
            window,
            fixed,
            container,
            video_area,
            controls,
            ratio_icon,
            handles,
            rect: Cell::new(MirrorRect {
                x: 100.0,
                y: 100.0,
                w: 300.0,
                h: 300.0,
            }),
            screen_size: Cell::new((1920, 1080)),
            is_square: Cell::new(true),
            is_flipped: Cell::new(true),
            hovered: Cell::new(false),
            interacting: Cell::new(false),
            controls_opacity: Cell::new(0.0),
            controls_gen: Cell::new(0),
            primary_rgb: Cell::new(primary_rgb),
            feed: RefCell::new(None),
            frame_timer: RefCell::new(None),
        });

        state.wire_callbacks();
        state
    }

    fn wire_callbacks(self: &Rc<Self>) {
        // Video draw func
        let st_v = Rc::downgrade(self);
        self.video_area.set_draw_func(move |_, cr, w, h| {
            let Some(st) = st_v.upgrade() else { return };
            let (wf, hf) = (f64::from(w), f64::from(h));
            rounded_clip(cr, wf, hf, container_radius());
            cr.clip();

            let latest = st
                .feed
                .borrow()
                .as_ref()
                .and_then(|f| f.latest.lock().ok().and_then(|g| g.clone()));
            if let Some(frame) = latest
                && frame.width > 0
                && frame.height > 0
                && let Ok(surf) = cairo::ImageSurface::create_for_data(
                    frame.bgrx,
                    cairo::Format::Rgb24,
                    frame.width,
                    frame.height,
                    frame.stride,
                )
            {
                let fw = f64::from(frame.width);
                let fh = f64::from(frame.height);
                let scale = (wf / fw).max(hf / fh);
                let _ = cr.save();
                cr.translate(wf / 2.0, hf / 2.0);
                if st.is_flipped.get() {
                    cr.scale(-scale, scale);
                } else {
                    cr.scale(scale, scale);
                }
                cr.translate(-fw / 2.0, -fh / 2.0);
                let _ = cr.set_source_surface(&surf, 0.0, 0.0);
                let _ = cr.paint();
                let _ = cr.restore();
                return;
            }
            cr.set_source_rgb(0.0, 0.0, 0.0);
            let _ = cr.paint();
        });

        // Container hover fade (200ms)
        let motion = EventControllerMotion::new();
        let st_enter = Rc::downgrade(self);
        motion.connect_enter(move |_, _, _| {
            if let Some(st) = st_enter.upgrade() {
                st.hovered.set(true);
                st.animate_hover(1.0);
            }
        });
        let st_leave = Rc::downgrade(self);
        motion.connect_leave(move |_| {
            if let Some(st) = st_leave.upgrade() {
                st.hovered.set(false);
                st.animate_hover(0.0);
            }
        });
        self.container.add_controller(motion);

        // Dragging on video_area
        let drag = GestureDrag::new();
        let drag_start = Rc::new(Cell::new((0.0, 0.0)));
        let st_db = Rc::downgrade(self);
        let ds_b = Rc::downgrade(&drag_start);
        drag.connect_drag_begin(move |_, _, _| {
            if let (Some(st), Some(ds)) = (st_db.upgrade(), ds_b.upgrade()) {
                let r = st.rect.get();
                ds.set((r.x, r.y));
                st.interacting.set(true);
                st.update_input_mask();
            }
        });
        let st_du = Rc::downgrade(self);
        let ds_u = Rc::downgrade(&drag_start);
        drag.connect_drag_update(move |_, dx, dy| {
            if let (Some(st), Some(ds)) = (st_du.upgrade(), ds_u.upgrade()) {
                let (sx, sy) = ds.get();
                let mut r = st.rect.get();
                r.x = sx + dx;
                r.y = sy + dy;
                st.apply_rect(r);
            }
        });
        let st_de = Rc::downgrade(self);
        drag.connect_drag_end(move |_, _, _| {
            if let Some(st) = st_de.upgrade() {
                st.interacting.set(false);
                st.update_input_mask();
            }
        });
        self.video_area.add_controller(drag);

        // Ratio toggle button
        let st_r = Rc::downgrade(self);
        if let Some(btn) = self
            .controls
            .first_child()
            .and_then(|w| w.downcast::<Button>().ok())
        {
            btn.connect_clicked(move |_| {
                let Some(st) = st_r.upgrade() else { return };
                let sq = !st.is_square.get();
                st.is_square.set(sq);
                st.ratio_icon
                    .set_text(if sq { icons::ARROWS_OUT } else { icons::CROP });
                let mut r = st.rect.get();
                r.w = if sq { 300.0 } else { 480.0 };
                r.h = 300.0;
                st.apply_rect(r);
            });
            if let Some(flip_btn) = btn.next_sibling().and_then(|w| w.downcast::<Button>().ok()) {
                let st_f = Rc::downgrade(self);
                flip_btn.connect_clicked(move |_| {
                    if let Some(st) = st_f.upgrade() {
                        st.is_flipped.set(!st.is_flipped.get());
                        st.video_area.queue_draw();
                    }
                });
                if let Some(close_btn) = flip_btn
                    .next_sibling()
                    .and_then(|w| w.downcast::<Button>().ok())
                {
                    let st_c = Rc::downgrade(self);
                    close_btn.connect_clicked(move |_| {
                        if let Some(st) = st_c.upgrade() {
                            st.hide();
                            crate::surfaces::menus::tools::set_mirror_visible(false);
                        }
                    });
                }
            }
        }

        // 4 Resize corner handles
        for (corner_idx, handle) in self.handles.iter().enumerate() {
            let st_hd = Rc::downgrade(self);
            handle.set_draw_func(move |_, cr, w, h| {
                let Some(st) = st_hd.upgrade() else { return };
                let alpha = st.controls_opacity.get() * 0.8;
                if alpha <= 0.01 {
                    return;
                }
                let rgb = st.primary_rgb.get();
                let icon = if corner_idx == 0 || corner_idx == 3 {
                    icons::CARET_DOUBLE_DOWN
                } else {
                    icons::CARET_DOUBLE_UP
                };
                let angle_deg = match corner_idx {
                    0 => -45.0_f64,
                    1 => 45.0_f64,
                    2 => -135.0_f64,
                    _ => 135.0_f64,
                };
                let _ = cr.save();
                cr.translate(f64::from(w) / 2.0, f64::from(h) / 2.0);
                cr.rotate(angle_deg.to_radians());
                cr.set_source_rgba(rgb.0, rgb.1, rgb.2, alpha);
                cr.select_font_face(
                    "Phosphor-Bold",
                    cairo::FontSlant::Normal,
                    cairo::FontWeight::Bold,
                );
                cr.set_font_size(12.0);
                if let Ok(ext) = cr.text_extents(icon) {
                    cr.move_to(-ext.width() / 2.0, ext.height() / 2.0);
                    let _ = cr.show_text(icon);
                }
                let _ = cr.restore();
            });

            let r_drag = GestureDrag::new();
            let start_rect = Rc::new(Cell::new(self.rect.get()));
            let st_rb = Rc::downgrade(self);
            let sr_b = Rc::downgrade(&start_rect);
            r_drag.connect_drag_begin(move |_, _, _| {
                if let (Some(st), Some(sr)) = (st_rb.upgrade(), sr_b.upgrade()) {
                    sr.set(st.rect.get());
                    st.interacting.set(true);
                    st.update_input_mask();
                }
            });
            let st_ru = Rc::downgrade(self);
            let sr_u = Rc::downgrade(&start_rect);
            r_drag.connect_drag_update(move |_, dx, dy| {
                if let (Some(st), Some(sr)) = (st_ru.upgrade(), sr_u.upgrade()) {
                    let next = apply_resize(corner_idx as u8, sr.get(), dx, dy, st.is_square.get());
                    st.apply_rect(next);
                }
            });
            let st_re = Rc::downgrade(self);
            r_drag.connect_drag_end(move |_, _, _| {
                if let Some(st) = st_re.upgrade() {
                    st.interacting.set(false);
                    st.update_input_mask();
                }
            });
            handle.add_controller(r_drag);
        }
    }

    fn apply_rect(&self, r: MirrorRect) {
        self.rect.set(r);
        self.container.set_size_request(r.w as i32, r.h as i32);
        self.video_area.set_size_request(r.w as i32, r.h as i32);
        self.fixed.move_(&self.container, r.x, r.y);
        self.update_input_mask();
        self.video_area.queue_draw();
    }

    fn update_input_mask(&self) {
        let Some(surface) = self.window.surface() else {
            return;
        };
        let r = self.rect.get();
        let rect = if self.interacting.get() {
            let (sw, sh) = self.screen_size.get();
            cairo::RectangleInt::new(0, 0, sw.max(1), sh.max(1))
        } else {
            cairo::RectangleInt::new(
                r.x.round() as i32,
                r.y.round() as i32,
                r.w as i32,
                r.h as i32,
            )
        };
        let region = cairo::Region::create_rectangle(&rect);
        surface.set_input_region(Some(&region));
    }

    fn animate_hover(self: &Rc<Self>, target: f64) {
        let from = self.controls_opacity.get();
        let r#gen = self.controls_gen.get().wrapping_add(1);
        self.controls_gen.set(r#gen);
        let t0 = Cell::new(-1i64);
        let st_weak = Rc::downgrade(self);
        self.controls.add_tick_callback(move |_, clock| {
            let Some(st) = st_weak.upgrade() else {
                return glib::ControlFlow::Break;
            };
            if st.controls_gen.get() != r#gen {
                return glib::ControlFlow::Break;
            }
            let now = clock.frame_time();
            if t0.get() < 0 {
                t0.set(now);
            }
            let t = ((now - t0.get()) as f64 / 200_000.0).clamp(0.0, 1.0);
            let op = from + (target - from) * t;
            st.controls_opacity.set(op);
            st.controls.set_opacity(op);
            for h in &st.handles {
                h.queue_draw();
            }
            if t >= 1.0 {
                glib::ControlFlow::Break
            } else {
                glib::ControlFlow::Continue
            }
        });
    }

    fn show(self: &Rc<Self>) {
        let palette = ThemePalette::load();
        self.primary_rgb
            .set(parse_hex_rgb(&palette.sr_item("overprimary")));
        if let Some(display) = gdk::Display::default() {
            let mons = display.monitors();
            if let Some(mon) = mons.item(0).and_then(|o| o.downcast::<gdk::Monitor>().ok()) {
                let geom = mon.geometry();
                self.screen_size.set((geom.width(), geom.height()));
                let r = self.rect.get();
                self.apply_rect(MirrorRect {
                    x: f64::from(geom.width()) - r.w - 20.0,
                    y: f64::from(geom.height()) / 2.0 - r.h / 2.0,
                    w: r.w,
                    h: r.h,
                });
            }
        }
        *self.feed.borrow_mut() = CameraFeed::start();
        if self.frame_timer.borrow().is_none() {
            let st_weak = Rc::downgrade(self);
            let id = glib::timeout_add_local(Duration::from_millis(33), move || {
                let Some(st) = st_weak.upgrade() else {
                    return glib::ControlFlow::Break;
                };
                if !st.window.is_visible() {
                    return glib::ControlFlow::Break;
                }
                st.video_area.queue_draw();
                glib::ControlFlow::Continue
            });
            *self.frame_timer.borrow_mut() = Some(id);
        }
        self.window.present();
        self.update_input_mask();
    }

    fn hide(&self) {
        if let Some(id) = self.frame_timer.borrow_mut().take() {
            crate::shell::animation::safe_remove_source(id);
        }
        if let Some(feed) = self.feed.borrow_mut().take() {
            feed.stop();
        }
        self.window.set_visible(false);
    }
}

#[cfg(test)]
#[path = "../../../test/surfaces/capture/mirror/tests.rs"]
mod tests;
