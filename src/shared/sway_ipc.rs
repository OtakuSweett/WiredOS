//! Native binary `i3-ipc` client for `sway` / `swayfx` via `SWAYSOCK`.
//! Zero external crates, zero `.unwrap()/.expect()`.

use serde_json::{Value, json};
use std::io::{Read, Write};
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

const MAGIC: &[u8; 6] = b"i3-ipc";
const MSG_RUN_COMMAND: u32 = 0;
const MSG_GET_WORKSPACES: u32 = 1;
const MSG_SUBSCRIBE: u32 = 2;
const MSG_GET_OUTPUTS: u32 = 3;
const MSG_GET_TREE: u32 = 4;

#[derive(Clone, Debug)]
pub struct SwayIpc {
    pub socket_path: PathBuf,
}

impl SwayIpc {
    pub fn new() -> Option<Self> {
        let path = std::env::var_os("SWAYSOCK").map(PathBuf::from)?;
        path.exists().then_some(Self { socket_path: path })
    }

    fn connect(&self) -> std::io::Result<UnixStream> {
        let stream = UnixStream::connect(&self.socket_path)?;
        let timeout = Some(Duration::from_millis(300));
        let _ = stream.set_read_timeout(timeout);
        let _ = stream.set_write_timeout(timeout);
        Ok(stream)
    }

    fn write_frame(stream: &mut UnixStream, msg_type: u32, payload: &[u8]) -> std::io::Result<()> {
        let len = payload.len() as u32;
        stream.write_all(MAGIC)?;
        stream.write_all(&len.to_le_bytes())?;
        stream.write_all(&msg_type.to_le_bytes())?;
        if !payload.is_empty() {
            stream.write_all(payload)?;
        }
        stream.flush()
    }

