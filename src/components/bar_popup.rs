use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BarPopupPosition {
    Top,
    Bottom,
    Left,
    Right,
}

impl BarPopupPosition {
    pub fn parse(s: &str) -> Self {
        match s {
            "bottom" => Self::Bottom,
            "left" => Self::Left,
            "right" => Self::Right,
            _ => Self::Top,
        }
    }

    pub fn is_vertical(self) -> bool {
        matches!(self, Self::Left | Self::Right)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BarPopupOrigin {
    Top,
    Bottom,
    Left,
    Right,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BarPopupConfig {
    pub popup_padding: i32,
    pub visual_margin: i32,
    pub shadow_margin: i32,
    pub variant: String,
    pub close_on_focus_lost: bool,
    pub group_id: String,
    pub click_through_margins: bool,
    pub content_width: i32,
    pub content_height: i32,
    pub bar_position: BarPopupPosition,
    pub frame_enabled: bool,
    pub contain_bar: bool,
    pub frame_thickness: i32,
}

impl Default for BarPopupConfig {
    fn default() -> Self {
        Self {
            popup_padding: 8,
            visual_margin: 8,
            shadow_margin: 16,
            variant: "popup".to_owned(),
            close_on_focus_lost: true,
            group_id: "bar".to_owned(),
            click_through_margins: false,
            content_width: 220,
            content_height: 150,
            bar_position: BarPopupPosition::Top,
            frame_enabled: false,
            contain_bar: false,
            frame_thickness: 6,
        }
    }
}

pub fn bar_popup_transform_origin(pos: BarPopupPosition) -> BarPopupOrigin {
    match pos {
        BarPopupPosition::Top => BarPopupOrigin::Top,
        BarPopupPosition::Bottom => BarPopupOrigin::Bottom,
        BarPopupPosition::Left => BarPopupOrigin::Left,
        BarPopupPosition::Right => BarPopupOrigin::Right,
    }
}

pub fn bar_popup_frame_offset(frame_enabled: bool, contain_bar: bool, frame_thickness: i32) -> i32 {
    if frame_enabled && contain_bar {
        frame_thickness.max(0)
    } else {
        0
    }
}

pub fn bar_popup_total_dims(content_w: i32, content_h: i32, shadow_margin: i32) -> (i32, i32) {
    let sm = shadow_margin.max(0);
    (content_w.max(0) + sm * 2, content_h.max(0) + sm * 2)
}

#[allow(clippy::too_many_arguments)]
pub fn bar_popup_anchor_rect(
    pos: BarPopupPosition,
    anchor_w: i32,
    anchor_h: i32,
    content_w: i32,
    content_h: i32,
    visual_margin: i32,
    shadow_margin: i32,
    frame_offset: i32,
) -> (i32, i32, i32, i32) {
    let (total_w, total_h) = bar_popup_total_dims(content_w, content_h, shadow_margin);
    let x = if pos.is_vertical() {
        if pos == BarPopupPosition::Left {
            anchor_w + visual_margin + frame_offset - shadow_margin
        } else {
            -total_w + shadow_margin - visual_margin - frame_offset
        }
    } else {
        (anchor_w - total_w) / 2
    };
    let y = if pos.is_vertical() {
        (anchor_h - total_h) / 2
    } else if pos == BarPopupPosition::Top {
        anchor_h + visual_margin + frame_offset - shadow_margin
    } else {
        -total_h + shadow_margin - visual_margin - frame_offset
    };
    (x, y, total_w, total_h)
}

/// Clamps a bar popup window's `(x, y)` origin to the monitor bounds so cards
/// anchored near the right/bottom edge (e.g. Clock/Weather/Pomodoro) never
/// clip off-screen and always keep their outer margin.
#[allow(clippy::too_many_arguments)]
pub fn clamp_bar_popup_origin(
    raw_x: i32,
    raw_y: i32,
    win_w: i32,
    win_h: i32,
    mon_w: i32,
    mon_h: i32,
    shadow_margin: i32,
    edge_pad: i32,
) -> (i32, i32) {
    let outer_gap = (edge_pad - shadow_margin).max(0);
    let max_x = (mon_w - win_w - outer_gap).max(0);
    let max_y = (mon_h - win_h - outer_gap).max(0);
    (raw_x.clamp(0, max_x), raw_y.clamp(0, max_y))
}

#[cfg(test)]
pub fn bar_popup_popover_offset(
    pos: BarPopupPosition,
    visual_margin: i32,
    shadow_margin: i32,
    frame_offset: i32,
) -> (i32, i32) {
    let gap = visual_margin + frame_offset - shadow_margin;
    match pos {
        BarPopupPosition::Top => (0, gap),
        BarPopupPosition::Bottom => (0, -gap),
        BarPopupPosition::Left => (gap, 0),
        BarPopupPosition::Right => (-gap, 0),
    }
}

pub fn bar_popup_close_delay_ms(anim_duration_ms: u32) -> u64 {
    if anim_duration_ms > 0 {
        u64::from(anim_duration_ms) + 50
    } else {
        50
    }
}

type BarPopupGroupMap = HashMap<String, Vec<(u64, Weak<BarPopupInner>)>>;

thread_local! {
    static BAR_POPUP_GROUPS: RefCell<BarPopupGroupMap> = RefCell::new(HashMap::new());
    static BAR_POPUP_NEXT_ID: Cell<u64> = const { Cell::new(1) };
}

fn next_bar_popup_id() -> u64 {
    BAR_POPUP_NEXT_ID.with(|cell| {
        let id = cell.get();
        cell.set(id.wrapping_add(1).max(1));
        id
    })
}

/// Tanda 2 (user request): while a tray drag-&-drop is active, the
/// full-screen grabs must not treat the button-crossing artifacts of the
/// drag as an outside click — the popup has to stay open so the user can
/// drop onto cells/pill/chevron. Set by the tray `DragSource` lifecycle in
/// `surfaces/bar.rs`, checked by the grab press handler below.
static TRAY_DND_ACTIVE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn set_tray_dnd_active(active: bool) {
    TRAY_DND_ACTIVE.store(active, std::sync::atomic::Ordering::Relaxed);
}

pub fn tray_dnd_active() -> bool {
    TRAY_DND_ACTIVE.load(std::sync::atomic::Ordering::Relaxed)
}

fn register_bar_popup(group_id: &str, id: u64, inner: &Rc<BarPopupInner>) {
    if group_id.is_empty() {
        return;
    }
    let others_to_close: Vec<Rc<BarPopupInner>> = BAR_POPUP_GROUPS.with(|groups| {
        let mut map = groups.borrow_mut();
        let entries = map.entry(group_id.to_owned()).or_default();
        entries.retain(|(_, w)| w.strong_count() > 0);
        let others: Vec<Rc<BarPopupInner>> = entries
            .iter()
            .filter(|(eid, _)| *eid != id)
            .filter_map(|(_, w)| w.upgrade())
            .collect();
        if !entries.iter().any(|(eid, _)| *eid == id) {
            entries.push((id, Rc::downgrade(inner)));
        }
        others
    });
    for other in others_to_close {
        if other.is_open.get() {
            other.close();
            // sibling closed by mutual exclusion instantly re-renders in
            // its closed state. The Rust mirrors of that state (button
            // draw variant / tooltip) need the same notification: fire the
            // owner's close callback (idempotent with the owner's own
            // inline reset, never double-fired — the eventual programmatic
            // popdown inside `close()` is guarded by `programmatic_close`).
            if let Some(cb) = other.closed_externally_cb.borrow().as_ref().cloned() {
                cb();
            }
        }
    }
}

fn unregister_bar_popup(group_id: &str, id: u64) {
    if group_id.is_empty() {
        return;
    }
    BAR_POPUP_GROUPS.with(|groups| {
        let mut map = groups.borrow_mut();
        if let Some(entries) = map.get_mut(group_id) {
            entries.retain(|(eid, w)| *eid != id && w.strong_count() > 0);
            if entries.is_empty() {
                map.remove(group_id);
            }
        }
    });
}

/// Tanda 3 (@27@, user request): close every currently-open bar popup in one
/// sweep — the layout/controls/battery/clock/tray popups *and* any tray item
/// menu opened from an icon (visible or overflow) — firing each popup's
/// `on_closed_externally` callback so its trigger button resets. Used when a
/// workspace/monitor change or another module (e.g. the launchpad) opens.
/// The systray overflow is normally dismissed first by the caller (it also
/// syncs the pill animation); this is a no-op for anything already closed.
pub fn close_all_open_bar_popups() {
    // Collect the open inners first: `external_close` unregisters (mutates the
    // registry), so the borrow must not span the close loop.
    let open: Vec<Rc<BarPopupInner>> = BAR_POPUP_GROUPS.with(|groups| {
        groups
            .borrow()
            .values()
            .flatten()
            .filter_map(|(_, w)| w.upgrade())
            .filter(|inner| inner.is_open.get())
            .collect()
    });
    for inner in open {
        if inner.is_open.get() {
            inner.external_close();
        }
    }
}

/// Layer-shell placement context for [`BarPopup`]: which monitor the popup
/// floats on plus the bar's edge offset, so the popup window can be anchored
#[derive(Clone, Default)]
struct BarPopupPlacement {
    monitor: Option<gtk4::gdk::Monitor>,
    edge_offset: i32,
    side: String,
}

struct BarPopupInner {
    id: u64,
    config: RefCell<BarPopupConfig>,
    /// Dedicated layer-shell surface. `gtk4::Popover` children of a
    /// layer-shell window are NOT composited by Hyprland (xdg_popup requires
    /// an xdg_surface parent), so the popup is its own top-layer window.
    window: gtk4::Window,
    /// Full-monitor transparent pointer grab mapped below the popup while it
    /// One transparent full-monitor click grab per configured monitor, mapped
    /// parity). A single-monitor grab missed clicks on the other monitor.
    grabs: RefCell<Vec<gtk4::Window>>,
    anchor: gtk4::Widget,
    placement: RefCell<BarPopupPlacement>,
    /// Last computed surface origin in monitor-local coords; the click grabs
    /// cut the card rect out of their input region with it.
    last_pos: RefCell<(i32, i32)>,
    /// Optional explicit monitor-local origin (used by nested child menus such
    /// as the systray overflow context menu anchored next to the open drawer).
    explicit_origin: RefCell<Option<(i32, i32)>>,
    /// Optional extra monitor-local rect subtracted from this popup's grab
    /// input region (e.g. the open systray overflow drawer when a nested
    /// context menu is open, so right-clicking another icon switches menus
    /// instead of dismissing both popups).
    extra_grab_cutout: RefCell<Option<(i32, i32, i32, i32)>>,
    /// While true (e.g. a child context menu is open), outside-click /
    /// external close requests on this popup are suppressed so it stays open.
    suspend_external_close: Cell<bool>,
    wrapper: Box,
    card: Box,
    content_box: Box,
    is_open: Cell<bool>,
    close_gen: Cell<u64>,
    opacity_track: RefCell<AnimTrack>,
    scale_track: RefCell<AnimTrack>,
    anim_ticking: Cell<bool>,
    closed_externally_cb: RefCell<Option<Rc<dyn Fn()>>>,
    /// The shell bar window. When set, the click grabs also cut the bar's
    /// strip out of their input region so presses on the bar (tray pill drag,
    /// chevron) reach the bar instead of closing the popup. Tanda 2 (user
    /// request): dragging a visible tray icon into the open overflow popup.
    bar_window: RefCell<Option<gtk4::ApplicationWindow>>,
}

impl BarPopupInner {
    fn apply_geometry(&self) {
        let cfg = self.config.borrow();

        let sm = cfg.shadow_margin.max(0);
        self.card.set_margin_top(sm);
        self.card.set_margin_bottom(sm);
        self.card.set_margin_start(sm);
        self.card.set_margin_end(sm);

        let pad = cfg.popup_padding.max(0);
        self.content_box.set_margin_top(pad);
        self.content_box.set_margin_bottom(pad);
        self.content_box.set_margin_start(pad);
        self.content_box.set_margin_end(pad);
        // `contentWidth`/`contentHeight` <= 0 means natural sizing (the
        // transparent clock popup tracks `popupColumn.width/height`, which
        // vary with weather-card visibility).
        if cfg.content_width > 0 && cfg.content_height > 0 {
            self.content_box
                .set_size_request(cfg.content_width, cfg.content_height);
        } else {
            self.content_box.set_size_request(-1, -1);
        }
    }

    fn apply_visual_frame(&self, opacity: f64, scale: f64) {
        let cfg = self.config.borrow();
        self.wrapper.set_opacity(opacity.clamp(0.0, 1.0));
        // Natural-size popups derive the scale shrink from the current
        // allocation instead of the (<= 0) configured content dims.
        let (cw, ch) = if cfg.content_width > 0 && cfg.content_height > 0 {
            (f64::from(cfg.content_width), f64::from(cfg.content_height))
        } else {
            (
                self.content_box.allocated_width().max(1) as f64,
                self.content_box.allocated_height().max(1) as f64,
            )
        };
        let shrink_x = ((1.0 - scale.clamp(0.9, 1.0)) * cw * 0.5).round().max(0.0) as i32;
        let shrink_y = ((1.0 - scale.clamp(0.9, 1.0)) * ch * 0.5).round().max(0.0) as i32;
        let sm = cfg.shadow_margin.max(0);
        let origin = bar_popup_transform_origin(cfg.bar_position);
        let (top_off, bot_off) = match origin {
            BarPopupOrigin::Top => (0, shrink_y * 2),
            BarPopupOrigin::Bottom => (shrink_y * 2, 0),
            _ => (shrink_y, shrink_y),
        };
        let (left_off, right_off) = match origin {
            BarPopupOrigin::Left => (0, shrink_x * 2),
            BarPopupOrigin::Right => (shrink_x * 2, 0),
            _ => (shrink_x, shrink_x),
        };
        self.card.set_margin_top(sm + top_off);
        self.card.set_margin_bottom(sm + bot_off);
        self.card.set_margin_start(sm + left_off);
        self.card.set_margin_end(sm + right_off);
    }

    fn ensure_tick(self: &Rc<Self>) {
        if self.anim_ticking.get() {
            return;
        }
        self.anim_ticking.set(true);
        let weak = Rc::downgrade(self);
        glib::timeout_add_local(Duration::from_millis(16), move || {
            let Some(inner) = weak.upgrade() else {
                return glib::ControlFlow::Break;
            };
            let now = glib::monotonic_time();
            let a = inner.opacity_track.borrow_mut().advance(now);
            let b = inner.scale_track.borrow_mut().advance(now);
            let op = inner.opacity_track.borrow().current;
            let sc = inner.scale_track.borrow().current;
            inner.apply_visual_frame(op, sc);
            if a || b {
                glib::ControlFlow::Continue
            } else {
                inner.anim_ticking.set(false);
                glib::ControlFlow::Break
            }
        });
    }

    /// bar-window origin inside the monitor + anchor chain inside the bar +
    /// anchor rect offset. Runs again after map (allocations settle then).
    fn position_window(&self) {
        let cfg = self.config.borrow();
        let pl = self.placement.borrow();
        let Some(mon) = pl.monitor.clone() else {
            return;
        };
        let frame_off =
            bar_popup_frame_offset(cfg.frame_enabled, cfg.contain_bar, cfg.frame_thickness);
        let anchor_a = self.anchor.allocation();
        let (cw, ch) = if cfg.content_width > 0 && cfg.content_height > 0 {
            (cfg.content_width, cfg.content_height)
        } else {
            (
                self.content_box.allocated_width().max(1),
                self.content_box.allocated_height().max(1),
            )
        };
        let (rx, ry, _rw, _rh) = bar_popup_anchor_rect(
            cfg.bar_position,
            anchor_a.width(),
            anchor_a.height(),
            cw,
            ch,
            cfg.visual_margin,
            cfg.shadow_margin,
            frame_off,
        );
        let (mut ax, mut ay) = (0, 0);
        let mut node: Option<gtk4::Widget> = Some(self.anchor.clone());
        let mut guard = 0;
        while let Some(w) = node {
            let a = w.allocation();
            ax += a.x();
            ay += a.y();
            node = w.parent();
            guard += 1;
            if guard > 16 {
                break;
            }
        }
        let win_a = self.window.allocation();
        let win_w = win_a
            .width()
            .max(cw + cfg.shadow_margin.max(0) * 2 + cfg.popup_padding.max(0) * 2);
        let win_h = win_a
            .height()
            .max(ch + cfg.shadow_margin.max(0) * 2 + cfg.popup_padding.max(0) * 2);
        let (raw_x, raw_y) = if let Some((ex, ey)) = *self.explicit_origin.borrow() {
            (ex, ey)
        } else {
            let (origin_x, origin_y) = match pl.side.as_str() {
                "bottom" => (
                    pl.edge_offset,
                    mon.geometry().height() - pl.edge_offset - win_a.height(),
                ),
                "left" => (0, pl.edge_offset),
                "right" => (
                    mon.geometry().width() - pl.edge_offset - win_a.width(),
                    pl.edge_offset,
                ),
                _ => (pl.edge_offset, 0),
            };
            (origin_x + ax + rx, origin_y + ay + ry)
        };
        let (mx, my) = clamp_bar_popup_origin(
            raw_x,
            raw_y,
            win_w,
            win_h,
            mon.geometry().width(),
            mon.geometry().height(),
            cfg.shadow_margin.max(0),
            cfg.visual_margin.max(8),
        );
        *self.last_pos.borrow_mut() = (mx, my);
        // Pin the surface to the bar's monitor: without it the compositor
        // picks another monitor and the margins above mean nothing.
        self.window.set_monitor(Some(&mon));
        self.window.set_anchor(Edge::Top, true);
        self.window.set_anchor(Edge::Left, true);
        self.window.set_anchor(Edge::Right, false);
        self.window.set_anchor(Edge::Bottom, false);
        self.window.set_margin(Edge::Left, mx);
        self.window.set_margin(Edge::Top, my);
        // The transparent shadow margins must not steal pointer input when
        let sm = cfg.shadow_margin.max(0);
        if let Some(surface) = self.window.surface() {
            if cfg.click_through_margins {
                let region =
                    gtk4::cairo::Region::create_rectangle(&gtk4::cairo::RectangleInt::new(
                        sm,
                        sm,
                        (win_a.width() - sm * 2).max(1),
                        (win_a.height() - sm * 2).max(1),
                    ));
                surface.set_input_region(Some(&region));
            } else {
                surface.set_input_region(None);
            }
        }
        self.update_grab_input_regions();
    }

    /// The grabs sit above the popup (Overlay layer); their input region is
    /// the monitor minus the visible card rect, so presses on the card reach
    /// the popup while any other press lands on the grab and closes it
    fn update_grab_input_regions(&self) {
        let (mx, my) = *self.last_pos.borrow();
        let pl = self.placement.borrow();
        let cfg = self.config.borrow();
        let Some(mon) = pl.monitor.clone() else {
            return;
        };
        let sm = cfg.shadow_margin.max(0);
        let win_a = self.window.allocation();
        let region = gtk4::cairo::Region::create_rectangle(&gtk4::cairo::RectangleInt::new(
            0,
            0,
            mon.geometry().width(),
            mon.geometry().height(),
        ));
        let card_w = (win_a.width() - sm * 2).max(1);
        let card_h = (win_a.height() - sm * 2).max(1);
        let _ = region.subtract_rectangle(&gtk4::cairo::RectangleInt::new(
            mx + sm,
            my + sm,
            card_w,
            card_h,
        ));
        if let Some((cx, cy, cw, ch)) = *self.extra_grab_cutout.borrow() {
            let _ = region.subtract_rectangle(&gtk4::cairo::RectangleInt::new(
                cx,
                cy,
                cw.max(1),
                ch.max(1),
            ));
        }
        // Cut the bar strip out too: the bar sits at the monitor edge per
        // `bar_position`, thickness from its live allocation. Presses there
        // (tray pill / chevron) must fall through to the bar so a tray icon
        // can be dragged without the grab closing the popup (user request).
        if let Some(bw) = self.bar_window.borrow().as_ref() {
            let a = bw.allocation();
            let mw = mon.geometry().width();
            let mh = mon.geometry().height();
            let thickness = match cfg.bar_position {
                BarPopupPosition::Top | BarPopupPosition::Bottom => a.height(),
                BarPopupPosition::Left | BarPopupPosition::Right => a.width(),
            };
            if thickness > 0 {
                let strip = match cfg.bar_position {
                    BarPopupPosition::Top => gtk4::cairo::RectangleInt::new(0, 0, mw, thickness),
                    BarPopupPosition::Bottom => {
                        gtk4::cairo::RectangleInt::new(0, mh - thickness, mw, thickness)
                    }
                    BarPopupPosition::Left => gtk4::cairo::RectangleInt::new(0, 0, thickness, mh),
                    BarPopupPosition::Right => {
                        gtk4::cairo::RectangleInt::new(mw - thickness, 0, thickness, mh)
                    }
                };
                let _ = region.subtract_rectangle(&strip);
            }
        }
        for gw in self.grabs.borrow().iter() {
            if gw.is_visible()
                && let Some(surface) = gw.surface()
            {
                surface.set_input_region(Some(&region));
            }
        }
    }

    fn show_grab(self: &Rc<Self>) {
        if !self.grabs.borrow().is_empty() {
            return;
        }
        // Defer one main-loop turn past the popup's own map: committing two
        // layer-shell maps from the same client in one batch left the later
        // surface uncommitted on Hyprland (the grabs never listed).
        let weak = Rc::downgrade(self);
        glib::timeout_add_local_once(Duration::from_millis(150), move || {
            let Some(inner) = weak.upgrade() else {
                return;
            };
            inner.create_grab_windows();
        });
    }

    fn create_grab_windows(self: &Rc<Self>) {
        if !self.grabs.borrow().is_empty() {
            return;
        }
        let monitors: Vec<gtk4::gdk::Monitor> = gtk4::gdk::Display::default()
            .map(|d| {
                let list = d.monitors();
                (0..list.n_items())
                    .filter_map(|i| {
                        list.item(i)
                            .and_then(|o| o.downcast::<gtk4::gdk::Monitor>().ok())
                    })
                    .collect()
            })
            .unwrap_or_default();
        let mut created = Vec::new();
        for mon in monitors {
            let gw = gtk4::Window::new();
            gw.init_layer_shell();
            // Byte-identical to `region_select.rs`' window (the only
            // on-demand full-monitor surface that maps and lists here):
            // monitor first, Overlay, default_size, all anchors, DrawingArea
            // child, present-only show, no pre-map input region.
            gw.set_monitor(Some(&mon));
            gw.set_layer(Layer::Overlay);
            gw.set_namespace(Some(&format!(
                "wiredos-bar-popup-grab-{}",
                mon.connector()
                    .map(|c| c.to_string())
                    .unwrap_or_else(|| "mon".to_owned())
            )));
            gw.set_keyboard_mode(KeyboardMode::None);
            gw.set_exclusive_zone(-1);
            gw.set_default_size(mon.geometry().width(), mon.geometry().height());
            gw.set_anchor(Edge::Top, true);
            gw.set_anchor(Edge::Left, true);
            gw.set_anchor(Edge::Right, true);
            gw.set_anchor(Edge::Bottom, true);
            gw.set_margin(Edge::Top, 0);
            gw.set_margin(Edge::Left, 0);
            gw.set_margin(Edge::Right, 0);
            gw.set_margin(Edge::Bottom, 0);
            let target = DrawingArea::new();
            target.set_hexpand(true);
            target.set_vexpand(true);
            // Every layer-shell surface that commits here (popup card,
            // `region_select`, `wiredos-frame`) paints content; the fully
            // transparent grabs without a draw func never committed a buffer,
            // so Hyprland never mapped or listed them. Force a transparent
            // frame commit.
            target.set_draw_func(|_, cr, w, h| {
                cr.set_source_rgba(0.0, 0.0, 0.0, 0.0);
                cr.set_operator(gtk4::cairo::Operator::Source);
                cr.rectangle(0.0, 0.0, f64::from(w), f64::from(h));
                let _ = cr.fill();
            });
            let weak = Rc::downgrade(self);
            let click = GestureClick::new();
            click.set_button(0);
            click.connect_pressed(move |_, _px, _py, _| {
                // Drag in progress: the button-crossing artifact of the DND
                // pointer is not an outside click (user: popup must stay open
                // while dragging tray items).
                if tray_dnd_active() {
                    return;
                }
                if let Some(inner) = weak.upgrade() {
                    inner.external_close();
                }
            });
            target.add_controller(click);
            gw.set_child(Some(&target));
            gw.present();
            created.push(gw);
        }
        *self.grabs.borrow_mut() = created;
        // The grabs sit on Overlay (above the popup's Top layer): cut the
        // card rect out of their input region so card clicks reach the popup.
        self.update_grab_input_regions();
    }

    fn hide_grab(&self) {
        for gw in self.grabs.borrow_mut().drain(..) {
            gw.destroy();
        }
    }

    /// Unmaps the popup surface after the current close generation wins.
    fn schedule_hide(self: &Rc<Self>, delay_ms: u64) {
        let r#gen = self.close_gen.get().wrapping_add(1);
        self.close_gen.set(r#gen);
        let weak = Rc::downgrade(self);
        glib::timeout_add_local_once(Duration::from_millis(delay_ms), move || {
            let Some(inner) = weak.upgrade() else {
                return;
            };
            if inner.close_gen.get() != r#gen || inner.is_open.get() {
                return;
            }
            inner.window.set_visible(false);
        });
    }

    /// + close, no programmatic-close flag needed (the grab owns the trigger).
    fn external_close(self: &Rc<Self>) {
        if !self.is_open.get() || self.suspend_external_close.get() {
            return;
        }
        set_tray_dnd_active(false);
        self.is_open.set(false);
        let group_id = self.config.borrow().group_id.clone();
        unregister_bar_popup(&group_id, self.id);
        self.apply_visual_frame(0.0, 0.9);
        self.hide_grab();
        self.schedule_hide(bar_popup_close_delay_ms(0));
        if let Some(cb) = self.closed_externally_cb.borrow().as_ref().cloned() {
            cb();
        }
    }

    /// `content` (grid/hint + `popupPadding * 2`, i.e. `contentWidth`), and
    /// the transparent shadow margin lives outside it
    /// already includes its own padding margin, so only the shadow margin is
    /// added here.
    fn apply_window_size(&self) {
        let cfg = self.config.borrow();
        let sm = cfg.shadow_margin.max(0);
        let cw = if cfg.content_width > 0 {
            cfg.content_width
        } else {
            self.content_box.measure(Orientation::Horizontal, -1).1
        };
        let ch = if cfg.content_height > 0 {
            cfg.content_height
        } else {
            self.content_box.measure(Orientation::Vertical, -1).1
        };
        let (w, h) = (cw.max(1) + sm * 2, ch.max(1) + sm * 2);
        self.window.set_size_request(w, h);
        self.window.set_default_size(w, h);
    }

    fn open(self: &Rc<Self>) {
        self.close_gen.set(self.close_gen.get().wrapping_add(1));
        self.is_open.set(true);
        let group_id = self.config.borrow().group_id.clone();
        register_bar_popup(&group_id, self.id, self);

        // Pin the surface size AFTER map (the idle callback below): a
        // pre-map `set_size_request` poisons post-map resizing on Hyprland
        // layer-shell toplevels, leaving the default 100x100 surface.
        self.position_window();
        // Grab first, popup second: the popup composes above the grab.
        self.show_grab();
        self.window.set_visible(true);
        self.window.present();
        // Allocations settle after map; re-place once they are real.
        let weak = Rc::downgrade(self);
        glib::idle_add_local_once(move || {
            if let Some(inner) = weak.upgrade() {
                inner.apply_window_size();
                inner.position_window();
            }
        });

        let dur = Motion::load().duration(1.0);
        let now = glib::monotonic_time();
        self.opacity_track.borrow_mut().set_target(1.0, dur, now);
        self.scale_track.borrow_mut().set_target(1.0, dur, now);
        self.ensure_tick();
    }

    fn close(self: &Rc<Self>) {
        // Safety: a drag whose source widget was destroyed mid-drop may not
        // emit `drag-end`; never leave the suppression flag stuck on.
        set_tray_dnd_active(false);
        self.suspend_external_close.set(false);
        self.is_open.set(false);
        let group_id = self.config.borrow().group_id.clone();
        unregister_bar_popup(&group_id, self.id);

        let dur = Motion::load().duration(1.0);
        let now = glib::monotonic_time();
        self.opacity_track.borrow_mut().set_target(0.0, dur, now);
        self.scale_track.borrow_mut().set_target(0.9, dur, now);
        self.ensure_tick();

        self.hide_grab();
        self.schedule_hide(bar_popup_close_delay_ms(dur));
    }
}

#[derive(Clone)]
pub struct BarPopup {
    inner: Rc<BarPopupInner>,
}

impl BarPopup {
    pub fn new(anchor: &impl IsA<gtk4::Widget>, config: BarPopupConfig) -> Self {
        // Own layer-shell top-layer surface (see `BarPopupInner::window`).
        // Plain `gtk4::Window`: layer-shell only needs a native GtkWindow,
        // and unlike `ApplicationWindow::new` it never depends on an
        // `Application` holder being alive.
        let window = gtk4::Window::new();
        window.init_layer_shell();
        // DEBUG: window-level press probe (child gestures claim first, so
        // this only fires for presses the item widgets did not claim).
        window.set_layer(Layer::Top);
        window.set_namespace(Some("wiredos-bar-popup"));
        window.set_keyboard_mode(KeyboardMode::None);
        window.set_exclusive_zone(-1);
        // Reservation-pattern sizing: these layer-shell toplevels only honor
        // the spacer/request/default-size trio at map time; a bare toplevel
        // `set_size_request` left the surface at the 100x100 default.
        window.set_resizable(false);
        window.add_css_class("bar-popup-pop");

        let wrapper = Box::new(Orientation::Vertical, 0);
        wrapper.set_opacity(0.0);

        let card = Box::new(Orientation::Vertical, 0);
        card.add_css_class("bar-popup-card");
        // the container StyledRect paints nothing; the inner cards provide
        // their own backgrounds. Fade+scale still animate the whole wrapper.
        if config.variant == "transparent" {
            card.add_css_class("bar-popup-card-transparent");
        }

        let content_box = Box::new(Orientation::Vertical, 0);
        card.append(&content_box);
        wrapper.append(&card);
        window.set_child(Some(&wrapper));

        let inner = Rc::new(BarPopupInner {
            id: next_bar_popup_id(),
            config: RefCell::new(config),
            window: window.clone(),
            grabs: RefCell::new(Vec::new()),
            anchor: anchor.upcast_ref::<gtk4::Widget>().clone(),
            placement: RefCell::new(BarPopupPlacement::default()),
            last_pos: RefCell::new((0, 0)),
            explicit_origin: RefCell::new(None),
            extra_grab_cutout: RefCell::new(None),
            suspend_external_close: Cell::new(false),
            wrapper,
            card,
            content_box,
            is_open: Cell::new(false),
            close_gen: Cell::new(0),
            opacity_track: RefCell::new(AnimTrack::new(0.0, EasingCurve::OutCubic)),
            scale_track: RefCell::new(AnimTrack::new(0.9, EasingCurve::OutCubic)),
            anim_ticking: Cell::new(false),
            closed_externally_cb: RefCell::new(None),
            bar_window: RefCell::new(None),
        });
        inner.apply_geometry();

        Self { inner }
    }

    /// Monitor/edge context for [`BarPopupInner::position_window`]; pushed by
    /// the bar whenever the bar background config changes.
    pub fn set_placement(
        &self,
        monitor: Option<&gtk4::gdk::Monitor>,
        edge_offset: i32,
        side: &str,
    ) {
        let monitor_changed = {
            let mut pl = self.inner.placement.borrow_mut();
            let changed =
                pl.monitor.as_ref().map(|m| m.description()) != monitor.map(|m| m.description());
            pl.monitor = monitor.cloned();
            pl.edge_offset = edge_offset;
            pl.side = side.to_owned();
            changed
        };
        if monitor_changed && self.inner.is_open.get() {
            // away (hotplug/reconfigure) the popup must not linger on a
            // stale surface.
            self.inner.external_close();
            return;
        }
        if self.inner.is_open.get() {
            self.inner.position_window();
        }
    }

    pub fn content_box(&self) -> &Box {
        &self.inner.content_box
    }

    pub fn card(&self) -> &Box {
        &self.inner.card
    }

    pub fn last_pos(&self) -> (i32, i32) {
        *self.inner.last_pos.borrow()
    }

    pub fn card_size(&self) -> (i32, i32) {
        let cfg = self.inner.config.borrow();
        let pad = cfg.popup_padding.max(0);
        let cw = if cfg.content_width > 0 {
            cfg.content_width + pad * 2
        } else {
            self.inner.card.allocated_width().max(1)
        };
        let ch = if cfg.content_height > 0 {
            cfg.content_height + pad * 2
        } else {
            self.inner.card.allocated_height().max(1)
        };
        (cw, ch)
    }

    pub fn shadow_margin(&self) -> i32 {
        self.inner.config.borrow().shadow_margin.max(0)
    }

    pub fn set_explicit_origin(&self, origin: Option<(i32, i32)>) {
        *self.inner.explicit_origin.borrow_mut() = origin;
    }

    pub fn set_extra_grab_cutout(&self, rect: Option<(i32, i32, i32, i32)>) {
        *self.inner.extra_grab_cutout.borrow_mut() = rect;
        if self.inner.is_open.get() {
            self.inner.update_grab_input_regions();
        }
    }

    pub fn set_suspend_external_close(&self, suspend: bool) {
        self.inner.suspend_external_close.set(suspend);
    }

    pub fn suspend_grabs_for_child(&self) {
        self.inner.suspend_external_close.set(true);
        self.inner.hide_grab();
    }

    pub fn resume_grabs_after_child(&self) {
        self.inner.suspend_external_close.set(false);
        if self.inner.is_open.get() {
            self.inner.show_grab();
        }
    }

    pub fn is_open(&self) -> bool {
        self.inner.is_open.get()
    }

    pub fn open(&self) {
        self.inner.open();
    }

    pub fn close(&self) {
        self.inner.close();
    }

    /// Tanda 2 (user request): during a tray drag-&-drop the full-screen grab
    /// surfaces must step aside. They sit on Overlay (above the bar), and
    /// Wayland delivers drops to the topmost surface under the pointer — a
    /// grab without a matching drop target would swallow drops aimed at the
    /// pill/chevron (hidden-item restore) and would also emit the button
    /// artifacts that close the popup mid-drag.
    pub fn suspend_grabs_for_drag(&self) {
        self.inner.hide_grab();
    }

    /// Re-create the grabs after the drag ended, if the popup is still open.
    pub fn resume_grabs_after_drag(&self) {
        if self.inner.is_open.get() {
            self.inner.show_grab();
        }
    }

    pub fn set_content_size(&self, width: i32, height: i32) {
        {
            let mut cfg = self.inner.config.borrow_mut();
            cfg.content_width = width.max(1);
            cfg.content_height = height.max(1);
        }
        self.inner.apply_geometry();
        // An open popup must track content changes (the systray overflow grid
        // grows/shrinks with the hidden count while it is visible).
        if self.inner.is_open.get() {
            self.inner.apply_window_size();
            self.inner.position_window();
        }
    }

    pub fn set_bar_context(
        &self,
        pos: BarPopupPosition,
        frame_enabled: bool,
        contain_bar: bool,
        frame_thickness: i32,
    ) {
        {
            let mut cfg = self.inner.config.borrow_mut();
            cfg.bar_position = pos;
            cfg.frame_enabled = frame_enabled;
            cfg.contain_bar = contain_bar;
            cfg.frame_thickness = frame_thickness;
        }
        self.inner.apply_geometry();
    }

    /// Gives the bar window so the click grabs cut the bar's strip out of
    /// their input region (presses on the tray pill must reach the bar's
    /// `DragSource`, not close the popup). Tanda 2 (user request).
    pub fn set_bar_window(&self, w: &gtk4::ApplicationWindow) {
        *self.inner.bar_window.borrow_mut() = Some(w.clone());
    }

    pub fn on_closed_externally<F: Fn() + 'static>(&self, cb: F) {
        *self.inner.closed_externally_cb.borrow_mut() = Some(Rc::new(cb));
    }
}
