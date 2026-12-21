//! La Gota morph host: delegates geometry, easing, and silhouette rendering to

use crate::shell::animation::Motion;
use crate::shell::config::{NotchSurfaceConfig, WiredConfig};
use crate::surfaces::notch::{
    NotchDrawSpec, NotchPosition, NotchRadii, NotchSurface, NotchTheme, draw_notch_silhouette,
    notch_corner_size, notch_edge_margin, notch_out_quart, notch_radii, notch_radius_easing,
    notch_size_easing, notch_total_corner_width,
};
use crate::surfaces::notifications::NotificationsSurface;
use crate::theme::ThemePalette;
use gtk4::gdk;
use gtk4::glib;
use gtk4::prelude::*;
use gtk4::{ApplicationWindow, DrawingArea, Overlay, Stack, StackTransitionType, Widget};
use gtk4_layer_shell::{Edge, KeyboardMode, Layer, LayerShell};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::time::Duration;

type KeyHandler = Rc<dyn Fn(gdk::Key) -> bool>;

pub const CLOSED_W: f64 = 290.0;
const CONTENT_MARGIN: i32 = 16;

/// Returns `(horizontal_margin, vertical_margin)` for a hosted morph module.
/// Compact horizontal strips (`tools`, `powermenu`) use tighter vertical padding
/// so there is no excess black space above or below the 48px icon row.
pub(crate) fn morph_content_margins(name: &str) -> (i32, i32) {
    match name {
        "tools" | "powermenu" => (12, 8),
        _ => (CONTENT_MARGIN, CONTENT_MARGIN),
    }
}

fn lerp(a: f64, b: f64, t: f64) -> f64 {
    a + (b - a) * t
}

/// Pure single-container interpolation for `(width, height, radius)` between
/// `from` and `to` (`small -> large` or `large -> small`).
pub(crate) fn interpolate_morph_rect(
    from: (f64, f64, f64),
    to: (f64, f64, f64),
    t: f64,
    opening: bool,
) -> (f64, f64, f64) {
    let ps = notch_size_easing(t, opening);
    let pr = notch_radius_easing(t, opening);
    (
        lerp(from.0, to.0, ps),
        lerp(from.1, to.1, ps),
        lerp(from.2, to.2, pr),
    )
}

