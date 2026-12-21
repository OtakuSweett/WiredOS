//! Short-lived thumbnail shown after a screenshot is saved.

use gtk4::gdk;
use gtk4::glib;
use gtk4::prelude::*;
use gtk4::{Application, ApplicationWindow, Box, Button, Label, Orientation, Picture};
use gtk4_layer_shell::{Edge, KeyboardMode, Layer, LayerShell};
use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;
use std::time::{Duration, Instant};

struct Preview {
    window: ApplicationWindow,
    picture: Picture,
    monitor_rect: Option<(i32, i32, i32, i32)>,
    hovered: Rc<Cell<bool>>,
    hide_at: Rc<Cell<Option<Instant>>>,
    path: Rc<RefCell<PathBuf>>,
}

thread_local! {
    static PREVIEWS: RefCell<Vec<Rc<Preview>>> = const { RefCell::new(Vec::new()) };
}

pub fn install(app: &Application, monitors: &[Option<gdk::Monitor>]) {
    let previews = monitors
        .iter()
        .map(|monitor| Preview::new(app, monitor.as_ref()))
        .collect();
    PREVIEWS.with(|slot| *slot.borrow_mut() = previews);
}

pub fn show(x: i32, y: i32, path: PathBuf) {
    let Some(pixbuf) = crate::surfaces::dashboard::load_pixbuf_any_format(&path) else {
        return;
    };
    show_pixbuf_at(x, y, &pixbuf, path);
}

pub fn show_rgba(x: i32, y: i32, rgba: &image::RgbaImage) {
    let w = rgba.width() as i32;
    let h = rgba.height() as i32;
    if w <= 0 || h <= 0 {
        return;
    }
    let (preview_width, preview_height) = preview_dimensions(f64::from(w), f64::from(h));
    let resized = image::imageops::resize(
        rgba,
        preview_width.max(1) as u32,
        preview_height.max(1) as u32,
        image::imageops::FilterType::Triangle,
    );
    let rw = resized.width() as i32;
    let rh = resized.height() as i32;
    let bytes = glib::Bytes::from_owned(resized.into_raw());
    let texture = gdk::MemoryTexture::new(
        rw,
        rh,
        gdk::MemoryFormat::R8g8b8a8,
        &bytes,
        (rw as usize) * 4,
    );
    show_texture_at(
        x,
        y,
        &texture,
        preview_width,
        preview_height,
        PathBuf::new(),
    );
}

pub fn update_path(path: PathBuf) {
    PREVIEWS.with(|slot| {
        for preview in slot.borrow().iter() {
            if preview.window.is_visible() {
                *preview.path.borrow_mut() = path.clone();
            }
        }
    });
}

fn show_pixbuf_at(x: i32, y: i32, pixbuf: &gtk4::gdk_pixbuf::Pixbuf, path: PathBuf) {
    let width = pixbuf.width().max(1) as f64;
    let height = pixbuf.height().max(1) as f64;
    let (preview_width, preview_height) = preview_dimensions(width, height);
    let scaled = pixbuf
        .scale_simple(
            preview_width.max(1),
            preview_height.max(1),
            gtk4::gdk_pixbuf::InterpType::Bilinear,
        )
        .unwrap_or_else(|| pixbuf.clone());
    let texture = gdk::MemoryTexture::new(
        scaled.width(),
        scaled.height(),
        if scaled.has_alpha() {
            gdk::MemoryFormat::R8g8b8a8
        } else {
            gdk::MemoryFormat::R8g8b8
        },
        &scaled.read_pixel_bytes(),
        scaled.rowstride() as usize,
    );
    show_texture_at(x, y, &texture, preview_width, preview_height, path);
}

fn show_texture_at(
    x: i32,
    y: i32,
    texture: &gdk::MemoryTexture,
    preview_width: i32,
    preview_height: i32,
    path: PathBuf,
) {
    PREVIEWS.with(|slot| {
        let previews = slot.borrow();
        let preview = previews
            .iter()
            .find(|preview| {
                preview
                    .monitor_rect
                    .is_some_and(|(left, top, width, height)| {
                        x >= left
                            && y >= top
                            && i64::from(x) < i64::from(left) + i64::from(width)
                            && i64::from(y) < i64::from(top) + i64::from(height)
                    })
            })
            .or_else(|| previews.first());
        if let Some(preview) = preview {
            preview.show_texture(texture, preview_width, preview_height, path);
        }
    });
}

