use std::collections::{HashMap, HashSet};
use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};

#[derive(Clone)]
pub struct HyprIpc {
    pub cmd_socket_path: PathBuf,
    pub event_socket_path: PathBuf,
}

impl HyprIpc {
    pub fn new() -> Option<Self> {
        let xdg = std::env::var("XDG_RUNTIME_DIR").unwrap_or_else(|_| {
            let uid = unsafe { libc::getuid() };
            format!("/run/user/{}", uid)
        });
        let hypr_root = PathBuf::from(&xdg).join("hypr");

        // 1) Firma del entorno (contexto Hyprland/autostart): comportamiento
        //    histórico, sin cambios.
        if let Ok(sig) = std::env::var("HYPRLAND_INSTANCE_SIGNATURE") {
            let dir = hypr_root.join(&sig);
            let cmd_socket_path = dir.join(".socket.sock");
            if cmd_socket_path.exists() {
                return Some(Self {
                    cmd_socket_path,
                    event_socket_path: dir.join(".socket2.sock"),
                });
            }
        }

        // 2) Autodescubrimiento (contexto systemd: el entorno de Hyprland no
        //    existe). Elige el directorio de sesión con socket activo y mtime
        //    más reciente: sobrevive reinicios de Hyprland sin relanzar nada.
        let cmd_socket_path = discover_session_socket(&hypr_root)?;
        let event_socket_path = cmd_socket_path.with_file_name(".socket2.sock");
        Some(Self {
            cmd_socket_path,
            event_socket_path,
        })
    }

    pub fn keyword(&self, key: &str, value: &str) -> std::io::Result<String> {
        let mut stream = self.connect_with_timeout()?;
        let full_cmd = format!("keyword {key} {value}");
        stream.write_all(full_cmd.as_bytes())?;
        let _ = stream.shutdown(std::net::Shutdown::Write);
        let mut resp = String::new();
        stream.read_to_string(&mut resp)?;
        Ok(resp)
    }

    pub fn dispatch(&self, command: &str) -> std::io::Result<String> {
        self.eval(&build_dispatch_lua(command)?)
    }

    fn connect_with_timeout(&self) -> std::io::Result<UnixStream> {
        let stream = UnixStream::connect(&self.cmd_socket_path)?;
        let timeout = Some(std::time::Duration::from_millis(250));
        let _ = stream.set_read_timeout(timeout);
        let _ = stream.set_write_timeout(timeout);
        Ok(stream)
    }

    pub fn eval(&self, lua_code: &str) -> std::io::Result<String> {
        let mut stream = self.connect_with_timeout()?;
        let full_cmd = format!("eval {}", lua_code);
        stream.write_all(full_cmd.as_bytes())?;
        let _ = stream.shutdown(std::net::Shutdown::Write);
        let mut response = String::new();
        let _ = stream.read_to_string(&mut response);
        Ok(response)
    }

    /// Toggle monitor DPMS power. Hyprland ≥0.55 evaluates dispatchers as Lua:
    /// the legacy `dispatch dpms off` string fails to parse (`')' expected`),
    /// and `hl.dsp.custom` does not exist. The documented form is
    /// `hl.dispatch(hl.dsp.dpms({action = ...}))`. No monitor selector is
    /// passed on purpose: a selector that matches no active monitor silently
    /// widens the action to every monitor (hyprwm/Hyprland#16471). Errors are
    /// propagated instead of failing silently like the old implementation.
    pub fn set_dpms(&self, on: bool) -> std::io::Result<()> {
        let action = if on { "on" } else { "off" };
        let res = self.eval(&format!(
            "return hl.dispatch(hl.dsp.dpms({{action = \"{action}\"}}))"
        ))?;
        let out = res.trim();
        if out == "ok" || out.is_empty() {
            return Ok(());
        }
        Err(std::io::Error::other(format!(
            "hyprland dpms {action} failed: {out}"
        )))
    }

    pub fn query_json(&self, command: &str) -> std::io::Result<String> {
        let mut stream = self.connect_with_timeout()?;
        let full_cmd = if command.starts_with("j/") {
            command.to_string()
        } else {
            format!("j/{}", command)
        };
        stream.write_all(full_cmd.as_bytes())?;
        let _ = stream.shutdown(std::net::Shutdown::Write);
        let mut response = String::new();
        let _ = stream.read_to_string(&mut response);
        Ok(response)
    }

    /// Read monitor state from Hyprland's native IPC socket. This is the same
    /// query used by `hyprctl -j monitors`, without starting a helper process.
    pub fn query_monitors(&self) -> std::io::Result<Vec<serde_json::Value>> {
        let response = self.query_json("monitors")?;
        serde_json::from_str(&response)
            .map_err(|error| std::io::Error::new(std::io::ErrorKind::InvalidData, error))
    }

    pub fn query_workspaces(&self) -> std::io::Result<Vec<serde_json::Value>> {
        let response = self.query_json("workspaces")?;
        serde_json::from_str(&response)
            .map_err(|error| std::io::Error::new(std::io::ErrorKind::InvalidData, error))
    }

