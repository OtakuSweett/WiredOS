use crate::components::{
    ContextMenu, ContextMenuConfig, ContextMenuItem, TintedConfig, TintedImage, tint_pixbuf,
};
use crate::shared::app_search;
use crate::shared::desktop::{DesktopItem, DesktopManager};
use crate::shell::animation::{AnimTrack, EasingCurve, Motion};
use crate::shell::config::{DesktopSurfaceConfig, WiredConfig};
use crate::shell::i18n;
use crate::shell::icons;
use crate::theme::ThemePalette;
use gtk4::gdk;
use gtk4::gdk_pixbuf::Pixbuf;
use gtk4::gio::prelude::*;
use gtk4::glib;
use gtk4::prelude::*;
use gtk4::{
    Application, ApplicationWindow, Box as GtkBox, DrawingArea, EventControllerMotion, Fixed,
    GestureClick, Label, Orientation, Overlay,
};
use gtk4_layer_shell::{Edge, KeyboardMode, Layer, LayerShell};
use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::mpsc::{Receiver, channel};
use std::time::Duration;

const DESKTOP_ICON_MIME: &str = "wiredos/desktop-icon";
const THUMB_VIDEO_EXTS: &[&str] = &["mp4", "webm", "mov", "avi", "mkv", "gif"];
const THUMB_IMAGE_EXTS: &[&str] = &["jpg", "jpeg", "png", "webp", "tif", "tiff", "bmp"];

#[cfg_attr(not(test), allow(dead_code))]
pub fn desktop_icon_dimensions(icon_size: i32) -> (i32, i32) {
    let w = (f64::from(icon_size) * 1.5).round() as i32;
    let h = icon_size + 40;
    (w.max(1), h.max(1))
}

/// for image/video files (never folders or `.desktop` entries).
pub fn desktop_thumbnail_path(
    item_path: &str,
    item_type: &str,
    is_desktop_file: bool,
    home_dir: &Path,
) -> Option<PathBuf> {
    if item_type == "folder" || is_desktop_file || item_path.is_empty() {
        return None;
    }
    let path = Path::new(item_path);
    let ext = path.extension()?.to_string_lossy().to_lowercase();
    if !THUMB_VIDEO_EXTS.contains(&ext.as_str()) && !THUMB_IMAGE_EXTS.contains(&ext.as_str()) {
        return None;
    }
    let file_name = path.file_name()?.to_string_lossy();
    if file_name.is_empty() {
        return None;
    }
    Some(
        home_dir
            .join(".cache/wiredos/desktop_thumbnails")
            .join(format!("{file_name}.jpg")),
    )
}

pub fn desktop_fallback_glyph(item_type: &str) -> &'static str {
    if item_type == "folder" {
        "📁"
    } else {
        "📄"
    }
}

