//! Normalized multi-compositor abstraction shared across `Hyprland`, `niri`
//! per-compositor config wrappers and shell services bind to) and the Sway
//! variant on top of the existing i3-IPC client.

use crate::shared::hypr_ipc::HyprIpc;
use crate::shared::niri_ipc::NiriIpc;
use crate::shared::sway_ipc::SwayIpc;
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum CompositorKind {
    Hyprland,
    Niri,
    Sway,
    Unknown,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct MonitorInfo {
    pub name: String,
    pub width: i32,
    pub height: i32,
    pub refresh_hz: f64,
    pub scale: f64,
    pub focused: bool,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct WorkspaceInfo {
    pub id: i64,
    pub idx: i64,
    pub name: String,
    pub output: String,
    pub active: bool,
    pub windows: usize,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct WindowInfo {
    pub id: String,
    pub app_id: String,
    pub title: String,
    pub workspace_id: i64,
    pub focused: bool,
}

#[derive(Clone)]
pub enum CompositorClient {
    Hyprland(HyprIpc),
    Niri(NiriIpc),
    Sway(SwayIpc),
}

/// Common backend surface implemented by every supported compositor client.
/// Each variant normalizes its native IPC payload into the shared `*Info`
/// structs, so shell services and the DM-facing wrappers stay
/// compositor-agnostic.
pub trait CompositorBackend {
    fn kind(&self) -> CompositorKind;
    fn monitors(&self) -> Vec<MonitorInfo>;
    fn workspaces(&self) -> Vec<WorkspaceInfo>;
    fn windows(&self) -> Vec<WindowInfo>;
}

impl CompositorBackend for CompositorClient {
    fn kind(&self) -> CompositorKind {
        CompositorClient::kind(self)
    }
    fn monitors(&self) -> Vec<MonitorInfo> {
        CompositorClient::monitors(self)
    }
    fn workspaces(&self) -> Vec<WorkspaceInfo> {
        CompositorClient::workspaces(self)
    }
    fn windows(&self) -> Vec<WindowInfo> {
        CompositorClient::windows(self)
    }
}

impl CompositorClient {
    pub fn detect() -> Option<Self> {
        if let Some(niri) = NiriIpc::new() {
            return Some(Self::Niri(niri));
        }
        if let Some(hypr) = HyprIpc::new() {
            return Some(Self::Hyprland(hypr));
        }
        SwayIpc::new().map(Self::Sway)
    }

    pub fn kind(&self) -> CompositorKind {
        match self {
            Self::Hyprland(_) => CompositorKind::Hyprland,
            Self::Niri(_) => CompositorKind::Niri,
            Self::Sway(_) => CompositorKind::Sway,
        }
    }

    pub fn monitors(&self) -> Vec<MonitorInfo> {
        match self {
            Self::Niri(niri) => niri
                .outputs()
                .into_iter()
                .filter_map(|v| {
                    let name = v.get("name")?.as_str()?.to_string();
                    let logical = v.get("logical")?;
                    Some(MonitorInfo {
                        name,
                        width: logical.get("width").and_then(Value::as_i64).unwrap_or(0) as i32,
                        height: logical.get("height").and_then(Value::as_i64).unwrap_or(0) as i32,
                        refresh_hz: 0.0,
                        scale: logical.get("scale").and_then(Value::as_f64).unwrap_or(1.0),
                        focused: false,
                    })
                })
                .collect(),
            Self::Hyprland(hypr) => hypr
                .query_json("monitors")
                .ok()
                .and_then(|s| serde_json::from_str::<Vec<Value>>(&s).ok())
                .unwrap_or_default()
                .into_iter()
                .filter_map(|v| {
                    Some(MonitorInfo {
                        name: v.get("name")?.as_str()?.to_string(),
                        width: v.get("width").and_then(Value::as_i64).unwrap_or(0) as i32,
                        height: v.get("height").and_then(Value::as_i64).unwrap_or(0) as i32,
                        refresh_hz: v.get("refreshRate").and_then(Value::as_f64).unwrap_or(0.0),
                        scale: v.get("scale").and_then(Value::as_f64).unwrap_or(1.0),
                        focused: v.get("focused").and_then(Value::as_bool).unwrap_or(false),
                    })
                })
                .collect(),
            Self::Sway(sway) => {
                let raw_w = sway.workspaces();
                SwayIpc::normalize_outputs(&sway.outputs(), &raw_w)
                    .into_iter()
                    .filter_map(|v| {
                        Some(MonitorInfo {
                            name: v.get("name")?.as_str()?.to_string(),
                            width: v.get("width").and_then(Value::as_i64).unwrap_or(0) as i32,
                            height: v.get("height").and_then(Value::as_i64).unwrap_or(0) as i32,
                            refresh_hz: 0.0,
                            scale: v.get("scale").and_then(Value::as_f64).unwrap_or(1.0),
                            focused: v.get("focused").and_then(Value::as_bool).unwrap_or(false),
                        })
                    })
                    .collect()
            }
        }
    }

    pub fn workspaces(&self) -> Vec<WorkspaceInfo> {
        match self {
            Self::Niri(niri) => niri
                .workspaces()
                .into_iter()
                .map(|v| {
                    let id = v.get("id").and_then(Value::as_i64).unwrap_or(0);
                    let idx = v.get("idx").and_then(Value::as_i64).unwrap_or(id);
                    let name = v
                        .get("name")
                        .and_then(Value::as_str)
                        .map(str::to_owned)
                        .unwrap_or_else(|| idx.to_string());
                    WorkspaceInfo {
                        id,
                        idx,
                        name,
                        output: v
                            .get("output")
                            .and_then(Value::as_str)
                            .unwrap_or_default()
                            .to_string(),
                        active: v.get("is_active").and_then(Value::as_bool).unwrap_or(false),
                        windows: usize::from(
                            v.get("active_window_id").is_some_and(|w| !w.is_null()),
                        ),
                    }
                })
                .collect(),
            Self::Hyprland(hypr) => hypr
                .query_json("workspaces")
                .ok()
                .and_then(|s| serde_json::from_str::<Vec<Value>>(&s).ok())
                .unwrap_or_default()
                .into_iter()
                .map(|v| {
                    let id = v.get("id").and_then(Value::as_i64).unwrap_or(0);
                    WorkspaceInfo {
                        id,
                        idx: id,
                        name: v
                            .get("name")
                            .and_then(Value::as_str)
                            .unwrap_or_default()
                            .to_string(),
                        output: v
                            .get("monitor")
                            .and_then(Value::as_str)
                            .unwrap_or_default()
                            .to_string(),
                        active: false,
                        windows: v.get("windows").and_then(Value::as_u64).unwrap_or(0) as usize,
                    }
                })
                .collect(),
            Self::Sway(sway) => {
                let raw_w = sway.workspaces();
                let norm_c = sway
                    .tree()
                    .map(|t| SwayIpc::normalize_windows_from_tree(&t, &sway.outputs()))
                    .unwrap_or_default();
                SwayIpc::normalize_workspaces(&raw_w, &norm_c)
                    .into_iter()
                    .map(|v| {
                        let id = v.get("id").and_then(Value::as_i64).unwrap_or(0);
                        let active = raw_w.iter().any(|w| {
                            w.get("num").and_then(Value::as_i64) == Some(id)
                                && w.get("focused").and_then(Value::as_bool).unwrap_or(false)
                        });
                        WorkspaceInfo {
                            id,
                            idx: id,
                            name: v
                                .get("name")
                                .and_then(Value::as_str)
                                .unwrap_or_default()
                                .to_string(),
                            output: v
                                .get("monitor")
                                .and_then(Value::as_str)
                                .unwrap_or_default()
                                .to_string(),
                            active,
                            windows: v.get("windows").and_then(Value::as_u64).unwrap_or(0) as usize,
                        }
                    })
                    .collect()
            }
        }
    }

    pub fn windows(&self) -> Vec<WindowInfo> {
        match self {
            Self::Niri(niri) => niri
                .windows()
                .into_iter()
                .map(|v| WindowInfo {
                    id: v
                        .get("id")
                        .and_then(Value::as_u64)
                        .map(|id| id.to_string())
                        .unwrap_or_default(),
                    app_id: v
                        .get("app_id")
                        .and_then(Value::as_str)
                        .unwrap_or_default()
                        .to_string(),
                    title: v
                        .get("title")
                        .and_then(Value::as_str)
                        .unwrap_or_default()
                        .to_string(),
                    workspace_id: v.get("workspace_id").and_then(Value::as_i64).unwrap_or(0),
                    focused: v
                        .get("is_focused")
                        .and_then(Value::as_bool)
                        .unwrap_or(false),
                })
                .collect(),
            Self::Hyprland(hypr) => hypr
                .query_json("clients")
                .ok()
                .and_then(|s| serde_json::from_str::<Vec<Value>>(&s).ok())
                .unwrap_or_default()
                .into_iter()
                .map(|v| WindowInfo {
                    id: v
                        .get("address")
                        .and_then(Value::as_str)
                        .unwrap_or_default()
                        .to_string(),
                    app_id: v
                        .get("class")
                        .and_then(Value::as_str)
                        .unwrap_or_default()
                        .to_string(),
                    title: v
                        .get("title")
                        .and_then(Value::as_str)
                        .unwrap_or_default()
                        .to_string(),
                    workspace_id: v
                        .get("workspace")
                        .and_then(|w| w.get("id"))
                        .and_then(Value::as_i64)
                        .unwrap_or(0),
                    focused: false,
                })
                .collect(),
            Self::Sway(sway) => sway
                .tree()
                .map(|t| SwayIpc::normalize_windows_from_tree(&t, &sway.outputs()))
                .unwrap_or_default()
                .into_iter()
                .map(|v| WindowInfo {
                    id: v
                        .get("address")
                        .and_then(Value::as_str)
                        .unwrap_or_default()
                        .to_string(),
                    app_id: v
                        .get("class")
                        .and_then(Value::as_str)
                        .unwrap_or_default()
                        .to_string(),
                    title: v
                        .get("title")
                        .and_then(Value::as_str)
                        .unwrap_or_default()
                        .to_string(),
                    workspace_id: v
                        .get("workspace")
                        .and_then(|w| w.get("id"))
                        .and_then(Value::as_i64)
                        .unwrap_or(0),
                    focused: v.get("focused").and_then(Value::as_bool).unwrap_or(false),
                })
                .collect(),
        }
    }
}

pub fn detect_compositor_kind() -> CompositorKind {
    if std::env::var_os("NIRI_SOCKET").is_some() {
        CompositorKind::Niri
    } else if std::env::var_os("HYPRLAND_INSTANCE_SIGNATURE").is_some() {
        CompositorKind::Hyprland
    } else if std::env::var_os("SWAYSOCK").is_some() {
        CompositorKind::Sway
    } else {
        CompositorKind::Unknown
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compositor_kind_roundtrip() {
        let k = CompositorKind::Niri;
        let json = serde_json::to_string(&k).unwrap_or_default();
        assert_eq!(json, "\"Niri\"");
        let parsed: Option<CompositorKind> = serde_json::from_str(&json).ok();
        assert_eq!(parsed, Some(CompositorKind::Niri));
    }

    #[test]
    fn sway_kind_serializes() {
        let json = serde_json::to_string(&CompositorKind::Sway).unwrap_or_default();
        assert_eq!(json, "\"Sway\"");
        let parsed: CompositorKind =
            serde_json::from_str("\"Sway\"").unwrap_or(CompositorKind::Unknown);
        assert_eq!(parsed, CompositorKind::Sway);
    }
}
