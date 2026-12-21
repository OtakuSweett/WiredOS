use crate::components::{
    DiagonalStripePattern, DiagonalStripePatternConfig, PositionSlider, PositionSliderConfig,
    StyledRect, draw_phosphor_icon, rounded_rect_corners,
};
use crate::services::MprisService;
use crate::shell::animation::{AnimTrack, EasingCurve, Motion};
use crate::shell::config::{NotchSurfaceConfig, WiredConfig};
use crate::shell::icons;
pub use crate::surfaces::notifications::{
    NotificationPopupItem, NotificationsSurface, friendly_notif_time_string,
    process_notification_body,
};
use crate::theme::{ThemePalette, parse_hex_rgb};
use gtk4::gdk;
use gtk4::gdk_pixbuf::Pixbuf;
use gtk4::glib;
use gtk4::pango;
use gtk4::prelude::*;
use gtk4::{
    Box, Button, DrawingArea, EventControllerKey, EventControllerScroll,
    EventControllerScrollFlags, GestureClick, Label, Orientation, Overlay, Revealer,
    RevealerTransitionType, Stack, StackTransitionType,
};
use gtk4_layer_shell::{Edge, Layer, LayerShell};
use std::cell::{Cell, RefCell};
use std::f64::consts::{FRAC_PI_2, PI, TAU};
use std::fs;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

// de god files). Cada submódulo conserva el comportamiento 1:1; los
// re-exports mantienen la API pública estable para el resto del crate.
mod behavior;
mod build_avatar;
mod build_geometry;
mod build_media;
mod build_net_bat;
mod build_notif;
mod build_pill;
mod content;
mod geometry;
mod notif_view;
#[cfg(test)]
#[path = "../../../test/surfaces/notch/tests.rs"]
mod tests;
mod wire_hover;
mod wire_mpris_listener;
mod wire_slider_refresh;
mod wire_status_poll;
// consumen vía `super::*` (allow dirigido, patrón clústeres components/).
#[allow(unused_imports)]
pub use behavior::*;
use build_avatar::{AvatarParts, build_avatar};
use build_geometry::{GeometryFns, build_geometry};
use build_media::{MediaParts, build_media};
use build_net_bat::{NetBatParts, build_net_bat};
use build_notif::{NotifParts, build_notif};
use build_pill::{PillParts, build_pill};
pub use content::*;
pub use geometry::*;
pub use notif_view::*;
use wire_hover::wire_hover;
use wire_mpris_listener::wire_mpris_listener;
use wire_slider_refresh::wire_slider_refresh;
use wire_status_poll::wire_status_poll;

type HoverObserver = Rc<dyn Fn(bool)>;
type NotificationSync = Rc<RefCell<Option<Rc<dyn Fn()>>>>;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct NotchCompositorContext {
    pub has_windows: bool,
    pub active_window_fullscreen: bool,
    pub bar_pinned: bool,
    pub bar_hover_active: bool,
    pub screen_notch_open: bool,
    pub dashboard_visible: bool,
    pub dashboard_current_tab: i32,
    pub widgets_tab_current_index: i32,
}

struct RevealRuntime {
    reveal_revealer: Revealer,
    hover_hitbox: Box,
    bg_drawing: DrawingArea,
    context: NotchContentContext,
    notch_hover: bool,
    hitbox_hover: bool,
    hide_delay_timer: Option<glib::SourceId>,
    open_on_hover_cb: Option<HoverObserver>,
}

type NotifIndicatorCallback = Rc<dyn Fn(usize, bool)>;
/// Pill title <-> transport-controls swap closure (`pill_sync`).
type PillSync = Rc<RefCell<Option<Rc<dyn Fn()>>>>;

pub struct NotchSurface {
    pub window: gtk4::ApplicationWindow,
    pub title_label: Label,
    pub play_btn: Button,
    pub media_revealer: Revealer,
    pub hover_state: Rc<Cell<bool>>,
    /// Parent-island hover flag; retained for the hover-sync weak-ref graph.
    #[allow(dead_code)]
    parent_hovered: Rc<Cell<bool>>,
    /// Child hover observer; retained so weak refs elsewhere stay resolvable.
    #[allow(dead_code)]
    child_hover_cb: Rc<RefCell<Option<HoverObserver>>>,
    config: Rc<RefCell<NotchSurfaceConfig>>,
    runtime: Rc<RefCell<RevealRuntime>>,
    notification_sync: NotificationSync,
    notif_indicator_sync: NotifIndicatorCallback,
    _notif_indicator_silent_obs: Rc<dyn Fn()>,
    default_view_sync: Rc<dyn Fn()>,
    default_view_has_notifs: Rc<Cell<bool>>,
    /// Retains the player-presence cell: every other reference (the MPRIS
    /// listener, the hover sync timer, `pill_sync`) is weak, so dropping the
    /// local killed the cell and the whole reactive MPRIS path silently died.
    #[allow(dead_code)]
    default_view_has_player: Rc<Cell<bool>>,
    default_view_bat_state: Rc<RefCell<Option<(i32, bool)>>>,
    default_view_net_connected: Rc<Cell<bool>>,
    default_view_media_expanded: Rc<Cell<bool>>,
    /// Retains the media-hover timer id cell: `sync_media_hover_timer` holds
    /// only a weak ref, so dropping the local made every sync early-return.
    #[allow(dead_code)]
    media_hover_timer: Rc<RefCell<Option<glib::SourceId>>>,
    /// Retains the pill title <-> transport-controls swap closure
    /// other references to it are weak.
    pill_sync: PillSync,
    default_view_refresh: Rc<dyn Fn()>,
    attached_popup_rev: Rc<RefCell<Option<glib::WeakRef<Revealer>>>>,
    notification_background: Rc<RefCell<Option<StyledRect>>>,
    /// Retains the embedded `NotchNotificationView` struct. The GTK widget
    /// survives as a child either way, but the view's internal `Rc` state must
    /// stay alive for `subscribe_popup_list` callbacks to resolve their
    /// `view_w` weak ref; dropping it made every post-connect popup sync
    /// early-return and notifications never revealed.
    notification_view: Rc<RefCell<Option<NotchNotificationView>>>,
    /// Same retention contract as `notification_view`, for the list embedded
    /// handle the local `Rc` died in `attach_notifications`, the view's internal
    /// `state` was freed, and every popup-sync weak ref resolved to nothing —
    /// stack pages were never built and the island list rendered empty.
    default_notification_view: Rc<RefCell<Option<NotchNotificationView>>>,
    content_box: Box,
    /// Outer container; owned by the window's widget tree, kept for clarity.
    #[allow(dead_code)]
    outer_box: Box,
    /// Root overlay; owned by the widget tree, kept for ownership clarity.
    #[allow(dead_code)]
    root_overlay: Overlay,
    morph_overlay: Overlay,
    morph_active: Rc<Cell<bool>>,
    /// Retained per-monitor flag (narrow/vertical layout); the dedicated morph
    /// overlay is always centered, so this is only kept for ownership clarity.
    #[allow(dead_code)]
    compact_mon: bool,
    bg_drawing: DrawingArea,
    /// Gdk monitor this surface lives on (cloned at construction so the
    /// dedicated morph overlay can bind to the same output).
    monitor: Option<gtk4::gdk::Monitor>,
    pub active_window_title: Rc<RefCell<String>>,
    show_mpris_view: Rc<Cell<bool>>,
    monitor_focused: Rc<Cell<bool>>,
    wp_area: DrawingArea,
    osd_area: DrawingArea,
    osd_state: Rc<RefCell<crate::surfaces::overlays::osd::OsdStateMachine>>,
    osd_tick_id: Rc<RefCell<Option<gtk4::TickCallbackId>>>,
    osd_hide_timer: Rc<RefCell<Option<glib::SourceId>>>,
    _avatar_obs: Rc<dyn Fn()>,
}