/// Exact width of the floating notification pill below Launcher/Dashboard:
/// matches the compact Notch pill width in rest, expanding only on hover.
#[cfg_attr(not(test), allow(dead_code))]
pub(crate) fn morph_notif_pill_width(hovered: bool) -> i32 {
    crate::surfaces::notch::notch_notif_width(hovered)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum MorphTransitionKind {
    OpenFromBase,
    DirectSwitch,
    CloseToBase,
}

/// Pure opacity curves for `(morph_slot_opacity, base_notch_opacity)`:
/// - `OpenFromBase`: crossfades base Notch out while the island fades in.
/// - `DirectSwitch` (`Isla A -> Isla B`): keeps `morph_slot` at `1.0` and
///   `base_notch` at `0.0` so switching islands never bounces through Notch base.
/// - `CloseToBase`: keeps the morph silhouette opaque throughout the shrink
///   and cross-fades smoothly into the base Notch over the final tail so the
///   collapse animation is never hidden or blank.
pub(crate) fn morph_opacities(kind: MorphTransitionKind, t: f64) -> (f64, f64) {
    let t = t.clamp(0.0, 1.0);
    match kind {
        MorphTransitionKind::OpenFromBase => {
            let slot = notch_out_quart(t);
            let base = (1.0 - slot * 1.5).clamp(0.0, 1.0);
            (slot, base)
        }
        MorphTransitionKind::DirectSwitch => (1.0, 0.0),
        MorphTransitionKind::CloseToBase => {
            let fade_t = ((t - 0.72) / 0.28).clamp(0.0, 1.0);
            let smooth = fade_t * fade_t * (3.0 - 2.0 * fade_t);
            let slot = 1.0 - smooth;
            // Keep the base Notch content at full opacity underneath the
            // fading black silhouette so `(1 - slot) * base` ramps strictly
            // monotonically (no dark `base^2` flicker during handoff).
            let base = if t < 0.72 { 0.0 } else { 1.0 };
            (slot, base)
        }
    }
}

/// Opacity curve for the inner module content (`clip`/`stack`) inside the
/// morph silhouette: fades the module UI out early during close while keeping
/// the black container silhouette solid as it shrinks to the closed pill.
pub(crate) fn morph_content_opacity(kind: MorphTransitionKind, t: f64) -> f64 {
    let t = t.clamp(0.0, 1.0);
    match kind {
        MorphTransitionKind::OpenFromBase => notch_out_quart((t * 1.4).min(1.0)),
        MorphTransitionKind::DirectSwitch => 1.0,
        MorphTransitionKind::CloseToBase => 1.0 - notch_out_quart((t * 2.0).min(1.0)),
    }
}

struct Anim {
    w: f64,
    h: f64,
    r: f64,
    from: (f64, f64, f64),
    to: (f64, f64, f64),
    t0: i64,
    r#gen: u64,
    kind: MorphTransitionKind,
}

/// One morph island frame: the silhouette rect `(w, h)` in overlay-window
/// coordinates plus the draw spec used to paint it. `None` in the frame cell
/// means "draw nothing" (morph hidden).
#[derive(Clone, Copy)]
struct MorphFrame {
    w: i32,
    h: i32,
    spec: NotchDrawSpec,
}

/// Per-monitor dedicated `Layer::Overlay` surface hosting the morph island.
///
/// Created once at startup but **mapped only while a morph is open**: while
/// idle the full-monitor overlay is unmapped so it never intercepts pointer
/// input (the layer-shell protocol has no click-through, and Hyprland routes
/// clicks to the topmost layer surface under the pointer — a mapped idle
/// full-monitor overlay would swallow every click on the monitor). `open()`
/// maps it ([`MorphOverlay::show`]) and `close()`/`close_immediate()` unmap it
/// ([`MorphOverlay::hide`]) after the close animation. The window is still
/// never *resized* — its geometry is fixed (fills the monitor minus the notch
/// edge margin) — so the Hyprland 0.57.2 incremental-`set_size` freeze trigger
/// never applies; the island animates *inside* the fixed-size surface (a
/// `size_request`-driven holder plus a cairo silhouette).
struct MorphOverlay {
    window: ApplicationWindow,
    bg: DrawingArea,
    holder: gtk4::Box,
    frame: Rc<RefCell<Option<MorphFrame>>>,
}

impl MorphOverlay {
    fn new(app: &gtk4::Application, monitor: Option<&gtk4::gdk::Monitor>) -> Rc<Self> {
        let cfg = WiredConfig::load_notch_surface_config();
        let theme = NotchTheme::from_str_cfg(&cfg.theme);
        let pos = NotchPosition::from_str_cfg(&cfg.position);
        let window = ApplicationWindow::new(app);
        window.init_layer_shell();
        window.set_monitor(monitor);
        // Always on `Overlay` so the island draws above fullscreen apps (mode-2
        // fullscreen covers `Top`/`Bottom`; only `Overlay` gets
        // ABOVE_FULLSCREEN). The layer never changes for the window's life.
        window.set_layer(Layer::Overlay);
        window.set_namespace(Some("wiredos-morph"));
        window.set_exclusive_zone(-1);
        // Fill the monitor, inset by the same edge margin the base notch uses
        // so the island aligns with the pill it grows out of. Anchored on all
        // edges => fixed size for the window's lifetime (never resized).
        let edge_margin =
            notch_edge_margin(theme, cfg.bar_frame_enabled, cfg.bar_frame_thickness, false);
        for edge in [Edge::Top, Edge::Bottom, Edge::Left, Edge::Right] {
            window.set_anchor(edge, true);
        }
        window.set_margin(Edge::Top, edge_margin);
        window.set_margin(Edge::Bottom, edge_margin);

        let bg = DrawingArea::new();
        let frame: Rc<RefCell<Option<MorphFrame>>> = Rc::new(RefCell::new(None));
        let fw_draw = Rc::downgrade(&frame);
        bg.set_draw_func(move |_, cr, width, height| {
            let Some(f) = fw_draw.upgrade().and_then(|c| *c.borrow()) else {
                return;
            };
            let pal = ThemePalette::load();
            let x = ((f64::from(width) - f64::from(f.w)) * 0.5).max(0.0);
            let y = match f.spec.position {
                NotchPosition::Top => 0.0,
                NotchPosition::Bottom => (f64::from(height) - f64::from(f.h)).max(0.0),
            };
            let _ = cr.save();
            cr.translate(x, y);
            draw_notch_silhouette(cr, f64::from(f.w), f64::from(f.h), &f.spec, &pal);
            let _ = cr.restore();
        });

        let root = Overlay::new();
        root.set_child(Some(&bg));
        let holder = gtk4::Box::new(gtk4::Orientation::Horizontal, 0);
        holder.set_halign(gtk4::Align::Center);
        holder.set_valign(match pos {
            NotchPosition::Top => gtk4::Align::Start,
            NotchPosition::Bottom => gtk4::Align::End,
        });
        root.add_overlay(&holder);
        root.set_measure_overlay(&holder, false);
        root.set_clip_overlay(&holder, true);
        window.set_child(Some(&root));

        // Created unmapped: the full-monitor overlay must NOT intercept pointer
        // input while idle (layer-shell has no click-through). `show()` maps it
        // when a morph opens; `hide()` unmaps it when the morph closes.
        window.set_can_target(false);
        window.set_keyboard_mode(KeyboardMode::None);
        window.set_opacity(0.0);
        window.set_visible(false);

        Rc::new(Self {
            window,
            bg,
            holder,
            frame,
        })
    }

    /// Attaches the shared morph key handler (Capture phase so module handlers
    /// see keys before anything else, mirroring the old notch-window
    /// controller). The handler is a fixed `Rc`, so unlike the old cell-based
    /// wiring there is no borrow-across-callback hazard when Escape closes.
    fn install_key_handler(&self, handler: KeyHandler) {
        let keys = gtk4::EventControllerKey::new();
        keys.set_propagation_phase(gtk4::PropagationPhase::Capture);
        keys.connect_key_pressed(move |_, key, _, _| {
            if handler(key) {
                glib::Propagation::Stop
            } else {
                glib::Propagation::Proceed
            }
        });
        self.window.add_controller(keys);
    }

    /// Maps the overlay and prepares it for an open transition: takes input +
    /// keyboard and stays fully transparent (the animation fades it in via
    /// `set_opacity`).
    fn show(&self) {
        self.window.set_visible(true);
        self.window.set_can_target(true);
        self.window.set_keyboard_mode(KeyboardMode::Exclusive);
    }

    /// Returns the overlay to its inert resting state: **unmaps it** (a mapped
    /// full-monitor Overlay surface would swallow every pointer click on the
    /// monitor — the layer-shell protocol has no click-through), drops the
    /// keyboard grab and clears the silhouette. Never resized.
    fn hide(&self) {
        self.window.set_can_target(false);
        self.window.set_keyboard_mode(KeyboardMode::None);
        self.window.set_visible(false);
        self.window.set_opacity(0.0);
        *self.frame.borrow_mut() = None;
        self.bg.queue_draw();
    }
}

pub struct MorphHost {
    notches: Vec<(String, Rc<NotchSurface>)>,
    /// Dedicated fixed-size overlay windows, one per monitor (same key/order
    /// as `notches`).
    overlays: Vec<(String, Rc<MorphOverlay>)>,
    active_notch: RefCell<Option<Rc<NotchSurface>>>,
    active_overlay: RefCell<Option<Rc<MorphOverlay>>>,
    config: RefCell<NotchSurfaceConfig>,
    clip: Overlay,
    stack: Stack,
    anim: Rc<RefCell<Anim>>,
    current: RefCell<Option<String>>,
    open_sizes: RefCell<HashMap<String, (i32, i32)>>,
    on_open: RefCell<HashMap<String, Rc<dyn Fn()>>>,
    on_key: RefCell<HashMap<String, KeyHandler>>,
    focus_grab: RefCell<Option<crate::services::FocusGrab>>,
}

thread_local! {
    static HOST: RefCell<Option<Rc<MorphHost>>> = const { RefCell::new(None) };
}

pub fn install(host: Rc<MorphHost>) {
    HOST.with(|h| *h.borrow_mut() = Some(host));
}

/// Pure single-container target geometry for any surface (`Notch base` or island).
/// Always computed exclusively from the destination surface's own dimensions.
pub(crate) fn morph_target_geometry_for(
    cfg: &NotchSurfaceConfig,
    name: &str,
    child_w: f64,
    child_h: f64,
    min_w: f64,
) -> (i32, i32, (f64, f64, f64)) {
    let theme = NotchTheme::from_str_cfg(&cfg.theme);
    let pos = NotchPosition::from_str_cfg(&cfg.position);
    let total_corners = f64::from(notch_total_corner_width(theme, cfg.roundness));
    let closed_h = f64::from(cfg.closed_height);
    let is_default = name == "default";
    let r = notch_radii(cfg.roundness, theme, pos, !is_default, false, is_default);
    let target_rad = match pos {
        NotchPosition::Top => r.bottom_left,
        NotchPosition::Bottom => r.top_left,
    };
    let max_w = (focused_monitor_width() - 32.0).max(min_w);
    let max_h = (focused_monitor_height() - 32.0).max(closed_h);
    let clamped_child_w = child_w.max(1.0).min((max_w - total_corners).max(1.0));
    let clamped_child_h = child_h.max(1.0).min(max_h);
    let to = (
        (clamped_child_w + total_corners).max(min_w).min(max_w),
        clamped_child_h.max(closed_h).min(max_h),
        target_rad,
    );
    (
        clamped_child_w.round() as i32,
        clamped_child_h.round() as i32,
        to,
    )
}

fn morph_target_geometry(
    cfg: &NotchSurfaceConfig,
    child_w: f64,
    child_h: f64,
) -> (i32, i32, (f64, f64, f64)) {
    morph_target_geometry_for(cfg, "", child_w, child_h, CLOSED_W)
}

/// Closes the expanded notch (no-op when nothing is hosted/open).
pub fn request_close() {
    let host = HOST.with(|h| h.borrow().clone());
    if let Some(h) = host {
        h.close();
    }
}

/// Immediately hides the morph host without waiting for the close animation,
/// then runs `after` on the next main-loop idle tick (so compositor workspace
/// or window focus changes are not reverted by layer-shell unmap).
pub fn close_immediate_and_then<F: FnOnce() + 'static>(after: F) {
    let host = HOST.with(|h| h.borrow().clone());
    if let Some(h) = host {
        h.close_immediate();
    }
    glib::idle_add_local_once(after);
}

