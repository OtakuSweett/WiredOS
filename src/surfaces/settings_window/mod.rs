//! Standalone floating window (900×650, title "WiredOS Settings") hosting the
//! `SettingsTab` content with a 16px margin (≡ `Loader anchors.margins: 16`).
//! Open/close is driven by `GlobalShortcuts.toggleSettings()` (≡ the dashboard
//! The placement timer mirrors `placementTimer` (100ms, ≤20 attempts): it
//! moves/focuses the window client onto the target workspace via
//! `movetoworkspacesilent` + `focuswindow` (≡ `placeOnTargetWorkspace`).

use crate::shell::global_states::GlobalStatesCoordinator;
use gtk4::glib;
use gtk4::prelude::*;
use gtk4::{Application, ApplicationWindow, Box, Orientation};
use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};
use std::time::Duration;

mod css;
use css::ensure_settings_css;
pub use css::refresh_settings_css;

/// `settingsWindowVisible`: container opacity 0 + icon srItem primary).
type VisibilityCb = Rc<dyn Fn(bool)>;

thread_local! {
    static SETTINGS_APP: RefCell<Option<Application>> = const { RefCell::new(None) };
    static SETTINGS_WINDOW: RefCell<Option<Rc<SettingsWindowSurface>>> = const { RefCell::new(None) };
    static SETTINGS_DESTROY_TIMER: RefCell<Option<glib::SourceId>> = const { RefCell::new(None) };
    static SETTINGS_VISIBILITY_CB: RefCell<Option<VisibilityCb>> = const { RefCell::new(None) };
}

pub fn install_app(app: Application) {
    SETTINGS_APP.with(|slot| *slot.borrow_mut() = Some(app));
}

pub fn install(surface: Rc<SettingsWindowSurface>) {
    SETTINGS_WINDOW.with(|slot| *slot.borrow_mut() = Some(surface));
}

fn cancel_destroy_timer() {
    SETTINGS_DESTROY_TIMER.with(|slot| {
        if let Some(id) = slot.borrow_mut().take() {
            id.remove();
        }
    });
}

fn schedule_destroy_after_idle() {
    cancel_destroy_timer();
    SETTINGS_DESTROY_TIMER.with(|slot| {
        let id = glib::timeout_add_local_once(Duration::from_secs(20), || {
            SETTINGS_DESTROY_TIMER.with(|t| *t.borrow_mut() = None);
            let should_destroy = SETTINGS_WINDOW.with(|w| {
                w.borrow()
                    .as_ref()
                    .is_some_and(|s| !s.visible.get() && !s.window.is_visible())
            });
            if should_destroy {
                SETTINGS_WINDOW.with(|w| {
                    if let Some(s) = w.borrow_mut().take() {
                        s.window.destroy();
                    }
                });
                // SAFETY: returns freed GTK widget heap pages to the OS.
                unsafe {
                    libc::malloc_trim(0);
                }
            }
        });
        *slot.borrow_mut() = Some(id);
    });
}

/// Registers the single settings-visibility observer (the dashboard gear).
pub fn set_visibility_observer(cb: VisibilityCb) {
    SETTINGS_VISIBILITY_CB.with(|slot| *slot.borrow_mut() = Some(cb));
}

fn notify_visibility(visible: bool) {
    SETTINGS_VISIBILITY_CB.with(|slot| {
        if let Some(cb) = slot.borrow().as_ref() {
            cb(visible);
        }
    });
}

/// ≡ `GlobalShortcuts.toggleSettings()` — entry point shared by the dashboard
/// `dashboard-controls`).
pub fn toggle() {
    cancel_destroy_timer();
    let existing = SETTINGS_WINDOW.with(|slot| slot.borrow().clone());
    let surface = if let Some(s) = existing {
        s
    } else {
        let Some(app) = SETTINGS_APP.with(|slot| slot.borrow().clone()) else {
            return;
        };
        let created = SettingsWindowSurface::new(&app);
        install(Rc::clone(&created));
        created
    };
    surface.toggle();
}