/// Snapshot of the MPRIS state the in-pill transport row renders
#[derive(Clone, Debug, Default)]
struct DefaultViewPlayerCtl {
    is_playing: bool,
    can_pause: bool,
    can_prev: bool,
    can_next: bool,
    can_seek: bool,
    shuffle: bool,
    shuffle_supported: bool,
    loop_supported: bool,
    loop_status: String,
    position_us: i64,
    duration_us: i64,
    dbus_name: String,
    identity: String,
}

/// Pop-scale driver for the in-pill transport glyphs
/// back to 1.0, `Behavior on scale` OutBack overshoot 1.5). A bounded 16ms
/// tick runs only while the track is active; no self-heal timers.
struct PopScale {
    track: Rc<RefCell<AnimTrack>>,
    looping: Rc<Cell<bool>>,
}

impl PopScale {
    fn new() -> Self {
        Self {
            track: Rc::new(RefCell::new(AnimTrack::new(1.0, EasingCurve::OutBack(1.5)))),
            looping: Rc::new(Cell::new(false)),
        }
    }

    /// Spawns the tick while the track animates (no-op when already running).
    fn ensure_loop(&self, area_w: &glib::WeakRef<DrawingArea>) {
        if self.looping.get() {
            return;
        }
        self.looping.set(true);
        let t = Rc::clone(&self.track);
        let a = area_w.clone();
        let l = Rc::clone(&self.looping);
        glib::timeout_add_local(Duration::from_millis(16), move || {
            let running = t.borrow_mut().advance(glib::monotonic_time());
            if let Some(w) = a.upgrade() {
                w.queue_draw();
            }
            if running {
                glib::ControlFlow::Continue
            } else {
                l.set(false);
                glib::ControlFlow::Break
            }
        });
    }

    /// `onClicked` + `*ScaleTimer`.
    fn press(self: &Rc<Self>, pop: f64, area_w: &glib::WeakRef<DrawingArea>) {
        let dur = Motion::load().duration(1.0);
        let _ = self
            .track
            .borrow_mut()
            .set_target(pop, dur, glib::monotonic_time());
        self.ensure_loop(area_w);
        let self_w = Rc::clone(self);
        let a = area_w.clone();
        glib::timeout_add_local_once(Duration::from_millis(100), move || {
            let _ = self_w
                .track
                .borrow_mut()
                .set_target(1.0, dur, glib::monotonic_time());
            self_w.ensure_loop(&a);
        });
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DefaultViewMediaKeyAction {
    TogglePlaying,
    SeekUs(i64),
    Previous,
    Next,
}

pub fn default_view_main_row_height(show_background: bool, theme: NotchTheme) -> i32 {
    match (show_background, theme) {
        (_, NotchTheme::Island) => 36,
        (true, NotchTheme::Default) => 44,
        (false, NotchTheme::Default) => 40,
    }
}

pub fn default_view_main_row_content_width(
    battery_available: bool,
    network_connected: bool,
    main_row_margin: i32,
) -> i32 {
    let spacing = 4;
    let battery_badge_w = if battery_available { 24 + spacing } else { 0 };
    let network_badge_w = if network_connected { 20 + spacing } else { 0 };
    // 24, NotificationIndicator 24. Balanced base player slot (190px).
    190 + 24 + 2 + 2 + 24 + battery_badge_w + network_badge_w + (spacing * 6) + main_row_margin
}

pub fn default_view_target_width(
    battery_available: bool,
    network_connected: bool,
    _has_active_notifs: bool,
    media_hover_expanded: bool,
    expanded_state: bool,
    main_row_margin: i32,
) -> i32 {
    let content_w =
        default_view_main_row_content_width(battery_available, network_connected, main_row_margin);
    if media_hover_expanded {
        let notif_min = if expanded_state { 420 } else { 320 };
        (notif_min + 32).max(content_w)
    } else {
        content_w
    }
}

pub fn default_view_should_start_media_hover_timer(
    expanded_state: bool,
    has_active_player: bool,
    has_active_notifs: bool,
    media_hover_expanded: bool,
    disable_hover_expansion: bool,
) -> bool {
    expanded_state
        && has_active_player
        && !has_active_notifs
        && !media_hover_expanded
        && !disable_hover_expansion
}

pub fn default_view_network_icon(ethernet: bool, strength: u64) -> &'static str {
    if ethernet {
        icons::ETHERNET
    } else if strength > 75 {
        icons::WIFI_HIGH
    } else if strength > 45 {
        icons::WIFI_MEDIUM
    } else if strength > 15 {
        icons::WIFI_LOW
    } else {
        icons::WIFI_NONE
    }
}

pub fn default_view_battery_style(
    pct: i32,
    is_charging: bool,
    pal: &ThemePalette,
) -> (i32, String, String) {
    let clamped = pct.clamp(0, 100);
    let fill_w = (((f64::from(clamped) / 100.0) * 17.0).round() as i32).clamp(2, 17);
    let border = if clamped <= 20 {
        pal.red.clone()
    } else if is_charging {
        pal.green.clone()
    } else {
        pal.over_background.clone()
    };
    let fill = if clamped <= 20 {
        pal.red.clone()
    } else if is_charging {
        pal.green.clone()
    } else {
        pal.primary.clone()
    };
    (fill_w, border, fill)
}

#[allow(clippy::too_many_arguments)]
pub fn default_view_media_key_action(
    key: gdk::Key,
    expanded_state: bool,
    has_active_player: bool,
    can_seek: bool,
    can_go_previous: bool,
    can_go_next: bool,
    position_us: i64,
    duration_us: i64,
) -> Option<DefaultViewMediaKeyAction> {
    if !(expanded_state && has_active_player) {
        return None;
    }
    const STEP_US: i64 = 10_000_000;
    if key == gdk::Key::space || key == gdk::Key::KP_Space {
        Some(DefaultViewMediaKeyAction::TogglePlaying)
    } else if key == gdk::Key::Left && can_seek {
        Some(DefaultViewMediaKeyAction::SeekUs(
            (position_us - STEP_US).max(0),
        ))
    } else if key == gdk::Key::Right && can_seek {
        let next_pos = if duration_us > 0 {
            (position_us + STEP_US).min(duration_us)
        } else {
            position_us + STEP_US
        };
        Some(DefaultViewMediaKeyAction::SeekUs(next_pos))
    } else if key == gdk::Key::Up && can_go_previous {
        Some(DefaultViewMediaKeyAction::Previous)
    } else if key == gdk::Key::Down && can_go_next {
        Some(DefaultViewMediaKeyAction::Next)
    } else {
        None
    }
}

pub fn notification_indicator_shake_angle_deg(elapsed_ms: f64) -> f64 {
    let t = elapsed_ms.clamp(0.0, 360.0);
    if t <= 50.0 {
        let p = t / 50.0;
        let ease = 1.0 - (1.0 - p).powi(2);
        -15.0 * ease
    } else if t <= 150.0 {
        let p = (t - 50.0) / 100.0;
        let ease = 0.5 * (1.0 - (PI * p).cos());
        -15.0 + 30.0 * ease
    } else if t <= 230.0 {
        let p = (t - 150.0) / 80.0;
        let ease = 0.5 * (1.0 - (PI * p).cos());
        15.0 - 25.0 * ease
    } else if t <= 310.0 {
        let p = (t - 230.0) / 80.0;
        let ease = 0.5 * (1.0 - (PI * p).cos());
        -10.0 + 20.0 * ease
    } else {
        let p = (t - 310.0) / 50.0;
        let ease = p * p;
        10.0 * (1.0 - ease)
    }
}

pub fn notification_indicator_glyph_and_color(
    silent: bool,
    has_notifications: bool,
    hovered: bool,
    pal: &ThemePalette,
) -> (&'static str, String) {
    let glyph = if silent {
        icons::BELL_Z
    } else if has_notifications {
        icons::BELL_RINGING
    } else {
        icons::BELL
    };
    let color = if hovered {
        pal.sr_item("overprimary")
    } else if silent || has_notifications {
        pal.error.clone()
    } else {
        pal.over_background.clone()
    };
    (glyph, color)
}

fn load_avatar_pixbuf(_size: i32) -> Option<Pixbuf> {
    let home = crate::shared::paths::home_dir()
        .to_string_lossy()
        .into_owned();
    let candidates = [
        PathBuf::from(&home).join(".face.icon"),
        PathBuf::from(&home).join(".face"),
    ];
    for path in candidates {
        if let Some(pb) = crate::surfaces::dashboard::load_pixbuf_any_format(&path) {
            return Some(pb);
        }
    }
    None
}

fn read_battery_state() -> Option<(i32, bool)> {
    let entries = fs::read_dir("/sys/class/power_supply").ok()?;
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        if name.starts_with("BAT") {
            let base = entry.path();
            if let Ok(cap) = fs::read_to_string(base.join("capacity"))
                && let Ok(pct) = cap.trim().parse::<i32>()
            {
                let charging = fs::read_to_string(base.join("status"))
                    .map(|s| s.trim() == "Charging")
                    .unwrap_or(false);
                return Some((pct.clamp(0, 100), charging));
            }
        }
    }
    None
}

