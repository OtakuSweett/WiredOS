//! Brazos IPC del dominio compositor: brazos `compositor.*` (estado/dispatch/eval/apply/keybinds de Hyprland).
//! `daemon_main.rs`; el bucle de lectura y el control de flujo viven allí.

use std::os::unix::net::UnixStream;

use super::ArmOutcome;
use crate::*;

pub(super) fn dispatch(
    stream: &mut UnixStream,
    id: i64,
    method: &str,
    params: &serde_json::Value,
    context: &ClientContext,
) -> Option<ArmOutcome> {
    let hypr = context.hypr.clone();
    let subscribers = context.subscribers.clone();
    match method {
        "compositor.state" => {
            if let Some(h) = hypr.as_ref() {
                let mons: serde_json::Value = h
                    .query_json("monitors")
                    .ok()
                    .and_then(|s| serde_json::from_str(&s).ok())
                    .unwrap_or(serde_json::json!([]));
                let wss: serde_json::Value = h
                    .query_json("workspaces")
                    .ok()
                    .and_then(|s| serde_json::from_str(&s).ok())
                    .unwrap_or(serde_json::json!([]));
                let wins: serde_json::Value = h
                    .query_json("clients")
                    .ok()
                    .and_then(|s| serde_json::from_str(&s).ok())
                    .unwrap_or(serde_json::json!([]));

                let resp = serde_json::json!({
                    "id": id,
                    "result": {
                        "monitors": mons,
                        "workspaces": wss,
                        "windows": wins,
                        "overview_open": false
                    }
                });
                let _ = stream.write_all(format!("{}\n", resp).as_bytes());
            } else if let Some(niri) = crate::shared::niri_ipc::NiriIpc::new() {
                let raw_o = niri.outputs();
                let raw_w = niri.workspaces();
                let raw_c = niri.windows();
                let resp = serde_json::json!({
                    "id": id,
                    "result": {
                        "monitors": crate::shared::niri_ipc::NiriIpc::normalize_outputs(&raw_o, &raw_w),
                        "workspaces": crate::shared::niri_ipc::NiriIpc::normalize_workspaces(&raw_w, &raw_c),
                        "windows": crate::shared::niri_ipc::NiriIpc::normalize_windows(&raw_c, &raw_w, &raw_o),
                        "overview_open": false
                    }
                });
                let _ = stream.write_all(format!("{}\n", resp).as_bytes());
            } else if let Some(sway) = crate::shared::sway_ipc::SwayIpc::new() {
                let (norm_o, norm_w, norm_c, _, _) = sway.snapshot();
                let resp = serde_json::json!({
                    "id": id,
                    "result": {
                        "monitors": norm_o,
                        "workspaces": norm_w,
                        "windows": norm_c,
                        "overview_open": false
                    }
                });
                let _ = stream.write_all(format!("{}\n", resp).as_bytes());
            } else {
                let resp = serde_json::json!({
                    "id": id,
                    "result": {
                        "monitors": [],
                        "workspaces": [],
                        "windows": [],
                        "overview_open": false
                    }
                });
                let _ = stream.write_all(format!("{}\n", resp).as_bytes());
            }
            Some(ArmOutcome::Done)
        }
        "compositor.dispatch" => {
            let mut stdout_resp = String::new();
            if let Some(args_arr) = params.get("args").and_then(|v| v.as_array()) {
                let full_cmd: Vec<String> = args_arr
                    .iter()
                    .filter_map(|v| v.as_str().map(|s| s.to_string()))
                    .collect();

                if full_cmd.len() >= 2 && full_cmd[0] == "system" && full_cmd[1] == "get-compositor"
                {
                    stdout_resp = format!("{}\n", detect_compositor_name());
                } else if full_cmd.len() >= 2 && full_cmd[0] == "layout" && full_cmd[1] == "list" {
                    let is_niri = std::env::var_os("NIRI_SOCKET").is_some();
                    let available: &[&str] = if is_niri {
                        &["scrolling"]
                    } else {
                        &["dwindle", "master", "scrolling", "monocle"]
                    };
                    let active_from_ipc = hypr
                        .as_ref()
                        .as_ref()
                        .and_then(|h| h.query_json("getoption general:layout").ok())
                        .and_then(|raw| serde_json::from_str::<serde_json::Value>(&raw).ok())
                        .and_then(|v| v.get("str").and_then(|s| s.as_str()).map(str::to_owned));
                    let active_from_state = state::get().ok().and_then(|doc| {
                        doc.get("compositorLayout")
                            .and_then(|v| v.as_str())
                            .map(str::to_owned)
                    });
                    let candidate = active_from_ipc
                        .or(active_from_state)
                        .unwrap_or_else(|| available[0].to_owned());
                    let active = if available.contains(&candidate.as_str()) {
                        candidate
                    } else {
                        available[0].to_owned()
                    };
                    let items: Vec<serde_json::Value> = available
                        .iter()
                        .map(|name| {
                            serde_json::json!({
                                "name": name,
                                "current": *name == active
                            })
                        })
                        .collect();
                    let payload = serde_json::json!({
                        "items": items,
                        "active": active,
                        "compositor": if is_niri { "niri" } else { "hyprland" }
                    });
                    stdout_resp = payload.to_string();
                } else if full_cmd.len() >= 3 && full_cmd[0] == "layout" && full_cmd[1] == "set" {
                    let target = &full_cmd[2];
                    if matches!(
                        target.as_str(),
                        "dwindle" | "master" | "scrolling" | "monocle"
                    ) {
                        let _ = state::set(
                            "compositorLayout",
                            serde_json::Value::String(target.clone()),
                        );
                        if let Some(h) = hypr.as_ref() {
                            let _ = h.dispatch(&format!("keyword general:layout {target}"));
                        }
                        stdout_resp = "ok\n".to_string();
                    } else {
                        stdout_resp = "error: invalid layout\n".to_string();
                    }
                } else if full_cmd.len() >= 2
                    && full_cmd[0] == "overview"
                    && full_cmd[1] == "toggle"
                {
                    if let Some(niri) = crate::shared::niri_ipc::NiriIpc::new() {
                        let _ = niri.toggle_overview();
                    } else {
                        notify_shell_ipc("overview");
                        broadcast_daemon_event(
                            &subscribers,
                            "ui.toggle",
                            serde_json::json!("overview"),
                        );
                    }
                    stdout_resp = "ok\n".to_string();
                } else if full_cmd.len() >= 3 && full_cmd[0] == "system" && full_cmd[1] == "execute"
                {
                    // `AxctlService.dispatch("system execute <cmd>")`
                    // native compositor IPC (Hyprland `exec` or Niri `Spawn`).
                    let script = full_cmd[2..].join(" ");
                    if let Some(h) = hypr.as_ref() {
                        let _ = h.dispatch(&format!("exec {script}"));
                    } else if let Some(niri) = crate::shared::niri_ipc::NiriIpc::new() {
                        let _ = niri.action(serde_json::json!({
                            "Spawn": { "command": ["sh", "-c", script] }
                        }));
                    }
                    stdout_resp = "ok\n".to_string();
                } else if let Some(hypr_cmd) = resolve_compositor_dispatch(&full_cmd) {
                    if let Some(h) = hypr.as_ref() {
                        let _ = h.dispatch(&hypr_cmd);
                    } else if let Some(niri) = crate::shared::niri_ipc::NiriIpc::new()
                        && let Some(idx_str) = hypr_cmd.strip_prefix("workspace ")
                        && let Ok(idx) = idx_str.trim().parse::<u8>()
                    {
                        let _ = niri.focus_workspace_idx(idx);
                    }
                    stdout_resp = "ok\n".to_string();
                } else {
                    let cmd_str = full_cmd.join(" ");
                    if let Some(h) = hypr.as_ref() {
                        let _ = h.dispatch(&cmd_str);
                    }
                    stdout_resp = "ok\n".to_string();
                }
            }
            let resp = serde_json::json!({
                "id": id,
                "result": {
                    "exit_code": 0,
                    "stdout": stdout_resp,
                    "stderr": ""
                }
            });
            let _ = stream.write_all(format!("{}\n", resp).as_bytes());
            Some(ArmOutcome::Done)
        }
        "compositor.eval" => {
            let expr = params
                .get("expression")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            let (success, output) = if expr.is_empty() {
                (false, "missing expression".to_string())
            } else if let Some(h) = hypr.as_ref() {
                match h.eval(expr) {
                    Ok(out) => (true, out),
                    Err(err) => (false, err.to_string()),
                }
            } else {
                (false, "Hyprland IPC unavailable".to_string())
            };
            let resp = serde_json::json!({
                "id": id,
                "result": { "success": success, "output": output }
            });
            let _ = stream.write_all(format!("{}\n", resp).as_bytes());
            Some(ArmOutcome::Done)
        }
        "compositor.apply" => {
            let gm = GAMEMODE_ACTIVE.load(std::sync::atomic::Ordering::Relaxed);
            let layout = params
                .get("layout")
                .and_then(|v| v.as_str())
                .map(str::to_owned)
                .or_else(|| current_compositor_layout(hypr.as_ref().as_ref()));
            if compositor_toml::has_user_compositor_or_keybind_config() {
                let input = compositor_toml::gather_input_from_disk(layout.as_deref(), gm);
                let toml = compositor_toml::render_axctl_toml(&input);
                let _ = compositor_toml::write_axctl_toml_atomic(
                    &compositor_toml::axctl_toml_path(),
                    &toml,
                );
            }
            let resp = if gm {
                serde_json::json!({ "id": id, "result": { "applied": false, "gamemode": true } })
            } else {
                let lua = hypr_ipc::build_compositor_config_lua_from_disk(layout.as_deref());
                let applied = hypr.as_ref().as_ref().is_some_and(|h| h.eval(&lua).is_ok());
                serde_json::json!({ "id": id, "result": { "applied": applied } })
            };
            let _ = stream.write_all(format!("{}\n", resp).as_bytes());
            Some(ArmOutcome::Done)
        }
        "compositor.write" => {
            let gm = GAMEMODE_ACTIVE.load(std::sync::atomic::Ordering::Relaxed);
            let input = if params.get("compositor").is_some() {
                params.clone()
            } else {
                let layout = params
                    .get("layout")
                    .and_then(|v| v.as_str())
                    .map(str::to_owned)
                    .or_else(|| current_compositor_layout(hypr.as_ref().as_ref()));
                compositor_toml::gather_input_from_disk(layout.as_deref(), gm)
            };
            let toml = compositor_toml::render_axctl_toml(&input);
            let path = compositor_toml::axctl_toml_path();
            let ok = compositor_toml::write_axctl_toml_atomic(&path, &toml)
                .or_else(|_| {
                    compositor_toml::write_axctl_toml_atomic(
                        &path,
                        compositor_toml::FALLBACK_AXCTL_TOML,
                    )
                })
                .is_ok();
            let resp = serde_json::json!({
                "id": id,
                "result": { "success": ok, "path": path }
            });
            let _ = stream.write_all(format!("{}\n", resp).as_bytes());
            Some(ArmOutcome::Done)
        }
        "compositor.animations" => {
            let animations = hypr
                .as_ref()
                .as_ref()
                .and_then(|h| h.query_json("animations").ok())
                .and_then(|raw| serde_json::from_str::<serde_json::Value>(&raw).ok())
                .unwrap_or_else(|| serde_json::json!([]));
            let resp = serde_json::json!({ "id": id, "result": animations });
            let _ = stream.write_all(format!("{}\n", resp).as_bytes());
            Some(ArmOutcome::Done)
        }
        "compositor.keybinds.batch" => {
            let resp =
                match serde_json::from_value::<keybinds::KeybindsBatchPayload>(params.clone()) {
                    Ok(batch) => {
                        let stmts = keybinds::build_keybinds_lua_statements(&batch);
                        let applied = hypr.as_ref().as_ref().is_some_and(|h| {
                            !stmts.is_empty() && h.eval(&stmts.join("\n")).is_ok()
                        });
                        serde_json::json!({
                            "id": id,
                            "result": {
                                "applied": applied,
                                "unbinds": batch.unbinds.len(),
                                "binds": batch.binds.len(),
                            }
                        })
                    }
                    Err(err) => serde_json::json!({ "id": id, "error": err.to_string() }),
                };
            let _ = stream.write_all(format!("{}\n", resp).as_bytes());
            Some(ArmOutcome::Done)
        }
        "compositor.keybinds.apply" => {
            let kb_path = keybinds::keybinds_config_path();
            let resp = if let Some(cfg) = fs::read_to_string(&kb_path)
                .ok()
                .and_then(|raw| serde_json::from_str::<serde_json::Value>(&raw).ok())
            {
                let layout = params
                    .get("layout")
                    .and_then(|v| v.as_str())
                    .map(str::to_owned)
                    .or_else(|| current_compositor_layout(hypr.as_ref().as_ref()))
                    .unwrap_or_default();
                let mut prev_guard = PREVIOUS_KEYBINDS.lock().ok();
                let prev_ref = prev_guard.as_ref().and_then(|g| g.as_ref());
                let (batch, next_snap) = keybinds::build_keybinds_batch(&cfg, &layout, prev_ref);
                if let Some(ref mut g) = prev_guard {
                    **g = Some(next_snap);
                }
                let stmts = keybinds::build_keybinds_lua_statements(&batch);
                let applied = hypr
                    .as_ref()
                    .as_ref()
                    .is_some_and(|h| !stmts.is_empty() && h.eval(&stmts.join("\n")).is_ok());
                serde_json::json!({
                    "id": id,
                    "result": {
                        "applied": applied,
                        "unbinds": batch.unbinds.len(),
                        "binds": batch.binds.len(),
                    }
                })
            } else {
                serde_json::json!({
                    "id": id,
                    "result": { "applied": false, "skipped": "no keybinds.json" }
                })
            };
            let _ = stream.write_all(format!("{}\n", resp).as_bytes());
            Some(ArmOutcome::Done)
        }
        _ => None,
    }
}
