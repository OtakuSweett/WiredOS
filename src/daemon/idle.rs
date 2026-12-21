//! Listens for compositor `idled` / `resumed` events directly over the Wayland socket and applies
//! MPRIS media playback inhibition when `respect_inhibitors` is enabled.

use crate::daemon::hardware::HardwareManager;
use futures_util::StreamExt;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::io::{ErrorKind, Read, Write};
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use zbus::MatchRule;

const WL_DISPLAY_ID: u32 = 1;
const WL_REGISTRY_ID: u32 = 2;
const INITIAL_SYNC_ID: u32 = 3;
const SEAT_ID: u32 = 4;
const IDLE_NOTIFIER_ID: u32 = 5;
const IDLE_NOTIFICATION_ID: u32 = 6;

const WL_DISPLAY_SYNC: u16 = 0;
const WL_DISPLAY_GET_REGISTRY: u16 = 1;
const WL_DISPLAY_ERROR_EVENT: u16 = 0;
const WL_REGISTRY_BIND: u16 = 0;
const WL_REGISTRY_GLOBAL_EVENT: u16 = 0;
const WL_CALLBACK_DONE_EVENT: u16 = 0;
const EXT_IDLE_NOTIFIER_DESTROY: u16 = 0;
const EXT_IDLE_NOTIFIER_GET_NOTIFICATION: u16 = 1;
const EXT_IDLE_NOTIFIER_GET_INPUT_NOTIFICATION: u16 = 2;
const EXT_IDLE_NOTIFICATION_DESTROY: u16 = 0;
const EXT_IDLE_NOTIFICATION_IDLED_EVENT: u16 = 0;
const EXT_IDLE_NOTIFICATION_RESUMED_EVENT: u16 = 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct GlobalRef {
    name: u32,
    version: u32,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct IdleMonitorState {
    pub id: u64,
    pub timeout_ms: u32,
    pub respect_inhibitors: bool,
    pub enabled: bool,
    pub is_idle: bool,
    pub backend_ready: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IdleWireEvent {
    Idled,
    Resumed,
}

struct MonitorEntry {
    timeout_ms: u32,
    respect_inhibitors: bool,
    enabled: bool,
    raw_idle: Arc<AtomicBool>,
    backend_ready: Arc<AtomicBool>,
    stop: Arc<AtomicBool>,
}

pub fn evaluate_effective_idle(
    raw_idle: bool,
    enabled: bool,
    respect_inhibitors: bool,
    media_playing: bool,
) -> bool {
    if !enabled {
        return false;
    }
    if respect_inhibitors && media_playing {
        return false;
    }
    raw_idle
}

fn wl_msg(object_id: u32, opcode: u16, payload: &[u8]) -> Vec<u8> {
    let size = 8 + payload.len();
    let mut out = Vec::with_capacity(size);
    out.extend_from_slice(&object_id.to_ne_bytes());
    out.extend_from_slice(&((opcode as u32) | ((size as u32) << 16)).to_ne_bytes());
    out.extend_from_slice(payload);
    out
}

fn wl_string(s: &str) -> Vec<u8> {
    let bytes = s.as_bytes();
    let len_with_nul = bytes.len() + 1;
    let padded = (len_with_nul + 3) & !3;
    let mut out = Vec::with_capacity(4 + padded);
    out.extend_from_slice(&(len_with_nul as u32).to_ne_bytes());
    out.extend_from_slice(bytes);
    out.resize(4 + padded, 0);
    out
}

fn wl_bind(name: u32, interface: &str, version: u32, new_id: u32) -> Vec<u8> {
    let mut payload = Vec::new();
    payload.extend_from_slice(&name.to_ne_bytes());
    payload.extend_from_slice(&wl_string(interface));
    payload.extend_from_slice(&version.to_ne_bytes());
    payload.extend_from_slice(&new_id.to_ne_bytes());
    wl_msg(WL_REGISTRY_ID, WL_REGISTRY_BIND, &payload)
}

fn wl_get_idle_notification(
    notifier_id: u32,
    notifier_version: u32,
    notification_id: u32,
    timeout_ms: u32,
    seat_id: u32,
    respect_inhibitors: bool,
) -> Vec<u8> {
    let opcode = if !respect_inhibitors && notifier_version >= 2 {
        EXT_IDLE_NOTIFIER_GET_INPUT_NOTIFICATION
    } else {
        EXT_IDLE_NOTIFIER_GET_NOTIFICATION
    };
    let mut payload = Vec::with_capacity(12);
    payload.extend_from_slice(&notification_id.to_ne_bytes());
    payload.extend_from_slice(&timeout_ms.to_ne_bytes());
    payload.extend_from_slice(&seat_id.to_ne_bytes());
    wl_msg(notifier_id, opcode, &payload)
}

fn read_u32(buf: &[u8], offset: usize) -> Option<u32> {
    let slice: [u8; 4] = buf.get(offset..offset + 4)?.try_into().ok()?;
    Some(u32::from_ne_bytes(slice))
}

fn read_wl_string(buf: &[u8], offset: usize) -> Option<String> {
    let len = read_u32(buf, offset)? as usize;
    if len == 0 {
        return Some(String::new());
    }
    let slice = buf.get(offset + 4..offset + 4 + len)?;
    let trimmed = slice.strip_suffix(&[0]).unwrap_or(slice);
    Some(String::from_utf8_lossy(trimmed).into_owned())
}

pub fn parse_idle_wire_event(obj_id: u32, opcode: u16) -> Option<IdleWireEvent> {
    if obj_id != IDLE_NOTIFICATION_ID {
        return None;
    }
    match opcode {
        EXT_IDLE_NOTIFICATION_IDLED_EVENT => Some(IdleWireEvent::Idled),
        EXT_IDLE_NOTIFICATION_RESUMED_EVENT => Some(IdleWireEvent::Resumed),
        _ => None,
    }
}

fn wayland_socket_path() -> Option<PathBuf> {
    let display = std::env::var_os("WAYLAND_DISPLAY")
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| "wayland-0".into());
    let display_path = PathBuf::from(&display);
    if display_path.is_absolute() {
        return Some(display_path);
    }
    let runtime_dir = std::env::var_os("XDG_RUNTIME_DIR")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)?;
    Some(runtime_dir.join(display_path))
}

