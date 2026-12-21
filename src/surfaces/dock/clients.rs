//! Clientes Hyprland: parseo, filtrado de regex ignoradas y merge con
//! los items fijados.

use super::*;

impl DockSurface {
    pub(super) fn query_hypr_state(
        ipc: &Option<HyprIpc>,
        connector: Option<&str>,
    ) -> (Vec<RunningClient>, Option<String>, bool, bool) {
        let Some(ipc_conn) = ipc else {
            if let Some(niri) = crate::shared::niri_ipc::NiriIpc::new() {
                let raw_o = niri.outputs();
                let raw_w = niri.workspaces();
                let raw_c = niri.windows();
                let norm_o = crate::shared::niri_ipc::NiriIpc::normalize_outputs(&raw_o, &raw_w);
                let norm_c =
                    crate::shared::niri_ipc::NiriIpc::normalize_windows(&raw_c, &raw_w, &raw_o);
                let clients = Self::parse_running_clients(&norm_c);
                let active_addr = raw_c
                    .iter()
                    .find(|w| {
                        w.get("is_focused")
                            .and_then(serde_json::Value::as_bool)
                            .unwrap_or(false)
                    })
                    .and_then(|w| w.get("id").and_then(serde_json::Value::as_u64))
                    .map(|id| format!("niri:{id}"));
                let active_ws_id = norm_o
                    .iter()
                    .find(|m| match connector {
                        Some(conn) if !conn.is_empty() => {
                            m.get("name").and_then(serde_json::Value::as_str) == Some(conn)
                        }
                        _ => m
                            .get("focused")
                            .and_then(serde_json::Value::as_bool)
                            .unwrap_or(false),
                    })
                    .and_then(|m| m.get("activeWorkspace").and_then(|w| w.get("id")))
                    .and_then(serde_json::Value::as_i64);
                let has_windows = active_ws_id
                    .map(|ws| clients.iter().any(|c| c.workspace_id == ws))
                    .unwrap_or(!clients.is_empty());
                return (clients, active_addr, has_windows, false);
            }
            if let Some(sway) = crate::shared::sway_ipc::SwayIpc::new() {
                let (norm_o, _, norm_c, active_addr, _) = sway.snapshot();
                let clients = Self::parse_running_clients(&norm_c);
                let active_ws_id = norm_o
                    .iter()
                    .find(|m| match connector {
                        Some(conn) if !conn.is_empty() => {
                            m.get("name").and_then(serde_json::Value::as_str) == Some(conn)
                        }
                        _ => m
                            .get("focused")
                            .and_then(serde_json::Value::as_bool)
                            .unwrap_or(false),
                    })
                    .and_then(|m| m.get("activeWorkspace").and_then(|w| w.get("id")))
                    .and_then(serde_json::Value::as_i64);
                let has_windows = active_ws_id
                    .map(|ws| clients.iter().any(|c| c.workspace_id == ws))
                    .unwrap_or(!clients.is_empty());
                return (clients, active_addr, has_windows, false);
            }
            return (Vec::new(), None, false, false);
        };

        let mut target_monitor_id: Option<i64> = None;
        let mut active_ws_id: Option<i64> = None;
        if let Ok(mons) = ipc_conn.query_monitors() {
            let chosen = mons.iter().find(|m| match connector {
                Some(conn) if !conn.is_empty() => {
                    m.get("name").and_then(serde_json::Value::as_str) == Some(conn)
                }
                _ => m
                    .get("focused")
                    .and_then(serde_json::Value::as_bool)
                    .unwrap_or(false),
            });
            if let Some(m) = chosen.or_else(|| mons.first()) {
                target_monitor_id = m.get("id").and_then(serde_json::Value::as_i64);
                active_ws_id = m
                    .get("activeWorkspace")
                    .and_then(|w| w.get("id"))
                    .and_then(serde_json::Value::as_i64);
            }
        }

        let active_addr = ipc_conn
            .query_json("activewindow")
            .ok()
            .and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok())
            .and_then(|v| {
                v.get("address")
                    .and_then(|a| a.as_str())
                    .map(|s| s.to_string())
            });

        let mut clients = Vec::new();
        if let Ok(clients_json) = ipc_conn.query_json("clients")
            && let Ok(arr) = serde_json::from_str::<Vec<serde_json::Value>>(&clients_json)
        {
            clients = Self::parse_running_clients(&arr);
        }

        let (has_windows, active_window_fullscreen) = match (active_ws_id, target_monitor_id) {
            (Some(ws_id), Some(mon_id)) => {
                let on_ws: Vec<&RunningClient> =
                    clients.iter().filter(|c| c.workspace_id == ws_id).collect();
                let has_win = !on_ws.is_empty();
                let fs = on_ws.iter().any(|c| c.fullscreen && c.monitor_id == mon_id);
                (has_win, fs)
            }
            _ => (!clients.is_empty(), clients.iter().any(|c| c.fullscreen)),
        };

