//! Protocol: line-delimited JSON-RPC over `$XDG_RUNTIME_DIR/wiredos.sock` (fallback `/tmp/wiredos.sock`).

use gtk4::glib;
use std::cell::RefCell;
use std::collections::HashMap;
use std::io::{BufRead, BufReader, ErrorKind, Write};
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::sync::{Arc, OnceLock, RwLock};
use std::time::Duration;

#[derive(Debug, Clone, PartialEq)]
pub struct SubscriptionEvent {
    pub service: String,
    pub data: serde_json::Value,
}

/// Shared subscription callback stored in the hub registry.
type SubscriptionCallback = Arc<dyn Fn(String, serde_json::Value) + 'static>;

/// One registered subscription. Only ever touched on the GLib main thread.
struct HubEntry {
    services: Vec<String>,
    callback: SubscriptionCallback,
    active: bool,
}

struct HubState {
    entries: HashMap<u64, HubEntry>,
    next_id: u64,
    hub_started: bool,
}

impl Default for HubState {
    fn default() -> Self {
        Self {
            entries: HashMap::new(),
            next_id: 1,
            hub_started: false,
        }
    }
}

thread_local! {
    /// Registry of live subscriptions. The hub (one shared daemon connection +
    /// one reader thread) starts on the first [`add_subscription`] and runs for
    /// the process lifetime. There are always persistent subscribers (the `ui`,
    /// `sleep`/`preset`/`wallpaper` and `vault.prompt` guards moved into the
    /// IPC pump closure in `build_ui`), so it never drains to idle in practice.
    static HUB: RefCell<HubState> = RefCell::new(HubState::default());
}

/// Handle to a live subscription. Dropping it (or calling
/// [`SubscriptionHandle::remove`]) unregisters it from the shared hub. Created,
/// toggled and dropped on the GLib main thread.
pub struct SubscriptionHandle {
    id: u64,
}

impl SubscriptionHandle {
    /// subscription's events. Unlike the old per-connection model this does not
    /// reconnect (the hub connection is shared); events simply stop/start being
    /// delivered. Consumers that need fresh state on resume fetch it via RPC
    /// (e.g. the metrics tab loads `systemmonitor.static` with `async_call`).
    pub fn set_active(&self, active: bool) {
        let _ = HUB.try_with(|h| {
            if let Some(entry) = h.borrow_mut().entries.get_mut(&self.id) {
                entry.active = active;
            }
        });
    }
}

impl Drop for SubscriptionHandle {
    fn drop(&mut self) {
        unsubscribe(self.id);
    }
}

/// Removes a subscription from the registry. Best-effort: a destroyed
/// thread-local (process teardown) simply leaves nothing to remove.
fn unsubscribe(id: u64) {
    let _ = HUB.try_with(|h| {
        h.borrow_mut().entries.remove(&id);
    });
}

pub fn socket_path() -> PathBuf {
    let runtime = std::env::var_os("XDG_RUNTIME_DIR")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/tmp"));
    runtime.join("wiredos.sock")
}

pub fn format_rpc_request(id: u64, method: &str, params: &serde_json::Value) -> String {
    format!(
        "{}\n",
        serde_json::json!({"id": id, "method": method, "params": params})
    )
}

pub fn format_subscribe_request(id: u64, services: &[String]) -> String {
    format_rpc_request(
        id,
        "subscribe",
        &serde_json::json!({ "services": services }),
    )
}

/// Parses a streamed line into its `{service, data}` pair (no filtering).
fn parse_subscription_event(line: &str) -> Option<SubscriptionEvent> {
    let trimmed = line.trim();
    if trimmed.is_empty() {
        return None;
    }
    let msg: serde_json::Value = serde_json::from_str(trimmed).ok()?;
    let ev = msg.get("result")?;
    let service = ev.get("service").and_then(|v| v.as_str())?;
    Some(SubscriptionEvent {
        service: service.to_string(),
        data: ev.get("data").cloned().unwrap_or(serde_json::Value::Null),
    })
}

/// Prefix match: an empty filter allows all; `"compositor"` matches
/// `"compositor"` and `"compositor.state"` but not `"compositorx"`.
fn service_matches_filter(service: &str, services_filter: &[String]) -> bool {
    services_filter.is_empty()
        || services_filter.iter().any(|prefix| {
            service == prefix
                || service
                    .strip_prefix(prefix.as_str())
                    .is_some_and(|rest| rest.starts_with('.'))
        })
}