    fn read_frame(stream: &mut UnixStream) -> std::io::Result<(u32, Vec<u8>)> {
        let mut hdr = [0u8; 14];
        stream.read_exact(&mut hdr)?;
        if &hdr[0..6] != MAGIC {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                "invalid i3-ipc magic",
            ));
        }
        let len = u32::from_le_bytes([hdr[6], hdr[7], hdr[8], hdr[9]]) as usize;
        let msg_type = u32::from_le_bytes([hdr[10], hdr[11], hdr[12], hdr[13]]);
        if len > 16 * 1024 * 1024 {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                "i3-ipc payload exceeds limit",
            ));
        }
        let mut buf = vec![0u8; len];
        if len > 0 {
            stream.read_exact(&mut buf)?;
        }
        Ok((msg_type, buf))
    }

    pub fn request(&self, msg_type: u32, payload: &str) -> std::io::Result<Value> {
        let mut stream = self.connect()?;
        Self::write_frame(&mut stream, msg_type, payload.as_bytes())?;
        let (_, body) = Self::read_frame(&mut stream)?;
        serde_json::from_slice(&body)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))
    }

    pub fn command(&self, cmd: &str) -> std::io::Result<Value> {
        self.request(MSG_RUN_COMMAND, cmd)
    }

    pub fn outputs(&self) -> Vec<Value> {
        self.request(MSG_GET_OUTPUTS, "")
            .ok()
            .and_then(|v| v.as_array().cloned())
            .unwrap_or_default()
    }

    pub fn workspaces(&self) -> Vec<Value> {
        self.request(MSG_GET_WORKSPACES, "")
            .ok()
            .and_then(|v| v.as_array().cloned())
            .unwrap_or_default()
    }

    pub fn tree(&self) -> Option<Value> {
        self.request(MSG_GET_TREE, "").ok()
    }

    pub fn subscribe_events(&self) -> mpsc::Receiver<Value> {
        let (tx, rx) = mpsc::channel();
        let path = self.socket_path.clone();
        thread::spawn(move || {
            let Ok(mut stream) = UnixStream::connect(&path) else {
                return;
            };
            let sub = r#"["workspace","output","window","shutdown"]"#;
            if Self::write_frame(&mut stream, MSG_SUBSCRIBE, sub.as_bytes()).is_err() {
                return;
            }
            // Read initial subscribe ack
            if Self::read_frame(&mut stream).is_err() {
                return;
            }
            while let Ok((_, body)) = Self::read_frame(&mut stream) {
                if let Ok(val) = serde_json::from_slice::<Value>(&body)
                    && tx.send(val).is_err()
                {
                    break;
                }
            }
        });
        rx
    }

    pub fn normalize_outputs(outputs: &[Value], workspaces: &[Value]) -> Vec<Value> {
        outputs
            .iter()
            .enumerate()
            .filter(|(_, o)| o.get("active").and_then(Value::as_bool).unwrap_or(true))
            .map(|(idx, o)| {
                let name = o.get("name").and_then(Value::as_str).unwrap_or_default();
                let rect = o.get("rect");
                let focused = o.get("focused").and_then(Value::as_bool).unwrap_or(false);
                let active_ws = workspaces
                    .iter()
                    .find(|w| {
                        w.get("output").and_then(Value::as_str) == Some(name)
                            && w.get("visible").and_then(Value::as_bool).unwrap_or(false)
                    })
                    .and_then(|w| w.get("num"))
                    .and_then(Value::as_i64)
                    .unwrap_or(1);
                let transform = match o.get("transform").and_then(Value::as_str).unwrap_or("normal")
                {
                    "90" => 1,
                    "180" => 2,
                    "270" => 3,
                    _ => 0,
                };
                json!({
                    "id": idx as i64,
                    "name": name,
                    "width": rect.and_then(|r| r.get("width")).and_then(Value::as_i64).unwrap_or(1920),
                    "height": rect.and_then(|r| r.get("height")).and_then(Value::as_i64).unwrap_or(1080),
                    "x": rect.and_then(|r| r.get("x")).and_then(Value::as_i64).unwrap_or(0),
                    "y": rect.and_then(|r| r.get("y")).and_then(Value::as_i64).unwrap_or(0),
                    "scale": o.get("scale").and_then(Value::as_f64).unwrap_or(1.0),
                    "transform": transform,
                    "focused": focused,
                    "activeWorkspace": { "id": active_ws, "name": active_ws.to_string() },
                    "specialWorkspace": { "id": 0, "name": "" },
                })
            })
            .collect()
    }

    pub fn normalize_workspaces(workspaces: &[Value], windows: &[Value]) -> Vec<Value> {
        workspaces
            .iter()
            .filter_map(|w| {
                let num = w.get("num").and_then(Value::as_i64)?;
                if num <= 0 {
                    return None;
                }
                let win_count = windows
                    .iter()
                    .filter(|win| {
                        win.get("workspace")
                            .and_then(|ws| ws.get("id"))
                            .and_then(Value::as_i64)
                            == Some(num)
                    })
                    .count();
                Some(json!({
                    "id": num,
                    "name": w.get("name").and_then(Value::as_str).unwrap_or(&num.to_string()),
                    "monitor": w.get("output").and_then(Value::as_str).unwrap_or_default(),
                    "windows": win_count,
                }))
            })
            .collect()
    }

    /// Recursively extracts leaf window nodes from a Sway `GET_TREE` payload
    /// into the shape consumed by `CompositorData::from_json` and `DockSurface`.
    pub fn normalize_windows_from_tree(tree: &Value, outputs: &[Value]) -> Vec<Value> {
        let mut out = Vec::new();
        collect_tree_windows(tree, 0, "", outputs, &mut out);
        out
    }

    pub fn snapshot(&self) -> (Vec<Value>, Vec<Value>, Vec<Value>, Option<String>, String) {
        let raw_o = self.outputs();
        let raw_w = self.workspaces();
        let norm_o = Self::normalize_outputs(&raw_o, &raw_w);
        let norm_c = self
            .tree()
            .map(|t| Self::normalize_windows_from_tree(&t, &raw_o))
            .unwrap_or_default();
        let norm_w = Self::normalize_workspaces(&raw_w, &norm_c);
        let active_title = norm_c
            .iter()
            .find(|c| c.get("focused").and_then(Value::as_bool).unwrap_or(false))
            .and_then(|c| c.get("title").and_then(Value::as_str))
            .unwrap_or_default()
            .to_string();
        let active_addr = norm_c
            .iter()
            .find(|c| c.get("focused").and_then(Value::as_bool).unwrap_or(false))
            .and_then(|c| c.get("address").and_then(Value::as_str))
            .map(str::to_owned);
        (norm_o, norm_w, norm_c, active_addr, active_title)
    }
}