/// surface uses when opened, so `open()` does not depend on the GTK minimum
/// size of inner columns (which ScrolledWindow/labels inflate).
pub fn set_open_size(name: &str, w: i32, h: i32) {
    if let Some(host) = HOST.with(|h| h.borrow().clone()) {
        host.open_sizes
            .borrow_mut()
            .insert(name.to_string(), (w, h));
    }
}

/// Returns true when `name` is currently hosted and visible in the morph host.
pub fn is_module_active(name: &str) -> bool {
    HOST.with(|h| {
        h.borrow()
            .as_ref()
            .is_some_and(|host| host.current.borrow().as_deref() == Some(name))
    })
}

/// Returns the currently hosted morph module name, if any.
pub fn active_module() -> Option<String> {
    HOST.with(|h| h.borrow().as_ref().and_then(|host| host.active_module()))
}

/// Resizes the active hosted morph surface smoothly when internal tab geometry changes.
pub fn resize_active_to(w: i32, h: i32) {
    let host = HOST.with(|h_cell| h_cell.borrow().clone());
    if let Some(host) = host
        && host.current.borrow().is_some()
    {
        let content_w = w + CONTENT_MARGIN * 2;
        let content_h = h + CONTENT_MARGIN * 2;
        let cfg = host.config.borrow().clone();
        let (stack_w, stack_h, to) =
            morph_target_geometry(&cfg, f64::from(content_w), f64::from(content_h));
        host.stack.set_size_request(stack_w, stack_h);
        host.animate_to(to, MorphTransitionKind::DirectSwitch, None);
    }
}

