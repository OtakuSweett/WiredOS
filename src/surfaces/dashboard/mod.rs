//! Left 48px sidebar (Widgets, Wallpapers, Metrics + Settings) + 3-tab Stack.

use crate::services::MprisService;
use crate::shell::animation::{AnimTrack, EasingCurve, Motion};
use crate::shell::icons;
use crate::theme::{ThemePalette, parse_hex_rgb};
use chrono::{Datelike, NaiveDate};
use gtk4::gdk;
use gtk4::gdk_pixbuf::Pixbuf;
use gtk4::gio::prelude::*;
use gtk4::glib;
use gtk4::pango;
use gtk4::prelude::*;
use gtk4::{
    Box, Button, ContentFit, DrawingArea, Entry, Label, Orientation, Picture, ScrolledWindow,
    Stack, StackTransitionType,
};
use gtk4_layer_shell::{KeyboardMode, Layer, LayerShell};
use std::cell::{Cell, RefCell};
use std::f64::consts::TAU;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

// Cada submodule conserva el comportamiento 1:1; los re-exports mantienen la
// API pública/`pub(crate)` estable para el resto del crate
// (`crate::surfaces::dashboard::*`).
mod artwork;
mod calendar;
mod css;
mod metrics;
mod mixer;
mod mixer_section;
mod player;
mod quick_controls;
mod video_thumbs;
pub use artwork::*;
pub use calendar::*;
pub use css::*;
pub use metrics::*;
pub use mixer::*;
pub use mixer_section::*;
pub use player::*;
pub use quick_controls::*;
pub use video_thumbs::*;

mod build_controls;
mod build_metrics_tab;
mod build_mid_column;
mod build_notif_column;
mod build_player_column;
mod build_sidebar;
mod build_wallpapers_tab;
use build_controls::build_controls;
use build_metrics_tab::build_metrics_tab;
use build_mid_column::build_mid_column;
use build_notif_column::build_notif_column;
use build_player_column::build_player_column;
use build_sidebar::build_sidebar;
use build_wallpapers_tab::build_wallpapers_tab;

/// the tab-root capture controller share the chain closures after construction.
type ChainCell = Rc<RefCell<Option<Rc<dyn Fn()>>>>;

fn dash_volume_icon(muted: bool, volume: f64) -> &'static str {
    if muted {
        icons::SPEAKER_SLASH
    } else if volume < 0.01 {
        icons::SPEAKER_X
    } else if volume < 0.19 {
        icons::SPEAKER_NONE
    } else if volume < 0.49 {
        icons::SPEAKER_LOW
    } else {
        icons::SPEAKER_HIGH
    }
}

fn dash_brightness_wheel(current: f64, up: bool) -> f64 {
    (current + if up { 0.1 } else { -0.1 }).clamp(0.0, 1.0)
}

/// `Colors.overBackground` @ opacity 0.1, `Styling.radius(0)` (square fill).
fn dashboard_main_separator() -> DrawingArea {
    let sep = DrawingArea::new();
    sep.set_size_request(2, -1);
    sep.set_vexpand(true);
    sep.set_draw_func(|_, cr, w, h| {
        let pal = ThemePalette::load();
        let (r, g, b) = parse_hex_rgb(&pal.over_background);
        cr.set_source_rgba(r, g, b, 0.1);
        cr.rectangle(0.0, 0.0, f64::from(w), f64::from(h));
        let _ = cr.fill();
    });
    sep
}

fn calendar_separator() -> DrawingArea {
    let sep = DrawingArea::new();
    sep.set_size_request(-1, 2);
    sep.set_hexpand(true);
    sep.set_margin_start(8);
    sep.set_margin_end(8);
    sep.set_draw_func(|_, cr, w, h| {
        let pal = ThemePalette::load();
        let (r, g, b) = parse_hex_rgb(&pal.over_background);
        cr.set_source_rgba(r, g, b, 0.1);
        cr.rectangle(0.0, 0.0, f64::from(w), f64::from(h));
        let _ = cr.fill();
    });
    sep
}