fn collect_tree_windows(
    node: &Value,
    cur_ws: i64,
    cur_output: &str,
    outputs: &[Value],
    out: &mut Vec<Value>,
) {
    let node_type = node.get("type").and_then(Value::as_str).unwrap_or_default();
    let ws = if node_type == "workspace" {
        node.get("num").and_then(Value::as_i64).unwrap_or(cur_ws)
    } else {
        cur_ws
    };
    let output = if node_type == "output" {
        node.get("name")
            .and_then(Value::as_str)
            .unwrap_or(cur_output)
    } else {
        cur_output
    };
    let has_pid = node
        .get("pid")
        .and_then(Value::as_i64)
        .is_some_and(|p| p > 0);
    if (node_type == "con" || node_type == "floating_con") && has_pid && ws > 0 {
        let id = node.get("id").and_then(Value::as_u64).unwrap_or(0);
        let app_id = node
            .get("app_id")
            .and_then(Value::as_str)
            .or_else(|| {
                node.get("window_properties")
                    .and_then(|wp| wp.get("class"))
                    .and_then(Value::as_str)
            })
            .unwrap_or_default();
        let title = node.get("name").and_then(Value::as_str).unwrap_or_default();
        let focused = node
            .get("focused")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let fullscreen = node
            .get("fullscreen_mode")
            .and_then(Value::as_i64)
            .is_some_and(|m| m > 0);
        let monitor_id = outputs
            .iter()
            .position(|o| o.get("name").and_then(Value::as_str) == Some(output))
            .map(|i| i as i64)
            .unwrap_or(0);
        let rect = node.get("rect");
        out.push(json!({
            "address": format!("sway:{id}"),
            "class": app_id,
            "initialClass": app_id,
            "title": title,
            "workspace": { "id": ws, "name": ws.to_string() },
            "monitor": monitor_id,
            "focused": focused,
            "fullscreen": fullscreen,
            "floating": node_type == "floating_con",
            "at": [
                rect.and_then(|r| r.get("x")).and_then(Value::as_i64).unwrap_or(0),
                rect.and_then(|r| r.get("y")).and_then(Value::as_i64).unwrap_or(0),
            ],
            "size": [
                rect.and_then(|r| r.get("width")).and_then(Value::as_i64).unwrap_or(0),
                rect.and_then(|r| r.get("height")).and_then(Value::as_i64).unwrap_or(0),
            ],
        }));
    }
    for key in ["nodes", "floating_nodes"] {
        if let Some(children) = node.get(key).and_then(Value::as_array) {
            for child in children {
                collect_tree_windows(child, ws, output, outputs, out);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::net::UnixListener;

    #[test]
    fn normalizers_extract_sway_outputs_workspaces_and_tree() {
        let outputs = vec![
            json!({ "name": "DP-1", "active": true, "focused": true, "transform": "normal", "scale": 1.0, "rect": { "x": 0, "y": 162, "width": 1920, "height": 1080 } }),
            json!({ "name": "HDMI-A-1", "active": true, "focused": false, "transform": "270", "scale": 1.0, "rect": { "x": 1920, "y": 0, "width": 1080, "height": 1920 } }),
        ];
        let workspaces = vec![
            json!({ "num": 1, "name": "1", "output": "DP-1", "visible": true, "focused": true }),
            json!({ "num": 6, "name": "6", "output": "HDMI-A-1", "visible": true, "focused": false }),
        ];
        let tree = json!({
            "type": "root",
            "nodes": [{
                "type": "output",
                "name": "DP-1",
                "nodes": [{
                    "type": "workspace",
                    "num": 1,
                    "nodes": [{
                        "type": "con",
                        "id": 99,
                        "pid": 1234,
                        "app_id": "footclient",
                        "name": "zsh",
                        "focused": true,
                        "fullscreen_mode": 0,
                        "rect": { "x": 4, "y": 200, "width": 950, "height": 800 }
                    }]
                }]
            }]
        });

        let norm_o = SwayIpc::normalize_outputs(&outputs, &workspaces);
        assert_eq!(norm_o.len(), 2);
        assert_eq!(norm_o[0]["name"], "DP-1");
        assert_eq!(norm_o[0]["focused"], true);
        assert_eq!(norm_o[1]["transform"], 3);

        let norm_c = SwayIpc::normalize_windows_from_tree(&tree, &outputs);
        assert_eq!(norm_c.len(), 1);
        assert_eq!(norm_c[0]["address"], "sway:99");
        assert_eq!(norm_c[0]["class"], "footclient");
        assert_eq!(norm_c[0]["workspace"]["id"], 1);
        assert_eq!(norm_c[0]["focused"], true);

        let norm_w = SwayIpc::normalize_workspaces(&workspaces, &norm_c);
        assert_eq!(norm_w[0]["windows"], 1);
        assert_eq!(norm_w[1]["windows"], 0);
    }

    #[test]
    fn mock_i3_ipc_binary_roundtrip() {
        let dir = std::env::temp_dir().join(format!("wiredos_sway_test_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::create_dir_all(&dir);
        let sock_path = dir.join("sway.sock");
        let listener = match UnixListener::bind(&sock_path) {
            Ok(l) => l,
            Err(e) => panic!("bind mock sway socket: {e}"),
        };

        let srv = thread::spawn(move || {
            if let Ok((mut stream, _)) = listener.accept()
                && let Ok((msg_type, _)) = SwayIpc::read_frame(&mut stream)
            {
                let reply = json!([{ "num": 1, "name": "1", "output": "DP-1", "visible": true }]);
                let _ = SwayIpc::write_frame(&mut stream, msg_type, reply.to_string().as_bytes());
            }
        });

        let client = SwayIpc {
            socket_path: sock_path,
        };
        let wss = client.workspaces();
        assert_eq!(wss.len(), 1);
        assert_eq!(wss[0]["output"], "DP-1");

        let _ = srv.join();
        let _ = std::fs::remove_dir_all(&dir);
    }
}