    pub fn query_clients(&self) -> std::io::Result<Vec<serde_json::Value>> {
        let response = self.query_json("clients")?;
        serde_json::from_str(&response)
            .map_err(|error| std::io::Error::new(std::io::ErrorKind::InvalidData, error))
    }

    pub fn focused_monitor(&self) -> std::io::Result<Option<serde_json::Value>> {
        Ok(self.query_monitors()?.into_iter().find(|monitor| {
            monitor
                .get("focused")
                .and_then(serde_json::Value::as_bool)
                .unwrap_or(false)
        }))
    }

    pub fn parse_cursor_pos(raw: &str) -> Option<(i32, i32)> {
        let trimmed = raw.trim();
        if let Ok(data) = serde_json::from_str::<serde_json::Value>(trimmed)
            && let (Some(x), Some(y)) = (
                data.get("x").and_then(serde_json::Value::as_f64),
                data.get("y").and_then(serde_json::Value::as_f64),
            )
        {
            return Some((x.round() as i32, y.round() as i32));
        }
        let mut parts = trimmed.split(',');
        let x = parts.next()?.trim().parse::<i32>().ok()?;
        let y = parts.next()?.trim().parse::<i32>().ok()?;
        Some((x, y))
    }

    pub fn query_cursor_pos(&self) -> Option<(i32, i32)> {
        self.query_json("cursorpos")
            .ok()
            .and_then(|raw| Self::parse_cursor_pos(&raw))
    }

    pub fn listen_events<F>(&self, callback: F) -> std::io::Result<()>
    where
        F: Fn(&str) + Send + 'static,
    {
        let stream = UnixStream::connect(&self.event_socket_path)?;
        let reader = BufReader::new(stream);
        for line in reader.lines().map_while(Result::ok) {
            callback(&line);
        }
        Ok(())
    }
}

/// Autodescubre el socket de comando de la sesión Hyprland activa: dentro de
/// `hypr_root` (`$XDG_RUNTIME_DIR/hypr`) elige el directorio con
/// `.socket.sock` existente y mtime más reciente. Cubre el arranque bajo
/// systemd (sin `HYPRLAND_INSTANCE_SIGNATURE` en el entorno) y los reinicios
/// de Hyprland. Devuelve el path del socket cmd.
fn discover_session_socket(hypr_root: &Path) -> Option<PathBuf> {
    let entries = std::fs::read_dir(hypr_root).ok()?;
    let mut best: Option<(std::time::SystemTime, PathBuf)> = None;
    for entry in entries.flatten() {
        let cmd_socket_path = entry.path().join(".socket.sock");
        if !cmd_socket_path.is_file() {
            continue;
        }
        let mtime = entry
            .metadata()
            .and_then(|m| m.modified())
            .unwrap_or(std::time::SystemTime::UNIX_EPOCH);
        if best
            .as_ref()
            .is_none_or(|(best_mtime, _)| mtime > *best_mtime)
        {
            best = Some((mtime, cmd_socket_path));
        }
    }
    best.map(|(_, cmd_socket_path)| cmd_socket_path)
}

pub fn lua_string(value: &str) -> std::io::Result<String> {
    let mut escaped = String::with_capacity(value.len() + 2);
    escaped.push('"');
    for ch in value.chars() {
        match ch {
            '"' => escaped.push_str("\\\""),
            '\\' => escaped.push_str("\\\\"),
            '\n' => escaped.push_str("\\n"),
            '\r' => escaped.push_str("\\r"),
            '\t' => escaped.push_str("\\t"),
            c if c.is_control() => {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::InvalidInput,
                    "control characters are not valid in a Hyprland selector",
                ));
            }
            c => escaped.push(c),
        }
    }
    escaped.push('"');
    Ok(escaped)
}

fn invalid_dispatch() -> std::io::Error {
    std::io::Error::new(
        std::io::ErrorKind::InvalidInput,
        "unsupported Hyprland dispatch",
    )
}