fn apply_window_position(window: &gtk4::ApplicationWindow, pos: NotchPosition) {
    match pos {
        NotchPosition::Top => {
            window.set_anchor(Edge::Bottom, false);
            window.set_anchor(Edge::Top, true);
        }
        NotchPosition::Bottom => {
            window.set_anchor(Edge::Top, false);
            window.set_anchor(Edge::Bottom, true);
        }
    }
}

impl NotchSurface {
    pub fn new(app: &gtk4::Application, monitor: Option<&gtk4::gdk::Monitor>) -> Self {
        let cfg_init = WiredConfig::load_notch_surface_config();
        let active_window_title = Rc::new(RefCell::new(String::new()));
        let monitor_w = monitor.map_or(1920, |m| m.geometry().width());
        let compact_mon = monitor_w <= NARROW_MONITOR_WIDTH_PX;
        let window = gtk4::ApplicationWindow::new(app);
        window.init_layer_shell();
        window.set_monitor(monitor);
        // Persistent chrome on `Top` (see bar): fullscreen mode 2 covers it
        // via compositor layering, no dynamic hiding needed.
        window.set_layer(Layer::Top);
        window.set_namespace(Some("wiredos-notch"));
        window.set_exclusive_zone(-1);
        // Layer-shell content must be allowed to grow for the attached notification card.
        window.set_resizable(true);
        apply_window_position(&window, NotchPosition::from_str_cfg(&cfg_init.position));
        if compact_mon {
            // Keep the Notch at its normal proportion on narrow/vertical monitors
            // (e.g. HDMI-A-1 1080px with all 1–0 workspaces) by nudging it slightly
            // right into the balanced gap between the pin button and right pills.
            window.set_anchor(Edge::Left, true);
            window.set_anchor(Edge::Right, false);
            window.set_margin(Edge::Left, 422);
        }
        let init_edge_margin = notch_edge_margin(
            NotchTheme::from_str_cfg(&cfg_init.theme),
            cfg_init.bar_frame_enabled,
            cfg_init.bar_frame_thickness,
            false,
        );
        window.set_margin(Edge::Top, init_edge_margin);
        window.set_margin(Edge::Bottom, init_edge_margin);

        let config = Rc::new(RefCell::new(cfg_init.clone()));
        let outer = Box::new(Orientation::Vertical, 0);
        let root_overlay = Overlay::new();
        let overlay = Overlay::new();
        let reveal_revealer = Revealer::new();
        let pos_init = NotchPosition::from_str_cfg(&cfg_init.position);
        reveal_revealer.set_transition_type(match pos_init {
            NotchPosition::Top => RevealerTransitionType::SlideDown,
            NotchPosition::Bottom => RevealerTransitionType::SlideUp,
        });
        reveal_revealer.set_transition_duration(Motion::load().duration(0.5));
        reveal_revealer.set_reveal_child(true);

        let hover_hitbox = Box::new(Orientation::Horizontal, 0);
        hover_hitbox.set_size_request(296, cfg_init.hover_region_height.max(8));
        hover_hitbox.set_halign(gtk4::Align::Center);
        hover_hitbox.set_valign(match pos_init {
            NotchPosition::Top => gtk4::Align::Start,
            NotchPosition::Bottom => gtk4::Align::End,
        });
        hover_hitbox.set_can_target(false);

        let palette = ThemePalette::load();
        let primary_rgb = parse_hex_rgb(&palette.primary);

        let morph_active = Rc::new(Cell::new(false));

        let bg = DrawingArea::new();
        let cfg_draw = Rc::downgrade(&config);
        bg.set_draw_func(move |_, cr, width, height| {
            let Some(cfg_rc) = cfg_draw.upgrade() else {
                return;
            };
            let cfg = cfg_rc.borrow();
            let theme = NotchTheme::from_str_cfg(&cfg.theme);
            let pos = NotchPosition::from_str_cfg(&cfg.position);
            let radii = notch_radii(cfg.roundness, theme, pos, false, false, true);
            let spec = NotchDrawSpec {
                theme,
                position: pos,
                corner_size: f64::from(notch_corner_size(cfg.roundness)),
                radii,
                unified_effect_active: false,
            };
            let pal = ThemePalette::load();
            draw_notch_silhouette(cr, f64::from(width), f64::from(height), &spec, &pal);
        });
        overlay.set_child(Some(&bg));

        let content_box = Box::new(Orientation::Vertical, 0);
        let init_theme = NotchTheme::from_str_cfg(&cfg_init.theme);
        let init_ear = match init_theme {
            NotchTheme::Default => notch_corner_size(cfg_init.roundness),
            NotchTheme::Island => 0,
        };
        content_box.set_halign(gtk4::Align::Center);
        content_box.set_valign(match pos_init {
            NotchPosition::Top => gtk4::Align::Start,
            NotchPosition::Bottom => gtk4::Align::End,
        });
        content_box.set_hexpand(false);
        content_box.set_vexpand(false);
        content_box.set_margin_start(init_ear);
        content_box.set_margin_end(init_ear);

        let default_view_has_notifs = Rc::new(Cell::new(false));
        let default_view_has_player = Rc::new(Cell::new(
            !MprisService::get_current_track().dbus_name.is_empty(),
        ));
        let show_mpris_view = Rc::new(Cell::new(MprisService::get_show_mpris()));
        let initial_focused = match monitor.and_then(|m| m.connector()) {
            Some(conn) => crate::surfaces::wallpaper::focused_monitor_name()
                .map(|f| f == conn.as_str())
                .unwrap_or(true),
            None => true,
        };
        let monitor_focused = Rc::new(Cell::new(initial_focused));
        let mpris_art_cache: Rc<RefCell<Option<(String, Pixbuf, Pixbuf)>>> =
            Rc::new(RefCell::new(None));
        let reset_hover_on_window_cb: PillSync = Rc::new(RefCell::new(None));
        let default_view_media_expanded = Rc::new(Cell::new(false));
        let default_view_net_connected = Rc::new(Cell::new(false));
        let default_view_bat_state = Rc::new(RefCell::new(read_battery_state()));

        let top_row = Box::new(Orientation::Horizontal, 4);
        top_row.add_css_class("notch-gota-content");
        top_row.set_halign(gtk4::Align::Center);
        top_row.set_hexpand(false);
        top_row.set_margin_start(8);
        top_row.set_margin_end(8);
        let init_h = default_view_main_row_height(cfg_init.show_background, init_theme);
        let init_w = default_view_target_width(
            default_view_bat_state.borrow().is_some(),
            default_view_net_connected.get(),
            false,
            false,
            false,
            16,
        );
        // Window width includes the silhouette ears on both sides
        let init_ear = match init_theme {
            NotchTheme::Default => notch_corner_size(cfg_init.roundness),
            NotchTheme::Island => 0,
        };
        top_row.set_size_request((init_w - 16).max(1), init_h);
        top_row.set_valign(gtk4::Align::Center);

        // submódulos `build_*` / `wire_*`; preámbulo (A) y ensamblaje (L) quedan aquí.
        let AvatarParts {
            avatar_obs,
            avatar_click,
        } = build_avatar(primary_rgb, &top_row);
        let PillParts {
            wp_area,
            title_label,
            ctl_state,
            pill_controls,
            ctl_artwork,
            ctl_prev,
            ctl_slider,
            ctl_next,
            ctl_mode_glyph,
            ctl_mode,
            ctl_player_glyph,
            ctl_pill_sync,
            ctl_player_icon,
            osd_area,
            osd_state,
        } = build_pill(
            &active_window_title,
            &default_view_has_player,
            &show_mpris_view,
            &monitor_focused,
            &mpris_art_cache,
            &reset_hover_on_window_cb,
            &top_row,
            compact_mon,
        );
        let NetBatParts {
            net_glyph,
            net_area,
            bat_area,
        } = build_net_bat(
            &default_view_net_connected,
            &default_view_bat_state,
            &top_row,
        );
        let NotifParts {
            notif_indicator_silent_obs,
            notif_indicator_sync,
        } = build_notif(&content_box, &top_row);
        let MediaParts {
            media_revealer,
            prev_btn,
            play_btn,
            next_btn,
            media_meta,
            hover_state,
            parent_hovered,
            pill_sync,
            child_hover_cb,
            media_hover_timer,
            default_w_anim,
            default_w_tick_active,
            attached_popup_rev,
            runtime,
            notification_sync,
            notification_background,
            notification_view,
            default_notification_view,
        } = build_media(
            &cfg_init,
            &active_window_title,
            &window,
            &outer,
            &root_overlay,
            &overlay,
            &reveal_revealer,
            &hover_hitbox,
            &bg,
            &content_box,
            init_ear,
            &default_view_has_player,
            &show_mpris_view,
            &monitor_focused,
            &reset_hover_on_window_cb,
            init_w,
            &avatar_click,
            &wp_area,
            &title_label,
            &pill_controls,
            &ctl_pill_sync,
        );
        let GeometryFns {
            apply_default_view_geometry,
            retarget_default_width,
            sync_media_hover_timer,
        } = build_geometry(
            &window,
            &config,
            &outer,
            &morph_active,
            &bg,
            &content_box,
            &default_view_has_notifs,
            &default_view_has_player,
            &reset_hover_on_window_cb,
            &default_view_media_expanded,
            &default_view_net_connected,
            &default_view_bat_state,
            &top_row,
            &hover_state,
            &parent_hovered,
            &pill_sync,
            &media_hover_timer,
            &default_w_anim,
            &default_w_tick_active,
            &attached_popup_rev,
            &runtime,
            &default_notification_view,
            monitor_w,
        );
        if compact_mon {
            title_label.set_max_width_chars(18);
            media_meta.set_max_width_chars(20);
        }
        wire_status_poll(
            &default_view_net_connected,
            &default_view_bat_state,
            &top_row,
            &net_glyph,
            &net_area,
            &bat_area,
            &retarget_default_width,
        );
        let sync_slider_refresh = wire_slider_refresh(&ctl_state, &pill_controls, &ctl_slider);
        wire_mpris_listener(
            &active_window_title,
            &default_view_has_player,
            &show_mpris_view,
            &monitor_focused,
            &mpris_art_cache,
            &wp_area,
            &title_label,
            &ctl_state,
            &ctl_artwork,
            &ctl_prev,
            &ctl_slider,
            &ctl_next,
            &ctl_mode_glyph,
            &ctl_mode,
            &ctl_player_glyph,
            &ctl_player_icon,
            &media_revealer,
            &prev_btn,
            &play_btn,
            &next_btn,
            &media_meta,
            &pill_sync,
            &sync_media_hover_timer,
            &sync_slider_refresh,
        );
        wire_hover(
            &window,
            &config,
            &overlay,
            &hover_hitbox,
            &hover_state,
            &parent_hovered,
            &child_hover_cb,
            &runtime,
            &retarget_default_width,
            &sync_media_hover_timer,
            &default_notification_view,
            &notification_view,
        );
        let default_view_sync: Rc<dyn Fn()> = {
            // Strong: the struct holds only this wrapper; weak refs here would
            // die with the constructor locals and freeze every geometry
            // recompute after startup.
            let s_t = Rc::clone(&sync_media_hover_timer);
            let r_w = Rc::clone(&retarget_default_width);
            Rc::new(move || {
                s_t();
                r_w();
            })
        };
        let default_view_refresh: Rc<dyn Fn()> = {
            let anim_w = Rc::downgrade(&default_w_anim);
            let apply_w = Rc::downgrade(&apply_default_view_geometry);
            let sync_w = Rc::downgrade(&default_view_sync);
            Rc::new(move || {
                if let (Some(a_rc), Some(app_fn)) = (anim_w.upgrade(), apply_w.upgrade()) {
                    let cur_w = a_rc.borrow().current.round() as i32;
                    app_fn(cur_w, None);
                }
                if let Some(sync_fn) = sync_w.upgrade() {
                    sync_fn();
                }
            })
        };

        let surface = Self {
            window,
            title_label,
            play_btn,
            media_revealer,
            hover_state,
            parent_hovered,
            child_hover_cb,
            config,
            runtime,
            notification_sync,
            notification_background,
            notification_view,
            default_notification_view,
            notif_indicator_sync,
            _notif_indicator_silent_obs: notif_indicator_silent_obs,
            default_view_sync,
            default_view_has_notifs,
            default_view_has_player,
            default_view_bat_state,
            default_view_net_connected,
            default_view_media_expanded,
            media_hover_timer,
            pill_sync,
            default_view_refresh,
            attached_popup_rev,
            content_box,
            outer_box: outer,
            root_overlay,
            morph_overlay: overlay,
            morph_active,
            compact_mon,
            bg_drawing: bg,
            monitor: monitor.cloned(),
            active_window_title,
            show_mpris_view,
            monitor_focused,
            wp_area,
            osd_area,
            osd_state,
            osd_tick_id: Rc::new(RefCell::new(None)),
            osd_hide_timer: Rc::new(RefCell::new(None)),
            _avatar_obs: avatar_obs,
        };
        apply_reveal_to_ui(&surface.runtime, &surface.config, &surface.window);
        (surface.default_view_refresh)();
        surface
    }