#[cfg_attr(not(test), allow(dead_code))]
/// Parses a streamed subscription event line and filters by `services_filter`
/// (empty filter allows all; prefix match allows e.g. `"compositor"` -> `"compositor.state"`).
pub fn parse_subscription_event_line(
    line: &str,
    services_filter: &[String],
) -> Option<SubscriptionEvent> {
    let ev = parse_subscription_event(line)?;
    if service_matches_filter(&ev.service, services_filter) {
        Some(ev)
    } else {
        None
    }
}

type AsyncCallback = Box<dyn FnOnce(Result<serde_json::Value, String>)>;

struct AsyncCallHub {
    next_id: std::cell::Cell<u64>,
    callbacks: std::rc::Rc<RefCell<std::collections::HashMap<u64, AsyncCallback>>>,
    tx: std::sync::mpsc::Sender<(u64, Result<serde_json::Value, String>)>,
    pipe: std::sync::Arc<crate::shell::event_pipe::EventPipe>,
}

thread_local! {
    static ASYNC_CALL_HUB: std::cell::OnceCell<AsyncCallHub> = const { std::cell::OnceCell::new() };
}

fn with_async_call_hub<R>(f: impl FnOnce(&AsyncCallHub) -> R) -> R {
    ASYNC_CALL_HUB.with(|cell| {
        let hub = cell.get_or_init(|| {
            let callbacks: std::rc::Rc<RefCell<std::collections::HashMap<u64, AsyncCallback>>> =
                std::rc::Rc::new(RefCell::new(std::collections::HashMap::new()));
            let (tx, rx) = std::sync::mpsc::channel::<(u64, Result<serde_json::Value, String>)>();
            let cb_drain = std::rc::Rc::clone(&callbacks);
            let pipe = std::sync::Arc::new(crate::shell::event_pipe::EventPipe::new(move || {
                let ready: Vec<_> = rx.try_iter().collect();
                for (id, result) in ready {
                    let cb = cb_drain.borrow_mut().remove(&id);
                    if let Some(cb) = cb {
                        cb(result);
                    }
                }
            }));
            AsyncCallHub {
                next_id: std::cell::Cell::new(1),
                callbacks,
                tx,
                pipe,
            }
        });
        f(hub)
    })
}

