//! Helpers de arranque/wiring del shell: snapshot de workspace no
//! bloqueante, sincronización de reservas por monitor, seek MPRIS y
//! opciones de frame/corners leídas de la configuración.

use super::config;
use crate::services;
use crate::shared::hypr_ipc;
use crate::shared::hypr_ipc::HyprIpc;
use crate::surfaces;
use crate::surfaces::{BarSurface, DockSurface, ReservationWindows};
use std::rc::Rc;

pub(crate) struct WorkspaceSnapshot {
    pub(crate) compositor: hypr_ipc::CompositorData,
    pub(crate) active_title: String,
    pub(crate) fullscreen: bool,
    pub(crate) fullscreen_monitors: std::collections::HashSet<String>,
    pub(crate) running_classes: Vec<String>,
    pub(crate) dock_clients: Vec<surfaces::dock::RunningClient>,
    pub(crate) active_window_address: Option<String>,
    pub(crate) compositor_layout: String,
}

pub(crate) fn fetch_workspace_snapshot(ipc: &Option<HyprIpc>) -> WorkspaceSnapshot {
    let mut active_title = String::new();
    let mut fullscreen = false;
    let mut fullscreen_monitors = std::collections::HashSet::new();
    let mut running_classes = Vec::new();
    let mut dock_clients = Vec::new();
    let mut active_window_address = None;
    let mut compositor_layout = String::new();
    let mut monitors_json = Vec::new();
    let mut workspaces_json = Vec::new();
    let mut clients_json = Vec::new();
    let mut compositor = hypr_ipc::CompositorData::default();
    if let Some(ipc_conn) = ipc {
        if let Ok(mons) = ipc_conn.query_monitors() {
            monitors_json = mons;
        }
        if let Ok(ws_list) = ipc_conn.query_workspaces() {
            workspaces_json = ws_list;
        }
        if let Ok(win_json) = ipc_conn.query_json("activewindow")
            && let Ok(val) = serde_json::from_str::<serde_json::Value>(&win_json)
        {
            if let Some(t) = val.get("title").and_then(|v| v.as_str()) {
                active_title = t.to_string();
            }
            active_window_address = val
                .get("address")
                .and_then(|v| v.as_str())
                .map(str::to_owned);
            fullscreen = val
                .get("fullscreen")
                .map(hypr_ipc::parse_fullscreen_flag)
                .unwrap_or(false);
        }
        if let Ok(clients) = ipc_conn.query_clients() {
            clients_json = clients;
            dock_clients = surfaces::dock::DockSurface::parse_running_clients(&clients_json);
            for c in &clients_json {
                if let Some(class) = c.get("class").and_then(|cl| cl.as_str()) {
                    running_classes.push(class.to_string());
                }
            }
        }
        compositor =
            hypr_ipc::CompositorData::from_json(&monitors_json, &workspaces_json, &clients_json);
        fullscreen_monitors = compositor.fullscreen_monitors();
        if let Ok(opt_json) = ipc_conn.query_json("getoption general:layout")
            && let Ok(val) = serde_json::from_str::<serde_json::Value>(&opt_json)
            && let Some(s) = val.get("str").and_then(|v| v.as_str())
        {
            compositor_layout = s.to_string();
        }
    } else if let Some(niri) = crate::shared::niri_ipc::NiriIpc::new() {
        let raw_o = niri.outputs();
        let raw_w = niri.workspaces();
        let raw_c = niri.windows();
        monitors_json = crate::shared::niri_ipc::NiriIpc::normalize_outputs(&raw_o, &raw_w);
        workspaces_json = crate::shared::niri_ipc::NiriIpc::normalize_workspaces(&raw_w, &raw_c);
        clients_json = crate::shared::niri_ipc::NiriIpc::normalize_windows(&raw_c, &raw_w, &raw_o);
        dock_clients = surfaces::dock::DockSurface::parse_running_clients(&clients_json);
        for c in &clients_json {
            if let Some(class) = c.get("class").and_then(|cl| cl.as_str()) {
                running_classes.push(class.to_string());
            }
        }
        if let Some(focused_win) = raw_c.iter().find(|w| {
            w.get("is_focused")
                .and_then(serde_json::Value::as_bool)
                .unwrap_or(false)
        }) {
            if let Some(t) = focused_win.get("title").and_then(|v| v.as_str()) {
                active_title = t.to_string();
            }
            active_window_address = focused_win
                .get("id")
                .and_then(serde_json::Value::as_u64)
                .map(|id| format!("niri:{id}"));
        }
        compositor =
            hypr_ipc::CompositorData::from_json(&monitors_json, &workspaces_json, &clients_json);
        fullscreen_monitors = compositor.fullscreen_monitors();
        compositor_layout = "scrolling".to_string();
    } else if let Some(sway) = crate::shared::sway_ipc::SwayIpc::new() {
        let (norm_o, norm_w, norm_c, addr, title) = sway.snapshot();
        monitors_json = norm_o;
        workspaces_json = norm_w;
        clients_json = norm_c;
        active_window_address = addr;
        active_title = title;
        dock_clients = surfaces::dock::DockSurface::parse_running_clients(&clients_json);
        for c in &clients_json {
            if let Some(class) = c.get("class").and_then(|cl| cl.as_str()) {
                running_classes.push(class.to_string());
            }
        }
        compositor =
            hypr_ipc::CompositorData::from_json(&monitors_json, &workspaces_json, &clients_json);
        fullscreen_monitors = compositor.fullscreen_monitors();
        compositor_layout = "dwindle".to_string();
    }
    WorkspaceSnapshot {
        compositor,
        active_title,
        fullscreen,
        fullscreen_monitors,
        running_classes,
        dock_clients,
        active_window_address,
        compositor_layout,
    }
}

