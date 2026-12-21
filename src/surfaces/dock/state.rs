//! Estado mutable del dock: `PinAnimState` (animación del pin) y
//! `DockState` (ventana, geometría, configs e IPC).

use super::*;

#[derive(Clone, Copy)]
pub(super) struct PinAnimState {
    pub(super) progress: f64, // 0.0 = unpinned (45deg, overBackground), 1.0 = pinned (0deg, overPrimary)
    pub(super) from: f64,
    pub(super) target: f64,
    pub(super) start_us: i64,
    pub(super) active: bool,
}

pub(super) struct DockState {
    pub(super) window: gtk4::ApplicationWindow,
    pub(super) revealer: Revealer,
    pub(super) dock_holder: Box,
    pub(super) hover_strip: Box,
    pub(super) bg_area: DrawingArea,
    pub(super) outline_area: DrawingArea,
    pub(super) content_holder: Box,
    pub(super) content_box: Box,
    pub(super) pin_button: RefCell<Option<Button>>,
    pub(super) pin_anim: Rc<RefCell<PinAnimState>>,
    pub(super) connector: Option<String>,
    pub(super) config: RefCell<DockVisualConfig>,
    pub(super) pinned: Cell<bool>,
    pub(super) hovered: Cell<bool>,
    pub(super) has_windows: Cell<bool>,
    pub(super) active_window_fullscreen: Cell<bool>,
    pub(super) revealed: Cell<bool>,
    pub(super) pinned_apps: RefCell<Vec<DockItem>>,
    pub(super) desktop_apps: RefCell<Vec<DesktopApp>>,
    pub(super) current_items: RefCell<Vec<DockItem>>,
    pub(super) last_layout_key: RefCell<Option<DockLayoutKey>>,
    pub(super) focus_cycle: RefCell<std::collections::HashMap<String, usize>>,
    pub(super) on_overview: RefCell<Option<Rc<dyn Fn()>>>,
    pub(super) ipc: Option<HyprIpc>,
}