#[derive(Clone)]
enum ResolvedTileVisual {
    Pixbuf { pb: Pixbuf, tinted: bool },
    ThemeIcon { name: String },
    Fallback,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DesktopMargins {
    pub top: i32,
    pub bottom: i32,
    pub left: i32,
    pub right: i32,
}

/// `barSize = showBackground ? 44 : 40`, base margins `16`, plus `barSize` on `barPosition` side.
pub fn desktop_container_margins(bar_position: &str, show_background: bool) -> DesktopMargins {
    let pos = if matches!(bar_position, "top" | "bottom" | "left" | "right") {
        bar_position
    } else {
        "top"
    };
    let bar_size = if show_background { 44 } else { 40 };
    DesktopMargins {
        top: if pos == "top" { bar_size + 16 } else { 16 },
        bottom: if pos == "bottom" { bar_size + 16 } else { 16 },
        left: if pos == "left" { bar_size + 16 } else { 16 },
        right: if pos == "right" { bar_size + 16 } else { 16 },
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DesktopGridMetrics {
    pub cell_size: i32,
    pub max_rows: usize,
    pub max_cols: usize,
}

impl DesktopGridMetrics {
    /// `cellHeight = iconSize + 40 + spacingVertical`, `cellWidth = cellHeight`,
    /// `maxRows = floor(height / cellHeight)`, `maxColumns = floor(width / cellWidth)`.
    pub fn compute(width: i32, height: i32, icon_size: i32, spacing_vertical: i32) -> Self {
        let cell_size = (icon_size + 40 + spacing_vertical).max(1);
        let max_rows = (height.max(0) / cell_size).max(1) as usize;
        let max_cols = (width.max(0) / cell_size).max(1) as usize;
        Self {
            cell_size,
            max_rows,
            max_cols,
        }
    }
}

pub fn desktop_slot_coords(index: usize, max_rows: usize, cell_size: i32) -> (f64, f64) {
    let rows = max_rows.max(1);
    let col = index / rows;
    let row = index % rows;
    (
        (col as i32 * cell_size) as f64,
        (row as i32 * cell_size) as f64,
    )
}

/// a clamped column-first `targetIndex`.
pub fn desktop_drop_target_index(
    drop_x: f64,
    drop_y: f64,
    container_w: f64,
    container_h: f64,
    cell_size: i32,
    max_rows: usize,
    max_cols: usize,
) -> Option<usize> {
    if !drop_x.is_finite()
        || !drop_y.is_finite()
        || drop_x < 0.0
        || drop_y < 0.0
        || drop_x >= container_w
        || drop_y >= container_h
    {
        return None;
    }
    let cell = f64::from(cell_size.max(1));
    let rows = max_rows.max(1);
    let cols = max_cols.max(1);
    let col = (drop_x / cell).floor().clamp(0.0, (cols - 1) as f64) as usize;
    let row = (drop_y / cell).floor().clamp(0.0, (rows - 1) as f64) as usize;
    Some(col * rows + row)
}

pub fn build_desktop_context_menu_items(
    path: &str,
    is_desktop_file: bool,
    on_deleted: Rc<dyn Fn()>,
) -> Vec<ContextMenuItem> {
    let open_path = path.to_owned();
    let del_path = path.to_owned();
    vec![
        ContextMenuItem {
            text: i18n::t("desktop.open"),
            icon: icons::LAUNCH.to_owned(),
            is_separator: false,
            on_triggered: Some(Rc::new(move || {
                if is_desktop_file {
                    let _ = DesktopManager::execute_desktop_file(&open_path);
                } else {
                    let _ = DesktopManager::open_file(&open_path);
                }
            })),
            ..ContextMenuItem::default()
        },
        ContextMenuItem::separator(),
        ContextMenuItem {
            text: i18n::t("desktop.delete"),
            icon: icons::TRASH.to_owned(),
            text_color: Some("overError".to_owned()),
            highlight_color: Some("error".to_owned()),
            is_separator: false,
            on_triggered: Some(Rc::new(move || {
                if DesktopManager::trash_file(&del_path).is_ok() {
                    on_deleted();
                }
            })),
            ..ContextMenuItem::default()
        },
    ]
}

struct TileEntry {
    widget: Overlay,
    /// Hover backdrop; owned by the widget tree, kept here for ownership
    /// clarity (never read back).
    #[allow(dead_code)]
    hover_bg: GtkBox,
    icon_host: Overlay,
    tinted_image: TintedImage,
    fallback_box: GtkBox,
    fallback_label: Label,
    label: Label,
    index: Cell<usize>,
    dragging: Cell<bool>,
    anim_x: AnimTrack,
    anim_y: AnimTrack,
    anim_opacity: AnimTrack,
    _thumb_monitor: Option<gtk4::gio::FileMonitor>,
}

struct DesktopState {
    window: ApplicationWindow,
    container: GtkBox,
    fixed: Fixed,
    drop_highlight: GtkBox,
    loading_card: GtkBox,
    loading_label: Label,
    context_menu: ContextMenu,
    manager: DesktopManager,
    config: DesktopSurfaceConfig,
    tiles: HashMap<String, TileEntry>,
    initial_load_complete: bool,
    scan_in_flight: bool,
    pending_rescan: bool,
    thumb_timer: Option<glib::SourceId>,
    thumb_in_flight: Rc<Cell<bool>>,
    animating: bool,
    last_metrics: DesktopGridMetrics,
    _dir_monitor: Option<gtk4::gio::FileMonitor>,
}

pub struct DesktopSurface {
    /// Layer-shell window; retained by the surface for its lifetime (the
    /// visible state is driven through `DesktopState`).
    #[allow(dead_code)]
    pub window: ApplicationWindow,
    state: Rc<RefCell<DesktopState>>,
}

impl DesktopSurface {
    pub fn new(app: &Application, monitor: Option<&gdk::Monitor>) -> Self {
        let config = WiredConfig::load_desktop_surface_config();
        let window = ApplicationWindow::builder()
            .application(app)
            .title("WiredOS Desktop")
            .decorated(false)
            .build();
        window.add_css_class("desktop-surface");
        window.init_layer_shell();
        window.set_monitor(monitor);
        window.set_layer(Layer::Bottom);
        window.set_namespace(Some("wiredos-desktop"));
        window.set_keyboard_mode(KeyboardMode::None);
        window.set_exclusive_zone(-1);
        for edge in [Edge::Top, Edge::Bottom, Edge::Left, Edge::Right] {
            window.set_anchor(edge, true);
        }

        let overlay = Overlay::new();
        overlay.set_hexpand(true);
        overlay.set_vexpand(true);

        let container = GtkBox::new(Orientation::Vertical, 0);
        container.set_hexpand(true);
        container.set_vexpand(true);
        apply_container_margins(&container, &config);

        let fixed = Fixed::new();
        fixed.set_hexpand(true);
        fixed.set_vexpand(true);
        container.append(&fixed);
        overlay.set_child(Some(&container));

        let drop_highlight = GtkBox::new(Orientation::Vertical, 0);
        drop_highlight.add_css_class("desktop-drop-cell");
        drop_highlight.set_opacity(0.5);
        drop_highlight.set_can_target(false);
        drop_highlight.set_visible(false);
        let init_cell = (config.icon_size + 40 + config.spacing_vertical).max(1);
        drop_highlight.set_size_request(init_cell, init_cell);
        fixed.put(&drop_highlight, 0.0, 0.0);

        let loading_card = GtkBox::new(Orientation::Vertical, 0);
        loading_card.add_css_class("desktop-loading-card");
        loading_card.set_size_request(200, 60);
        loading_card.set_halign(gtk4::Align::Center);
        loading_card.set_valign(gtk4::Align::Center);
        loading_card.set_can_target(false);
        let loading_label = Label::new(Some(&i18n::t("lockscreen.loading")));
        loading_label.add_css_class("desktop-loading-text");
        loading_label.set_halign(gtk4::Align::Center);
        loading_label.set_valign(gtk4::Align::Center);
        loading_label.set_hexpand(true);
        loading_label.set_vexpand(true);
        loading_card.append(&loading_label);
        overlay.add_overlay(&loading_card);

        window.set_child(Some(&overlay));

        let context_menu = ContextMenu::new(app, ContextMenuConfig::default());
        let manager = DesktopManager::new();
        let desktop_dir = manager.desktop_dir().to_path_buf();
        let _dir_monitor = gtk4::gio::File::for_path(&desktop_dir)
            .monitor_directory(
                gtk4::gio::FileMonitorFlags::NONE,
                None::<&gtk4::gio::Cancellable>,
            )
            .ok();

        let state = Rc::new(RefCell::new(DesktopState {
            window: window.clone(),
            container: container.clone(),
            fixed: fixed.clone(),
            drop_highlight,
            loading_card,
            loading_label,
            context_menu,
            manager,
            config: config.clone(),
            tiles: HashMap::new(),
            initial_load_complete: false,
            scan_in_flight: false,
            pending_rescan: false,
            thumb_timer: None,
            thumb_in_flight: Rc::new(Cell::new(false)),
            animating: false,
            last_metrics: DesktopGridMetrics::compute(
                1920,
                1080,
                config.icon_size,
                config.spacing_vertical,
            ),
            _dir_monitor,
        }));

        install_container_drop_target(&container, &state);
        if let Some(ref mon) = state.borrow()._dir_monitor {
            let state_w = Rc::downgrade(&state);
            mon.connect_changed(move |_, _, _, ev| {
                use gtk4::gio::FileMonitorEvent;
                if matches!(
                    ev,
                    FileMonitorEvent::Created
                        | FileMonitorEvent::Deleted
                        | FileMonitorEvent::Renamed
                        | FileMonitorEvent::MovedIn
                        | FileMonitorEvent::MovedOut
                        | FileMonitorEvent::ChangesDoneHint
                ) && let Some(st) = state_w.upgrade()
                {
                    trigger_async_scan(&st);
                    schedule_thumbnail_generation(&st);
                }
            });
        }

        // Recompute layout cleanly when monitor container resizes (`maxRows` / `maxColumns`)
        // using notify signals instead of a 2s polling timer (0 Hz idle).
        let state_tick_w = Rc::downgrade(&state);
        let cont_w = container.downgrade();
        let last_size = Rc::new(Cell::new((0, 0)));
        let on_resize: Rc<dyn Fn()> = Rc::new(move || {
            let (Some(st), Some(cont)) = (state_tick_w.upgrade(), cont_w.upgrade()) else {
                return;
            };
            if st.borrow().config.enabled {
                let w = cont.width();
                let h = cont.height();
                if w > 0 && h > 0 && (w, h) != last_size.get() {
                    last_size.set((w, h));
                    trigger_async_scan(&st);
                }
            }
        });
        let on_w = Rc::clone(&on_resize);
        container.connect_notify_local(Some("width"), move |_, _| on_w());
        let on_h = Rc::clone(&on_resize);
        container.connect_notify_local(Some("height"), move |_, _| on_h());

        window.set_visible(config.enabled);
        if config.enabled {
            trigger_async_scan(&state);
            schedule_thumbnail_generation(&state);
        }

        Self { window, state }
    }

    pub fn refresh(&self) {
        let next_cfg = WiredConfig::load_desktop_surface_config();
        let mut st = self.state.borrow_mut();
        let prev_enabled = st.config.enabled;
        let layout_changed = st.config != next_cfg;
        st.config = next_cfg.clone();
        st.loading_label.set_text(&i18n::t("lockscreen.loading"));
        if layout_changed {
            apply_container_margins(&st.container, &next_cfg);
        }
        st.window.set_visible(next_cfg.enabled);
        drop(st);
        if next_cfg.enabled && (!prev_enabled || layout_changed) {
            trigger_async_scan(&self.state);
            schedule_thumbnail_generation(&self.state);
        }
    }
}

fn apply_container_margins(container: &GtkBox, cfg: &DesktopSurfaceConfig) {
    let m = desktop_container_margins(&cfg.bar_position, cfg.show_background);
    container.set_margin_top(m.top);
    container.set_margin_bottom(m.bottom);
    container.set_margin_start(m.left);
    container.set_margin_end(m.right);
}

fn install_container_drop_target(container: &GtkBox, state: &Rc<RefCell<DesktopState>>) {
    let formats = gdk::ContentFormats::new(&[DESKTOP_ICON_MIME]);
    let target = gtk4::DropTargetAsync::new(Some(formats), gdk::DragAction::MOVE);

    let st_motion = Rc::downgrade(state);
    target.connect_drag_enter(move |_, _, x, y| {
        if let Some(st) = st_motion.upgrade() {
            update_drop_highlight(&st, Some((x, y)));
        }
        gdk::DragAction::MOVE
    });

    let st_move = Rc::downgrade(state);
    target.connect_drag_motion(move |_, _, x, y| {
        if let Some(st) = st_move.upgrade() {
            update_drop_highlight(&st, Some((x, y)));
        }
        gdk::DragAction::MOVE
    });

    let st_leave = Rc::downgrade(state);
    target.connect_drag_leave(move |_, _| {
        if let Some(st) = st_leave.upgrade() {
            update_drop_highlight(&st, None);
        }
    });

    let st_drop = Rc::downgrade(state);
    target.connect_drop(move |_, drop, x, y| {
        let Some(st) = st_drop.upgrade() else {
            drop.finish(gdk::DragAction::empty());
            return false;
        };
        update_drop_highlight(&st, None);
        let st_read = Rc::downgrade(&st);
        let drop_ref = drop.clone();
        drop.read_async(
            &[DESKTOP_ICON_MIME],
            glib::Priority::DEFAULT,
            None::<&gtk4::gio::Cancellable>,
            move |res| {
                let Ok((stream, _)) = res else {
                    drop_ref.finish(gdk::DragAction::empty());
                    return;
                };
                let st_bytes = st_read.clone();
                let drop_fin = drop_ref.clone();
                stream.read_bytes_async(
                    256,
                    glib::Priority::DEFAULT,
                    None::<&gtk4::gio::Cancellable>,
                    move |bytes_res| {
                        let mut moved = false;
                        if let (Some(st), Ok(bytes)) = (st_bytes.upgrade(), bytes_res)
                            && let Ok(from_idx) =
                                String::from_utf8_lossy(&bytes).trim().parse::<usize>()
                        {
                            moved = handle_drop_at(&st, from_idx, x, y);
                        }
                        drop_fin.finish(if moved {
                            gdk::DragAction::MOVE
                        } else {
                            gdk::DragAction::empty()
                        });
                    },
                );
            },
        );
        true
    });

    container.add_controller(target);
}

fn current_metrics(st: &DesktopState) -> DesktopGridMetrics {
    let w = st.fixed.width().max(1);
    let h = st.fixed.height().max(1);
    let cw = if st.fixed.width() > 0 { w } else { 1920 };
    let ch = if st.fixed.height() > 0 { h } else { 1080 };
    DesktopGridMetrics::compute(cw, ch, st.config.icon_size, st.config.spacing_vertical)
}

fn update_drop_highlight(state: &Rc<RefCell<DesktopState>>, pos: Option<(f64, f64)>) {
    let st = state.borrow();
    let Some((x, y)) = pos else {
        st.drop_highlight.set_visible(false);
        return;
    };
    let m = current_metrics(&st);
    let cw = f64::from(st.fixed.width().max(m.cell_size));
    let ch = f64::from(st.fixed.height().max(m.cell_size));
    if let Some(target_idx) =
        desktop_drop_target_index(x, y, cw, ch, m.cell_size, m.max_rows, m.max_cols)
    {
        let (hx, hy) = desktop_slot_coords(target_idx, m.max_rows, m.cell_size);
        st.drop_highlight.set_size_request(m.cell_size, m.cell_size);
        st.fixed.move_(&st.drop_highlight, hx, hy);
        st.drop_highlight.set_visible(true);
    } else {
        st.drop_highlight.set_visible(false);
    }
}

fn handle_drop_at(state: &Rc<RefCell<DesktopState>>, from_index: usize, x: f64, y: f64) -> bool {
    let (metrics, target_opt) = {
        let st = state.borrow();
        let m = current_metrics(&st);
        let cw = f64::from(st.fixed.width().max(m.cell_size));
        let ch = f64::from(st.fixed.height().max(m.cell_size));
        let target = desktop_drop_target_index(x, y, cw, ch, m.cell_size, m.max_rows, m.max_cols);
        (m, target)
    };
    let Some(target_index) = target_opt else {
        return false;
    };
    if target_index == from_index {
        return true;
    }
    let moved = {
        let mut st = state.borrow_mut();
        st.manager
            .move_grid_item(from_index, target_index, metrics.max_rows, metrics.max_cols)
    };
    if moved {
        trigger_async_scan(state);
    }
    moved
}

fn trigger_async_scan(state: &Rc<RefCell<DesktopState>>) {
    let (metrics, desktop_dir) = {
        let mut st = state.borrow_mut();
        if st.scan_in_flight {
            st.pending_rescan = true;
            return;
        }
        st.scan_in_flight = true;
        st.pending_rescan = false;
        let m = current_metrics(&st);
        st.last_metrics = m;
        st.loading_card.set_visible(!st.initial_load_complete);
        (m, st.manager.desktop_dir().to_path_buf())
    };

    let (tx, rx): (
        std::sync::mpsc::Sender<Vec<DesktopItem>>,
        Receiver<Vec<DesktopItem>>,
    ) = channel();
    std::thread::spawn(move || {
        let pos_file = DesktopManager::default_positions_file();
        let mgr = DesktopManager::from_paths(desktop_dir, pos_file);
        let items = mgr.build_grid_slots(metrics.max_rows, metrics.max_cols);
        let _ = tx.send(items);
    });

    let st_w = Rc::downgrade(state);
    glib::timeout_add_local(Duration::from_millis(16), move || {
        let Some(st) = st_w.upgrade() else {
            return glib::ControlFlow::Break;
        };
        match rx.try_recv() {
            Ok(items) => {
                apply_scanned_items(&st, items, metrics);
                let rescan = {
                    let mut s = st.borrow_mut();
                    s.scan_in_flight = false;
                    let r = s.pending_rescan;
                    s.pending_rescan = false;
                    r
                };
                if rescan {
                    trigger_async_scan(&st);
                }
                glib::ControlFlow::Break
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => glib::ControlFlow::Continue,
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                st.borrow_mut().scan_in_flight = false;
                glib::ControlFlow::Break
            }
        }
    });
}

fn schedule_thumbnail_generation(state: &Rc<RefCell<DesktopState>>) {
    let mut st = state.borrow_mut();
    if let Some(prev_id) = st.thumb_timer.take() {
        crate::shell::animation::safe_remove_source(prev_id);
    }
    let st_w = Rc::downgrade(state);
    st.thumb_timer = Some(glib::timeout_add_local_once(
        Duration::from_millis(1000),
        move || {
            let Some(st) = st_w.upgrade() else {
                return;
            };
            let (desktop_dir, in_flight) = {
                let mut s = st.borrow_mut();
                s.thumb_timer = None;
                if s.thumb_in_flight.get() {
                    return;
                }
                s.thumb_in_flight.set(true);
                (
                    s.manager.desktop_dir().to_path_buf(),
                    Rc::clone(&s.thumb_in_flight),
                )
            };
            let (tx, rx) = channel::<()>();
            std::thread::spawn(move || {
                let cache_dir = DesktopManager::default_thumbnails_cache_dir();
                DesktopManager::generate_thumbnails_in(&desktop_dir, &cache_dir);
                let _ = tx.send(());
            });
            let flag_w = Rc::downgrade(&in_flight);
            glib::timeout_add_local(Duration::from_millis(50), move || match rx.try_recv() {
                Ok(()) | Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    if let Some(flag) = flag_w.upgrade() {
                        flag.set(false);
                    }
                    glib::ControlFlow::Break
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => glib::ControlFlow::Continue,
            });
        },
    ));
}

fn apply_scanned_items(
    state: &Rc<RefCell<DesktopState>>,
    slots: Vec<DesktopItem>,
    metrics: DesktopGridMetrics,
) {
    let now_us = glib::monotonic_time();
    let anim_dur = Motion::load().duration(1.0);
    let palette = ThemePalette::load();
    let text_hex = {
        let st = state.borrow();
        palette.resolve_color(&st.config.text_color)
    };

    let mut seen_paths: HashSet<String> = HashSet::new();
    {
        let mut st = state.borrow_mut();
        st.initial_load_complete = true;
        st.loading_card.set_visible(false);
        st.manager.load_positions();
        let icon_size = st.config.icon_size;
        let tint_icons = WiredConfig::qml_theme_bool("tintIcons", false);
        let fixed = st.fixed.clone();

        for (slot_idx, item) in slots.iter().enumerate() {
            if item.is_placeholder || item.path.is_empty() {
                continue;
            }
            seen_paths.insert(item.path.clone());
            let (tx, ty) = desktop_slot_coords(slot_idx, metrics.max_rows, metrics.cell_size);
            if let Some(entry) = st.tiles.get_mut(&item.path) {
                entry.index.set(slot_idx);
                entry
                    .widget
                    .set_size_request(metrics.cell_size, metrics.cell_size);
                apply_tile_visual(entry, item, icon_size, tint_icons);
                let escaped = glib::markup_escape_text(&item.name);
                entry
                    .label
                    .set_markup(&format!("<span foreground=\"{text_hex}\">{escaped}</span>"));
                if !entry.dragging.get() {
                    if anim_dur > 0 {
                        entry.anim_x.set_target(tx, anim_dur, now_us);
                        entry.anim_y.set_target(ty, anim_dur, now_us);
                    } else {
                        entry.anim_x = AnimTrack::new(tx, EasingCurve::OutCubic);
                        entry.anim_y = AnimTrack::new(ty, EasingCurve::OutCubic);
                        fixed.move_(&entry.widget, tx, ty);
                    }
                }
            } else {
                let entry = build_tile_entry(
                    state,
                    item,
                    slot_idx,
                    metrics.cell_size,
                    icon_size,
                    tint_icons,
                    &text_hex,
                    tx,
                    ty,
                );
                st.fixed.put(&entry.widget, tx, ty);
                st.tiles.insert(item.path.clone(), entry);
            }
        }

        let stale: Vec<String> = st
            .tiles
            .keys()
            .filter(|k| !seen_paths.contains(*k))
            .cloned()
            .collect();
        for key in stale {
            if let Some(entry) = st.tiles.remove(&key) {
                st.fixed.remove(&entry.widget);
            }
        }
        // Keep drop highlight drawn on top of tiles inside `Fixed`
        if let Some(last) = st.fixed.last_child()
            && last != *st.drop_highlight.upcast_ref::<gtk4::Widget>()
        {
            st.drop_highlight.insert_after(&st.fixed, Some(&last));
        }
    }

    ensure_tile_animation_tick(state);
}

#[allow(clippy::too_many_arguments)]
fn build_tile_entry(
    state: &Rc<RefCell<DesktopState>>,
    item: &DesktopItem,
    slot_idx: usize,
    cell_size: i32,
    icon_size: i32,
    tint_icons: bool,
    text_hex: &str,
    init_x: f64,
    init_y: f64,
) -> TileEntry {
    let widget = Overlay::new();
    widget.set_size_request(cell_size, cell_size);
    widget.set_halign(gtk4::Align::Center);
    widget.set_valign(gtk4::Align::Center);

    let hover_bg = GtkBox::new(Orientation::Vertical, 0);
    hover_bg.add_css_class("desktop-tile-bg");
    hover_bg.set_hexpand(true);
    hover_bg.set_vexpand(true);
    hover_bg.set_can_target(false);
    widget.set_child(Some(&hover_bg));

    let motion = EventControllerMotion::new();
    let bg_enter = hover_bg.downgrade();
    motion.connect_enter(move |_, _, _| {
        if let Some(bg) = bg_enter.upgrade() {
            bg.add_css_class("hovered");
        }
    });
    let bg_leave = hover_bg.downgrade();
    motion.connect_leave(move |_| {
        if let Some(bg) = bg_leave.upgrade() {
            bg.remove_css_class("hovered");
        }
    });
    widget.add_controller(motion);

    let content_box = GtkBox::new(Orientation::Vertical, 4);
    content_box.set_margin_top(8);
    content_box.set_margin_bottom(8);
    content_box.set_margin_start(8);
    content_box.set_margin_end(8);
    content_box.set_hexpand(true);
    content_box.set_vexpand(true);

    let icon_host = Overlay::new();
    icon_host.set_halign(gtk4::Align::Center);
    icon_host.set_valign(gtk4::Align::Center);
    icon_host.set_size_request(icon_size, icon_size);

    let tinted_image = TintedImage::new(TintedConfig {
        active: tint_icons,
        full_tint: false,
    });
    tinted_image.image.add_css_class("desktop-tile-icon");
    tinted_image.image.set_halign(gtk4::Align::Center);
    tinted_image.image.set_valign(gtk4::Align::Center);
    icon_host.set_child(Some(&tinted_image.image));

    let fallback_box = GtkBox::new(Orientation::Vertical, 0);
    fallback_box.add_css_class("desktop-icon-fallback");
    fallback_box.set_size_request(icon_size, icon_size);
    fallback_box.set_visible(false);
    let fallback_label = Label::new(Some(desktop_fallback_glyph(&item.item_type)));
    fallback_label.set_halign(gtk4::Align::Center);
    fallback_label.set_valign(gtk4::Align::Center);
    fallback_label.set_hexpand(true);
    fallback_label.set_vexpand(true);
    fallback_box.append(&fallback_label);
    icon_host.add_overlay(&fallback_box);

    let label = Label::new(None);
    label.add_css_class("desktop-tile-label");
    let escaped = glib::markup_escape_text(&item.name);
    label.set_markup(&format!("<span foreground=\"{text_hex}\">{escaped}</span>"));
    label.set_halign(gtk4::Align::Center);
    label.set_hexpand(true);
    label.set_ellipsize(gtk4::pango::EllipsizeMode::End);
    label.set_lines(2);
    label.set_wrap(true);
    label.set_justify(gtk4::Justification::Center);
    label.set_max_width_chars(12);

    content_box.append(&icon_host);
    content_box.append(&label);
    widget.add_overlay(&content_box);

    let thumb_path_opt = desktop_thumbnail_path(
        &item.path,
        &item.item_type,
        item.is_desktop_file,
        &crate::shared::paths::home_dir(),
    );
    let _thumb_monitor = thumb_path_opt.and_then(|tp| {
        let mon = gtk4::gio::File::for_path(&tp)
            .monitor_file(
                gtk4::gio::FileMonitorFlags::NONE,
                None::<&gtk4::gio::Cancellable>,
            )
            .ok()?;
        let st_mon = Rc::downgrade(state);
        let item_mon = item.clone();
        mon.connect_changed(move |_, _, _, ev| {
            use gtk4::gio::FileMonitorEvent;
            if matches!(
                ev,
                FileMonitorEvent::Created
                    | FileMonitorEvent::Changed
                    | FileMonitorEvent::Deleted
                    | FileMonitorEvent::ChangesDoneHint
            ) && let Some(st) = st_mon.upgrade()
            {
                let mut s = st.borrow_mut();
                let sz = s.config.icon_size;
                let tint = WiredConfig::qml_theme_bool("tintIcons", false);
                if let Some(entry) = s.tiles.get_mut(&item_mon.path) {
                    apply_tile_visual(entry, &item_mon, sz, tint);
                }
            }
        });
        Some(mon)
    });

    let index = Cell::new(slot_idx);
    let dragging = Cell::new(false);

    let primary_click = GestureClick::new();
    primary_click.set_button(1);
    let path_open = item.path.clone();
    let is_desktop = item.is_desktop_file;
    primary_click.connect_released(move |_, n_press, _, _| {
        if n_press >= 2 {
            if is_desktop {
                let _ = DesktopManager::execute_desktop_file(&path_open);
            } else {
                let _ = DesktopManager::open_file(&path_open);
            }
        }
    });
    widget.add_controller(primary_click);

    let secondary_click = GestureClick::new();
    secondary_click.set_button(3);
    let st_ctx = Rc::downgrade(state);
    let path_ctx = item.path.clone();
    secondary_click.connect_pressed(move |_, _, _, _| {
        let Some(st) = st_ctx.upgrade() else {
            return;
        };
        let st_del = Rc::downgrade(&st);
        let items = build_desktop_context_menu_items(
            &path_ctx,
            is_desktop,
            Rc::new(move || {
                if let Some(st2) = st_del.upgrade() {
                    trigger_async_scan(&st2);
                }
            }),
        );
        st.borrow()
            .context_menu
            .open_custom_menu(&items, Some(160), Some(32), "desktop");
    });
    widget.add_controller(secondary_click);

    // DragSource (`DragHandler` + `dragPreview` 1:1)
    let drag = gtk4::DragSource::new();
    drag.set_actions(gdk::DragAction::MOVE);
    let st_prep = Rc::downgrade(state);
    let item_drag = item.clone();
    drag.connect_prepare(move |ds, _, _| {
        let st = st_prep.upgrade()?;
        let s = st.borrow();
        let entry = s.tiles.get(&item_drag.path)?;
        let slot_str = entry.index.get().to_string();
        let cs = s.last_metrics.cell_size;
        let preview = build_drag_preview(&item_drag, cs, s.config.icon_size);
        let paintable = gtk4::WidgetPaintable::new(Some(&preview));
        ds.set_icon(Some(&paintable), cs / 2, cs / 2);
        Some(gdk::ContentProvider::for_bytes(
            DESKTOP_ICON_MIME,
            &glib::Bytes::from(slot_str.as_bytes()),
        ))
    });

    let st_beg = Rc::downgrade(state);
    let item_path_beg = item.path.clone();
    drag.connect_drag_begin(move |_, _| {
        let Some(st) = st_beg.upgrade() else {
            return;
        };
        let now_us = glib::monotonic_time();
        let half_dur = Motion::load().duration(0.5);
        {
            let mut s = st.borrow_mut();
            if let Some(entry) = s.tiles.get_mut(&item_path_beg) {
                entry.dragging.set(true);
                if half_dur > 0 {
                    entry.anim_opacity.set_target(0.3, half_dur, now_us);
                } else {
                    entry.anim_opacity = AnimTrack::new(0.3, EasingCurve::OutCubic);
                    entry.widget.set_opacity(0.3);
                }
            }
        }
        ensure_tile_animation_tick(&st);
    });

    let st_end = Rc::downgrade(state);
    let item_path_end = item.path.clone();
    drag.connect_drag_end(move |_, _, _| {
        let Some(st) = st_end.upgrade() else {
            return;
        };
        let now_us = glib::monotonic_time();
        let half_dur = Motion::load().duration(0.5);
        {
            let mut s = st.borrow_mut();
            s.drop_highlight.set_visible(false);
            if let Some(entry) = s.tiles.get_mut(&item_path_end) {
                entry.dragging.set(false);
                if half_dur > 0 {
                    entry.anim_opacity.set_target(1.0, half_dur, now_us);
                } else {
                    entry.anim_opacity = AnimTrack::new(1.0, EasingCurve::OutCubic);
                    entry.widget.set_opacity(1.0);
                }
            }
        }
        ensure_tile_animation_tick(&st);
    });
    widget.add_controller(drag);

    let mut entry = TileEntry {
        widget,
        hover_bg,
        icon_host,
        tinted_image,
        fallback_box,
        fallback_label,
        label,
        index,
        dragging,
        anim_x: AnimTrack::new(init_x, EasingCurve::OutCubic),
        anim_y: AnimTrack::new(init_y, EasingCurve::OutCubic),
        anim_opacity: AnimTrack::new(1.0, EasingCurve::OutCubic),
        _thumb_monitor,
    };
    apply_tile_visual(&mut entry, item, icon_size, tint_icons);
    entry
}

fn apply_tile_visual(entry: &mut TileEntry, item: &DesktopItem, icon_size: i32, tint_icons: bool) {
    entry.icon_host.set_size_request(icon_size, icon_size);
    entry.fallback_box.set_size_request(icon_size, icon_size);
    let glyph_px = (icon_size / 2).max(8);
    let attrs = gtk4::pango::AttrList::new();
    attrs.insert(gtk4::pango::AttrSize::new_size_absolute(
        glyph_px * gtk4::pango::SCALE,
    ));
    entry.fallback_label.set_attributes(Some(&attrs));
    entry
        .fallback_label
        .set_text(desktop_fallback_glyph(&item.item_type));

    match load_desktop_tile_visual(item, icon_size, tint_icons) {
        ResolvedTileVisual::Pixbuf { pb, tinted } => {
            entry.fallback_box.set_visible(false);
            entry.tinted_image.image.set_visible(true);
            entry.tinted_image.image.set_pixel_size(icon_size);
            entry.tinted_image.set_active(tinted);
            entry.tinted_image.set_pixbuf(Some(&pb));
        }
        ResolvedTileVisual::ThemeIcon { name } => {
            entry.fallback_box.set_visible(false);
            entry.tinted_image.image.set_visible(true);
            entry.tinted_image.set_pixbuf(None);
            entry.tinted_image.image.set_icon_name(Some(&name));
            entry.tinted_image.image.set_pixel_size(icon_size);
        }
        ResolvedTileVisual::Fallback => {
            entry.tinted_image.set_pixbuf(None);
            entry.tinted_image.image.set_visible(false);
            entry.fallback_box.set_visible(true);
        }
    }
}

fn load_desktop_tile_visual(
    item: &DesktopItem,
    icon_size: i32,
    tint_icons: bool,
) -> ResolvedTileVisual {
    let home = crate::shared::paths::home_dir();
    let thumb_opt =
        desktop_thumbnail_path(&item.path, &item.item_type, item.is_desktop_file, &home);
    let has_thumb_cfg = thumb_opt.is_some();

    if let Some(ref thumb_path) = thumb_opt
        && thumb_path.is_file()
        && let Ok(pb) = Pixbuf::from_file_at_scale(thumb_path, icon_size, icon_size, true)
    {
        return ResolvedTileVisual::Pixbuf { pb, tinted: false };
    }

    let resolved = validate_desktop_icon(&item.icon);
    if Path::new(&resolved).is_file()
        && let Ok(pb) = Pixbuf::from_file_at_scale(&resolved, icon_size, icon_size, true)
    {
        return ResolvedTileVisual::Pixbuf {
            pb,
            tinted: tint_icons && !has_thumb_cfg,
        };
    }

    if !resolved.is_empty()
        && let Some(display) = gdk::Display::default()
    {
        let theme = gtk4::IconTheme::for_display(&display);
        if theme.has_icon(&resolved) {
            let paintable = theme.lookup_icon(
                &resolved,
                &[],
                icon_size,
                1,
                gtk4::TextDirection::None,
                gtk4::IconLookupFlags::empty(),
            );
            if let Some(file_path) = paintable.file().and_then(|f| f.path())
                && let Ok(pb) = Pixbuf::from_file_at_scale(&file_path, icon_size, icon_size, true)
            {
                return ResolvedTileVisual::Pixbuf {
                    pb,
                    tinted: tint_icons && !has_thumb_cfg,
                };
            }
            return ResolvedTileVisual::ThemeIcon { name: resolved };
        }
    }

    ResolvedTileVisual::Fallback
}

fn build_drag_preview(item: &DesktopItem, cell_size: i32, icon_size: i32) -> DrawingArea {
    let area = DrawingArea::new();
    let scaled_w = (f64::from(cell_size) * 1.05).ceil() as i32;
    area.set_content_width(scaled_w);
    area.set_content_height(scaled_w);
    let item_owned = item.clone();
    let tint_icons = WiredConfig::qml_theme_bool("tintIcons", false);
    let visual = load_desktop_tile_visual(&item_owned, icon_size, tint_icons);
    area.set_draw_func(move |_, cr, w, h| {
        let _ = cr.save();
        cr.scale(1.05, 1.05);
        let base_w = f64::from(w) / 1.05;
        let base_h = f64::from(h) / 1.05;
        let pal = ThemePalette::load();
        match &visual {
            ResolvedTileVisual::Pixbuf { pb, tinted } => {
                let drawn = if *tinted {
                    tint_pixbuf(
                        pb,
                        TintedConfig {
                            active: true,
                            full_tint: false,
                        },
                        &pal,
                    )
                } else {
                    pb.clone()
                };
                cr.set_source_pixbuf(&drawn, (base_w - f64::from(drawn.width())) * 0.5, 8.0);
                let _ = cr.paint_with_alpha(0.7);
            }
            _ => {
                let (r, g, b) = crate::theme::parse_hex_rgb(&pal.outline);
                cr.set_source_rgba(r, g, b, 0.7);
                let pad = (base_w - f64::from(icon_size)) * 0.5;
                cr.set_line_width(1.0);
                cr.rectangle(pad, 8.0, f64::from(icon_size), f64::from(icon_size));
                let _ = cr.stroke();
            }
        }
        let _ = base_h;
        let _ = cr.restore();
    });
    area
}

fn validate_desktop_icon(icon: &str) -> String {
    let icon_theme = gdk::Display::default().map(|d| gtk4::IconTheme::for_display(&d));
    app_search::validate_icon_with(icon, |candidate| {
        Path::new(candidate).is_file()
            || icon_theme
                .as_ref()
                .is_some_and(|theme| theme.has_icon(candidate))
    })
}

fn ensure_tile_animation_tick(state: &Rc<RefCell<DesktopState>>) {
    let already_running = {
        let mut s = state.borrow_mut();
        let any_active = s
            .tiles
            .values()
            .any(|t| t.anim_x.active || t.anim_y.active || t.anim_opacity.active);
        if !any_active {
            for t in s.tiles.values() {
                s.fixed.move_(&t.widget, t.anim_x.current, t.anim_y.current);
                t.widget.set_opacity(t.anim_opacity.current);
            }
            return;
        }
        if s.animating {
            true
        } else {
            s.animating = true;
            false
        }
    };
    if already_running {
        return;
    }

    let st_w = Rc::downgrade(state);
    glib::timeout_add_local(Duration::from_millis(16), move || {
        let Some(st) = st_w.upgrade() else {
            return glib::ControlFlow::Break;
        };
        let now_us = glib::monotonic_time();
        let mut s = st.borrow_mut();
        let mut any_active = false;
        let updates: Vec<(Overlay, f64, f64, f64)> = s
            .tiles
            .values_mut()
            .map(|t| {
                let ax = t.anim_x.advance(now_us);
                let ay = t.anim_y.advance(now_us);
                let ao = t.anim_opacity.advance(now_us);
                any_active |= ax || ay || ao;
                (
                    t.widget.clone(),
                    t.anim_x.current,
                    t.anim_y.current,
                    t.anim_opacity.current,
                )
            })
            .collect();
        for (w, x, y, op) in updates {
            s.fixed.move_(&w, x, y);
            w.set_opacity(op);
        }
        if !any_active {
            s.animating = false;
            glib::ControlFlow::Break
        } else {
            glib::ControlFlow::Continue
        }
    });
}

#[cfg(test)]
#[path = "../../../test/surfaces/overlays/desktop/tests.rs"]
mod tests;
