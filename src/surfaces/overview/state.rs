//! Estado del overview: `OverviewShared` (estado compartido
//! mutable) y `OverviewUi` (widgets GTK).

use super::data::WinInfo;
use super::*;

// ── Shared state ───────────────────────────────────────────────────────────

pub(super) struct OverviewShared {
    pub(super) windows: Vec<WinInfo>,
    /// (address, init_x, init_y, width, height) — glow repositioning.
    pub(super) layout: Vec<(String, f64, f64, f64, f64)>,
    /// Sorted matching window addresses.
    pub(super) match_addrs: Vec<String>,
    /// Index into `match_addrs`, −1 when none.
    pub(super) selected_idx: i32,
    pub(super) active_ws: i32,
    pub(super) selected_ws: i32,
    pub(super) monitor_id: i64,
    /// Source workspace of the ongoing drag (−1 when none).
    pub(super) drag_from: i32,
    /// Workspace value under the dragged window (−1 when none).
    pub(super) drag_target: i32,
    pub(super) dragging: bool,
    /// Delegate drawing areas (search-state and thumbnail redraws).
    pub(super) delegate_areas: Vec<DrawingArea>,
    /// Delegate icon pairs `(address, center_icon, corner_icon)` for thumbnail toggle.
    pub(super) delegate_icons: Vec<(String, Image, Option<Image>)>,
    /// Workspace cell drawing areas (drag-hover redraws).
    pub(super) cells: Vec<DrawingArea>,
    /// Active-workspace border indicator (instant redraw on keyboard nav).
    pub(super) indicator: Option<DrawingArea>,
    /// Current grid column count (for Up/Down row stepping).
    pub(super) cols: i32,
    /// Current workspace group (`0` for 1..=10, `1` for 11..=20, etc.).
    pub(super) group: i32,
    /// Live captured window thumbnails keyed by Hyprland window address.
    pub(super) thumbnails: HashMap<String, Pixbuf>,
    /// Targets for the next/periodic live capture pass.
    pub(super) capture_targets: Vec<crate::shell::toplevel_capture::CaptureTarget>,
    /// True while a background Wayland toplevel capture batch is running.
    pub(super) capture_in_flight: bool,
    /// Last compositor signature for the poll refresh.
    pub(super) signature: String,
}

impl Default for OverviewShared {
    fn default() -> Self {
        Self {
            windows: Vec::new(),
            layout: Vec::new(),
            match_addrs: Vec::new(),
            selected_idx: -1,
            active_ws: 1,
            selected_ws: 1,
            monitor_id: 0,
            drag_from: -1,
            drag_target: -1,
            dragging: false,
            delegate_areas: Vec::new(),
            delegate_icons: Vec::new(),
            cells: Vec::new(),
            indicator: None,
            cols: 5,
            group: 0,
            thumbnails: HashMap::new(),
            capture_targets: Vec::new(),
            capture_in_flight: false,
            signature: String::new(),
        }
    }
}

// ── UI state ───────────────────────────────────────────────────────────────

pub(super) struct OverviewUi {
    pub(super) grid: gtk4::Fixed,
    pub(super) glow: DrawingArea,
    pub(super) panel: gtk4::Overlay,
    pub(super) search_wrap: gtk4::Overlay,
    pub(super) counter: Label,
    pub(super) entry: Entry,
    pub(super) shared: Rc<RefCell<OverviewShared>>,
    pub(super) apps: Rc<Vec<crate::shared::app_search::DesktopApp>>,
    pub(super) ipc: Rc<RefCell<Option<HyprIpc>>>,
    pub(super) wallpaper: RefCell<Option<(String, Pixbuf)>>,
}
