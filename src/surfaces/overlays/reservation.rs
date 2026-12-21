use gtk4::prelude::*;
use gtk4::{Application, ApplicationWindow, DrawingArea, gdk};
use gtk4_layer_shell::{Edge, KeyboardMode, Layer, LayerShell};
use std::cell::Cell;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReservationSide {
    Top,
    Bottom,
    Left,
    Right,
}

impl ReservationSide {
    pub fn from_config(raw: &str, default: Self) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "top" => Self::Top,
            "bottom" => Self::Bottom,
            "left" => Self::Left,
            "right" => Self::Right,
            _ => default,
        }
    }

    pub const fn namespace(self) -> &'static str {
        // `wiredos:reservation:{top,bottom,left,right}` (colon-separated). Keep
        // the exact literal so existing compositor window rules that target the
        match self {
            Self::Top => "wiredos:reservation:top",
            Self::Bottom => "wiredos:reservation:bottom",
            Self::Left => "wiredos:reservation:left",
            Self::Right => "wiredos:reservation:right",
        }
    }

    pub const fn is_vertical(self) -> bool {
        matches!(self, Self::Left | Self::Right)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ReservationInputs {
    pub bar_ready: bool,
    pub bar_enabled: bool,
    pub bar_position: ReservationSide,
    pub bar_pinned: bool,
    pub bar_size: i32,
    pub bar_outer_margin: i32,
    pub contain_bar: bool,
    pub dock_enabled: bool,
    pub dock_position: ReservationSide,
    pub dock_pinned: bool,
    pub dock_height: i32,
    pub frame_enabled: bool,
    pub frame_thickness: i32,
}

impl Default for ReservationInputs {
    fn default() -> Self {
        Self {
            bar_ready: true,
            bar_enabled: true,
            bar_position: ReservationSide::Top,
            bar_pinned: true,
            bar_size: 0,
            bar_outer_margin: 0,
            contain_bar: false,
            dock_enabled: true,
            dock_position: ReservationSide::Bottom,
            dock_pinned: true,
            dock_height: 0,
            frame_enabled: false,
            frame_thickness: 6,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct ReservationZones {
    pub top: i32,
    pub bottom: i32,
    pub left: i32,
    pub right: i32,
}

pub fn compute_side_zone(inputs: &ReservationInputs, side: ReservationSide) -> i32 {
    if !inputs.bar_ready {
        return 0;
    }
    let actual_frame_size = if inputs.frame_enabled {
        inputs.frame_thickness.max(0)
    } else {
        0
    };
    let mut zone = actual_frame_size;
    if inputs.bar_enabled && inputs.bar_position == side && inputs.bar_pinned {
        // Add 8px breathing space on top so maximized windows/tabs don't touch the notch
        let notch_breathing = if side == ReservationSide::Top { 8 } else { 0 };
        zone += inputs.bar_size.max(0) + inputs.bar_outer_margin.max(0) + notch_breathing;
        if inputs.contain_bar && inputs.frame_enabled {
            zone += actual_frame_size;
        }
    }
    if inputs.dock_enabled && inputs.dock_position == side && inputs.dock_pinned {
        zone += inputs.dock_height.max(0);
    }
    zone.max(0)
}

pub fn compute_reservation_zones(inputs: &ReservationInputs) -> ReservationZones {
    ReservationZones {
        top: compute_side_zone(inputs, ReservationSide::Top),
        bottom: compute_side_zone(inputs, ReservationSide::Bottom),
        left: compute_side_zone(inputs, ReservationSide::Left),
        right: compute_side_zone(inputs, ReservationSide::Right),
    }
}

struct EdgeReservationWindow {
    side: ReservationSide,
    window: ApplicationWindow,
    spacer: DrawingArea,
    last_zone: Cell<i32>,
}

impl EdgeReservationWindow {
    fn new(app: &Application, monitor: Option<&gdk::Monitor>, side: ReservationSide) -> Self {
        let window = ApplicationWindow::new(app);
        window.init_layer_shell();
        window.set_monitor(monitor);
        window.set_layer(Layer::Top);
        window.set_keyboard_mode(KeyboardMode::None);
        window.set_namespace(Some(side.namespace()));
        window.set_exclusive_zone(0);
        window.set_resizable(false);
        match side {
            ReservationSide::Top => {
                window.set_anchor(Edge::Top, true);
                window.set_anchor(Edge::Left, true);
                window.set_anchor(Edge::Right, true);
            }
            ReservationSide::Bottom => {
                window.set_anchor(Edge::Bottom, true);
                window.set_anchor(Edge::Left, true);
                window.set_anchor(Edge::Right, true);
            }
            ReservationSide::Left => {
                window.set_anchor(Edge::Left, true);
                window.set_anchor(Edge::Top, true);
                window.set_anchor(Edge::Bottom, true);
            }
            ReservationSide::Right => {
                window.set_anchor(Edge::Right, true);
                window.set_anchor(Edge::Top, true);
                window.set_anchor(Edge::Bottom, true);
            }
        }

        window.connect_realize(|win| {
            if let Some(surface) = win.surface() {
                let empty_region = gtk4::cairo::Region::create();
                surface.set_input_region(Some(&empty_region));
            }
        });

        let spacer = DrawingArea::new();
        spacer.set_can_target(false);
        spacer.set_can_focus(false);
        spacer.set_draw_func(|_, cr, _, _| {
            cr.set_source_rgba(0.0, 0.0, 0.0, 0.0);
            let _ = cr.paint();
        });
        window.set_child(Some(&spacer));
        window.set_visible(false);

        Self {
            side,
            window,
            spacer,
            last_zone: Cell::new(0),
        }
    }

    fn apply_zone(&self, zone: i32) {
        let clamped = zone.max(0);
        if self.last_zone.replace(clamped) == clamped {
            return;
        }
        let dim = clamped.max(1);
        if self.side.is_vertical() {
            self.spacer.set_size_request(dim, 1);
            self.window.set_size_request(dim, 1);
            self.window.set_default_size(dim, 1);
        } else {
            self.spacer.set_size_request(1, dim);
            self.window.set_size_request(1, dim);
            self.window.set_default_size(1, dim);
        }
        // Never unmap/remap a layer-shell window: re-mapping one renders it
        // with an invalid size (gdkshm.c:204 CAIRO_STATUS_INVALID_SIZE ->
        // error surface -> NULL user data -> SIGSEGV). Map once, then hide
        // with opacity 0 and drop the exclusive zone; the empty input region
        // set at realize keeps it click-through while "hidden".
        if !self.window.is_visible() {
            self.window.set_visible(true);
        }
        self.window.set_exclusive_zone(clamped);
        self.window.set_opacity(if clamped > 0 { 1.0 } else { 0.0 });
        self.spacer.queue_draw();
    }
}

pub struct ReservationWindows {
    top: EdgeReservationWindow,
    bottom: EdgeReservationWindow,
    left: EdgeReservationWindow,
    right: EdgeReservationWindow,
    last_inputs: Cell<Option<ReservationInputs>>,
}

impl ReservationWindows {
    pub fn new(app: &Application, monitor: Option<&gdk::Monitor>) -> Self {
        Self {
            top: EdgeReservationWindow::new(app, monitor, ReservationSide::Top),
            bottom: EdgeReservationWindow::new(app, monitor, ReservationSide::Bottom),
            left: EdgeReservationWindow::new(app, monitor, ReservationSide::Left),
            right: EdgeReservationWindow::new(app, monitor, ReservationSide::Right),
            last_inputs: Cell::new(None),
        }
    }

    pub fn sync(&self, inputs: ReservationInputs) {
        if self.last_inputs.get() == Some(inputs) {
            return;
        }
        self.last_inputs.set(Some(inputs));
        let zones = compute_reservation_zones(&inputs);
        self.top.apply_zone(zones.top);
        self.bottom.apply_zone(zones.bottom);
        self.left.apply_zone(zones.left);
        self.right.apply_zone(zones.right);
    }
}

#[cfg(test)]
#[path = "../../../test/surfaces/overlays/reservation/tests.rs"]
mod tests;