    pub fn refresh(&self) {
        let next = WiredConfig::load_notch_surface_config();
        *self.config.borrow_mut() = next.clone();
        let pos = NotchPosition::from_str_cfg(&next.position);
        apply_window_position(&self.window, pos);
        {
            let mut rt = self.runtime.borrow_mut();
            rt.context.bar_position = next.bar_position.clone();
            rt.context.notch_position = next.position.clone();
            rt.context.bar_available_on_fullscreen = next.bar_available_on_fullscreen;
            rt.context.notch_keep_hidden = next.keep_hidden;
            rt.context.notch_theme = NotchTheme::from_str_cfg(&next.theme);
            rt.reveal_revealer.set_transition_type(match pos {
                NotchPosition::Top => RevealerTransitionType::SlideDown,
                NotchPosition::Bottom => RevealerTransitionType::SlideUp,
            });
            rt.hover_hitbox.set_valign(match pos {
                NotchPosition::Top => gtk4::Align::Start,
                NotchPosition::Bottom => gtk4::Align::End,
            });
        }
        self.content_box.set_valign(match pos {
            NotchPosition::Top => gtk4::Align::Start,
            NotchPosition::Bottom => gtk4::Align::End,
        });
        apply_reveal_to_ui(&self.runtime, &self.config, &self.window);
        (self.default_view_refresh)();
        self.wp_area.queue_draw();
        self.bg_drawing.queue_draw();
    }