/// `Layout.fillWidth`, spacing provided by the parent RowLayout.
fn plain_separator_h() -> DrawingArea {
    let sep = DrawingArea::new();
    sep.set_size_request(-1, 2);
    sep.set_hexpand(true);
    sep.set_valign(gtk4::Align::Center);
    sep.set_draw_func(|_, cr, w, h| {
        let pal = ThemePalette::load();
        let (r, g, b) = parse_hex_rgb(&pal.over_background);
        cr.set_source_rgba(r, g, b, 0.1);
        cr.rectangle(0.0, 0.0, f64::from(w), f64::from(h));
        let _ = cr.fill();
    });
    sep
}

fn plain_separator_v() -> DrawingArea {
    let sep = DrawingArea::new();
    sep.set_size_request(2, -1);
    sep.set_vexpand(true);
    sep.set_draw_func(|_, cr, w, h| {
        let pal = ThemePalette::load();
        let (r, g, b) = parse_hex_rgb(&pal.over_background);
        cr.set_source_rgba(r, g, b, 0.1);
        cr.rectangle(0.0, 0.0, f64::from(w), f64::from(h));
        let _ = cr.fill();
    });
    sep
}

pub fn dashboard_tab_next(current: i32, tab_count: i32) -> i32 {
    (current + 1).rem_euclid(tab_count)
}

pub fn dashboard_tab_prev(current: i32, tab_count: i32) -> i32 {
    let prev = current - 1;
    if prev < 0 { tab_count - 1 } else { prev }
}

/// delta 0 cae en la rama "abajo".
pub fn dashboard_tab_wheel(current: i32, delta_y: f64, tab_count: i32) -> i32 {
    let scroll_up = delta_y < 0.0;
    if scroll_up && current > 0 {
        current - 1
    } else if !scroll_up && current < tab_count - 1 {
        current + 1
    } else {
        current
    }
}

/// Activa un tab del dashboard: transición Motion 0.6, `.active` en el botón, y sincroniza
fn activate_dashboard_tab(stack: &Stack, btns: &[Button], idx: usize, last: &Cell<i32>) {
    stack.set_transition_duration(Motion::load().duration(0.6));
    let target = match idx {
        0 => "widgets",
        1 => "wallpapers",
        _ => "metrics",
    };
    stack.set_visible_child_name(target);
    for (i, b) in btns.iter().enumerate() {
        if i == idx {
            b.add_css_class("active");
        } else {
            b.remove_css_class("active");
        }
        if let Some(child) = b.child() {
            child.queue_draw();
        }
    }
    last.set(idx as i32);
    crate::shell::global_states::GlobalStatesCoordinator::shared()
        .state()
        .borrow_mut()
        .dashboard_current_tab = idx as i32;
    let content_w = DASH_CONTENT_W;
    if let Some(root) = stack.parent() {
        root.set_size_request(content_w, DASH_CONTENT_H);
    }
    crate::surfaces::effects::morph::set_open_size("dashboard", content_w, DASH_CONTENT_H);
    if crate::surfaces::effects::morph::is_module_active("dashboard") {
        crate::surfaces::effects::morph::resize_active_to(content_w, DASH_CONTENT_H);
    }
}

/// Content width matching the reference design (all tabs share one width).
/// 896 original + 52 (AI Mode 6th QuickControls button) + 16 (symmetric
/// breathing room for the right `v_col` circular controls, zero clipping).
const DASH_CONTENT_W: i32 = 964;
/// FullPlayer, QuickControls+Calendar (64+8+324), NotificationHistory, and
/// the right brightness/audio column close flush with zero dead space.
const DASH_CONTENT_H: i32 = 344;
/// Fixed NotificationHistory column width (882 - 216 - 324 - 48 - 24 = 270)
/// so empty vs. populated states never resize the panel.
const NOTIF_PANEL_WIDTH: i32 = 270;
/// Empty-state `wiredos-logo.svg` (`256×85` 3:1 archlinux wordmark) at 64px height.
const NOTIF_EMPTY_LOGO_W: i32 = 192;
const NOTIF_EMPTY_LOGO_H: i32 = 64;

fn refresh_wallpaper_surfaces() {
    let _ = crate::shell::ipc_server::send_ipc_command("reload-wallpaper");
    glib::timeout_add_local_once(Duration::from_millis(1100), || {
        let _ = crate::shell::ipc_server::send_ipc_command("reload");
    });
}