pub fn async_call<F>(method: &'static str, params: serde_json::Value, callback: F)
where
    F: FnOnce(Result<serde_json::Value, String>) + 'static,
{
    let (id, tx, pipe) = with_async_call_hub(|hub| {
        let id = hub.next_id.get();
        hub.next_id.set(id.wrapping_add(1).max(1));
        hub.callbacks.borrow_mut().insert(id, Box::new(callback));
        (id, hub.tx.clone(), std::sync::Arc::clone(&hub.pipe))
    });
    std::thread::spawn(move || {
        let result = call(method, params);
        if tx.send((id, result)).is_ok() {
            pipe.notify();
        }
    });
}

pub fn notify(method: &'static str, params: serde_json::Value) {
    std::thread::spawn(move || {
        let _ = call(method, params);
    });
}

/// `{service, data}` events on the GLib main loop.
///
/// All subscriptions share a single daemon connection and a single reader
/// thread (the "hub"); the broadcast stream is demultiplexed here by service
/// prefix on the main thread. This replaces the old one-thread-per-subscription
/// model (which spawned ~17 reader threads for ~17 subscriptions). The daemon
/// does not filter by service — `subscribe` registers the connection and
/// broadcasts every event to every subscriber (`ipc/config.rs`) — so one shared
/// connection receiving the full broadcast is enough.
///
/// Event-driven (no polling): the reader thread wakes the main loop through
/// [`crate::shell::event_pipe::EventPipe`] after every queued event, so the main loop
/// sleeps in `poll()` (0% CPU) while idle. Must be called on the GLib
/// main-context thread (all callers build UI on the main thread).
pub fn add_subscription<F>(services: Vec<String>, callback: F) -> SubscriptionHandle
where
    F: Fn(String, serde_json::Value) + 'static,
{
    let id = HUB
        .try_with(|h| {
            let mut h = h.borrow_mut();
            let id = h.next_id;
            h.next_id = h.next_id.wrapping_add(1);
            h.entries.insert(
                id,
                HubEntry {
                    services,
                    callback: Arc::new(callback),
                    active: true,
                },
            );
            id
        })
        .unwrap_or(u64::MAX);

    ensure_hub_started();

    SubscriptionHandle { id }
}

/// Starts the shared hub (one connection + one reader thread) on first use.
/// Idempotent: subsequent calls are no-ops once the hub is running.
fn ensure_hub_started() {
    let needs_start = HUB
        .try_with(|h| {
            let mut h = h.borrow_mut();
            if h.hub_started {
                false
            } else {
                h.hub_started = true;
                true
            }
        })
        .unwrap_or(false);
    if needs_start {
        start_hub();
    }
}

/// Opens the shared daemon connection plumbing and spawns the single reader
/// thread. The fd watch lives for the process lifetime; the reader thread
/// reconnects automatically if the connection drops.
fn start_hub() {
    let (sender, receiver) = std::sync::mpsc::channel::<SubscriptionEvent>();

    // fd watch on the main context: drains the queue and demultiplexes each
    // event to the matching active subscriptions. Lives for the process.
    let pipe = crate::shell::event_pipe::EventPipe::new(move || {
        while let Ok(ev) = receiver.try_recv() {
            dispatch_subscription_event(&ev);
        }
    });

    // Union of services at hub start, sent in the subscribe request for
    // semantic correctness (the daemon broadcasts regardless of the list).
    let services: Vec<String> = HUB
        .try_with(|h| {
            let mut union: Vec<String> = Vec::new();
            for entry in h.borrow().entries.values() {
                for svc in &entry.services {
                    if !union.contains(svc) {
                        union.push(svc.clone());
                    }
                }
            }
            union
        })
        .unwrap_or_default();

    std::thread::spawn(move || hub_reader_loop(sender, pipe, services));
}

/// The single reader thread: connects to the daemon, subscribes once, and
/// forwards every broadcast line to the main loop. Reconnects (and re-subscribes)
/// on connection loss, mirroring the old per-subscription retry behaviour.
fn hub_reader_loop(
    sender: std::sync::mpsc::Sender<SubscriptionEvent>,
    pipe: crate::shell::event_pipe::EventPipe,
    services: Vec<String>,
) {
    let sub_req = format_subscribe_request(1, &services);
    loop {
        let Ok(mut stream) = UnixStream::connect(socket_path()) else {
            std::thread::sleep(Duration::from_millis(1000));
            continue;
        };
        let _ = stream.set_read_timeout(Some(Duration::from_millis(250)));
        let _ = stream.set_write_timeout(Some(Duration::from_millis(500)));
        if stream.write_all(sub_req.as_bytes()).is_err() {
            std::thread::sleep(Duration::from_millis(1000));
            continue;
        }
        let mut reader = BufReader::new(stream);
        let mut line = String::new();
        loop {
            line.clear();
            match reader.read_line(&mut line) {
                Ok(0) => break,
                Ok(_) => {
                    if let Some(ev) = parse_subscription_event(&line) {
                        if sender.send(ev).is_err() {
                            return; // main loop gone
                        }
                        pipe.notify();
                    }
                }
                Err(e) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => {
                    continue;
                }
                Err(_) => break,
            }
        }
        // Connection dropped: back off briefly, then reconnect & re-subscribe.
        std::thread::sleep(Duration::from_millis(1000));
    }
}

/// Demultiplexes one event to every active subscription whose filter matches.
/// Runs on the GLib main thread (driven by the hub's EventPipe watch).
fn dispatch_subscription_event(ev: &SubscriptionEvent) {
    // Snapshot the matching callbacks first so the registry borrow is released
    // before any callback runs (a callback may register/unregister subscriptions).
    let matching: Vec<SubscriptionCallback> = HUB
        .try_with(|h| {
            let h = h.borrow();
            h.entries
                .values()
                .filter(|entry| {
                    entry.active && service_matches_filter(&ev.service, &entry.services)
                })
                .map(|entry| Arc::clone(&entry.callback))
                .collect()
        })
        .unwrap_or_default();

    for callback in matching {
        callback(ev.service.clone(), ev.data.clone());
    }
}

pub fn call(method: &str, params: serde_json::Value) -> Result<serde_json::Value, String> {
    let socket = socket_path();
    let stream =
        UnixStream::connect(&socket).map_err(|error| format!("{}: {}", socket.display(), error))?;
    stream
        .set_read_timeout(Some(Duration::from_secs(4)))
        .map_err(|error| error.to_string())?;
    stream
        .set_write_timeout(Some(Duration::from_secs(2)))
        .map_err(|error| error.to_string())?;
    let mut writer = stream.try_clone().map_err(|error| error.to_string())?;
    writer
        .write_all(format_rpc_request(1, method, &params).as_bytes())
        .map_err(|error| error.to_string())?;
    let mut response = String::new();
    BufReader::new(stream)
        .read_line(&mut response)
        .map_err(|error| error.to_string())?;
    let response: serde_json::Value =
        serde_json::from_str(&response).map_err(|error| error.to_string())?;
    if let Some(error) = response.get("error") {
        return Err(error.to_string());
    }
    response
        .get("result")
        .cloned()
        .ok_or_else(|| "empty daemon response".into())
}

#[derive(Default)]
struct StateClientCache {
    initialized: bool,
    data: serde_json::Map<String, serde_json::Value>,
}

impl StateClientCache {
    fn apply_loaded(&mut self, value: serde_json::Value) -> bool {
        self.data = value.as_object().cloned().unwrap_or_default();
        let was_initialized = self.initialized;
        self.initialized = true;
        !was_initialized
    }

    fn get(&self, key: &str, default: serde_json::Value) -> serde_json::Value {
        if key.is_empty() {
            return default;
        }
        match self.data.get(key) {
            Some(v) if !v.is_null() => v.clone(),
            _ => default,
        }
    }

    #[cfg_attr(not(test), allow(dead_code))]
    fn set(&mut self, key: &str, value: serde_json::Value) -> bool {
        if !self.initialized || key.is_empty() {
            return false;
        }
        self.data.insert(key.to_owned(), value);
        true
    }

    #[cfg_attr(not(test), allow(dead_code))]
    fn clear(&mut self) {
        self.data.clear();
    }
}

static STATE_CLIENT: OnceLock<RwLock<StateClientCache>> = OnceLock::new();

fn state_cache() -> &'static RwLock<StateClientCache> {
    STATE_CLIENT.get_or_init(|| RwLock::new(StateClientCache::default()))
}