fn compute_morph_radii(theme: NotchTheme, pos: NotchPosition, base_r: f64) -> NotchRadii {
    let r = base_r.max(0.0);
    match theme {
        NotchTheme::Default => match pos {
            NotchPosition::Top => NotchRadii {
                top_left: 0.0,
                top_right: 0.0,
                bottom_left: r,
                bottom_right: r,
            },
            NotchPosition::Bottom => NotchRadii {
                top_left: r,
                top_right: r,
                bottom_left: 0.0,
                bottom_right: 0.0,
            },
        },
        NotchTheme::Island => NotchRadii {
            top_left: r,
            top_right: r,
            bottom_left: r,
            bottom_right: r,
        },
    }
}

fn popdown_descendant_popovers(widget: &Widget) {
    if let Some(pop) = widget.downcast_ref::<gtk4::Popover>() {
        pop.popdown();
        return;
    }
    let mut child = widget.first_child();
    while let Some(c) = child {
        popdown_descendant_popovers(&c);
        child = c.next_sibling();
    }
}

impl MorphHost {
    pub fn new(app: &gtk4::Application, notches: Vec<(String, Rc<NotchSurface>)>) -> Rc<Self> {
        let cfg = WiredConfig::load_notch_surface_config();
        // One dedicated fixed-size overlay per monitor, bound to the same
        // output as each notch. Created up front (unmapped) so open() never
        // has to create a layer surface; it is mapped by show() on open and
        // unmapped by hide() on close — a mapped idle full-monitor Overlay
        // surface would swallow every pointer click on the monitor (the
        // layer-shell protocol has no click-through).
        let overlays: Vec<(String, Rc<MorphOverlay>)> = notches
            .iter()
            .map(|(name, n)| (name.clone(), MorphOverlay::new(app, n.monitor().as_ref())))
            .collect();
        let closed_h = f64::from(cfg.closed_height);
        let r_closed = if cfg.roundness > 0 {
            f64::from(cfg.roundness + 4)
        } else {
            0.0
        };
        let anim = Rc::new(RefCell::new(Anim {
            w: CLOSED_W,
            h: closed_h,
            r: r_closed,
            from: (CLOSED_W, closed_h, r_closed),
            to: (CLOSED_W, closed_h, r_closed),
            t0: -1,
            r#gen: 0,
            kind: MorphTransitionKind::CloseToBase,
        }));

        let stack = Stack::new();
        stack.set_transition_type(StackTransitionType::None);
        stack.set_transition_duration(0);
        stack.set_hhomogeneous(false);
        stack.set_vhomogeneous(false);
        stack.set_halign(gtk4::Align::Center);
        stack.set_valign(gtk4::Align::Start);
        stack.set_visible(false);

        let clip = Overlay::new();
        clip.set_overflow(gtk4::Overflow::Hidden);
        clip.set_hexpand(true);
        clip.set_vexpand(true);
        clip.add_overlay(&stack);
        clip.set_measure_overlay(&stack, false);
        clip.set_clip_overlay(&stack, true);

        let host = Rc::new(Self {
            notches,
            overlays,
            active_notch: RefCell::new(None),
            active_overlay: RefCell::new(None),
            config: RefCell::new(cfg),
            clip,
            stack,
            anim,
            current: RefCell::new(None),
            open_sizes: RefCell::new(HashMap::new()),
            on_open: RefCell::new(HashMap::new()),
            on_key: RefCell::new(HashMap::new()),
            focus_grab: RefCell::new(None),
        });
        {
            let h_grab = Rc::downgrade(&host);
            *host.focus_grab.borrow_mut() = Some(crate::services::FocusGrab::new(move || {
                if let Some(h) = h_grab.upgrade() {
                    h.close();
                }
            }));
        }
        // Route morph keys through every overlay window (Capture phase). The
        // handler is built once from the host and shared; it upgrades the host
        // weakly, so it is inert once the host is dropped.
        let kh = host.make_key_handler();
        for (_, ov) in host.overlays.iter() {
            ov.install_key_handler(Rc::clone(&kh));
        }
        host
    }