pub(crate) fn sync_monitor_reservations(
    bars: &[Rc<BarSurface>],
    docks: &[Rc<DockSurface>],
    reservations: &[Rc<ReservationWindows>],
) {
    for (idx, res) in reservations.iter().enumerate() {
        let (Some(bar), Some(dock)) = (bars.get(idx), docks.get(idx)) else {
            continue;
        };
        let (
            bar_enabled,
            bar_position,
            bar_pinned,
            bar_size,
            bar_outer_margin,
            contain_bar,
            frame_enabled,
            frame_thickness,
        ) = bar.reservation_inputs_part();
        let (dock_enabled, dock_position, dock_pinned, dock_height) =
            dock.reservation_inputs_part();
        res.sync(surfaces::overlays::reservation::ReservationInputs {
            bar_ready: true,
            bar_enabled,
            bar_position,
            bar_pinned,
            bar_size,
            bar_outer_margin,
            contain_bar,
            dock_enabled,
            dock_position,
            dock_pinned,
            dock_height,
            frame_enabled,
            frame_thickness,
        });
    }
}

/// the active MPRIS player by `±mediaSeekStepMs`, clamped to `[0, length]`.
/// (ReferenceError → the case is dead there); the intended step is 5s, used
/// here. `MprisService::seek` applies the `can_seek` guard and clamps to the
/// clamp — stricter, documented deviation).
pub(crate) fn ipc_media_seek(dir: i64) {
    const SEEK_STEP_US: i64 = 5_000_000;
    let track = services::MprisService::get_current_track();
    if track.can_seek {
        services::MprisService::seek(track.position_us + dir * SEEK_STEP_US);
    }
}

pub(crate) fn load_frame_options() -> surfaces::overlays::corners::FrameOptions {
    use surfaces::overlays::corners::FrameSide;
    let bar_position = config::WiredConfig::qml_module_string("bar", "position", "top");
    let notch_position = config::WiredConfig::qml_module_string("notch", "position", "top");
    let user_dock_position = config::WiredConfig::qml_module_string("dock", "position", "bottom");
    let eff_dock_position = surfaces::dock::DockVisualConfig::effective_position(
        &user_dock_position,
        &bar_position,
        &notch_position,
    );
    let roundness = config::WiredConfig::qml_theme_integer("roundness", 16);
    let radius_p4 = if roundness > 0 { roundness + 4 } else { 0 } as f64;
    surfaces::overlays::corners::FrameOptions {
        radius: radius_p4,
        show_corners: config::WiredConfig::qml_theme_bool("enableCorners", true),
        frame_enabled: config::WiredConfig::qml_module_bool("bar", "frameEnabled", false),
        frame_thickness: config::WiredConfig::qml_module_integer("bar", "frameThickness", 6)
            .clamp(0, 40) as f64,
        contain_bar: config::WiredConfig::qml_module_bool("bar", "containBar", false),
        bar_side: FrameSide::from_config(Some(&bar_position), FrameSide::Top),
        dock_side: FrameSide::from_config(Some(&eff_dock_position), FrameSide::Bottom),
        notch_side: FrameSide::from_config(Some(&notch_position), FrameSide::Top),
        bar_size: 46.0,
    }
}
