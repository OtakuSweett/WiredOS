//! Plumbing de config: mark_shell_changed + accessores read/write por sección.

use super::*;

// ── Config plumbing ──

fn mark_shell_changed() {
    if let Some(dir) = crate::shell::config::WiredConfig::qml_config_dir() {
        crate::shell::global_states::GlobalStatesCoordinator::shared()
            .state()
            .borrow_mut()
            .mark_shell_changed_at(&dir);
    }
}

/// `Config.weather.<key>` (module in the allow-list).
pub(super) fn weather_string(key: &str, default: &str) -> String {
    crate::shell::config::WiredConfig::qml_module_string("weather", key, default)
}

pub(super) fn write_weather(key: &str, value: Value) {
    let _ = crate::shell::config::WiredConfig::set_qml_module_value("weather", key, value);
}

/// `Config.system.language` (module in the allow-list).
pub(super) fn system_language() -> String {
    crate::shell::config::WiredConfig::qml_module_string("system", "language", "auto")
}

pub(super) fn write_system_language(value: &str) {
    let _ = crate::shell::config::WiredConfig::set_qml_module_value(
        "system",
        "language",
        Value::String(value.to_owned()),
    );
}

/// `Config.prefix.<key>` — the `prefix` module is NOT in the
/// `set_qml_module_value` allow-list; object read/write instead.
pub(super) fn prefix_string(key: &str) -> String {
    let Some(dir) = crate::shell::config::WiredConfig::qml_config_dir() else {
        return String::new();
    };
    crate::shell::config::WiredConfig::read_qml_module_object_at(&dir, "prefix")
        .get(key)
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned()
}

pub(super) fn write_prefix(key: &str, value: &str) {
    let Some(dir) = crate::shell::config::WiredConfig::qml_config_dir() else {
        return;
    };
    let mut obj = crate::shell::config::WiredConfig::read_qml_module_object_at(&dir, "prefix");
    obj.insert(key.to_owned(), Value::String(value.to_owned()));
    let _ = crate::shell::config::WiredConfig::write_qml_module_object_at(&dir, "prefix", &obj);
}

/// `Config.performance.<key>` — module NOT in the allow-list; missing keys
pub(super) fn perf_bool(key: &str) -> bool {
    let Some(dir) = crate::shell::config::WiredConfig::qml_config_dir() else {
        return false;
    };
    crate::shell::config::WiredConfig::read_qml_module_object_at(&dir, "performance")
        .get(key)
        .and_then(Value::as_bool)
        .unwrap_or(false)
}

pub(super) fn write_perf(key: &str, value: bool) {
    let Some(dir) = crate::shell::config::WiredConfig::qml_config_dir() else {
        return;
    };
    let mut obj = crate::shell::config::WiredConfig::read_qml_module_object_at(&dir, "performance");
    obj.insert(key.to_owned(), Value::Bool(value));
    let _ =
        crate::shell::config::WiredConfig::write_qml_module_object_at(&dir, "performance", &obj);
}

/// `Config.system.disks` (module in the allow-list).
pub(super) fn system_disks() -> Vec<String> {
    crate::shell::config::WiredConfig::system_disks()
}

pub(super) fn write_disks(disks: &[String]) {
    let _ = crate::shell::config::WiredConfig::set_qml_module_value(
        "system",
        "disks",
        Value::Array(
            disks
                .iter()
                .map(|d| Value::String(d.clone()))
                .collect::<Vec<Value>>(),
        ),
    );
}

/// `Config.system.idle` — nested object `{general: {...}, listeners: [...]}`.
fn idle_object() -> Value {
    let Some(dir) = crate::shell::config::WiredConfig::qml_config_dir() else {
        return json!({});
    };
    crate::shell::config::WiredConfig::read_qml_module_object_at(&dir, "system")
        .get("idle")
        .cloned()
        .unwrap_or_else(|| json!({}))
}

fn write_idle(idle: Value) {
    let Some(dir) = crate::shell::config::WiredConfig::qml_config_dir() else {
        return;
    };
    let mut system = crate::shell::config::WiredConfig::read_qml_module_object_at(&dir, "system");
    system.insert("idle".to_owned(), idle);
    let _ = crate::shell::config::WiredConfig::write_qml_module_object_at(&dir, "system", &system);
}

pub(super) fn idle_general_string(key: &str) -> String {
    idle_object()
        .get("general")
        .and_then(|g| g.get(key))
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned()
}

pub(super) fn write_idle_general(key: &str, value: &str) {
    let mut idle = idle_object();
    let mut general = idle
        .get("general")
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();
    general.insert(key.to_owned(), Value::String(value.to_owned()));
    idle["general"] = Value::Object(general);
    mark_shell_changed();
    write_idle(idle);
}

pub(super) fn idle_listeners() -> Vec<Value> {
    idle_object()
        .get("listeners")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default()
}

pub(super) fn write_idle_listeners(listeners: &[Value]) {
    let mut idle = idle_object();
    idle["listeners"] = Value::Array(listeners.to_vec());
    mark_shell_changed();
    write_idle(idle);
}

/// `Config.general.<key>` (module in the allow-list).
pub(super) fn general_string(key: &str, default: &str) -> String {
    crate::shell::config::WiredConfig::qml_module_string("general", key, default)
}

pub(super) fn write_general(key: &str, value: Value) {
    let _ = crate::shell::config::WiredConfig::set_qml_module_value("general", key, value);
}

pub(super) fn general_bool(key: &str, default: bool) -> bool {
    crate::shell::config::WiredConfig::qml_module_bool("general", key, default)
}

/// `Config.system.clipboard?.tmpfs ?? false` — nested object merge.
pub(super) fn clipboard_tmpfs() -> bool {
    let Some(dir) = crate::shell::config::WiredConfig::qml_config_dir() else {
        return false;
    };
    crate::shell::config::WiredConfig::read_qml_module_object_at(&dir, "system")
        .get("clipboard")
        .and_then(|c| c.get("tmpfs"))
        .and_then(Value::as_bool)
        .unwrap_or(false)
}

pub(super) fn write_clipboard_tmpfs(value: bool) {
    let Some(dir) = crate::shell::config::WiredConfig::qml_config_dir() else {
        return;
    };
    let mut system = crate::shell::config::WiredConfig::read_qml_module_object_at(&dir, "system");
    let mut clipboard = system
        .get("clipboard")
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();
    clipboard.insert("tmpfs".to_owned(), Value::Bool(value));
    system.insert("clipboard".to_owned(), Value::Object(clipboard));
    let _ = crate::shell::config::WiredConfig::write_qml_module_object_at(&dir, "system", &system);
    // `BackendService.call("clipboard.setTmpMode", {enabled: checked})`
    // boot as well.
    crate::shell::backend::async_call("clipboard.setTmpMode", json!({ "enabled": value }), |_| {});
}