    pub fn refresh_config(&self) {
        let next = WiredConfig::load_notch_surface_config();
        *self.config.borrow_mut() = next;
        for (_, n) in &self.notches {
            n.refresh();
        }
    }

    pub fn queue_draw_all(&self) {
        fn walk(w: &gtk4::Widget) {
            w.queue_draw();
            let mut c = w.first_child();
            while let Some(child) = c {
                walk(&child);
                c = child.next_sibling();
            }
        }
        walk(self.stack.upcast_ref());
    }
    pub fn set_bar_windows(&self, _wins: Vec<gtk4::ApplicationWindow>) {}

    pub fn attach_notifications(self: &Rc<Self>, _notifications: &Rc<NotificationsSurface>) {}

    /// Detach the content of a standalone popup window and host it inside the notch.
    pub fn adopt(
        &self,
        name: &str,
        win: &ApplicationWindow,
        on_open: Rc<dyn Fn()>,
        on_key: Option<Rc<dyn Fn(gdk::Key) -> bool>>,
    ) {
        let Some(child) = win.child() else { return };
        win.set_child(None::<&Widget>);
        for cls in ["popup-card", "dashboard-card", "launcher-panel"] {
            child.remove_css_class(cls);
        }
        if let Some(rev) = child.downcast_ref::<gtk4::Revealer>()
            && let Some(inner) = rev.child()
        {
            for cls in ["popup-card", "dashboard-card", "launcher-panel"] {
                inner.remove_css_class(cls);
            }
        }
        let (mx, my) = morph_content_margins(name);
        child.set_margin_top(my);
        child.set_margin_bottom(my);
        child.set_margin_start(mx);
        child.set_margin_end(mx);
        self.stack.add_named(&child, Some(name));
        self.on_open.borrow_mut().insert(name.to_string(), on_open);
        if let Some(k) = on_key {
            self.on_key.borrow_mut().insert(name.to_string(), k);
        }
    }

    pub fn toggle(self: &Rc<Self>, name: &str) {
        if self.current.borrow().as_deref() == Some(name) {
            self.close();
        } else {
            self.open(name);
        }
    }

    pub fn is_open(&self) -> bool {
        self.current.borrow().is_some()
    }

    pub fn active_module(&self) -> Option<String> {
        self.current.borrow().clone()
    }

    fn active_notch_closed_size(&self, cfg: &NotchSurfaceConfig) -> (f64, f64) {
        let closed_h = f64::from(cfg.closed_height);
        let notch_opt = self.active_notch.borrow().clone().or_else(|| {
            let focused = focused_monitor_name();
            self.notches
                .iter()
                .find(|(n, _)| *n == focused)
                .or_else(|| self.notches.first())
                .map(|(_, n)| Rc::clone(n))
        });
        if let Some(notch) = notch_opt {
            let (w, h) = notch.closed_base_size();
            if w > 0.0 && h > 0.0 {
                return (w, h.max(closed_h));
            }
        }
        (CLOSED_W, closed_h)
    }

    fn make_key_handler(self: &Rc<Self>) -> KeyHandler {
        let h_key = Rc::downgrade(self);
        Rc::new(move |key| {
            let Some(h) = h_key.upgrade() else {
                return false;
            };
            if key == gdk::Key::Escape {
                h.close();
                return true;
            }
            let cur = h.current.borrow().clone();
            if let Some(name) = cur {
                let handler = h.on_key.borrow().get(&name).cloned();
                if let Some(f) = handler {
                    return f(key);
                }
            }
            false
        })
    }