    /// Computes the natural closed `(width, height)` of the base notch pill
    /// independent of any currently active morph expansion.
    pub fn closed_base_size(&self) -> (f64, f64) {
        let cfg_b = self.config.borrow();
        let theme = NotchTheme::from_str_cfg(&cfg_b.theme);
        let ear = match theme {
            NotchTheme::Default => notch_corner_size(cfg_b.roundness),
            NotchTheme::Island => 0,
        };
        let main_h = default_view_main_row_height(cfg_b.show_background, theme);
        let formula_w = default_view_target_width(
            self.default_view_bat_state.borrow().is_some(),
            self.default_view_net_connected.get(),
            self.default_view_has_notifs.get(),
            self.default_view_media_expanded.get(),
            false,
            16,
        ) + ear * 2;
        let content_min_w = self.content_box.preferred_size().0.width();
        let w = formula_w.max(content_min_w);
        (
            f64::from(w.clamp(1, 520)),
            f64::from(main_h.max(cfg_b.closed_height)),
        )
    }

    /// The monitor this notch lives on (used to bind the dedicated morph
    /// overlay to the same output).
    pub fn monitor(&self) -> Option<gtk4::gdk::Monitor> {
        self.monitor.clone()
    }

    /// Fades the base (closed) notch content in/out while a morph transition
    /// runs. The morph island itself lives in a separate dedicated overlay
    /// window, so the base content only cross-fades here.
    pub fn set_content_opacity(&self, op: f64) {
        self.content_box.set_opacity(op.clamp(0.0, 1.0));
    }

    /// Returns `true` when this Notch can host the integrated OSD pill
    /// (enabled, visible, not hidden by preset, not hovered, and not morphed open).
    pub fn is_monitor_focused(&self) -> bool {
        self.monitor_focused.get()
    }

    pub fn is_osd_available(&self) -> bool {
        let cfg = self.config.borrow();
        !cfg.keep_hidden
            && self.window.is_visible()
            && !self.morph_active.get()
            && !self.hover_state.get()
    }

    /// Displays or updates the integrated M3 Expressive OSD inside the Notch
    /// pill. Uses a cancelable `add_tick_callback` that stops at 0 Hz when the
    /// ~180 ms morph/progress transition settles.
    pub fn show_osd(
        &self,
        indicator: crate::surfaces::overlays::osd::OsdIndicator,
        percentage: u8,
        muted: bool,
    ) -> bool {
        if crate::surfaces::effects::morph::is_module_active("dashboard") {
            return true;
        }
        if !self.is_osd_available() {
            return false;
        }
        let now_ms = (glib::monotonic_time() / 1000).max(0) as u64;
        self.osd_state.borrow_mut().show(
            indicator,
            percentage,
            muted,
            crate::surfaces::overlays::osd::OsdRoute::Notch,
            now_ms,
        );
        self.title_label.set_opacity(0.0);
        self.osd_area.set_visible(true);
        self.osd_area.queue_draw();
        spawn_notch_osd_tick(
            &self.osd_area,
            &self.osd_state,
            &self.osd_tick_id,
            &self.title_label,
        );
        self.schedule_osd_hide();
        true
    }

    fn schedule_osd_hide(&self) {
        if let Some(prev) = self.osd_hide_timer.borrow_mut().take() {
            crate::shell::animation::safe_remove_source(prev);
        }
        let st_weak = Rc::downgrade(&self.osd_state);
        let tick_weak = Rc::downgrade(&self.osd_tick_id);
        let timer_weak = Rc::downgrade(&self.osd_hide_timer);
        let area_weak = self.osd_area.downgrade();
        let title_weak = self.title_label.downgrade();
        let src = glib::timeout_add_local_once(
            Duration::from_millis(crate::surfaces::overlays::osd::OSD_HIDE_TIMEOUT_MS),
            move || {
                if let Some(t) = timer_weak.upgrade() {
                    *t.borrow_mut() = None;
                }
                let Some(st_rc) = st_weak.upgrade() else {
                    return;
                };
                let now_ms = (glib::monotonic_time() / 1000).max(0) as u64;
                if !st_rc.borrow_mut().tick_hide(now_ms) {
                    return;
                }
                if let (Some(area), Some(tick_rc), Some(title_lbl)) = (
                    area_weak.upgrade(),
                    tick_weak.upgrade(),
                    title_weak.upgrade(),
                ) {
                    spawn_notch_osd_tick(&area, &st_rc, &tick_rc, &title_lbl);
                }
            },
        );
        *self.osd_hide_timer.borrow_mut() = Some(src);
    }

    /// Marks a morph transition as active/inactive. The morph island itself
    /// renders in a dedicated `Layer::Overlay` window (see `effects::morph`),
    /// so this only gates the base-notch reactivity: while a morph is open the
    /// base content stops measuring the overlay and stops taking input (it is
    /// cross-fading out), and the default-view geometry sync is suppressed.
    pub fn set_morph_active(&self, active: bool) {
        self.morph_active.set(active);
        self.morph_overlay
            .set_measure_overlay(&self.content_box, !active);
        self.content_box.set_can_target(!active);
    }

    pub fn finish_morph_close(&self) {
        self.set_morph_active(false);
        self.content_box.set_opacity(1.0);
        (self.default_view_refresh)();
    }