fn spawn_wayland_idle_worker(
    timeout_ms: u32,
    respect_inhibitors: bool,
    raw_idle: Arc<AtomicBool>,
    backend_ready: Arc<AtomicBool>,
    stop: Arc<AtomicBool>,
) {
    std::thread::spawn(move || {
        let Some(sock_path) = wayland_socket_path() else {
            return;
        };
        let Ok(mut stream) = UnixStream::connect(sock_path) else {
            return;
        };
        let _ = stream.set_read_timeout(Some(Duration::from_millis(250)));
        let _ = stream.set_write_timeout(Some(Duration::from_millis(500)));

        let mut handshake = Vec::new();
        handshake.extend_from_slice(&wl_msg(
            WL_DISPLAY_ID,
            WL_DISPLAY_GET_REGISTRY,
            &WL_REGISTRY_ID.to_ne_bytes(),
        ));
        handshake.extend_from_slice(&wl_msg(
            WL_DISPLAY_ID,
            WL_DISPLAY_SYNC,
            &INITIAL_SYNC_ID.to_ne_bytes(),
        ));
        if stream.write_all(&handshake).is_err() {
            return;
        }

        let mut buf = Vec::<u8>::new();
        let mut seat = None;
        let mut notifier = None;
        let mut sync_done = false;
        let start = Instant::now();

        let mut chunk = [0u8; 4096];
        while !sync_done
            && !stop.load(Ordering::Relaxed)
            && start.elapsed() < Duration::from_secs(2)
        {
            match stream.read(&mut chunk) {
                Ok(0) => return,
                Ok(n) => buf.extend_from_slice(&chunk[..n]),
                Err(e) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => {
                    continue;
                }
                Err(_) => return,
            }
            while buf.len() >= 8 {
                let obj = read_u32(&buf, 0).unwrap_or(0);
                let header = read_u32(&buf, 4).unwrap_or(0);
                let opcode = (header & 0xffff) as u16;
                let size = (header >> 16) as usize;
                if size < 8 || buf.len() < size {
                    break;
                }
                let payload = &buf[8..size];
                if obj == WL_REGISTRY_ID && opcode == WL_REGISTRY_GLOBAL_EVENT {
                    if let (Some(name), Some(iface)) =
                        (read_u32(payload, 0), read_wl_string(payload, 4))
                    {
                        let str_len = read_u32(payload, 4).unwrap_or(0) as usize;
                        let padded = (str_len + 3) & !3;
                        let ver = read_u32(payload, 8 + padded).unwrap_or(1);
                        if iface == "wl_seat" && seat.is_none() {
                            seat = Some(GlobalRef {
                                name,
                                version: ver.min(9),
                            });
                        } else if iface == "ext_idle_notifier_v1" && notifier.is_none() {
                            notifier = Some(GlobalRef {
                                name,
                                version: ver.min(2),
                            });
                        }
                    }
                } else if obj == INITIAL_SYNC_ID && opcode == WL_CALLBACK_DONE_EVENT {
                    sync_done = true;
                } else if obj == WL_DISPLAY_ID && opcode == WL_DISPLAY_ERROR_EVENT {
                    return;
                }
                buf.drain(..size);
            }
        }

        let (Some(seat), Some(notifier)) = (seat, notifier) else {
            return;
        };

        let mut setup = Vec::new();
        setup.extend_from_slice(&wl_bind(seat.name, "wl_seat", seat.version, SEAT_ID));
        setup.extend_from_slice(&wl_bind(
            notifier.name,
            "ext_idle_notifier_v1",
            notifier.version,
            IDLE_NOTIFIER_ID,
        ));
        setup.extend_from_slice(&wl_get_idle_notification(
            IDLE_NOTIFIER_ID,
            notifier.version,
            IDLE_NOTIFICATION_ID,
            timeout_ms.max(1),
            SEAT_ID,
            respect_inhibitors,
        ));
        if stream.write_all(&setup).is_err() {
            return;
        }
        backend_ready.store(true, Ordering::Relaxed);

        while !stop.load(Ordering::Relaxed) {
            match stream.read(&mut chunk) {
                Ok(0) => break,
                Ok(n) => buf.extend_from_slice(&chunk[..n]),
                Err(e) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => {
                    continue;
                }
                Err(_) => break,
            }
            while buf.len() >= 8 {
                let obj = read_u32(&buf, 0).unwrap_or(0);
                let header = read_u32(&buf, 4).unwrap_or(0);
                let opcode = (header & 0xffff) as u16;
                let size = (header >> 16) as usize;
                if size < 8 || buf.len() < size {
                    break;
                }
                match parse_idle_wire_event(obj, opcode) {
                    Some(IdleWireEvent::Idled) => raw_idle.store(true, Ordering::Relaxed),
                    Some(IdleWireEvent::Resumed) => raw_idle.store(false, Ordering::Relaxed),
                    None => {}
                }
                if obj == WL_DISPLAY_ID && opcode == WL_DISPLAY_ERROR_EVENT {
                    stop.store(true, Ordering::Relaxed);
                }
                buf.drain(..size);
            }
        }

        let mut teardown = Vec::new();
        teardown.extend_from_slice(&wl_msg(
            IDLE_NOTIFICATION_ID,
            EXT_IDLE_NOTIFICATION_DESTROY,
            &[],
        ));
        teardown.extend_from_slice(&wl_msg(IDLE_NOTIFIER_ID, EXT_IDLE_NOTIFIER_DESTROY, &[]));
        let _ = stream.write_all(&teardown);
    });
}