#[cfg(test)]
fn wifi_signal_icon(strength: u64) -> &'static str {
    if strength > 80 {
        icons::WIFI_HIGH
    } else if strength > 55 {
        icons::WIFI_MEDIUM
    } else if strength > 30 {
        icons::WIFI_LOW
    } else if strength > 0 {
        icons::WIFI_NONE
    } else {
        icons::WIFI_OFF
    }
}

/// Strong-ref aliases for the retention bags on [`DashboardSurface`]. Other
/// owners hold Weak refs, so the bags must outlive `new()`; naming the types
/// also keeps the field signatures readable (clippy `type_complexity`).
type HistoryObserver = Rc<dyn Fn()>;
type GroupDestroyCb = Rc<dyn Fn(bool)>;
type ObserverBag = Rc<RefCell<Vec<HistoryObserver>>>;
type GroupDestroyBag = Rc<RefCell<Vec<GroupDestroyCb>>>;
type TabSwitchCb = Rc<RefCell<Option<Rc<dyn Fn(usize)>>>>;

pub struct DashboardSurface {
    pub window: gtk4::ApplicationWindow,
    /// Root reveal wrapper; kept for widget-tree ownership (never read back).
    #[allow(dead_code)]
    revealer: gtk4::Revealer,
    refresh_cb: Rc<dyn Fn()>,
    /// Keeps strong refs to the history-rebuild closure and the popup-list
    /// observer alive: other owners store them as Weak refs, so dropping the
    /// local Rcs at the end of `new()` turned every later rebuild into a
    /// silent no-op (empty Notifications pane — parity FAIL, fixed 2026-12-08).
    #[allow(dead_code)]
    observers: ObserverBag,
    /// Strong ref for the notification-group destroy callbacks: `rebuild_history`
    /// and the cascading discard hold Weak refs; a dead local Rc made rebuilds
    /// abort silently (`destroys=false`).
    #[allow(dead_code)]
    group_destroys: GroupDestroyBag,
    /// `GlobalShortcuts.toggleDashboardTab` IPC hook — set in `new()` to the
    /// same closure path the sidebar buttons / Ctrl+Tab / wheel use, so shell
    /// IPC can switch the visible dashboard tab.
    tab_switch: TabSwitchCb,
}