        (clients, active_addr, has_windows, active_window_fullscreen)
    }

    pub(crate) fn parse_running_clients(arr: &[serde_json::Value]) -> Vec<RunningClient> {
        let mut clients = Vec::new();
        for c in arr {
            let class = c
                .get("class")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let initial_class = c
                .get("initialClass")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let title = c
                .get("title")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let address = c
                .get("address")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let workspace_id = c
                .get("workspace")
                .and_then(|w| w.get("id"))
                .and_then(serde_json::Value::as_i64)
                .unwrap_or(-1);
            let monitor_id = c
                .get("monitor")
                .and_then(serde_json::Value::as_i64)
                .unwrap_or(-1);
            let fullscreen = c
                .get("fullscreen")
                .map(|v| {
                    v.as_bool()
                        .unwrap_or_else(|| v.as_i64().is_some_and(|n| n != 0))
                })
                .unwrap_or(false);
            if (!class.is_empty() || !initial_class.is_empty()) && !address.is_empty() {
                clients.push(RunningClient {
                    class,
                    initial_class,
                    title,
                    address,
                    workspace_id,
                    monitor_id,
                    fullscreen,
                });
            }
        }
        clients
    }

    pub(crate) fn filter_ignored_clients(
        clients: Vec<RunningClient>,
        patterns: &[String],
    ) -> Vec<RunningClient> {
        if patterns.is_empty() {
            return clients;
        }
        clients
            .into_iter()
            .filter(|c| {
                !patterns
                    .iter()
                    .any(|pat| regex_matches(pat, &c.class) || regex_matches(pat, &c.initial_class))
            })
            .collect()
    }

    fn resolve_icon_for_class(desktop_apps: &[DesktopApp], raw_class: &str) -> String {
        crate::surfaces::resolve_gtk_icon_for_class(desktop_apps, raw_class)
    }

    pub(crate) fn merge_items(
        pinned: &[DockItem],
        desktop_apps: &[DesktopApp],
        clients: &[RunningClient],
        active_addr: Option<&str>,
    ) -> Vec<DockItem> {
        let mut pinned_items = Vec::with_capacity(pinned.len());
        let mut matched_clients = vec![false; clients.len()];
        let mut has_explicit_separator = false;

        for p in pinned {
            let mut item = p.clone();
            if item.id == "SEPARATOR" {
                has_explicit_separator = true;
                pinned_items.push(item);
                continue;
            }
            let needle = p.class_match.to_lowercase();
            let mut addrs = Vec::new();
            let mut focused = false;

            if !needle.is_empty() && needle != "__overview__" {
                for (idx, c) in clients.iter().enumerate() {
                    let cls = c.class.to_lowercase();
                    let init_cls = c.initial_class.to_lowercase();
                    if cls.contains(&needle) || init_cls.contains(&needle) {
                        matched_clients[idx] = true;
                        addrs.push(c.address.clone());
                        if active_addr == Some(c.address.as_str()) {
                            focused = true;
                        }
                    }
                }
            }

            item.is_running = !addrs.is_empty();
            item.is_focused = focused;
            item.window_addresses = addrs;
            pinned_items.push(item);
        }

        let mut unpinned_items: Vec<DockItem> = Vec::new();
        let mut by_class: HashSet<String> = HashSet::new();
        for (idx, c) in clients.iter().enumerate() {
            if matched_clients[idx] {
                continue;
            }
            let raw_class = if !c.class.is_empty() {
                &c.class
            } else {
                &c.initial_class
            };
            let norm = raw_class.to_lowercase();
            let is_active = active_addr == Some(c.address.as_str());
            if !by_class.insert(norm.clone()) {
                if let Some(existing) = unpinned_items.iter_mut().find(|it| it.class_match == norm)
                {
                    existing.window_addresses.push(c.address.clone());
                    if is_active {
                        existing.is_focused = true;
                    }
                }
                continue;
            }

            // appToplevel?.appId` — prefer the desktop-entry name via the same
            // heuristic lookup, fall back to the raw class (appId).
            let display_name = match Self::heuristic_lookup_desktop_app(desktop_apps, raw_class) {
                Some(app) if !app.name.is_empty() => app.name.clone(),
                _ => raw_class.to_string(),
            };

            unpinned_items.push(DockItem {
                id: norm.clone(),
                name: display_name,
                icon_name: Self::resolve_icon_for_class(desktop_apps, raw_class),
                exec_cmd: norm.clone(),
                class_match: norm,
                is_pinned: false,
                is_running: true,
                is_focused: is_active,
                window_addresses: vec![c.address.clone()],
            });
        }

        let mut items = Vec::with_capacity(pinned_items.len() + unpinned_items.len() + 1);
        let has_real_pinned = pinned_items.iter().any(|p| p.id != "SEPARATOR");
        items.extend(pinned_items);
        if !has_explicit_separator && has_real_pinned && !unpinned_items.is_empty() {
            items.push(DockItem {
                id: "SEPARATOR".into(),
                name: String::new(),
                icon_name: String::new(),
                exec_cmd: String::new(),
                class_match: "separator".into(),
                is_pinned: false,
                is_running: false,
                is_focused: false,
                window_addresses: Vec::new(),
            });
        }
        items.extend(unpinned_items);
        items
    }

    pub(crate) fn launch_item(app_id: &str, cmd: &str, app_name: &str) {
        crate::surfaces::launch_desktop_app_async(app_id, cmd, app_name, false);
    }
}