fn build_dispatch_lua(command: &str) -> std::io::Result<String> {
    let mut parts = command.split_whitespace();
    let op = parts.next().ok_or_else(invalid_dispatch)?;
    let rest = parts.collect::<Vec<_>>();
    let one = || {
        rest.first()
            .copied()
            .filter(|_| rest.len() == 1)
            .ok_or_else(invalid_dispatch)
    };
    let window_table = |selector: &str| -> std::io::Result<String> {
        Ok(format!("window = {}", lua_string(selector)?))
    };

    match op {
        "workspace" => Ok(format!(
            "return hl.dispatch(hl.dsp.focus({{ workspace = {} }}))",
            lua_string(&rest.join(" "))?
        )),
        "togglespecialworkspace" => {
            if rest.is_empty() {
                Ok("return hl.dispatch(hl.dsp.workspace.toggle_special(\"\"))".to_string())
            } else {
                let name = one()?.strip_prefix("special:").unwrap_or(one()?);
                Ok(format!(
                    "return hl.dispatch(hl.dsp.workspace.toggle_special({}))",
                    lua_string(name)?
                ))
            }
        }
        "focusmonitor" => Ok(format!(
            "return hl.dispatch(hl.dsp.focus({{ monitor = {} }}))",
            lua_string(&rest.join(" "))?
        )),
        "focuswindow" => Ok(format!(
            "return hl.dispatch(hl.dsp.focus({{ window = {} }}))",
            lua_string(&rest.join(" "))?
        )),
        "sendshortcut" => send_shortcut_lua(&rest.join(" ")),
        "togglefloating" | "setfloating" => {
            let args = if rest.is_empty() || rest == ["active"] {
                String::new()
            } else {
                format!("{}, ", window_table(&rest.join(" "))?)
            };
            let action = if op == "togglefloating" {
                "toggle"
            } else {
                "set"
            };
            Ok(format!(
                "return hl.dispatch(hl.dsp.window.float({{{}action = \"{}\"}}))",
                args, action
            ))
        }
        "centerwindow" => {
            let args = if rest.is_empty() || rest == ["active"] {
                String::new()
            } else {
                format!("{{ {} }}", window_table(&rest.join(" "))?)
            };
            Ok(format!(
                "return hl.dispatch(hl.dsp.window.center({}))",
                args
            ))
        }
        "resizewindowpixel" | "movewindowpixel" => {
            let exact = rest.first() == Some(&"exact");
            let mut coordinate_text = rest.as_slice();
            if exact {
                coordinate_text = &coordinate_text[1..];
            }
            let coordinate_text = coordinate_text.join(" ");
            let (coordinate_text, selector) = match coordinate_text.split_once(',') {
                Some((coordinates, selector)) => (coordinates.trim(), Some(selector.trim())),
                None => (coordinate_text.trim(), None),
            };
            let coordinates = coordinate_text.split_whitespace().collect::<Vec<_>>();
            if coordinates.len() != 2 {
                return Err(invalid_dispatch());
            }
            let x = coordinates[0]
                .parse::<i32>()
                .map_err(|_| invalid_dispatch())?;
            let y = coordinates[1]
                .parse::<i32>()
                .map_err(|_| invalid_dispatch())?;
            if op == "resizewindowpixel" && (x <= 0 || y <= 0) {
                return Err(invalid_dispatch());
            }
            let window = selector
                .map(window_table)
                .transpose()?
                .map(|field| format!("{}, ", field))
                .unwrap_or_default();
            let relative = if exact { "false" } else { "true" };
            let dispatcher = if op == "resizewindowpixel" {
                "resize"
            } else {
                "move"
            };
            Ok(format!(
                "return hl.dispatch(hl.dsp.window.{}({{{}x = {}, y = {}, relative = {}}}))",
                dispatcher, window, x, y, relative
            ))
        }
        "closewindow" | "killactive" => {
            let args = if rest.is_empty() {
                String::new()
            } else {
                format!("{{ {} }}", window_table(&rest.join(" "))?)
            };
            Ok(format!("return hl.dispatch(hl.dsp.window.close({}))", args))
        }
        "moveworkspacetomonitor" => match rest.as_slice() {
            [monitor] => Ok(format!(
                "return hl.dispatch(hl.dsp.workspace.move({{ monitor = {} }}))",
                lua_string(monitor)?
            )),
            [workspace, monitor] => Ok(format!(
                "return hl.dispatch(hl.dsp.workspace.move({{ workspace = {}, monitor = {} }}))",
                lua_string(workspace)?,
                lua_string(monitor)?
            )),
            _ => Err(invalid_dispatch()),
        },
        "dispatch" if rest.as_slice() == ["layoutmsg", "orientationcycle"] => {
            Ok("return hl.dispatch(hl.dsp.layout(\"orientationcycle\"))".into())
        }
        "keyword" if rest.as_slice() == ["general:layout", "dwindle"] => {
            Ok("return hl.config({ general = { layout = \"dwindle\" } })".into())
        }
        "keyword" if rest.as_slice() == ["general:layout", "master"] => {
            Ok("return hl.config({ general = { layout = \"master\" } })".into())
        }
        "keyword" if rest.as_slice() == ["general:layout", "scrolling"] => {
            Ok("return hl.config({ general = { layout = \"scrolling\" } })".into())
        }
        "keyword" if rest.as_slice() == ["general:layout", "monocle"] => {
            Ok("return hl.config({ general = { layout = \"monocle\" } })".into())
        }
        "exit" => Ok("return hl.dispatch(hl.dsp.exit())".into()),
        _ => Err(invalid_dispatch()),
    }
}