#[derive(Default)]
pub struct IdleMonitorManager {
    next_id: AtomicU64,
    monitors: Mutex<HashMap<u64, MonitorEntry>>,
}

impl IdleMonitorManager {
    pub fn new() -> Self {
        Self {
            next_id: AtomicU64::new(1),
            monitors: Mutex::new(HashMap::new()),
        }
    }

    pub fn create(&self, timeout_ms: u32, respect_inhibitors: bool, enabled: bool) -> u64 {
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        let raw_idle = Arc::new(AtomicBool::new(false));
        let backend_ready = Arc::new(AtomicBool::new(false));
        let stop = Arc::new(AtomicBool::new(false));
        if enabled && timeout_ms > 0 {
            spawn_wayland_idle_worker(
                timeout_ms,
                respect_inhibitors,
                Arc::clone(&raw_idle),
                Arc::clone(&backend_ready),
                Arc::clone(&stop),
            );
        }
        if let Ok(mut map) = self.monitors.lock() {
            map.insert(
                id,
                MonitorEntry {
                    timeout_ms,
                    respect_inhibitors,
                    enabled,
                    raw_idle,
                    backend_ready,
                    stop,
                },
            );
        }
        id
    }

    pub fn get(&self, id: u64) -> Option<IdleMonitorState> {
        let (timeout_ms, respect_inhibitors, enabled, raw_idle, backend_ready) = {
            let map = self.monitors.lock().ok()?;
            let entry = map.get(&id)?;
            (
                entry.timeout_ms,
                entry.respect_inhibitors,
                entry.enabled,
                entry.raw_idle.load(Ordering::Relaxed),
                entry.backend_ready.load(Ordering::Relaxed),
            )
        };
        let media_playing = if enabled && respect_inhibitors && raw_idle {
            HardwareManager::any_mpris_playing()
        } else {
            false
        };
        Some(IdleMonitorState {
            id,
            timeout_ms,
            respect_inhibitors,
            enabled,
            is_idle: evaluate_effective_idle(raw_idle, enabled, respect_inhibitors, media_playing),
            backend_ready,
        })
    }