    pub fn open(self: &Rc<Self>, name: &str) {
        if self.stack.child_by_name(name).is_none() {
            return;
        }
        let was_open = self.active_notch.borrow().is_some();
        let hook = self.on_open.borrow().get(name).cloned();
        if let Some(h) = hook {
            h();
        }
        self.stack.set_size_request(-1, -1);
        if was_open {
            self.stack
                .set_transition_type(StackTransitionType::Crossfade);
            self.stack
                .set_transition_duration(Motion::load().duration(0.8));
        } else {
            self.stack.set_transition_type(StackTransitionType::None);
            self.stack.set_transition_duration(0);
        }
        self.stack.set_visible_child_name(name);
        self.stack.set_visible(true);
        self.clip.set_visible(true);
        self.clip.set_opacity(if was_open { 1.0 } else { 0.0 });
        *self.current.borrow_mut() = Some(name.to_string());

        let cfg = self.config.borrow().clone();
        let theme = NotchTheme::from_str_cfg(&cfg.theme);
        let pos = NotchPosition::from_str_cfg(&cfg.position);
        let (closed_w, closed_h) = self.active_notch_closed_size(&cfg);
        let closed_r = notch_radii(cfg.roundness, theme, pos, false, false, true);
        let closed_rad = match pos {
            NotchPosition::Top => closed_r.bottom_left,
            NotchPosition::Bottom => closed_r.top_left,
        };

        let (mx, my) = morph_content_margins(name);
        let nat = self
            .stack
            .child_by_name(name)
            .map(|c| c.preferred_size().0)
            .unwrap_or_else(|| self.stack.preferred_size().0);
        let (nat_w, nat_h) = match self.open_sizes.borrow().get(name) {
            Some((w, h)) => (*w + mx * 2, *h + my * 2),
            None => (nat.width() + mx * 2, nat.height() + my * 2),
        };
        let (stack_w, stack_h, to) =
            morph_target_geometry_for(&cfg, name, f64::from(nat_w), f64::from(nat_h), CLOSED_W);
        self.stack.set_hexpand(false);
        self.stack.set_vexpand(false);
        self.stack.set_halign(gtk4::Align::Center);
        self.stack.set_valign(match pos {
            NotchPosition::Top => gtk4::Align::Start,
            NotchPosition::Bottom => gtk4::Align::End,
        });
        self.stack.set_size_request(stack_w, stack_h);

        let focused = focused_monitor_name();
        let connected: Vec<String> = self.notches.iter().map(|(n, _)| n.clone()).collect();
        let focused_opt = (!focused.is_empty()).then_some(focused.as_str());

        if !was_open {
            let picked = self
                .notches
                .iter()
                .find(|(n, _)| *n == focused)
                .or_else(|| self.notches.first())
                .cloned();
            let Some((mon_name, notch)) = picked else {
                return;
            };
            let Some(overlay) = self
                .overlays
                .iter()
                .find(|(n, _)| *n == mon_name)
                .map(|(_, o)| Rc::clone(o))
            else {
                return;
            };
            {
                let mut a = self.anim.borrow_mut();
                a.w = closed_w;
                a.h = closed_h;
                a.r = closed_rad;
            }
            if self.clip.parent().is_some() {
                self.clip.unparent();
            }
            // Reparent the module content into the dedicated overlay's holder.
            // The overlay window itself is never resized; only the holder's
            // `size_request` animates, so Hyprland's layer geometry is stable.
            overlay.holder.append(&self.clip);
            overlay.show();
            notch.set_morph_active(true);
            *self.active_notch.borrow_mut() = Some(Rc::clone(&notch));
            *self.active_overlay.borrow_mut() = Some(Rc::clone(&overlay));
            self.apply(closed_w, closed_h, 0.0, 1.0, closed_rad);

            crate::shell::global_states::GlobalStatesCoordinator::shared()
                .state()
                .borrow_mut()
                .set_active_module(name, Some(&mon_name), focused_opt, &connected, None);

            if let Some(grab) = self.focus_grab.borrow_mut().as_mut() {
                grab.set_windows(&[&overlay.window]);
                grab.set_active(true);
            }
        } else {
            crate::shell::global_states::GlobalStatesCoordinator::shared()
                .state()
                .borrow_mut()
                .set_active_module(name, None, focused_opt, &connected, None);
            if let Some(overlay) = self.active_overlay.borrow().as_ref()
                && let Some(grab) = self.focus_grab.borrow_mut().as_mut()
            {
                grab.set_windows(&[&overlay.window]);
                grab.set_active(true);
            }
        }

        let kind = if was_open {
            MorphTransitionKind::DirectSwitch
        } else {
            MorphTransitionKind::OpenFromBase
        };
        self.animate_to(to, kind, None);
    }

    pub fn close_immediate(self: &Rc<Self>) {
        if let Some(grab) = self.focus_grab.borrow_mut().as_mut() {
            grab.set_active(false);
        }
        popdown_descendant_popovers(self.stack.upcast_ref());
        *self.current.borrow_mut() = None;
        {
            let mut a = self.anim.borrow_mut();
            a.r#gen = a.r#gen.wrapping_add(1);
            a.kind = MorphTransitionKind::CloseToBase;
        }
        self.stack.set_visible(false);
        self.stack.set_size_request(1, 1);
        self.clip.set_visible(false);
        if self.clip.parent().is_some() {
            self.clip.unparent();
        }
        if let Some(notch) = self.active_notch.borrow_mut().take() {
            notch.finish_morph_close();
        }
        if let Some(ov) = self.active_overlay.borrow_mut().take() {
            ov.hide();
        }
        let connected: Vec<String> = self.notches.iter().map(|(n, _)| n.clone()).collect();
        let focused = focused_monitor_name();
        let focused_opt = (!focused.is_empty()).then_some(focused.as_str());
        crate::shell::global_states::GlobalStatesCoordinator::shared()
            .state()
            .borrow_mut()
            .set_active_module("", None, focused_opt, &connected, None);
    }