impl Preview {
    fn new(app: &Application, monitor: Option<&gdk::Monitor>) -> Rc<Self> {
        let window = ApplicationWindow::new(app);
        window.init_layer_shell();
        window.set_namespace(Some("wiredos-screenshot-preview"));
        window.set_layer(Layer::Overlay);
        window.set_keyboard_mode(KeyboardMode::None);
        window.set_exclusive_zone(-1);
        window.set_monitor(monitor);
        window.set_anchor(Edge::Left, true);
        window.set_anchor(Edge::Bottom, true);

        // tracks the row size (set per image in `show`), so no fixed request.
        let root = Box::new(Orientation::Horizontal, 8);
        root.set_margin_start(20);
        root.set_margin_bottom(20);

        let hovered = Rc::new(Cell::new(false));
        let path = Rc::new(RefCell::new(PathBuf::new()));
        let hide_at = Rc::new(Cell::new(None));
        let picture = Picture::new();
        picture.set_can_shrink(true);
        // qtdeclarative qquickpositioners.cpp doPositioning.
        picture.set_valign(gtk4::Align::Start);
        picture.add_css_class("screenshot-preview-image");

        let drag = gtk4::DragSource::new();
        drag.set_actions(gdk::DragAction::COPY);
        let drag_path = Rc::clone(&path);
        let drag_icon = picture.downgrade();
        drag.connect_prepare(move |source, _, _| {
            let path = drag_path.borrow();
            if path.as_os_str().is_empty() {
                return None;
            }
            if let Some(picture) = drag_icon.upgrade() {
                let paintable = gtk4::WidgetPaintable::new(Some(&picture));
                source.set_icon(Some(&paintable), picture.width() / 2, picture.height() / 2);
            }
            let uri = glib::filename_to_uri(path.as_path(), None).ok()?;
            let uri_list = format!("{uri}\r\n");
            Some(gdk::ContentProvider::for_bytes(
                "text/uri-list",
                &glib::Bytes::from(uri_list.as_bytes()),
            ))
        });
        picture.add_controller(drag);

        // 0.8 while the pointer is over the image (Behavior 200ms, linear).
        let grab_label = Label::new(Some(crate::shell::icons::HAND_GRAB));
        grab_label.add_css_class("screenshot-preview-grab");
        grab_label.set_halign(gtk4::Align::Center);
        grab_label.set_valign(gtk4::Align::Center);
        grab_label.set_can_target(false); // clicks/drags pass through to the image
        grab_label.set_opacity(0.0);
        let preview_shell = gtk4::Overlay::new();
        preview_shell.set_child(Some(&picture));
        preview_shell.add_overlay(&grab_label);
        root.append(&preview_shell);

        let click = gtk4::GestureClick::new();
        click.set_button(0);
        click.set_propagation_phase(gtk4::PropagationPhase::Capture);
        let click_path = Rc::clone(&path);
        let click_app = app.clone();
        let click_window = window.downgrade();
        let click_hide_at = Rc::clone(&hide_at);
        let click_hovered = Rc::clone(&hovered);
        click.connect_released(move |gesture, _, _, _| {
            let path = click_path.borrow().clone();
            if path.as_os_str().is_empty() {
                return;
            }
            match preview_click_action(gesture.current_button()) {
                Some(PreviewClickAction::OpenEditor) => {
                    gesture.set_state(gtk4::EventSequenceState::Claimed);
                    click_hovered.set(false);
                    open_editor(&click_app, &path, &click_window, &click_hide_at);
                }
                Some(PreviewClickAction::Delete) => {
                    gesture.set_state(gtk4::EventSequenceState::Claimed);
                    click_hovered.set(false);
                    click_hide_at.set(None);
                    crate::shell::backend::async_call(
                        "screenshot.delete",
                        serde_json::json!({"path": path.to_string_lossy()}),
                        |_| {},
                    );
                    if let Some(window) = click_window.upgrade() {
                        window.set_visible(false);
                    }
                }
                None => {}
            }
        });
        preview_shell.add_controller(click);

        let grab_opacity = Rc::new(Cell::new(0.0f64));
        let grab_target = Rc::new(Cell::new(0.0f64));
        let grab_fading = Rc::new(Cell::new(false));
        let picture_motion = gtk4::EventControllerMotion::new();
        {
            let label_w = grab_label.downgrade();
            let opacity = Rc::clone(&grab_opacity);
            let target = Rc::clone(&grab_target);
            let fading = Rc::clone(&grab_fading);
            picture_motion.connect_enter(move |_, _, _| {
                target.set(0.8);
                schedule_grab_fade(&label_w, &opacity, &target, &fading);
            });
        }
        {
            let label_w = grab_label.downgrade();
            let opacity = Rc::clone(&grab_opacity);
            let target = Rc::clone(&grab_target);
            let fading = Rc::clone(&grab_fading);
            picture_motion.connect_leave(move |_| {
                target.set(0.0);
                schedule_grab_fade(&label_w, &opacity, &target, &fading);
            });
        }
        picture.add_controller(picture_motion);

        let actions = Box::new(Orientation::Vertical, 4);
        actions.set_valign(gtk4::Align::Center);
        let copy = action_button(
            crate::shell::icons::COPY,
            &crate::shell::i18n::t("common.copy"),
        );
        let close = action_button(
            crate::shell::icons::DISK,
            &crate::shell::i18n::t("common.save_close"),
        );
        let edit = action_button(
            crate::shell::icons::EDIT,
            &crate::shell::i18n::t("wallpapers.edit_gradia"),
        );
        let trash = action_button(
            crate::shell::icons::TRASH,
            &crate::shell::i18n::t("common.delete"),
        );
        trash.add_css_class("trash");
        actions.append(&copy);
        actions.append(&close);
        actions.append(&edit);
        actions.append(&trash);
        root.append(&actions);
        window.set_child(Some(&root));
        window.set_visible(false);

        let motion = gtk4::EventControllerMotion::new();
        let enter_hovered = Rc::clone(&hovered);
        let enter_hide_at = Rc::clone(&hide_at);
        motion.connect_enter(move |_, _, _| {
            enter_hovered.set(true);
            enter_hide_at.set(None);
        });
        let leave_hovered = Rc::clone(&hovered);
        let leave_hide_at = Rc::clone(&hide_at);
        motion.connect_leave(move |_| {
            leave_hovered.set(false);
            leave_hide_at.set(Some(
                Instant::now() + Duration::from_secs(PREVIEW_AUTO_HIDE_SECS),
            ));
        });
        root.add_controller(motion);

        let copy_path = Rc::clone(&path);
        copy.connect_clicked(move |_| {
            let path = copy_path.borrow().to_string_lossy().into_owned();
            crate::shell::backend::async_call(
                "clipboard.setImagePath",
                serde_json::json!({"path": path, "mime": "image/png"}),
                |_| {},
            );
        });

        let hide_window = window.downgrade();
        let close_hovered = Rc::clone(&hovered);
        let close_hide_at = Rc::clone(&hide_at);
        close.connect_clicked(move |_| {
            close_hovered.set(false);
            close_hide_at.set(None);
            if let Some(window) = hide_window.upgrade() {
                window.set_visible(false);
            }
        });

        let edit_path = Rc::clone(&path);
        let editor_app = app.clone();
        let editor_window = window.downgrade();
        let edit_hide_at = Rc::clone(&hide_at);
        let edit_hovered = Rc::clone(&hovered);
        edit.connect_clicked(move |_| {
            edit_hovered.set(false);
            let path = edit_path.borrow().clone();
            open_editor(&editor_app, &path, &editor_window, &edit_hide_at);
        });

        let delete_path = Rc::clone(&path);
        let delete_window = window.downgrade();
        let delete_hovered = Rc::clone(&hovered);
        let delete_hide_at = Rc::clone(&hide_at);
        trash.connect_clicked(move |_| {
            delete_hovered.set(false);
            delete_hide_at.set(None);
            let path = delete_path.borrow().to_string_lossy().into_owned();
            crate::shell::backend::async_call(
                "screenshot.delete",
                serde_json::json!({"path": path}),
                |_| {},
            );
            if let Some(window) = delete_window.upgrade() {
                window.set_visible(false);
            }
        });

        let preview = Rc::new(Self {
            window,
            picture,
            monitor_rect: monitor.map(|monitor| {
                let rect = monitor.geometry();
                (rect.x(), rect.y(), rect.width(), rect.height())
            }),
            hovered,
            hide_at,
            path,
        });
        let weak = Rc::downgrade(&preview);
        let timer_slot: Rc<RefCell<Option<glib::SourceId>>> = Rc::new(RefCell::new(None));
        let slot_vis = Rc::clone(&timer_slot);
        let weak_vis = weak.clone();
        preview.window.connect_visible_notify(move |win| {
            if !win.is_visible() {
                if let Some(id) = slot_vis.borrow_mut().take() {
                    crate::shell::animation::safe_remove_source(id);
                }
                if let Some(p) = weak_vis.upgrade() {
                    p.picture.set_paintable(None::<&gdk::Paintable>);
                }
                crate::shell::memory::trim_heap_soon(Duration::from_millis(300));
                return;
            }
            if slot_vis.borrow().is_some() {
                return;
            }
            let weak_t = weak_vis.clone();
            let slot_t = Rc::clone(&slot_vis);
            let id = glib::timeout_add_local(Duration::from_millis(250), move || {
                let Some(preview) = weak_t.upgrade() else {
                    *slot_t.borrow_mut() = None;
                    return glib::ControlFlow::Break;
                };
                if !preview.window.is_visible() {
                    *slot_t.borrow_mut() = None;
                    return glib::ControlFlow::Break;
                }
                if should_auto_hide_preview(
                    preview.hovered.get(),
                    preview.hide_at.get(),
                    Instant::now(),
                ) {
                    preview.hovered.set(false);
                    preview.window.set_visible(false);
                    preview.hide_at.set(None);
                    *slot_t.borrow_mut() = None;
                    return glib::ControlFlow::Break;
                }
                glib::ControlFlow::Continue
            });
            *slot_vis.borrow_mut() = Some(id);
        });
        preview
    }

