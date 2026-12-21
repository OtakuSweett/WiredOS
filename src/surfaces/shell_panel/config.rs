//! Lectura/escritura de `config/shell*.json` del panel: helpers tipados,
//! marca de suciedad, escritura de claves y apply/discard de cambios.

use super::*;

// ── Config plumbing (`config/<module>.json` + dirty state) ──

pub(super) fn shell_bool(module: &str, key: &str, default: bool) -> bool {
    crate::shell::config::WiredConfig::qml_module_bool(module, key, default)
}

pub(super) fn shell_int(module: &str, key: &str, default: i32) -> i32 {
    crate::shell::config::WiredConfig::qml_module_integer(module, key, default)
}

pub(super) fn shell_string(module: &str, key: &str, default: &str) -> String {
    crate::shell::config::WiredConfig::qml_module_string(module, key, default)
}

pub(super) fn shell_f64(module: &str, key: &str, default: f64) -> f64 {
    crate::shell::config::WiredConfig::qml_module_value(module, key)
        .and_then(|v| v.as_f64())
        .unwrap_or(default)
}

pub(super) fn shell_strings(module: &str, key: &str, default: &[&str]) -> Vec<String> {
    crate::shell::config::WiredConfig::qml_module_string_list(module, key, default)
}

pub(super) fn shell_dirty() -> bool {
    crate::shell::global_states::GlobalStatesCoordinator::shared()
        .state()
        .borrow()
        .shell_has_changes
}

/// `GlobalStates.markShellChanged()` — snapshot before the first edit.
fn mark_shell_changed() {
    if let Some(dir) = crate::shell::config::WiredConfig::qml_config_dir() {
        crate::shell::global_states::GlobalStatesCoordinator::shared()
            .state()
            .borrow_mut()
            .mark_shell_changed_at(&dir);
    }
}

/// `Config.<module>.<key> = value` after `GlobalStates.markShellChanged()`
/// a `visible:` binding (`bar.containBar`, `notch.noMediaDisplay`,
pub(super) fn write_shell(
    ui: &Rc<Ui>,
    module: &str,
    key: &str,
    value: Value,
    affects_visibility: bool,
) {
    mark_shell_changed();
    let _ = crate::shell::config::WiredConfig::set_qml_module_value(module, key, value);
    if affects_visibility {
        rebuild(ui);
    }
}

/// `Config.system.ocr.<key> = value` — the `ocr` field is a nested object;
/// merge into the current one so sibling languages survive. OCR keys never
/// drive a `visible:` binding, so no rebuild is needed.
pub(super) fn write_ocr(key: &str, value: Value) {
    mark_shell_changed();
    if let Some(dir) = crate::shell::config::WiredConfig::qml_config_dir() {
        let mut ocr = crate::shell::config::WiredConfig::read_qml_module_object_at(&dir, "system")
            .get("ocr")
            .and_then(Value::as_object)
            .cloned()
            .unwrap_or_default();
        ocr.insert(key.to_owned(), value);
        let _ = crate::shell::config::WiredConfig::set_qml_module_value(
            "system",
            "ocr",
            Value::Object(ocr),
        );
    }
}

/// `GlobalStates.applyShellChanges()`.
pub(super) fn apply_changes(ui: &Rc<Ui>) {
    if let Some(dir) = crate::shell::config::WiredConfig::qml_config_dir() {
        let _ = crate::shell::global_states::GlobalStatesCoordinator::shared()
            .state()
            .borrow_mut()
            .apply_shell_changes_at(&dir);
    }
    rebuild(ui);
}

/// `GlobalStates.discardShellChanges()` — restore the snapshot; every row
/// re-reads its config on the rebuild.
pub(super) fn discard_changes(ui: &Rc<Ui>) {
    if let Some(dir) = crate::shell::config::WiredConfig::qml_config_dir() {
        let _ = crate::shell::global_states::GlobalStatesCoordinator::shared()
            .state()
            .borrow_mut()
            .discard_shell_changes_at(&dir);
    }
    rebuild(ui);
}