/// ≡ `toggleSettings` target resolution (:131-132): focused monitor screen
/// name + `activeWorkspace.id` (0 when unresolved; the placement tick then
/// focusedWorkspace?.id || 0` fallback chain).
fn parse_target(monitor: Option<&serde_json::Value>) -> (String, i32) {
    let screen_name = monitor
        .and_then(|m| m.get("name").and_then(|v| v.as_str()).map(str::to_owned))
        .unwrap_or_default();
    let workspace_id = monitor
        .and_then(|m| {
            m.get("activeWorkspace")
                .and_then(|w| w.get("id"))
                .and_then(|v| v.as_i64())
        })
        .map(|id| id as i32)
        .unwrap_or(0);
    (screen_name, workspace_id)
}

pub struct SettingsWindowSurface {
    window: ApplicationWindow,
    /// ≡ `GlobalStates.settingsWindowVisible`.
    visible: Cell<bool>,
    /// ≡ `GlobalStates.settingsTargetWorkspaceId`.
    target_workspace: Cell<i32>,
    /// ≡ `placementTimer.attempts`.
    attempts: Cell<u32>,
    /// Guards against stale placement chains after a close/reopen cycle.
    generation: Cell<u32>,
    /// Self weak ref for the placement timer chain.
    me: RefCell<Option<Weak<SettingsWindowSurface>>>,
}

impl SettingsWindowSurface {
    pub fn new(app: &Application) -> Rc<Self> {
        ensure_settings_css();

        let window = ApplicationWindow::builder()
            .application(app)
            .title("WiredOS Settings")
            .build();
        // `set_size_request` pins the FLOOR: a content minimum taller/wider
        // the floating window past 900×650.
        window.set_default_size(900, 650);
        window.set_size_request(900, 650);
        window.set_hide_on_close(true);
        window.add_css_class("wiredos-settings-window");

        // StyledRect with a 16px margin and hosts SettingsTab.
        let root = Box::new(Orientation::Vertical, 0);
        root.set_margin_start(16);
        root.set_margin_end(16);
        root.set_margin_top(16);
        root.set_margin_bottom(16);
        let tab = crate::surfaces::settings::build_settings_tab(
            crate::surfaces::dashboard::build_audio_mixer_section,
        );
        tab.set_vexpand(true);
        root.append(&tab);
        window.set_child(Some(&root));

        let surface = Rc::new(Self {
            window: window.clone(),
            visible: Cell::new(false),
            target_workspace: Cell::new(0),
            attempts: Cell::new(0),
            generation: Cell::new(0),
            me: RefCell::new(None),
        });
        *surface.me.borrow_mut() = Some(Rc::downgrade(&surface));

        // so subsequent open -> close cycles keep all handlers intact.
        let weak = Rc::downgrade(&surface);
        window.connect_close_request(move |_| {
            if let Some(st) = weak.upgrade() {
                st.close();
            }
            glib::Propagation::Stop
        });

        let keys = gtk4::EventControllerKey::new();
        let weak_k = Rc::downgrade(&surface);
        keys.connect_key_pressed(move |_, key, _, _| {
            if key == gtk4::gdk::Key::Escape {
                if let Some(st) = weak_k.upgrade() {
                    st.close();
                }
                return glib::Propagation::Stop;
            }
            glib::Propagation::Proceed
        });
        window.add_controller(keys);

        surface
    }

    pub fn close(&self) {
        self.generation.set(self.generation.get().wrapping_add(1));
        self.window.set_visible(false);
        self.sync_hidden();
        // SAFETY: reclaim freed temporary pages immediately; destroy tree after 20s idle.
        unsafe {
            libc::malloc_trim(0);
        }
        schedule_destroy_after_idle();
    }