fn send_shortcut_lua(args: &str) -> std::io::Result<String> {
    let mut args = args.split_whitespace();
    let mods = args.next().unwrap_or("");
    let key = args.next().unwrap_or("");
    let valid = |value: &str| {
        value
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '_' | '-'))
    };
    if key.is_empty() || !valid(mods) || !valid(key) {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "invalid shortcut",
        ));
    }
    Ok(format!(
        "return hl.dispatch(hl.dsp.send_shortcut({{ mods = \"{}\", key = \"{}\" }}))",
        mods, key
    ))
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CompositorMonitor {
    pub id: i64,
    pub name: String,
    pub width: i32,
    pub height: i32,
    pub active_workspace_id: i32,
    pub active_workspace_name: String,
    pub active_workspace_special: bool,
    pub special_workspace_id: i32,
    pub special_workspace_name: String,
    pub focused: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CompositorWorkspace {
    pub id: i32,
    pub name: String,
    pub monitor: String,
    pub monitor_id: i64,
    pub windows: i32,
}

/// Hyprland reports `fullscreen` as an integer mode: `0` = none, `1` =
/// maximized, `2` = true fullscreen. Only mode 2 covers the monitor (and must
/// hide shell chrome); mode 1 must NOT be conflated with it — the old
/// `n != 0` parse hid the chrome on plain maximize and produced nondeterministic
/// transition state. Boolean sources (niri) pass through unchanged.
pub fn parse_fullscreen_flag(v: &serde_json::Value) -> bool {
    if let Some(b) = v.as_bool() {
        return b;
    }
    v.as_i64().is_some_and(|n| n == 2)
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CompositorClient {
    pub address: String,
    pub class: String,
    pub title: String,
    pub workspace_id: i32,
    pub workspace_name: String,
    pub monitor: i64,
    pub at: [i32; 2],
    pub size: [i32; 2],
    pub focus_history_id: i64,
    pub fullscreen: bool,
    pub floating: bool,
}

#[derive(Clone, Debug, Default)]
pub struct CompositorData {
    pub monitors: Vec<CompositorMonitor>,
    pub workspaces: Vec<CompositorWorkspace>,
    pub window_list: Vec<CompositorClient>,
    pub addresses: Vec<String>,
    pub window_by_address: HashMap<String, CompositorClient>,
    pub workspace_occupation: HashSet<i32>,
    pub workspace_windows: HashMap<i32, Vec<CompositorClient>>,
}

impl CompositorData {
    pub fn from_json(
        monitors_json: &[serde_json::Value],
        workspaces_json: &[serde_json::Value],
        clients_json: &[serde_json::Value],
    ) -> Self {
        let monitors: Vec<CompositorMonitor> = monitors_json
            .iter()
            .filter_map(|m| {
                let name = m.get("name")?.as_str()?.to_owned();
                let id = m.get("id").and_then(|v| v.as_i64()).unwrap_or(0);
                let raw_width = m.get("width").and_then(|v| v.as_i64()).unwrap_or(1920) as i32;
                let raw_height = m.get("height").and_then(|v| v.as_i64()).unwrap_or(1080) as i32;
                let transform = m.get("transform").and_then(|v| v.as_i64()).unwrap_or(0);
                let (width, height) = if matches!(transform, 1 | 3 | 5 | 7) {
                    (raw_height, raw_width)
                } else {
                    (raw_width, raw_height)
                };
                let active_workspace_id = m
                    .get("activeWorkspace")
                    .and_then(|w| w.get("id"))
                    .and_then(|i| i.as_i64())
                    .unwrap_or(1) as i32;
                let active_workspace_name = m
                    .get("activeWorkspace")
                    .and_then(|w| w.get("name"))
                    .and_then(|s| s.as_str())
                    .unwrap_or("")
                    .to_owned();
                let active_workspace_special = m
                    .get("activeWorkspace")
                    .and_then(|w| w.get("special"))
                    .and_then(|b| b.as_bool())
                    .unwrap_or(false)
                    || active_workspace_id < 0;
                let special_workspace_id = m
                    .get("specialWorkspace")
                    .and_then(|w| w.get("id"))
                    .and_then(|i| i.as_i64())
                    .unwrap_or(0) as i32;
                let special_workspace_name = m
                    .get("specialWorkspace")
                    .and_then(|w| w.get("name"))
                    .and_then(|s| s.as_str())
                    .unwrap_or("")
                    .to_owned();
                let focused = m.get("focused").and_then(|v| v.as_bool()).unwrap_or(false);
                Some(CompositorMonitor {
                    id,
                    name,
                    width,
                    height,
                    active_workspace_id,
                    active_workspace_name,
                    active_workspace_special,
                    special_workspace_id,
                    special_workspace_name,
                    focused,
                })
            })
            .collect();

        let workspaces: Vec<CompositorWorkspace> = workspaces_json
            .iter()
            .filter_map(|w| {
                let id = w.get("id").and_then(|v| v.as_i64())? as i32;
                Some(CompositorWorkspace {
                    id,
                    name: w
                        .get("name")
                        .and_then(|s| s.as_str())
                        .unwrap_or("")
                        .to_owned(),
                    monitor: w
                        .get("monitor")
                        .and_then(|s| s.as_str())
                        .unwrap_or("")
                        .to_owned(),
                    monitor_id: w.get("monitorID").and_then(|v| v.as_i64()).unwrap_or(0),
                    windows: w.get("windows").and_then(|v| v.as_i64()).unwrap_or(0) as i32,
                })
            })
            .collect();

        let mut window_list = Vec::with_capacity(clients_json.len());
        let mut addresses = Vec::with_capacity(clients_json.len());
        let mut window_by_address = HashMap::new();

        for c in clients_json {
            let address = c
                .get("address")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_owned();
            let class = c
                .get("class")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_owned();
            let title = c
                .get("title")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_owned();
            let workspace_id = c
                .get("workspace")
                .and_then(|w| w.get("id"))
                .and_then(|i| i.as_i64())
                .unwrap_or(0) as i32;
            let workspace_name = c
                .get("workspace")
                .and_then(|w| w.get("name"))
                .and_then(|s| s.as_str())
                .unwrap_or("")
                .to_owned();
            let monitor = c.get("monitor").and_then(|v| v.as_i64()).unwrap_or(-1);
            let at = [
                c.get("at")
                    .and_then(|a| a.get(0))
                    .and_then(|v| v.as_i64())
                    .unwrap_or(0) as i32,
                c.get("at")
                    .and_then(|a| a.get(1))
                    .and_then(|v| v.as_i64())
                    .unwrap_or(0) as i32,
            ];
            let size = [
                c.get("size")
                    .and_then(|a| a.get(0))
                    .and_then(|v| v.as_i64())
                    .unwrap_or(0) as i32,
                c.get("size")
                    .and_then(|a| a.get(1))
                    .and_then(|v| v.as_i64())
                    .unwrap_or(0) as i32,
            ];
            let focus_history_id = c
                .get("focusHistoryID")
                .and_then(|v| v.as_i64())
                .unwrap_or(i64::MAX);
            let fullscreen = c
                .get("fullscreen")
                .map(parse_fullscreen_flag)
                .unwrap_or(false);
            let floating = c.get("floating").and_then(|v| v.as_bool()).unwrap_or(false);

            let client = CompositorClient {
                address: address.clone(),
                class,
                title,
                workspace_id,
                workspace_name,
                monitor,
                at,
                size,
                focus_history_id,
                fullscreen,
                floating,
            };
            if !address.is_empty() {
                addresses.push(address.clone());
                window_by_address.insert(address, client.clone());
            }
            window_list.push(client);
        }

        // 1. Authoritative occupation from `workspaces` (ws.id > 0 && ws.windows > 0)
        // 2. Merged with live `windowList` clients
        let mut workspace_occupation = HashSet::new();
        for ws in &workspaces {
            if ws.id > 0 && ws.windows > 0 {
                workspace_occupation.insert(ws.id);
            }
        }
        let mut workspace_windows: HashMap<i32, Vec<CompositorClient>> = HashMap::new();
        for win in &window_list {
            if win.workspace_id > 0 {
                workspace_occupation.insert(win.workspace_id);
                workspace_windows
                    .entry(win.workspace_id)
                    .or_default()
                    .push(win.clone());
            }
        }

        Self {
            monitors,
            workspaces,
            window_list,
            addresses,
            window_by_address,
            workspace_occupation,
            workspace_windows,
        }
    }

    pub fn monitor_has_fullscreen(&self, monitor_name: &str) -> bool {
        let Some(mon) = self.monitors.iter().find(|m| m.name == monitor_name) else {
            return false;
        };
        let ws_id = mon.active_workspace_id;
        self.window_list
            .iter()
            .any(|w| w.monitor == mon.id && w.fullscreen && w.workspace_id == ws_id)
    }

    pub fn monitor_has_windows(&self, monitor_name: &str) -> bool {
        let Some(mon) = self.monitors.iter().find(|m| m.name == monitor_name) else {
            return false;
        };
        let ws_id = mon.active_workspace_id;
        self.window_list.iter().any(|w| w.workspace_id == ws_id)
    }

    pub fn is_monitor_focused(&self, monitor_name: &str) -> bool {
        self.monitors
            .iter()
            .find(|m| m.name == monitor_name)
            .is_some_and(|m| m.focused)
    }

    pub fn active_window_title_for_monitor(
        &self,
        monitor_name: &str,
        focused_addr: Option<&str>,
    ) -> String {
        let Some(mon) = self.monitors.iter().find(|m| m.name == monitor_name) else {
            return String::new();
        };
        let ws_id = mon.active_workspace_id;
        let mut candidates: Vec<&CompositorClient> = self
            .window_list
            .iter()
            .filter(|w| w.workspace_id == ws_id)
            .collect();
        if candidates.is_empty() {
            return String::new();
        }
        if let Some(addr) = focused_addr
            && let Some(exact) = candidates.iter().find(|w| w.address == addr)
        {
            return if exact.title.is_empty() {
                exact.class.clone()
            } else {
                exact.title.clone()
            };
        }
        candidates.sort_by_key(|w| w.focus_history_id);
        let top = candidates[0];
        if top.title.is_empty() {
            top.class.clone()
        } else {
            top.title.clone()
        }
    }

    pub fn fullscreen_monitors(&self) -> HashSet<String> {
        self.monitors
            .iter()
            .filter(|m| self.monitor_has_fullscreen(&m.name))
            .map(|m| m.name.clone())
            .collect()
    }
}

pub fn is_compositor_sync_event(line: &str) -> bool {
    const PREFIXES: &[&str] = &[
        "workspace>>",
        "workspacev2>>",
        "focusedmon>>",
        "focusedmonv2>>",
        "createworkspace>>",
        "createworkspacev2>>",
        "destroyworkspace>>",
        "destroyworkspacev2>>",
        "renameworkspace>>",
        "moveworkspace>>",
        "moveworkspacev2>>",
        "activewindow>>",
        "activewindowv2>>",
        "openwindow>>",
        "closewindow>>",
        "movewindow>>",
        "movewindowv2>>",
        "fullscreen>>",
    ];
    PREFIXES.iter().any(|p| line.starts_with(p))
}

/// Resolves a theme token or hex color into `(r, g, b, a)` in `0..=255`, then formats
/// Returns `None` if neither the palette nor hex parsing recognizes the token.
pub fn try_format_color_for_compositor(
    token_or_hex: &str,
    palette: &serde_json::Map<String, serde_json::Value>,
    alpha_scale: Option<f64>,
) -> Option<String> {
    let (r, g, b, a) = resolve_rgba_opt(token_or_hex, palette)?;
    let final_a = if let Some(scale) = alpha_scale {
        ((f64::from(a) * scale.clamp(0.0, 1.0)).round() as i64).clamp(0, 255) as u8
    } else {
        a
    };
    if final_a == 255 {
        Some(format!("rgb({r:02x}{g:02x}{b:02x})"))
    } else {
        Some(format!("rgba({r:02x}{g:02x}{b:02x}{final_a:02x})"))
    }
}

/// Resolves a theme token or hex color into `(r, g, b, a)` with fallback defaults
pub fn format_color_for_compositor(
    token_or_hex: &str,
    palette: &serde_json::Map<String, serde_json::Value>,
    alpha_scale: Option<f64>,
) -> String {
    if let Some(formatted) = try_format_color_for_compositor(token_or_hex, palette, alpha_scale) {
        return formatted;
    }
    let fallback_hex = match token_or_hex {
        "primary" => "#cba6f7",
        "surface" => "#1e1e2e",
        "surfaceBright" | "surface_bright" => "#45475a",
        "shadow" => "#000000",
        _ => "#cba6f7",
    };
    try_format_color_for_compositor(fallback_hex, palette, alpha_scale)
        .unwrap_or_else(|| "rgb(cba6f7)".to_string())
}

fn resolve_rgba_opt(
    token_or_hex: &str,
    palette: &serde_json::Map<String, serde_json::Value>,
) -> Option<(u8, u8, u8, u8)> {
    let raw = palette
        .get(token_or_hex)
        .and_then(serde_json::Value::as_str)
        .or_else(|| {
            // Also try snake_case lookup when `~/.cache/wiredos/colors.json` stores snake_case keys
            palette.iter().find_map(|(k, v)| {
                let norm_k: String = k.chars().filter(|c| *c != '_').collect();
                if norm_k.eq_ignore_ascii_case(token_or_hex) {
                    v.as_str()
                } else {
                    None
                }
            })
        })
        .unwrap_or(token_or_hex);
    parse_hex_rgba(raw)
}

fn parse_hex_rgba(hex: &str) -> Option<(u8, u8, u8, u8)> {
    let s = hex.trim().strip_prefix('#')?;
    match s.len() {
        6 => Some((
            u8::from_str_radix(&s[0..2], 16).ok()?,
            u8::from_str_radix(&s[2..4], 16).ok()?,
            u8::from_str_radix(&s[4..6], 16).ok()?,
            255,
        )),
        8 => Some((
            u8::from_str_radix(&s[0..2], 16).ok()?,
            u8::from_str_radix(&s[2..4], 16).ok()?,
            u8::from_str_radix(&s[4..6], 16).ok()?,
            u8::from_str_radix(&s[6..8], 16).ok()?,
        )),
        _ => None,
    }
}

pub fn lua_literal(value: &serde_json::Value) -> String {
    match value {
        serde_json::Value::Null => "nil".to_string(),
        serde_json::Value::Bool(b) => {
            if *b {
                "true".to_string()
            } else {
                "false".to_string()
            }
        }
        serde_json::Value::Number(n) => n.to_string(),
        serde_json::Value::String(s) => serde_json::to_string(s).unwrap_or_else(|_| "\"\"".into()),
        serde_json::Value::Array(arr) => {
            let items: Vec<String> = arr.iter().map(lua_literal).collect();
            format!("{{{}}}", items.join(", "))
        }
        serde_json::Value::Object(map) => {
            let mut parts = Vec::new();
            for (k, v) in map {
                let mut chars = k.chars();
                let valid = chars
                    .next()
                    .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
                    && chars.all(|c| c.is_ascii_alphanumeric() || c == '_');
                if !valid {
                    continue;
                }
                parts.push(format!("{k} = {}", lua_literal(v)));
            }
            format!("{{{}}}", parts.join(", "))
        }
    }
}

pub fn format_border_color_for_lua(
    color_names: Option<&[String]>,
    angle: i64,
    fallback_name: &str,
    palette: &serde_json::Map<String, serde_json::Value>,
) -> serde_json::Value {
    match color_names {
        Some(names) if names.len() > 1 => {
            let colors: Vec<serde_json::Value> = names
                .iter()
                .map(|n| serde_json::Value::String(format_color_for_compositor(n, palette, None)))
                .collect();
            serde_json::json!({ "colors": colors, "angle": angle })
        }
        Some(names) if names.len() == 1 => {
            serde_json::Value::String(format_color_for_compositor(&names[0], palette, None))
        }
        _ => serde_json::Value::String(format_color_for_compositor(fallback_name, palette, None)),
    }
}

/// Builds the full `hl.config({...})` Lua expression from `compositor.json`, `theme.json`,
pub fn build_compositor_config_lua(
    comp: &serde_json::Map<String, serde_json::Value>,
    theme: &serde_json::Map<String, serde_json::Value>,
    palette: &serde_json::Map<String, serde_json::Value>,
    layout: Option<&str>,
) -> String {
    let bool_or = |m: &serde_json::Map<String, serde_json::Value>, k: &str, d: bool| {
        m.get(k).and_then(serde_json::Value::as_bool).unwrap_or(d)
    };
    let i64_or = |m: &serde_json::Map<String, serde_json::Value>, k: &str, d: i64| {
        m.get(k).and_then(serde_json::Value::as_i64).unwrap_or(d)
    };
    let f64_or = |m: &serde_json::Map<String, serde_json::Value>, k: &str, d: f64| {
        m.get(k).and_then(serde_json::Value::as_f64).unwrap_or(d)
    };
    let str_or = |m: &serde_json::Map<String, serde_json::Value>, k: &str, d: &str| {
        m.get(k)
            .and_then(serde_json::Value::as_str)
            .unwrap_or(d)
            .to_string()
    };
    let str_vec_or = |m: &serde_json::Map<String, serde_json::Value>, k: &str, d: &[&str]| {
        m.get(k)
            .and_then(serde_json::Value::as_array)
            .map(|arr| {
                arr.iter()
                    .filter_map(|v| v.as_str().map(str::to_string))
                    .collect::<Vec<_>>()
            })
            .filter(|v| !v.is_empty())
            .unwrap_or_else(|| d.iter().map(|s| (*s).to_string()).collect())
    };

    let sync_roundness = bool_or(comp, "syncRoundness", true);
    let rounding = if sync_roundness {
        i64_or(theme, "roundness", 16)
    } else {
        i64_or(comp, "rounding", 16)
    };

    let sr_bg_border = theme
        .get("srBg")
        .and_then(|v| v.get("border"))
        .and_then(serde_json::Value::as_array);
    let theme_border_color = sr_bg_border
        .and_then(|arr| arr.first())
        .and_then(serde_json::Value::as_str)
        .unwrap_or("surfaceBright");
    let theme_border_size = sr_bg_border
        .and_then(|arr| arr.get(1))
        .and_then(serde_json::Value::as_i64)
        .unwrap_or(0);

    let sync_border_width = bool_or(comp, "syncBorderWidth", false);
    let border_size = if sync_border_width {
        theme_border_size
    } else {
        i64_or(comp, "borderSize", 2)
    };

    let sync_border_color = bool_or(comp, "syncBorderColor", false);
    let active_colors = str_vec_or(comp, "activeBorderColor", &["primary"]);
    let active_border_lua = format_border_color_for_lua(
        (!sync_border_color).then_some(active_colors.as_slice()),
        i64_or(comp, "borderAngle", 45),
        theme_border_color,
        palette,
    );

    let inactive_colors = str_vec_or(comp, "inactiveBorderColor", &["surface"]);
    let inactive_border_lua = format_border_color_for_lua(
        Some(inactive_colors.as_slice()),
        i64_or(comp, "inactiveBorderAngle", 45),
        "surface",
        palette,
    );

    let sync_shadow_color = bool_or(comp, "syncShadowColor", false);
    let shadow_base_token = if sync_shadow_color {
        str_or(theme, "shadowColor", "shadow")
    } else {
        str_or(comp, "shadowColor", "shadow")
    };
    let shadow_inactive_token = str_or(comp, "shadowColorInactive", "shadow");
    let sync_shadow_opacity = bool_or(comp, "syncShadowOpacity", false);
    let shadow_opacity = if comp.contains_key("shadowOpacity") && !sync_shadow_opacity {
        f64_or(comp, "shadowOpacity", 0.5)
    } else {
        theme
            .get("shadowOpacity")
            .and_then(serde_json::Value::as_f64)
            .unwrap_or_else(|| f64_or(comp, "shadowOpacity", 0.5))
    };

    let shadow_color_rgba =
        format_color_for_compositor(&shadow_base_token, palette, Some(shadow_opacity));
    let shadow_color_inactive_rgba =
        format_color_for_compositor(&shadow_inactive_token, palette, Some(shadow_opacity));

    let mut general = serde_json::Map::new();
    general.insert(
        "gaps_in".into(),
        serde_json::json!(i64_or(comp, "gapsIn", 2)),
    );
    general.insert(
        "gaps_out".into(),
        serde_json::json!(i64_or(comp, "gapsOut", 4)),
    );
    general.insert("border_size".into(), serde_json::json!(border_size));
    general.insert(
        "col".into(),
        serde_json::json!({
            "active_border": active_border_lua,
            "inactive_border": inactive_border_lua,
        }),
    );
    if let Some(layout_name) = layout.filter(|s| !s.is_empty()) {
        general.insert("layout".into(), serde_json::json!(layout_name));
    }

    let hl_config = serde_json::json!({
        "general": serde_json::Value::Object(general),
        "decoration": {
            "rounding": rounding,
            "active_opacity": f64_or(comp, "activeOpacity", 1.0),
            "inactive_opacity": f64_or(comp, "inactiveOpacity", 1.0),
            "shadow": {
                "enabled": bool_or(comp, "shadowEnabled", true),
                "range": i64_or(comp, "shadowRange", 8),
                "render_power": i64_or(comp, "shadowRenderPower", 3),
                "sharp": bool_or(comp, "shadowSharp", false),
                "color": shadow_color_rgba,
                "color_inactive": shadow_color_inactive_rgba,
                "offset": str_or(comp, "shadowOffset", "0 0"),
                "scale": f64_or(comp, "shadowScale", 1.0),
            },
            "blur": {
                "enabled": bool_or(comp, "blurEnabled", true),
                "size": i64_or(comp, "blurSize", 4),
                "passes": i64_or(comp, "blurPasses", 2),
                "ignore_opacity": bool_or(comp, "blurIgnoreOpacity", true),
                "new_optimizations": bool_or(comp, "blurNewOptimizations", true),
                "xray": bool_or(comp, "blurXray", false),
                "noise": f64_or(comp, "blurNoise", 0.0),
                "contrast": f64_or(comp, "blurContrast", 1.0),
                "brightness": f64_or(comp, "blurBrightness", 1.0),
                "vibrancy": f64_or(comp, "blurVibrancy", 0.0),
                "vibrancy_darkness": f64_or(comp, "blurVibrancyDarkness", 0.0),
                "special": bool_or(comp, "blurSpecial", true),
                "popups": bool_or(comp, "blurPopups", false),
                "popups_ignorealpha": f64_or(comp, "blurPopupsIgnorealpha", 0.2),
                "input_methods": bool_or(comp, "blurInputMethods", false),
                "input_methods_ignorealpha": f64_or(comp, "blurInputMethodsIgnorealpha", 0.2),
            },
        },
    });

    format!("hl.config({})", lua_literal(&hl_config))
}

/// Reads user `compositor.json`, `theme.json`, and `~/.cache/wiredos/colors.json` and builds
pub fn build_compositor_config_lua_from_disk(layout: Option<&str>) -> String {
    let config_dir = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
        .unwrap_or_else(|| PathBuf::from("/tmp"))
        .join("wiredos/config");
    let read_map = |path: PathBuf| -> serde_json::Map<String, serde_json::Value> {
        std::fs::read_to_string(path)
            .ok()
            .and_then(|raw| serde_json::from_str(&raw).ok())
            .unwrap_or_default()
    };
    let comp = read_map(config_dir.join("compositor.json"));
    let theme = read_map(config_dir.join("theme.json"));
    let colors_path = std::env::var_os("HOME")
        .map(|h| PathBuf::from(h).join(".cache/wiredos/colors.json"))
        .unwrap_or_else(|| PathBuf::from("/tmp/colors.json"));
    let palette = read_map(colors_path);
    build_compositor_config_lua(&comp, &theme, &palette, layout)
}

pub fn build_gamemode_lua() -> String {
    let gamemode_cfg = serde_json::json!({
        "animations": { "enabled": false },
        "decoration": {
            "shadow": { "enabled": false },
            "blur": { "enabled": false },
            "active_opacity": 1.0,
            "inactive_opacity": 1.0,
            "fullscreen_opacity": 1.0,
            "rounding": 0,
        },
        "general": {
            "gaps_in": 0,
            "gaps_out": 0,
            "border_size": 1,
        },
    });
    format!("hl.config({})", lua_literal(&gamemode_cfg))
}

/// desactiva animaciones, sombras y blur para liberar GPU ante inferencia
/// local, conservando gaps, bordes, rounding y opacidad (el escritorio
/// sigue siendo usable). A diferencia de gamemode no fuerza opacidad ni
/// gaps; al desactivar se restaura la config completa desde disco.
pub fn build_ai_mode_lua() -> String {
    let ai_cfg = serde_json::json!({
        "animations": { "enabled": false },
        "decoration": {
            "shadow": { "enabled": false },
            "blur": { "enabled": false },
        },
    });
    format!("hl.config({})", lua_literal(&ai_cfg))
}

#[cfg(test)]
#[path = "../../test/hypr_ipc/tests.rs"]
mod tests;
