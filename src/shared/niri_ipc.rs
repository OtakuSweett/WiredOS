//! Native JSON line-delimited IPC client for the `niri` Wayland compositor
//! via `NIRI_SOCKET` (zero external crates, zero `.unwrap()/.expect()`).

use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

#[derive(Clone, Debug)]
pub struct NiriIpc {
    pub socket_path: PathBuf,
}

impl NiriIpc {
    pub fn new() -> Option<Self> {
        let path = std::env::var_os("NIRI_SOCKET").map(PathBuf::from)?;
        path.exists().then_some(Self { socket_path: path })
    }

    fn connect(&self) -> std::io::Result<UnixStream> {
        let stream = UnixStream::connect(&self.socket_path)?;
        let timeout = Some(Duration::from_millis(300));
        let _ = stream.set_read_timeout(timeout);
        let _ = stream.set_write_timeout(timeout);
        Ok(stream)
    }

    /// Sends a single Niri JSON request (`"Outputs"`, `"Workspaces"`,
    /// `"Windows"`, `{"Action": {...}}`) and parses the JSON reply line.
    pub fn request(&self, payload: &Value) -> std::io::Result<Value> {
        let mut stream = self.connect()?;
        let line = format!("{payload}\n");
        stream.write_all(line.as_bytes())?;
        stream.flush()?;
        let _ = stream.shutdown(std::net::Shutdown::Write);

        let mut reader = BufReader::new(stream);
        let mut resp = String::new();
        reader.read_line(&mut resp)?;
        serde_json::from_str::<Value>(resp.trim())
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))
    }

    fn unwrap_ok_variant(resp: Value, variant: &str) -> Option<Value> {
        resp.get("Ok")?.get(variant).cloned()
    }

    pub fn outputs(&self) -> Vec<Value> {
        let Ok(resp) = self.request(&json!("Outputs")) else {
            return Vec::new();
        };
        Self::unwrap_ok_variant(resp, "Outputs")
            .and_then(|v| v.as_object().map(|m| m.values().cloned().collect()))
            .unwrap_or_default()
    }

    pub fn workspaces(&self) -> Vec<Value> {
        let Ok(resp) = self.request(&json!("Workspaces")) else {
            return Vec::new();
        };
        Self::unwrap_ok_variant(resp, "Workspaces")
            .and_then(|v| v.as_array().cloned())
            .unwrap_or_default()
    }

    pub fn windows(&self) -> Vec<Value> {
        let Ok(resp) = self.request(&json!("Windows")) else {
            return Vec::new();
        };
        Self::unwrap_ok_variant(resp, "Windows")
            .and_then(|v| v.as_array().cloned())
            .unwrap_or_default()
    }

    pub fn action(&self, action: Value) -> std::io::Result<Value> {
        self.request(&json!({ "Action": action }))
    }

    pub fn focus_workspace_idx(&self, index: u8) -> std::io::Result<()> {
        let _ = self.action(json!({
            "FocusWorkspace": {
                "reference": { "Index": index }
            }
        }))?;
        Ok(())
    }

    pub fn focus_window(&self, id: u64) -> std::io::Result<()> {
        let _ = self.action(json!({ "FocusWindow": { "id": id } }))?;
        Ok(())
    }

    pub fn close_window(&self, id: u64) -> std::io::Result<()> {
        let _ = self.action(json!({ "CloseWindow": { "id": id } }))?;
        Ok(())
    }

    pub fn toggle_overview(&self) -> std::io::Result<()> {
        let _ = self.action(json!({ "ToggleOverview": {} }))?;
        Ok(())
    }

    /// Spawns a background reader streaming raw JSON events from Niri's
    /// `EventStream` socket connection.
    pub fn subscribe_events(&self) -> mpsc::Receiver<Value> {
        let (tx, rx) = mpsc::channel();
        let path = self.socket_path.clone();
        thread::spawn(move || {
            let Ok(mut stream) = UnixStream::connect(&path) else {
                return;
            };
            if stream.write_all(b"\"EventStream\"\n").is_err() {
                return;
            }
            let _ = stream.flush();
            let reader = BufReader::new(stream);
            for line in reader.lines().map_while(Result::ok) {
                if let Ok(val) = serde_json::from_str::<Value>(line.trim())
                    && tx.send(val).is_err()
                {
                    break;
                }
            }
        });
        rx
    }

    /// Converts Niri `Outputs` JSON into the shape consumed by
    /// `CompositorData::from_json` and `DockSurface`.
    pub fn normalize_outputs(outputs: &[Value], workspaces: &[Value]) -> Vec<Value> {
        outputs
            .iter()
            .enumerate()
            .map(|(idx, o)| {
                let name = o.get("name").and_then(Value::as_str).unwrap_or_default();
                let logical = o.get("logical");
                let active_ws = workspaces
                    .iter()
                    .find(|w| {
                        w.get("output").and_then(Value::as_str) == Some(name)
                            && w.get("is_active").and_then(Value::as_bool).unwrap_or(false)
                    })
                    .and_then(|w| w.get("idx").or_else(|| w.get("id")))
                    .and_then(Value::as_i64)
                    .unwrap_or(1);
                let focused = workspaces.iter().any(|w| {
                    w.get("output").and_then(Value::as_str) == Some(name)
                        && w.get("is_focused")
                            .and_then(Value::as_bool)
                            .unwrap_or(false)
                });
                json!({
                    "id": idx as i64,
                    "name": name,
                    "width": logical.and_then(|l| l.get("width")).and_then(Value::as_i64).unwrap_or(1920),
                    "height": logical.and_then(|l| l.get("height")).and_then(Value::as_i64).unwrap_or(1080),
                    "x": logical.and_then(|l| l.get("x")).and_then(Value::as_i64).unwrap_or(0),
                    "y": logical.and_then(|l| l.get("y")).and_then(Value::as_i64).unwrap_or(0),
                    "scale": logical.and_then(|l| l.get("scale")).and_then(Value::as_f64).unwrap_or(1.0),
                    "focused": focused,
                    "activeWorkspace": { "id": active_ws, "name": active_ws.to_string() },
                    "specialWorkspace": { "id": 0, "name": "" },
                })
            })
            .collect()
    }

    /// Converts Niri `Workspaces` JSON into the shape consumed by
    /// `CompositorData::from_json`.
    pub fn normalize_workspaces(workspaces: &[Value], windows: &[Value]) -> Vec<Value> {
        workspaces
            .iter()
            .map(|w| {
                let id = w.get("id").and_then(Value::as_i64).unwrap_or(0);
                let idx = w.get("idx").and_then(Value::as_i64).unwrap_or(id);
                let name = w
                    .get("name")
                    .and_then(Value::as_str)
                    .map(str::to_owned)
                    .unwrap_or_else(|| idx.to_string());
                let win_count = windows
                    .iter()
                    .filter(|win| win.get("workspace_id").and_then(Value::as_i64) == Some(id))
                    .count();
                json!({
                    "id": idx,
                    "name": name,
                    "monitor": w.get("output").and_then(Value::as_str).unwrap_or_default(),
                    "windows": win_count,
                })
            })
            .collect()
    }

    /// Converts Niri `Windows` JSON into the shape consumed by
    /// `CompositorData::from_json` and `DockSurface::parse_running_clients`.
    pub fn normalize_windows(
        windows: &[Value],
        workspaces: &[Value],
        outputs: &[Value],
    ) -> Vec<Value> {
        windows
            .iter()
            .map(|win| {
                let id = win.get("id").and_then(Value::as_u64).unwrap_or(0);
                let ws_id = win
                    .get("workspace_id")
                    .and_then(Value::as_i64)
                    .unwrap_or(-1);
                let ws = workspaces
                    .iter()
                    .find(|w| w.get("id").and_then(Value::as_i64) == Some(ws_id));
                let ws_idx = ws
                    .and_then(|w| w.get("idx"))
                    .and_then(Value::as_i64)
                    .unwrap_or(ws_id);
                let output_name = ws
                    .and_then(|w| w.get("output"))
                    .and_then(Value::as_str)
                    .unwrap_or_default();
                let monitor_id = outputs
                    .iter()
                    .position(|o| o.get("name").and_then(Value::as_str) == Some(output_name))
                    .map(|i| i as i64)
                    .unwrap_or(0);
                let app_id = win
                    .get("app_id")
                    .and_then(Value::as_str)
                    .unwrap_or_default();
                let title = win.get("title").and_then(Value::as_str).unwrap_or_default();
                json!({
                    "address": format!("niri:{id}"),
                    "class": app_id,
                    "initialClass": app_id,
                    "title": title,
                    "workspace": { "id": ws_idx, "name": ws_idx.to_string() },
                    "monitor": monitor_id,
                    "fullscreen": win.get("is_fullscreen").and_then(Value::as_bool).unwrap_or(false),
                    "floating": win.get("is_floating").and_then(Value::as_bool).unwrap_or(false),
                })
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::net::UnixListener;

    #[test]
    fn normalizers_map_niri_schema_to_compositor_data_shape() {
        let outputs = vec![
            json!({ "name": "DP-1", "logical": { "x": 0, "y": 162, "width": 1920, "height": 1080, "scale": 1.0 } }),
            json!({ "name": "HDMI-A-1", "logical": { "x": 1920, "y": 0, "width": 1080, "height": 1920, "scale": 1.0 } }),
        ];
        let workspaces = vec![
            json!({ "id": 10, "idx": 1, "output": "DP-1", "is_active": true, "is_focused": true }),
            json!({ "id": 11, "idx": 2, "output": "HDMI-A-1", "is_active": true, "is_focused": false }),
        ];
        let windows = vec![json!({
            "id": 42,
            "app_id": "footclient",
            "title": "zsh",
            "workspace_id": 10,
            "is_focused": true,
            "is_floating": false,
        })];

        let norm_o = NiriIpc::normalize_outputs(&outputs, &workspaces);
        assert_eq!(norm_o.len(), 2);
        assert_eq!(norm_o[0]["name"], "DP-1");
        assert_eq!(norm_o[0]["focused"], true);
        assert_eq!(norm_o[0]["activeWorkspace"]["id"], 1);
        assert_eq!(norm_o[1]["width"], 1080);
        assert_eq!(norm_o[1]["height"], 1920);

        let norm_w = NiriIpc::normalize_workspaces(&workspaces, &windows);
        assert_eq!(norm_w[0]["id"], 1);
        assert_eq!(norm_w[0]["windows"], 1);
        assert_eq!(norm_w[1]["windows"], 0);

        let norm_c = NiriIpc::normalize_windows(&windows, &workspaces, &outputs);
        assert_eq!(norm_c[0]["address"], "niri:42");
        assert_eq!(norm_c[0]["class"], "footclient");
        assert_eq!(norm_c[0]["workspace"]["id"], 1);
        assert_eq!(norm_c[0]["monitor"], 0);
    }

    #[test]
    fn mock_unix_socket_roundtrip_and_actions() {
        let dir = std::env::temp_dir().join(format!("wiredos_niri_test_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::create_dir_all(&dir);
        let sock_path = dir.join("niri.sock");
        let listener = match UnixListener::bind(&sock_path) {
            Ok(l) => l,
            Err(e) => panic!("bind mock niri socket: {e}"),
        };

        let srv = thread::spawn(move || {
            for _ in 0..3 {
                let Ok((mut stream, _)) = listener.accept() else {
                    break;
                };
                let mut line = String::new();
                let mut reader = BufReader::new(&stream);
                let _ = reader.read_line(&mut line);
                let reply = if line.contains("Outputs") {
                    json!({ "Ok": { "Outputs": { "DP-1": { "name": "DP-1", "logical": { "width": 1920, "height": 1080, "scale": 1.0 } } } } })
                } else if line.contains("Workspaces") {
                    json!({ "Ok": { "Workspaces": [{ "id": 1, "idx": 1, "output": "DP-1", "is_active": true, "is_focused": true }] } })
                } else {
                    json!({ "Ok": "Handled" })
                };
                let _ = stream.write_all(format!("{reply}\n").as_bytes());
                let _ = stream.flush();
            }
        });

        let client = NiriIpc {
            socket_path: sock_path.clone(),
        };
        let outs = client.outputs();
        assert_eq!(outs.len(), 1);
        assert_eq!(outs[0]["name"], "DP-1");

        let wss = client.workspaces();
        assert_eq!(wss.len(), 1);
        assert_eq!(wss[0]["idx"], 1);

        assert!(client.toggle_overview().is_ok());

        let _ = srv.join();
        let _ = std::fs::remove_dir_all(&dir);
    }
}