impl DashboardSurface {
    pub fn new(
        app: &gtk4::Application,
        notifications: Rc<crate::surfaces::notifications::NotificationsSurface>,
    ) -> Self {
        ensure_dashboard_css();
        let palette = ThemePalette::load();
        let primary_rgb = parse_hex_rgb(&palette.primary);
        let home = crate::shared::paths::home_dir()
            .to_string_lossy()
            .into_owned();

        let window = gtk4::ApplicationWindow::new(app);
        window.init_layer_shell();
        window.set_layer(Layer::Overlay);
        window.set_namespace(Some("wiredos-dashboard"));
        window.set_keyboard_mode(KeyboardMode::Exclusive);
        window.set_exclusive_zone(-1);
        window.set_resizable(false);

        // tabsContainer(48) | Separator(2, vert) | viewWrapper.
        let root = Box::new(Orientation::Horizontal, 8);
        // implicitHeight 430.
        root.set_size_request(DASH_CONTENT_W, DASH_CONTENT_H);

        // ─── Left Sidebar (48px) — build_sidebar.rs ───────────────────────
        let (stack, tab_btns, last_tab, tab_switch) = build_sidebar(&root);

        // ─── Tab 0: WidgetsTab (1:1) ───────────────────────────────────────
        let widgets_tab = Box::new(Orientation::Horizontal, 8);
        // User request: the notification column must expand to the right. The
        // row's natural width is only 650px (fp 216 + quick 324 + notif rail +
        // v_col 48 + spacing), but it is hosted in a ScrolledWindow whose
        // viewport is the full ~882px stack width. Without hexpand the row kept
        // its 598px natural width and `notif_overlay` (hexpand) had no free
        // width to absorb — it stayed a ~38px rail and the cards truncated.
        // hexpand makes the row fill the viewport so the notification column
        // takes the remainder (≈270px) and pushes v_col to the right edge.
        widgets_tab.set_hexpand(true);

        build_player_column(&widgets_tab, &palette, primary_rgb);

        // Col 2: QuickControls + Calendar + scroll interno — build_mid_column.rs
        let (q_active_panel, toggle_qc_panel) = build_mid_column(&widgets_tab);

        // Col 3: NotificationHistory + rebuild/clear — build_notif_column.rs
        let (n_scroll, rebuild_history, discard_all_with_animation, active_group_destroys) =
            build_notif_column(&root, &stack, &widgets_tab, &notifications);

        // build_controls.rs
        build_controls(&widgets_tab);

        // leaks into the others. GtkStack takes the MAX minimum across all
        // named children: the widgets row (216+324+48+24 = 612 min) would pin
        // notch silhouette. Hosting widgets in a scrollable ScrolledWindow
        // (min 0 in both axes) restores the per-tab minimum contract; on tab 0
        // the 650px content fits the 650px allocation exactly, so no scrollbar
        // ever shows.
        let widgets_scroll = ScrolledWindow::new();
        widgets_scroll.set_policy(gtk4::PolicyType::Automatic, gtk4::PolicyType::Automatic);
        widgets_scroll.set_overflow(gtk4::Overflow::Hidden);
        widgets_scroll.set_child(Some(&widgets_tab));
        stack.add_named(&widgets_scroll, Some("widgets"));

        // ─── Tab 1: WallpapersTab — build_wallpapers_tab.rs ───────────────
        let w_scroll = build_wallpapers_tab(&stack);

        // ─── Tab 2: MetricsTab — build_metrics_tab.rs ─────────────────────
        let build_metrics_tab::MetricsTabState {
            sync_sys_monitor,
            res_scroll,
            mon_active,
            sys_sub_handle,
            sys_res,
            chart_zoom,
            gpu_state,
            disk_state,
        } = build_metrics_tab(&root, &stack, home);
        {
            let sync_tab = Rc::downgrade(&sync_sys_monitor);
            stack.connect_visible_child_name_notify(move |_| {
                if let Some(f) = sync_tab.upgrade() {
                    f();
                }
            });
            let sync_map = Rc::downgrade(&sync_sys_monitor);
            root.connect_map(move |_| {
                if let Some(f) = sync_map.upgrade() {
                    f();
                }
            });
            let sync_unmap = Rc::downgrade(&sync_sys_monitor);
            let st_unmap = stack.downgrade();
            let btns_unmap = tab_btns.clone();
            let last_unmap = Rc::clone(&last_tab);
            let qc_panel_unmap = Rc::clone(&q_active_panel);
            let toggle_qc_unmap = Rc::downgrade(&toggle_qc_panel);
            let scrolls_unmap = [
                widgets_scroll.downgrade(),
                n_scroll.downgrade(),
                w_scroll.downgrade(),
                res_scroll.downgrade(),
            ];
            root.connect_unmap(move |_| {
                if let Some(f) = sync_unmap.upgrade() {
                    f();
                }
                let active_qc = qc_panel_unmap.get();
                if active_qc != -1
                    && let Some(toggle) = toggle_qc_unmap.upgrade()
                {
                    toggle(active_qc);
                }
                if let Some(st) = st_unmap.upgrade() {
                    activate_dashboard_tab(&st, &btns_unmap, 0, &last_unmap);
                }
                for sw_w in &scrolls_unmap {
                    if let Some(sw) = sw_w.upgrade() {
                        sw.vadjustment().set_value(0.0);
                        sw.hadjustment().set_value(0.0);
                    }
                }
            });
            let active_destroy = Rc::clone(&mon_active);
            let sub_destroy = Rc::clone(&sys_sub_handle);
            let sys_keep = Rc::clone(&sys_res);
            let zoom_keep = Rc::clone(&chart_zoom);
            let gpu_keep = Rc::clone(&gpu_state);
            let disk_keep = Rc::clone(&disk_state);
            root.connect_destroy(move |_| {
                if active_destroy.replace(false) {
                    crate::shell::backend::notify(
                        "systemmonitor.configure",
                        serde_json::json!({ "enabled": false }),
                    );
                }
                sub_destroy.borrow_mut().take();
                let _ = (&sys_keep, &zoom_keep);
                // Free the dynamic GPU/disk row state with the surface.
                gpu_keep.borrow_mut().clear();
                disk_keep.borrow_mut().clear();
            });
        }

        // the widgets/wallpapers/metrics tabs, and the gear button
        // window (mirrored in `settings_window.rs`). The SettingsTab content
        // is hosted there with `build_settings_tab`.

        stack.set_visible_child_name("widgets");

        root.append(&stack);

        // the morph host opens at 664×430 (+CONTENT_MARGIN) even on the first
        // open. Without this, `open()` fell back to the child natural size
        // (inflated by inner columns/ScrolledWindows) and the surface grew to
        // ~815×484, pushing the sidebar gear button below the visible panel.
        crate::surfaces::effects::morph::set_open_size("dashboard", DASH_CONTENT_W, DASH_CONTENT_H);

        let sync_open = Rc::clone(&sync_sys_monitor);
        let sync_open_idle = Rc::downgrade(&sync_sys_monitor);
        let notif_obs_root_w = root.downgrade();
        let rebuild_obs_w = Rc::downgrade(&rebuild_history);
        let notif_obs: Rc<dyn Fn()> = Rc::new(move || {
            if notif_obs_root_w.upgrade().is_some_and(|r| r.is_mapped())
                && let Some(cb) = rebuild_obs_w.upgrade()
            {
                cb();
            }
        });
        notifications.subscribe_popup_list(&notif_obs);
        crate::surfaces::notifications::subscribe_silent(&notif_obs);
        // Keep a strong ref alive for root's lifetime (Weak elsewhere).
        let notif_obs_keep = Rc::clone(&notif_obs);
        root.connect_destroy(move |_| {
            let _ = &notif_obs_keep;
        });

        let refresh_cb: Rc<dyn Fn()> = {
            let rebuild_w = Rc::downgrade(&rebuild_history);
            Rc::new(move || {
                sync_open();
                let sync_idle = sync_open_idle.clone();
                glib::idle_add_local_once(move || {
                    if let Some(f) = sync_idle.upgrade() {
                        f();
                    }
                });
                if let Some(cb) = rebuild_w.upgrade() {
                    cb();
                }
            })
        };

        let r_timer = Rc::downgrade(&refresh_cb);
        let refresh_source: Rc<RefCell<Option<glib::SourceId>>> = Rc::new(RefCell::new(None));
        let map_source = Rc::clone(&refresh_source);
        root.connect_map(move |w| {
            if map_source.borrow().is_some() {
                return;
            }
            let w_weak = w.downgrade();
            let cb_weak = r_timer.clone();
            let src_clear = Rc::clone(&map_source);
            let id = glib::timeout_add_local(Duration::from_secs(2), move || {
                let (Some(root_w), Some(cb)) = (w_weak.upgrade(), cb_weak.upgrade()) else {
                    *src_clear.borrow_mut() = None;
                    return glib::ControlFlow::Break;
                };
                if !root_w.is_mapped() {
                    *src_clear.borrow_mut() = None;
                    return glib::ControlFlow::Break;
                }
                cb();
                glib::ControlFlow::Continue
            });
            *map_source.borrow_mut() = Some(id);
        });
        let unmap_source = Rc::clone(&refresh_source);
        root.connect_unmap(move |_| {
            if let Some(id) = unmap_source.borrow_mut().take() {
                id.remove();
            }
            crate::shell::memory::trim_heap_soon(Duration::from_millis(300));
        });

        let revealer = gtk4::Revealer::new();
        revealer.set_reveal_child(true);
        revealer.set_child(Some(&root));
        window.set_child(Some(&revealer));
        window.set_visible(false);

        let observers = Rc::new(RefCell::new(Vec::new()));
        observers.borrow_mut().push(Rc::clone(&rebuild_history));
        observers.borrow_mut().push(Rc::clone(&notif_obs));
        observers
            .borrow_mut()
            .push(Rc::clone(&discard_all_with_animation));

        Self {
            window,
            revealer,
            refresh_cb,
            observers,
            group_destroys: active_group_destroys,
            tab_switch,
        }
    }

    /// `GlobalShortcuts.toggleDashboardTab` via shell IPC — switches the
    /// visible dashboard tab through the same path as the sidebar buttons.
    pub fn ipc_switch_tab(&self, idx: usize) {
        if let Some(f) = self.tab_switch.borrow().as_ref() {
            f(idx);
        }
    }

    pub fn prepare(&self) {
        (self.refresh_cb)();
    }
}
#[cfg(test)]
#[path = "../../../test/surfaces/dashboard/tests.rs"]
mod tests;