    pub fn close(self: &Rc<Self>) {
        if let Some(grab) = self.focus_grab.borrow_mut().as_mut() {
            grab.set_active(false);
        }
        if self.current.borrow().is_none() || self.active_notch.borrow().is_none() {
            return;
        }
        popdown_descendant_popovers(self.stack.upcast_ref());
        *self.current.borrow_mut() = None;
        let connected: Vec<String> = self.notches.iter().map(|(n, _)| n.clone()).collect();
        let focused = focused_monitor_name();
        let focused_opt = (!focused.is_empty()).then_some(focused.as_str());
        crate::shell::global_states::GlobalStatesCoordinator::shared()
            .state()
            .borrow_mut()
            .set_active_module("", None, focused_opt, &connected, None);

        let cfg = self.config.borrow().clone();
        let theme = NotchTheme::from_str_cfg(&cfg.theme);
        let pos = NotchPosition::from_str_cfg(&cfg.position);
        let (closed_w, closed_h) = self.active_notch_closed_size(&cfg);
        let closed_r = notch_radii(cfg.roundness, theme, pos, false, false, true);
        let closed_rad = match pos {
            NotchPosition::Top => closed_r.bottom_left,
            NotchPosition::Bottom => closed_r.top_left,
        };
        let me_w = Rc::downgrade(self);
        self.animate_to(
            (closed_w, closed_h, closed_rad),
            MorphTransitionKind::CloseToBase,
            Some(Box::new(move || {
                let Some(me) = me_w.upgrade() else {
                    return;
                };
                if me.current.borrow().is_none() {
                    popdown_descendant_popovers(me.stack.upcast_ref());
                    me.stack.set_visible(false);
                    me.stack.set_size_request(1, 1);
                    me.clip.set_visible(false);
                    if me.clip.parent().is_some() {
                        me.clip.unparent();
                    }
                    if let Some(notch) = me.active_notch.borrow_mut().take() {
                        notch.finish_morph_close();
                    }
                    if let Some(ov) = me.active_overlay.borrow_mut().take() {
                        ov.hide();
                    }
                }
            })),
        );
        // Watchdog: if the tick chain stalls (generation race, frame-clock
        // hiccup) the `done` callback above may never run, leaving the
        // full-monitor overlay mapped + interactive while idle — it would
        // swallow every pointer click on the monitor (layer-shell has no
        // click-through). Force the inert state after the animation duration
        // plus a margin. Guarded by generation: a newer open/close supersedes
        // this close and the watchdog becomes a no-op.
        let close_gen = self.anim.borrow().r#gen;
        let me_wd = Rc::downgrade(self);
        let wd_ms = u64::from(Motion::load().duration_ms) + 250;
        glib::timeout_add_local_once(Duration::from_millis(wd_ms), move || {
            let Some(me) = me_wd.upgrade() else {
                return;
            };
            if me.current.borrow().is_some() || me.anim.borrow().r#gen != close_gen {
                return;
            }
            if me.active_overlay.borrow().is_some() || me.active_notch.borrow().is_some() {
                eprintln!(
                    "[WiredOS] morph watchdog: close animation stalled -> forcing overlay hide"
                );
                popdown_descendant_popovers(me.stack.upcast_ref());
                me.stack.set_visible(false);
                me.stack.set_size_request(1, 1);
                me.clip.set_visible(false);
                if me.clip.parent().is_some() {
                    me.clip.unparent();
                }
                if let Some(notch) = me.active_notch.borrow_mut().take() {
                    notch.finish_morph_close();
                }
                if let Some(ov) = me.active_overlay.borrow_mut().take() {
                    ov.hide();
                }
            }
        });
    }

    fn apply(&self, w: f64, h: f64, slot_opacity: f64, base_opacity: f64, r: f64) {
        let Some(overlay) = self.active_overlay.borrow().clone() else {
            return;
        };
        let cfg = self.config.borrow();
        let theme = NotchTheme::from_str_cfg(&cfg.theme);
        let pos = NotchPosition::from_str_cfg(&cfg.position);
        let corner_pad = match theme {
            NotchTheme::Default => notch_corner_size(cfg.roundness),
            NotchTheme::Island => 0,
        };
        let radii = compute_morph_radii(theme, pos, r);
        let spec = NotchDrawSpec {
            theme,
            position: pos,
            corner_size: f64::from(notch_corner_size(cfg.roundness)),
            radii,
            unified_effect_active: false,
        };
        // The silhouette and content animate INSIDE the fixed-size overlay
        // window: only the holder's `size_request` and the cairo frame change,
        // so the layer surface is never resized. That removes the Hyprland
        // 0.57.2 freeze trigger (incremental `set_size` commits dropping size
        // tracking) entirely — the animation is now a pure GTK re-flow.
        *overlay.frame.borrow_mut() = Some(MorphFrame {
            w: (w.round() as i32).max(1),
            h: (h.round() as i32).max(1),
            spec,
        });
        overlay.bg.queue_draw();
        overlay.window.set_opacity(slot_opacity.clamp(0.0, 1.0));
        overlay
            .holder
            .set_size_request(w.max(1.0).round() as i32, h.max(1.0).round() as i32);
        self.clip.set_margin_start(corner_pad);
        self.clip.set_margin_end(corner_pad);
        if let Some(notch) = self.active_notch.borrow().as_ref() {
            notch.set_content_opacity(base_opacity);
        }
    }

    fn animate_to(
        self: &Rc<Self>,
        to: (f64, f64, f64),
        kind: MorphTransitionKind,
        done: Option<Box<dyn Fn()>>,
    ) {
        let Some(overlay) = self.active_overlay.borrow().clone() else {
            return;
        };
        let opening = !matches!(kind, MorphTransitionKind::CloseToBase);
        let duration_us = Motion::load().duration_ms as f64 * 1000.0;
        if duration_us == 0.0 {
            {
                let mut a = self.anim.borrow_mut();
                a.w = to.0;
                a.h = to.1;
                a.r = to.2;
            }
            let (slot_op, base_op) = morph_opacities(kind, 1.0);
            let content_op = morph_content_opacity(kind, 1.0);
            self.clip.set_opacity(content_op);
            self.apply(to.0, to.1, slot_op, base_op, to.2);
            if let Some(d) = done {
                d();
            }
            return;
        }
        let r#gen = {
            let mut a = self.anim.borrow_mut();
            a.r#gen += 1;
            a.from = (a.w, a.h, a.r);
            a.to = to;
            a.t0 = -1;
            a.kind = kind;
            a.r#gen
        };
        let me_w = Rc::downgrade(self);
        // Guarantee a pending frame so the tick callback fires even when the
        // overlay bg has no other draw source queued (e.g. the close animation,
        // where the previous open animation has long settled). Without this the
        // first tick — and thus the whole transition + its `done` cleanup —
        // could stall on an idle frame clock.
        overlay.bg.queue_draw();
        overlay.bg.add_tick_callback(move |_, clock| {
            let Some(me) = me_w.upgrade() else {
                return glib::ControlFlow::Break;
            };
            let now = clock.frame_time();
            let (w, h, r, slot_op, base_op, content_op, finished) = {
                let mut a = me.anim.borrow_mut();
                if a.r#gen != r#gen {
                    return glib::ControlFlow::Break;
                }
                if a.t0 < 0 {
                    a.t0 = now;
                }
                let t = ((now - a.t0) as f64 / duration_us).clamp(0.0, 1.0);
                let (w, h, r) = interpolate_morph_rect(a.from, a.to, t, opening);
                a.w = w;
                a.h = h;
                a.r = r;
                let (slot_op, base_op) = morph_opacities(a.kind, t);
                let content_op = morph_content_opacity(a.kind, t);
                (a.w, a.h, a.r, slot_op, base_op, content_op, t >= 1.0)
            };
            me.clip.set_opacity(content_op);
            me.apply(w, h, slot_op, base_op, r);
            if finished {
                if let Some(d) = &done {
                    d();
                }
                glib::ControlFlow::Break
            } else {
                glib::ControlFlow::Continue
            }
        });
    }
}