    /// ≡ `GlobalShortcuts.toggleSettings()` (:127-140). The gear path calls
    /// this without a screen name, so the target monitor is the focused one
    /// and no `focusmonitor` dispatch is needed (≡ `targetMonitor.id !==
    /// focusedMonitor.id` false).
    pub fn toggle(&self) {
        if self.visible.get() || self.window.is_visible() {
            // block (target resolution + setActiveModule("")) is skipped.
            self.close();
            return;
        }
        // willOpen = true: resolve the target from the focused monitor.
        let monitor = crate::shared::hypr_ipc::HyprIpc::new()
            .and_then(|ipc| ipc.focused_monitor().ok().flatten());
        let (screen_name, workspace_id) = parse_target(monitor.as_ref());
        {
            let coordinator = GlobalStatesCoordinator::shared();
            let mut state = coordinator.state().borrow_mut();
            state.settings_target_workspace_id = workspace_id;
            state.settings_target_screen_name = screen_name;
            state.settings_window_visible = true;
        }
        self.target_workspace.set(workspace_id);
        self.attempts.set(0);
        self.generation.set(self.generation.get() + 1);

        self.window.present();
        self.visible.set(true);
        notify_visibility(true);

        // ≡ `Qt.callLater(() => Visibilities.setActiveModule(""))` — opening
        // the standalone settings window clears the active bar module.
        crate::surfaces::effects::morph::request_close();

        // hidden, placed, or after 20 attempts.
        self.schedule_placement(self.generation.get());
    }

    fn schedule_placement(&self, generation: u32) {
        let weak = self.me.borrow().clone();
        glib::timeout_add_local_once(Duration::from_millis(100), move || {
            let Some(st) = weak.as_ref().and_then(|w| w.upgrade()) else {
                return;
            };
            // A newer open() (or a close) invalidates this chain.
            if st.generation.get() != generation {
                return;
            }
            // placementTimer.onTriggered: attempts++ then stop when hidden,
            // placed, or attempts >= 20.
            st.attempts.set(st.attempts.get() + 1);
            if !st.window.is_visible() {
                st.sync_hidden();
                return;
            }
            if st.place_on_target_workspace() || st.attempts.get() >= 20 {
                return;
            }
            st.schedule_placement(generation);
        });
    }

    /// ≡ `placeOnTargetWorkspace()` (:46-63): find the window client by title,
    /// move it to the target workspace when needed, focus it, and report
    fn place_on_target_workspace(&self) -> bool {
        let mut target = self.target_workspace.get();
        if target == 0 {
            // Live fallback chain (settingsTargetWorkspaceId unset).
            let monitor = crate::shared::hypr_ipc::HyprIpc::new()
                .and_then(|ipc| ipc.focused_monitor().ok().flatten());
            target = parse_target(monitor.as_ref()).1;
            self.target_workspace.set(target);
        }
        if target == 0 {
            return false;
        }
        let Some(ipc) = crate::shared::hypr_ipc::HyprIpc::new() else {
            return false;
        };
        let Ok(clients) = ipc.query_clients() else {
            return false;
        };
        let Some(client) = clients
            .iter()
            .find(|c| c.get("title").and_then(|v| v.as_str()) == Some("WiredOS Settings"))
        else {
            return false;
        };
        let Some(address) = client.get("address").and_then(|v| v.as_str()) else {
            return false;
        };
        let ws_id = client
            .get("workspace")
            .and_then(|w| w.get("id"))
            .and_then(|v| v.as_i64())
            .unwrap_or(-1);
        if ws_id != i64::from(target) {
            let _ = ipc.dispatch(&format!(
                "movetoworkspacesilent {target}, address:{address}"
            ));
        }
        let _ = ipc.dispatch(&format!("focuswindow address:{address}"));
        true
    }

    /// Keeps `settingsWindowVisible` consistent when the window disappears
    /// without an explicit toggle-close.
    fn sync_hidden(&self) {
        self.visible.set(false);
        notify_visibility(false);
        let coordinator = GlobalStatesCoordinator::shared();
        let mut state = coordinator.state().borrow_mut();
        state.settings_window_visible = false;
    }
}

#[cfg(test)]
#[path = "../../../test/surfaces/settings_window/tests.rs"]
mod tests;