    pub fn update(
        &self,
        id: u64,
        timeout_ms: u32,
        respect_inhibitors: bool,
        enabled: bool,
    ) -> bool {
        let Ok(mut map) = self.monitors.lock() else {
            return false;
        };
        let Some(entry) = map.get_mut(&id) else {
            return false;
        };
        entry.stop.store(true, Ordering::Relaxed);
        entry.raw_idle.store(false, Ordering::Relaxed);
        entry.backend_ready.store(false, Ordering::Relaxed);
        entry.timeout_ms = timeout_ms;
        entry.respect_inhibitors = respect_inhibitors;
        entry.enabled = enabled;
        entry.stop = Arc::new(AtomicBool::new(false));
        if enabled && timeout_ms > 0 {
            spawn_wayland_idle_worker(
                timeout_ms,
                respect_inhibitors,
                Arc::clone(&entry.raw_idle),
                Arc::clone(&entry.backend_ready),
                Arc::clone(&entry.stop),
            );
        }
        true
    }

    pub fn destroy(&self, id: u64) -> bool {
        let Ok(mut map) = self.monitors.lock() else {
            return false;
        };
        if let Some(entry) = map.remove(&id) {
            entry.stop.store(true, Ordering::Relaxed);
            true
        } else {
            false
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SleepCommands {
    pub lock: String,
    pub before: String,
    pub after: String,
}

impl Default for SleepCommands {
    fn default() -> Self {
        Self {
            lock: "wiredos lock".into(),
            before: "loginctl lock-session".into(),
            after: "wiredos screen on".into(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct IdleListenerSpec {
    pub timeout: u64,
    #[serde(default)]
    pub on_timeout: Option<String>,
    #[serde(default)]
    pub on_resume: Option<String>,
}

impl Default for IdleListenerSpec {
    fn default() -> Self {
        Self {
            timeout: 60,
            on_timeout: None,
            on_resume: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NativeIdleAction {
    Lock,
    ScreenOff,
    ScreenOn,
    Suspend,
    BrightnessSave(String),
    BrightnessRestore,
    CustomCommand(String),
}

pub fn parse_native_idle_action(cmd: &str) -> Option<NativeIdleAction> {
    let trimmed = cmd.trim();
    if trimmed.is_empty() {
        return None;
    }
    match trimmed {
        "wiredos lock" | "loginctl lock-session" | "loginctl lock-sessions" => {
            Some(NativeIdleAction::Lock)
        }
        "wiredos screen off" => Some(NativeIdleAction::ScreenOff),
        "wiredos screen on" => Some(NativeIdleAction::ScreenOn),
        "wiredos suspend" | "systemctl suspend" => Some(NativeIdleAction::Suspend),
        "wiredos brightness -r" => Some(NativeIdleAction::BrightnessRestore),
        other => {
            if let Some(rest) = other.strip_prefix("wiredos brightness ") {
                let target = rest
                    .split_whitespace()
                    .find(|tok| *tok != "-s" && *tok != "-r")
                    .unwrap_or("10")
                    .to_string();
                return Some(NativeIdleAction::BrightnessSave(target));
            }
            Some(NativeIdleAction::CustomCommand(other.to_string()))
        }
    }
}

pub fn should_use_internal_sleep_lock(before_sleep_cmd: &str) -> bool {
    let cmd = before_sleep_cmd.trim();
    cmd == "loginctl lock-session" || cmd == "loginctl lock-sessions" || cmd == "wiredos lock"
}

pub fn load_idle_config_from_disk() -> (SleepCommands, Vec<IdleListenerSpec>) {
    let cfg_path = std::env::var_os("XDG_CONFIG_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| crate::shared::paths::home_dir().join(".config"))
        .join("wiredos/config/system.json");

    let default_listeners = vec![
        IdleListenerSpec {
            timeout: 150,
            on_timeout: Some("wiredos brightness 10 -s".into()),
            on_resume: Some("wiredos brightness -r".into()),
        },
        IdleListenerSpec {
            timeout: 300,
            on_timeout: Some("loginctl lock-session".into()),
            on_resume: None,
        },
        IdleListenerSpec {
            timeout: 330,
            on_timeout: Some("wiredos screen off".into()),
            on_resume: Some("wiredos screen on".into()),
        },
        IdleListenerSpec {
            timeout: 1800,
            on_timeout: Some("wiredos suspend".into()),
            on_resume: None,
        },
    ];

    let Ok(raw) = fs::read_to_string(cfg_path) else {
        return (SleepCommands::default(), default_listeners);
    };
    let Ok(doc) = serde_json::from_str::<serde_json::Value>(&raw) else {
        return (SleepCommands::default(), default_listeners);
    };
    let Some(idle) = doc.get("idle") else {
        return (SleepCommands::default(), default_listeners);
    };
    let mut cmds = SleepCommands::default();
    if let Some(gen_obj) = idle.get("general") {
        if let Some(s) = gen_obj.get("lock_cmd").and_then(serde_json::Value::as_str) {
            cmds.lock = s.to_string();
        }
        if let Some(s) = gen_obj
            .get("before_sleep_cmd")
            .and_then(serde_json::Value::as_str)
        {
            cmds.before = s.to_string();
        }
        if let Some(s) = gen_obj
            .get("after_sleep_cmd")
            .and_then(serde_json::Value::as_str)
        {
            cmds.after = s.to_string();
        }
    }
    let listeners = idle
        .get("listeners")
        .and_then(|v| serde_json::from_value::<Vec<IdleListenerSpec>>(v.clone()).ok())
        .unwrap_or(default_listeners);
    (cmds, listeners)
}

#[derive(Debug, Default)]
pub struct IdleServiceState {
    pub elapsed_idle_secs: u64,
    pub triggered_indices: Vec<usize>,
}

impl IdleServiceState {
    pub fn tick_and_collect_triggers(&mut self, listeners: &[IdleListenerSpec]) -> Vec<String> {
        self.elapsed_idle_secs = self.elapsed_idle_secs.saturating_add(1);
        let mut to_run = Vec::new();
        for (i, listener) in listeners.iter().enumerate() {
            let threshold = if listener.timeout == 0 {
                60
            } else {
                listener.timeout
            };
            if self.elapsed_idle_secs >= threshold && !self.triggered_indices.contains(&i) {
                if let Some(ref cmd) = listener.on_timeout
                    && !cmd.trim().is_empty()
                {
                    to_run.push(cmd.clone());
                }
                self.triggered_indices.push(i);
            }
        }
        to_run
    }

    pub fn reset_and_collect_resumes(&mut self, listeners: &[IdleListenerSpec]) -> Vec<String> {
        let mut to_run = Vec::new();
        for &idx in self.triggered_indices.iter().rev() {
            if let Some(listener) = listeners.get(idx)
                && let Some(ref cmd) = listener.on_resume
                && !cmd.trim().is_empty()
            {
                to_run.push(cmd.clone());
            }
        }
        self.elapsed_idle_secs = 0;
        self.triggered_indices.clear();
        to_run
    }
}

pub fn spawn_sleep_dbus_watcher<F>(on_event: F)
where
    F: Fn(&'static str) + Send + Sync + 'static,
{
    crate::shared::dbus::spawn_watcher(async move {
        let Ok(conn) = crate::shared::dbus::system_connection().await else {
            return;
        };
        let Ok(sleep_rule) = MatchRule::builder()
            .msg_type(zbus::message::Type::Signal)
            .interface("org.freedesktop.login1.Manager")
            .and_then(|b| b.member("PrepareForSleep"))
            .map(|b| b.build())
        else {
            return;
        };
        let Ok(lock_rule) = MatchRule::builder()
            .msg_type(zbus::message::Type::Signal)
            .interface("org.freedesktop.login1.Session")
            .and_then(|b| b.member("Lock"))
            .map(|b| b.build())
        else {
            return;
        };

        let Ok(proxy) = zbus::fdo::DBusProxy::new(&conn).await else {
            return;
        };
        let _ = proxy.add_match_rule(sleep_rule).await;
        let _ = proxy.add_match_rule(lock_rule).await;

        let mut stream = zbus::MessageStream::from(&conn);
        while let Some(msg_res) = stream.next().await {
            let Ok(msg) = msg_res else {
                continue;
            };
            let hdr = msg.header();
            match hdr.member().map(|m| m.as_str()) {
                Some("PrepareForSleep") => {
                    if let Ok(sleeping) = msg.body().deserialize::<bool>() {
                        on_event(if sleeping { "SUSPEND" } else { "WAKE" });
                    }
                }
                Some("Lock") => on_event("LOCK"),
                _ => {}
            }
        }
    });
}

pub fn spawn_master_idle_loop<F>(manager: Arc<IdleMonitorManager>, execute_cmd: F)
where
    F: Fn(&str) + Send + Sync + 'static,
{
    std::thread::spawn(move || {
        let master_id = manager.create(1000, true, true);
        let mut engine = IdleServiceState::default();
        let mut was_idle = false;
        let mut listeners = load_idle_config_from_disk().1;
        let mut rescan_counter = 0u32;

        loop {
            std::thread::sleep(Duration::from_secs(1));
            rescan_counter = rescan_counter.wrapping_add(1);
            if rescan_counter.is_multiple_of(15) {
                listeners = load_idle_config_from_disk().1;
            }
            let is_idle = manager
                .get(master_id)
                .map(|s| s.is_idle && s.backend_ready)
                .unwrap_or(false);
            if is_idle {
                if !was_idle {
                    listeners = load_idle_config_from_disk().1;
                    was_idle = true;
                }
                for cmd in engine.tick_and_collect_triggers(&listeners) {
                    execute_cmd(&cmd);
                }
            } else if was_idle {
                was_idle = false;
                for cmd in engine.reset_and_collect_resumes(&listeners) {
                    execute_cmd(&cmd);
                }
            }
        }
    });
}

#[cfg(test)]
#[path = "../../test/idle/tests.rs"]
mod tests;