/// Name of the monitor that has keyboard/pointer focus in Hyprland (empty if unknown).
pub fn focused_monitor_name() -> String {
    focused_monitor()
        .and_then(|monitor| {
            monitor
                .get("name")
                .and_then(serde_json::Value::as_str)
                .map(str::to_owned)
        })
        .unwrap_or_default()
}

fn focused_monitor() -> Option<serde_json::Value> {
    if let Some(hypr) = crate::shared::hypr_ipc::HyprIpc::new() {
        return hypr.focused_monitor().ok().flatten();
    }
    if let Some(niri) = crate::shared::niri_ipc::NiriIpc::new() {
        let raw_o = niri.outputs();
        let raw_w = niri.workspaces();
        return crate::shared::niri_ipc::NiriIpc::normalize_outputs(&raw_o, &raw_w)
            .into_iter()
            .find(|m| {
                m.get("focused")
                    .and_then(serde_json::Value::as_bool)
                    .unwrap_or(false)
            });
    }
    let sway = crate::shared::sway_ipc::SwayIpc::new()?;
    let raw_o = sway.outputs();
    let raw_w = sway.workspaces();
    crate::shared::sway_ipc::SwayIpc::normalize_outputs(&raw_o, &raw_w)
        .into_iter()
        .find(|m| {
            m.get("focused")
                .and_then(serde_json::Value::as_bool)
                .unwrap_or(false)
        })
}

fn focused_monitor_height() -> f64 {
    focused_monitor()
        .map(|monitor| {
            let h = monitor
                .get("height")
                .and_then(serde_json::Value::as_f64)
                .unwrap_or(1080.0);
            let w = monitor
                .get("width")
                .and_then(serde_json::Value::as_f64)
                .unwrap_or(1920.0);
            let transform = monitor
                .get("transform")
                .and_then(serde_json::Value::as_i64)
                .unwrap_or(0);
            if matches!(transform, 1 | 3 | 5 | 7) {
                w
            } else {
                h
            }
        })
        .unwrap_or(1080.0)
}

fn focused_monitor_width() -> f64 {
    focused_monitor()
        .map(|monitor| {
            let w = monitor
                .get("width")
                .and_then(serde_json::Value::as_f64)
                .unwrap_or(1920.0);
            let h = monitor
                .get("height")
                .and_then(serde_json::Value::as_f64)
                .unwrap_or(1080.0);
            let transform = monitor
                .get("transform")
                .and_then(serde_json::Value::as_i64)
                .unwrap_or(0);
            if matches!(transform, 1 | 3 | 5 | 7) {
                h
            } else {
                w
            }
        })
        .unwrap_or(1920.0)
}

#[cfg(test)]
#[path = "../../../test/surfaces/effects/morph/tests.rs"]
mod tests;