    pub fn sync_content_context(&self, next: NotchCompositorContext) {
        let changed = {
            let mut rt = self.runtime.borrow_mut();
            let c = &mut rt.context;
            let diff = c.has_windows != next.has_windows
                || c.active_window_fullscreen != next.active_window_fullscreen
                || c.bar_pinned != next.bar_pinned
                || c.bar_hover_active != next.bar_hover_active
                || c.screen_notch_open != next.screen_notch_open
                || c.dashboard_visible != next.dashboard_visible
                || c.dashboard_current_tab != next.dashboard_current_tab
                || c.widgets_tab_current_index != next.widgets_tab_current_index;
            c.has_windows = next.has_windows;
            c.active_window_fullscreen = next.active_window_fullscreen;
            c.bar_pinned = next.bar_pinned;
            c.bar_hover_active = next.bar_hover_active;
            c.screen_notch_open = next.screen_notch_open;
            c.dashboard_visible = next.dashboard_visible;
            c.dashboard_current_tab = next.dashboard_current_tab;
            c.widgets_tab_current_index = next.widgets_tab_current_index;
            diff
        };
        if changed {
            apply_reveal_to_ui(&self.runtime, &self.config, &self.window);
            // Recompute the island geometry from state so the width returns to
            // the base formula when the morph closes (e.g. Super+D), instead of
            // sticking at the last size. Event-driven, no timer.
            (self.default_view_refresh)();
            if let Some(sync) = self.notification_sync.borrow().as_ref() {
                sync();
            }
        }
    }

    pub fn set_open_on_hover_callback(&self, cb: HoverObserver) {
        self.runtime.borrow_mut().open_on_hover_cb = Some(cb);
    }