pub fn state_load<F>(on_loaded: F)
where
    F: FnOnce() + 'static,
{
    async_call("config.statesGet", serde_json::json!({}), move |result| {
        let value = match result {
            Ok(v) if v.is_object() => v,
            Ok(_) => serde_json::json!({}),
            Err(_) => crate::shared::state::get()
                .ok()
                .filter(|v| v.is_object())
                .unwrap_or_else(|| serde_json::json!({})),
        };
        let first_init = state_cache()
            .write()
            .unwrap_or_else(|e| e.into_inner())
            .apply_loaded(value);
        if first_init {
            on_loaded();
        }
    });
}

pub fn state_schedule_initial_load<F>(on_loaded: F)
where
    F: FnOnce() + 'static,
{
    glib::timeout_add_local_once(Duration::from_millis(50), move || {
        let initialized = state_cache()
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .initialized;
        if !initialized {
            state_load(on_loaded);
        }
    });
}

pub fn state_get(key: &str, default: serde_json::Value) -> serde_json::Value {
    let guard = state_cache().read().unwrap_or_else(|e| e.into_inner());
    if guard.initialized {
        guard.get(key, default)
    } else {
        drop(guard);
        crate::shared::state::get()
            .ok()
            .and_then(|doc| doc.get(key).cloned())
            .filter(|v| !v.is_null())
            .unwrap_or(default)
    }
}

pub fn state_set_persisted(key: &str, value: serde_json::Value) {
    let key_owned = key.to_owned();
    {
        let mut guard = state_cache().write().unwrap_or_else(|e| e.into_inner());
        if guard.initialized && !key_owned.is_empty() {
            guard.data.insert(key_owned.clone(), value.clone());
        }
    }
    std::thread::spawn(move || {
        if call(
            "config.stateSet",
            serde_json::json!({ "key": key_owned, "value": value }),
        )
        .is_err()
        {
            let _ = crate::shared::state::set(&key_owned, value);
        }
    });
}

pub fn systray_hidden() -> Vec<String> {
    let raw = state_get("systrayHidden", serde_json::json!([]));
    crate::shared::state::parse_systray_hidden(Some(&raw))
}

pub fn set_systray_hidden(ids: &[String]) {
    let arr =
        serde_json::Value::Array(ids.iter().cloned().map(serde_json::Value::String).collect());
    state_set_persisted("systrayHidden", arr);
}

/// Tanda 2 deviation (user request): persisted drag order of the tray
/// overflow popup (`systrayOrder`), same wire shape as `systrayHidden`.
pub fn systray_order() -> Vec<String> {
    let raw = state_get("systrayOrder", serde_json::json!([]));
    crate::shared::state::parse_systray_order(Some(&raw))
}

pub fn set_systray_order(ids: &[String]) {
    let arr =
        serde_json::Value::Array(ids.iter().cloned().map(serde_json::Value::String).collect());
    state_set_persisted("systrayOrder", arr);
}

#[cfg(test)]
#[path = "../../test/backend/tests.rs"]
mod tests;