    fn show_texture(
        &self,
        texture: &gdk::MemoryTexture,
        preview_width: i32,
        preview_height: i32,
        path: PathBuf,
    ) {
        self.hovered.set(false);
        self.picture.set_size_request(preview_width, preview_height);
        self.picture.set_paintable(Some(texture));
        // image + spacing 8 + action column 36; height = max(image, action
        // column 4x36 + 3x4 = 156). Margins 20 already accounted.
        self.window
            .set_size_request(preview_width + 64, preview_height.max(156) + 20);
        *self.path.borrow_mut() = path;
        self.window.set_visible(true);
        self.hide_at.set(Some(
            Instant::now() + Duration::from_secs(PREVIEW_AUTO_HIDE_SECS),
        ));
    }
}

pub const PREVIEW_AUTO_HIDE_SECS: u64 = 5;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PreviewClickAction {
    OpenEditor,
    Delete,
}

pub fn preview_click_action(button: u32) -> Option<PreviewClickAction> {
    match button {
        1 => Some(PreviewClickAction::OpenEditor),
        2 => Some(PreviewClickAction::Delete),
        _ => None,
    }
}

pub fn should_auto_hide_preview(hovered: bool, deadline: Option<Instant>, now: Instant) -> bool {
    !hovered && deadline.is_some_and(|d| now >= d)
}