    /// Connects `NotchSurface` reveal & embedded `NotchNotificationView` to `NotificationsSurface`
    pub fn attach_notifications(&self, notifications: &Rc<NotificationsSurface>) {
        let notif_view = NotchNotificationView::new(Rc::clone(notifications));
        let card_wrap = Box::new(Orientation::Vertical, 0);
        card_wrap.add_css_class("notch-notif-popup-content");
        card_wrap.set_halign(gtk4::Align::Center);
        card_wrap.set_overflow(gtk4::Overflow::Hidden);
        let position = NotchPosition::from_str_cfg(&self.config.borrow().position);
        let card_background = StyledRect::new("bg");
        card_background.set_radius(999.0);
        card_background.set_enable_shadow(true);
        card_background.set_child(&card_wrap);
        card_background.overlay.set_halign(gtk4::Align::Center);
        match position {
            NotchPosition::Top => card_background.overlay.set_margin_top(4),
            NotchPosition::Bottom => card_background.overlay.set_margin_bottom(4),
        }
        card_wrap.append(&notif_view.widget);

        let card_revealer = Revealer::new();
        card_revealer.set_halign(gtk4::Align::Center);
        card_revealer.set_transition_type(match position {
            NotchPosition::Top => RevealerTransitionType::SlideDown,
            NotchPosition::Bottom => RevealerTransitionType::SlideUp,
        });
        card_revealer.set_transition_duration(Motion::load().duration(1.0));
        card_revealer.set_reveal_child(false);
        card_revealer.set_child(Some(&card_background.overlay));
        // A closed Revealer collapses only along its transition axis: the
        // child's HORIZONTAL natural size (368 + shadow) keeps leaking into the
        // layer-shell window width, freezing the island at ~411px and blocking
        // every shrink back to base. Gate visibility on the reveal state so a
        // hidden card contributes nothing to the window's size request.
        card_wrap.set_visible(false);
        let card_wrap_w = card_wrap.downgrade();

        let host_outer = self.window.child().and_then(|w| w.downcast::<Box>().ok());
        let notch_root = host_outer
            .as_ref()
            .and_then(|outer| outer.first_child()?.downcast::<Overlay>().ok());
        if let Some(outer) = host_outer.as_ref() {
            if position == NotchPosition::Bottom {
                if let Some(notch_root) = notch_root.as_ref() {
                    outer.remove(notch_root);
                    outer.append(&card_revealer);
                    outer.append(notch_root);
                } else {
                    outer.append(&card_revealer);
                }
            } else {
                outer.append(&card_revealer);
            }
        }

        // module occupies the notch, active notifications render INSIDE the
        // island itself (notificationContainer below mainRow), not as a popup.
        let default_notif_view = NotchNotificationView::new(Rc::clone(notifications));
        // Retention: the view's popup-sync callbacks resolve weak refs to its
        // internal state; without a strong handle stored here the state died
        // with this local and the in-island list never rebuilt its rows.
        *self.default_notification_view.borrow_mut() = Some(default_notif_view.clone());
        let default_notif_wrap = Box::new(Orientation::Vertical, 0);
        default_notif_wrap.set_halign(gtk4::Align::Center);
        default_notif_wrap.set_hexpand(false);
        default_notif_wrap.set_overflow(gtk4::Overflow::Hidden);
        default_notif_wrap.set_margin_start(12);
        default_notif_wrap.set_margin_end(12);
        default_notif_wrap.set_margin_top(6);
        default_notif_wrap.set_margin_bottom(12);
        default_notif_wrap.append(&default_notif_view.widget);
        {
            let dv_sync_cb = Rc::downgrade(&self.default_view_sync);
            default_notif_view.set_on_state_changed(Rc::new(move || {
                if let Some(f) = dv_sync_cb.upgrade() {
                    f();
                }
            }));
            let dnv_enter = default_notif_view.downgrade();
            let d_hover = gtk4::EventControllerMotion::new();
            d_hover.connect_enter(move |_, _, _| {
                if let Some(nv) = dnv_enter.upgrade() {
                    nv.on_hover_enter();
                }
            });
            let dnv_leave = default_notif_view.downgrade();
            d_hover.connect_leave(move |_| {
                if let Some(nv) = dnv_leave.upgrade() {
                    nv.on_hover_leave();
                }
            });
            default_notif_wrap.add_controller(d_hover);
        }
        let default_notif_rev = Revealer::new();
        default_notif_rev.set_transition_type(match position {
            NotchPosition::Top => RevealerTransitionType::SlideDown,
            NotchPosition::Bottom => RevealerTransitionType::SlideUp,
        });
        default_notif_rev.set_transition_duration(Motion::load().duration(0.5));
        default_notif_rev.set_reveal_child(false);
        default_notif_rev.set_child(Some(&default_notif_wrap));
        // Same horizontal-natural leak as the popup card: hide the wrapper
        // once the slide-down/up transition has fully collapsed (one-shot at
        // the deterministic transition end, guarded by `reveals_child`).
        default_notif_wrap.set_visible(false);
        let def_wrap_w = default_notif_wrap.downgrade();
        let def_view_cell_w = Rc::downgrade(&self.default_notification_view);
        // mainRow INSIDE the DefaultView item, so the island silhouette (which
        // fills the item) also covers the revealed list.
        self.content_box.append(&default_notif_rev);

        let dv_sync_resize_w = Rc::downgrade(&self.default_view_sync);
        let resize_cb: Rc<dyn Fn()> = Rc::new(move || {
            // 77-79`); hover only changes popup-card size requests, so re-run
            // the formula instead of re-measuring (measurement would pick up
            // stale minimums and transient revealer state).
            if let Some(f) = dv_sync_resize_w.upgrade() {
                f();
            }
        });

        {
            let nv_sc = notif_view.downgrade();
            let wrap_sc = card_background.overlay.downgrade();
            let cw_sc = card_wrap_w.clone();
            let rev_sc = card_revealer.downgrade();
            let cb_sc = card_background.clone();
            let resize_sc = Rc::clone(&resize_cb);
            notif_view.set_on_state_changed(Rc::new(move || {
                let revealed = rev_sc.upgrade().is_some_and(|r| r.reveals_child());
                if revealed
                    && let Some(nv) = nv_sc.upgrade()
                    && let Some((tw, _)) = nv.hovered_target_size()
                {
                    let card_w = (tw + 24).clamp(1, 520);
                    cb_sc.set_radius(24.0);
                    if let Some(cw) = cw_sc.upgrade() {
                        cw.set_size_request(card_w, -1);
                    }
                    if let Some(wrap) = wrap_sc.upgrade() {
                        wrap.set_size_request(card_w, -1);
                    }
                } else {
                    cb_sc.set_radius(999.0);
                    if let Some(cw) = cw_sc.upgrade() {
                        cw.set_size_request(-1, -1);
                    }
                    if let Some(wrap) = wrap_sc.upgrade() {
                        wrap.set_size_request(-1, -1);
                    }
                }
                resize_sc();
            }));
        }

        let hover_ctrl = gtk4::EventControllerMotion::new();
        let nv_enter = notif_view.downgrade();
        let rev_enter = card_revealer.downgrade();
        hover_ctrl.connect_enter(move |_, _, _| {
            if rev_enter.upgrade().is_some_and(|r| r.reveals_child())
                && let Some(nv) = nv_enter.upgrade()
            {
                nv.on_hover_enter();
            }
        });
        let nv_leave = notif_view.downgrade();
        hover_ctrl.connect_leave(move |_| {
            if let Some(nv) = nv_leave.upgrade() {
                nv.on_hover_leave();
            }
        });
        card_background.overlay.add_controller(hover_ctrl);

        let rt_w = Rc::downgrade(&self.runtime);
        let cfg_w = Rc::downgrade(&self.config);
        let win_w = self.window.downgrade();
        let notif_w = Rc::downgrade(notifications);
        let wrap_w = card_background.overlay.downgrade();
        let reveal_w = card_revealer.downgrade();
        let view_w = notif_view.downgrade();
        let ind_sync_w = Rc::downgrade(&self.notif_indicator_sync);
        let dv_has_notifs_w = Rc::downgrade(&self.default_view_has_notifs);
        let dv_sync_w = Rc::downgrade(&self.default_view_sync);
        let mon_focused_w = Rc::downgrade(&self.monitor_focused);
        *self.attached_popup_rev.borrow_mut() = Some(card_revealer.downgrade());
        let def_notif_w = default_notif_rev.downgrade();
        let sync_cb: Rc<dyn Fn()> = Rc::new(move || {
            let (Some(rt), Some(cfg), Some(win), Some(n), Some(wrap), Some(reveal), Some(view)) = (
                rt_w.upgrade(),
                cfg_w.upgrade(),
                win_w.upgrade(),
                notif_w.upgrade(),
                wrap_w.upgrade(),
                reveal_w.upgrade(),
                view_w.upgrade(),
            ) else {
                return;
            };
            let popups_len = n.popup_list().len();
            let has_notifs = popups_len > 0;
            if let Some(drev) = def_notif_w.upgrade() {
                drev.set_reveal_child(has_notifs);
            }
            // Row rebuild is driven by the view's own `subscribe_popup_list`
            // callback (single source of truth); sync_cb only handles reveal +
            // `notificationView.implicitHeight`), no manual row math.
            let has_any_notifs = has_notifs || !n.history_list().is_empty();
            if let Some(ind_sync) = ind_sync_w.upgrade() {
                ind_sync(popups_len, has_any_notifs);
            }
            if let Some(dv_has) = dv_has_notifs_w.upgrade() {
                dv_has.replace(has_notifs);
            }
            let hovered = view.is_hovered();
            let is_mon_focused = mon_focused_w.upgrade().is_none_or(|c| c.get());
            let (changed, should_show) = {
                let mut r = rt.borrow_mut();
                let diff = r.context.has_active_notifications != has_notifs;
                r.context.has_active_notifications = has_notifs;
                (
                    diff,
                    notch_should_show_notification_popup_on_monitor(
                        has_notifs,
                        r.context.screen_notch_open,
                        r.context.dashboard_visible,
                        r.context.dashboard_current_tab,
                        r.context.widgets_tab_current_index,
                        is_mon_focused,
                    ),
                )
            };
            if changed {
                apply_reveal_to_ui(&rt, &cfg, &win);
            }
            reveal.set_reveal_child(should_show);
            // The popup card lives in the SAME layer-shell window as the island,
            // so its `size_request` leaks into the island's minimum width (a
            // closed Revealer still collapses only along its transition axis).
            // Apply the card widths only while it is revealed; otherwise clear
            // them so the island width stays a pure function of its own state.
            if should_show {
                wrap.set_size_request(if hovered { 384 } else { -1 }, -1);
                view.widget
                    .set_size_request(if hovered { 384 } else { -1 }, -1);
                if let Some(cw) = card_wrap_w.upgrade() {
                    cw.set_visible(true);
                    cw.set_size_request(if hovered { 384 } else { -1 }, -1);
                }
            } else {
                wrap.set_size_request(-1, -1);
                view.widget.set_size_request(-1, -1);
                // One-shot at the deterministic transition end: hide the card
                // so its horizontal natural size stops constraining the window.
                let cw2 = card_wrap_w.clone();
                let rv2 = reveal.clone();
                let dur = u64::from(Motion::load().duration(0.5));
                glib::timeout_add_local_once(Duration::from_millis(dur), move || {
                    if !rv2.reveals_child()
                        && let Some(c) = cw2.upgrade()
                    {
                        c.set_visible(false);
                    }
                });
            }
            // Keep the in-island notification compact (<= natural Notch width)
            // when not hovered so long text never stretches the Notch.
            if let Some(dw) = def_wrap_w.upgrade() {
                dw.set_size_request(-1, -1);
                if has_notifs {
                    dw.set_visible(true);
                }
            }
            if !has_notifs {
                let dw2 = def_wrap_w.clone();
                let rv3 = def_notif_w.clone();
                let dur = u64::from(Motion::load().duration(0.5));
                glib::timeout_add_local_once(Duration::from_millis(dur), move || {
                    if let Some(r) = rv3.upgrade()
                        && !r.reveals_child()
                        && let Some(w) = dw2.upgrade()
                    {
                        w.set_visible(false);
                    }
                });
            }
            if let Some(cell) = def_view_cell_w.upgrade()
                && let Some(v) = cell.borrow().as_ref()
            {
                v.widget.set_size_request(-1, -1);
            }
            // Single source of truth for island geometry: `default_view_sync`
            // re-measures the content (mainRow + revealed notificationContainer,
            if let Some(dv_s) = dv_sync_w.upgrade() {
                dv_s();
            }
        });
        notifications.subscribe_popup_list(&sync_cb);
        *self.notification_sync.borrow_mut() = Some(Rc::clone(&sync_cb));
        *self.notification_background.borrow_mut() = Some(card_background);
        *self.notification_view.borrow_mut() = Some(notif_view);
        sync_cb();
    }