fn open_editor(
    app: &Application,
    path: &std::path::Path,
    preview_window: &glib::WeakRef<ApplicationWindow>,
    hide_at: &Rc<Cell<Option<Instant>>>,
) {
    if path.as_os_str().is_empty() {
        return;
    }
    // `mainRow` immediately (the panel itself stays visible but empty while
    // `previewExpanded` is true). The editor's Escape/save handlers reset
    // `previewExpanded`/`imagePath` on close, so the preview never returns;
    // hiding the whole window here is visually equivalent.
    if let Some(window) = preview_window.upgrade() {
        window.set_visible(false);
    }
    hide_at.set(None);
    let on_close: Rc<dyn Fn()> = Rc::new(|| {});
    crate::surfaces::capture::screenshot_editor::open(app, path.to_path_buf(), on_close);
}

fn preview_dimensions(width: f64, height: f64) -> (i32, i32) {
    if width <= 0.0 || height <= 0.0 {
        return (0, 0);
    }
    let ratio = width / height;
    if ratio > 1.0 {
        (250, (height * (250.0 / width)).min(250.0).round() as i32)
    } else {
        ((width * (250.0 / height)).min(250.0).round() as i32, 250)
    }
}

fn action_button(icon: &str, tooltip: &str) -> Button {
    let button = Button::new();
    button.set_size_request(36, 36);
    button.add_css_class("screenshot-action-btn");
    button.set_tooltip_text(Some(tooltip));
    let label = Label::new(Some(icon));
    label.add_css_class("qml-action-icon");
    button.set_child(Some(&label));
    button
}

/// linear fade in both directions (no easing function specified → Linear).
/// Implemented as 16 ms ticks stepping opacity linearly toward `target`;
/// a running tick loop picks up mid-flight target changes for free.
fn schedule_grab_fade(
    label: &glib::WeakRef<Label>,
    opacity: &Rc<Cell<f64>>,
    target: &Rc<Cell<f64>>,
    fading: &Rc<Cell<bool>>,
) {
    if fading.get() {
        // Loop already running; it reads `target` each tick.
        return;
    }
    fading.set(true);
    let label = label.clone();
    let opacity = Rc::clone(opacity);
    let target = Rc::clone(target);
    let fading = Rc::clone(fading);
    glib::timeout_add_local(Duration::from_millis(16), move || {
        let Some(label) = label.upgrade() else {
            fading.set(false);
            return glib::ControlFlow::Break;
        };
        let (current, goal) = (opacity.get(), target.get());
        let step = 16.0 / 200.0; // 16 ms tick / 200 ms duration, linear
        let next = if current < goal {
            (current + step).min(goal)
        } else if current > goal {
            (current - step).max(goal)
        } else {
            goal
        };
        opacity.set(next);
        label.set_opacity(next);
        if next == goal {
            fading.set(false);
            return glib::ControlFlow::Break;
        }
        glib::ControlFlow::Continue
    });
}

#[cfg(test)]
#[path = "../../../test/surfaces/capture/screenshot_preview/tests.rs"]
mod tests;