    pub fn toggle_media_drawer(&self) {
        let next = !self.media_revealer.reveals_child();
        self.media_revealer
            .set_transition_duration(Motion::load().duration(1.0));
        self.media_revealer.set_visible(next);
        self.media_revealer.set_reveal_child(next);
        self.bg_drawing.queue_draw();
        if next {
            let track = MprisService::get_current_track();
            let title = if track.title.is_empty() {
                "No media playing".to_string()
            } else if track.artist.is_empty() {
                track.title.clone()
            } else {
                format!("{} - {}", track.artist, track.title)
            };
            self.title_label.set_text(&title);
            self.play_btn.set_label(if track.is_playing {
                icons::PAUSE
            } else {
                icons::PLAY
            });
        } else {
            let cur = self.active_window_title.borrow().clone();
            if cur.is_empty() {
                self.title_label.set_text("wiredos");
            } else {
                self.title_label.set_text(&cur);
            }
        }
        self.window.present();
    }

    pub fn set_monitor_focused(&self, focused: bool) {
        if self.monitor_focused.replace(focused) != focused {
            self.wp_area.queue_draw();
            if let Some(f) = self.pill_sync.borrow().as_ref() {
                f();
            }
            if let Some(sync) = self.notification_sync.borrow().as_ref() {
                sync();
            }
        }
    }

    pub fn set_active_title(&self, title: &str) {
        let clean = title.trim();
        let changed = {
            let mut cur = self.active_window_title.borrow_mut();
            if *cur == clean {
                false
            } else {
                *cur = clean.to_string();
                true
            }
        };
        if self.media_revealer.reveals_child() {
            return;
        }
        let mpris_allowed = self.show_mpris_view.get()
            && (!crate::shell::config::WiredConfig::notch_mpris_per_monitor()
                || self.monitor_focused.get());
        let track = MprisService::get_current_track();
        if mpris_allowed && !track.title.is_empty() {
            let title = if track.artist.is_empty() {
                track.title
            } else {
                format!("{} - {}", track.artist, track.title)
            };
            self.title_label.set_text(&title);
            return;
        }
        if !changed && !self.title_label.text().is_empty() {
            return;
        }
        if clean.is_empty() {
            self.title_label.set_text("wiredos");
        } else {
            self.title_label.set_text(clean);
        }
    }
}

fn set_surface_mouse_over(
    runtime: &Rc<RefCell<RevealRuntime>>,
    config: &Rc<RefCell<NotchSurfaceConfig>>,
    from_notch: bool,
    hovered: bool,
) {
    let open_cb = {
        let mut rt = runtime.borrow_mut();
        if from_notch {
            rt.notch_hover = hovered;
        } else {
            rt.hitbox_hover = hovered;
        }
        let is_over = rt.notch_hover || rt.hitbox_hover;
        if is_over {
            if let Some(id) = rt.hide_delay_timer.take() {
                crate::shell::animation::safe_remove_source(id);
            }
            rt.context.hover_active = true;
            if config.borrow().open_on_hover {
                rt.open_on_hover_cb.clone().map(|cb| (cb, true))
            } else {
                None
            }
        } else {
            if let Some(id) = rt.hide_delay_timer.take() {
                crate::shell::animation::safe_remove_source(id);
            }
            let rt_w = Rc::downgrade(runtime);
            let cfg_w = Rc::downgrade(config);
            let id = glib::timeout_add_local_once(Duration::from_millis(400), move || {
                let (Some(rt2), Some(cfg2)) = (rt_w.upgrade(), cfg_w.upgrade()) else {
                    return;
                };
                let cb_opt = {
                    let mut r = rt2.borrow_mut();
                    r.hide_delay_timer = None;
                    if !(r.notch_hover || r.hitbox_hover) {
                        r.context.hover_active = false;
                        if cfg2.borrow().open_on_hover {
                            r.open_on_hover_cb.clone()
                        } else {
                            None
                        }
                    } else {
                        None
                    }
                };
                apply_reveal_to_ui_no_win(&rt2, &cfg2);
                if let Some(cb) = cb_opt {
                    cb(false);
                }
            });
            rt.hide_delay_timer = Some(id);
            None
        }
    };
    apply_reveal_to_ui_no_win(runtime, config);
    if let Some((cb, open)) = open_cb {
        cb(open);
    }
}

fn apply_reveal_to_ui_no_win(
    runtime: &Rc<RefCell<RevealRuntime>>,
    config: &Rc<RefCell<NotchSurfaceConfig>>,
) {
    let rt = runtime.borrow();
    let cfg = config.borrow();
    let reveal = notch_should_reveal(&rt.context);
    rt.reveal_revealer
        .set_transition_duration(Motion::load().duration(0.5));
    rt.reveal_revealer.set_reveal_child(reveal);
    rt.hover_hitbox.set_can_target(!reveal);
    let theme = NotchTheme::from_str_cfg(&cfg.theme);
    let main_h = default_view_main_row_height(cfg.show_background, theme);
    let cur_w = rt
        .bg_drawing
        .width()
        .max(rt.hover_hitbox.width_request())
        .max(290);
    let (_, hit_h) = notch_hover_region_dims(cur_w, main_h, reveal, cfg.hover_region_height);
    rt.hover_hitbox.set_size_request(cur_w, hit_h);
    rt.bg_drawing.queue_draw();
}

fn apply_reveal_to_ui(
    runtime: &Rc<RefCell<RevealRuntime>>,
    config: &Rc<RefCell<NotchSurfaceConfig>>,
    window: &gtk4::ApplicationWindow,
) {
    {
        let rt = runtime.borrow();
        let cfg = config.borrow();
        let edge_margin = notch_edge_margin(
            NotchTheme::from_str_cfg(&cfg.theme),
            cfg.bar_frame_enabled,
            cfg.bar_frame_thickness,
            rt.context.active_window_fullscreen,
        );
        window.set_margin(Edge::Top, edge_margin);
        window.set_margin(Edge::Bottom, edge_margin);
    }
    apply_reveal_to_ui_no_win(runtime, config);
}

fn spawn_notch_osd_tick(
    osd_area: &DrawingArea,
    osd_state: &Rc<RefCell<crate::surfaces::overlays::osd::OsdStateMachine>>,
    osd_tick_id: &Rc<RefCell<Option<gtk4::TickCallbackId>>>,
    title_label: &Label,
) {
    if osd_tick_id.borrow().is_some() {
        return;
    }
    let st_weak = Rc::downgrade(osd_state);
    let tick_weak = Rc::downgrade(osd_tick_id);
    let title_weak = title_label.downgrade();
    let last_t = Rc::new(Cell::new(-1i64));
    let id = osd_area.add_tick_callback(move |area, clock| {
        let Some(st_rc) = st_weak.upgrade() else {
            return glib::ControlFlow::Break;
        };
        let frame_t = clock.frame_time();
        let prev_t = last_t.get();
        last_t.set(frame_t);
        let dt_s = if prev_t < 0 {
            1.0 / 60.0
        } else {
            ((frame_t - prev_t) as f64 / 1_000_000.0).clamp(0.001, 0.05)
        };
        let (moving, visible) = {
            let mut st = st_rc.borrow_mut();
            let m = st.step(dt_s);
            (m, st.is_visible())
        };
        area.queue_draw();
        if !visible {
            area.set_visible(false);
            if let Some(lbl) = title_weak.upgrade() {
                lbl.set_opacity(1.0);
            }
        }
        if !moving {
            if let Some(t_rc) = tick_weak.upgrade() {
                *t_rc.borrow_mut() = None;
            }
            glib::ControlFlow::Break
        } else {
            glib::ControlFlow::Continue
        }
    });
    *osd_tick_id.borrow_mut() = Some(id);
}
