//! (`mods.*`): `apply_status`, `request` y todas las `op_*`.

use super::*;

/// `ModsService.applyStatus` (:33-48). The backend owns `restartRequired`
/// (never latched locally); `modsEnabled` is the negation of `modsDisabled`.
pub(super) fn apply_status(ui: &Rc<ModsUi>, result: &Value) {
    ui.mods.replace(
        result
            .get("mods")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default(),
    );
    ui.base_version.replace(
        result
            .get("baseVersion")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
    );
    ui.base_revision.replace(
        result
            .get("baseRevision")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
    );
    ui.active_generation.replace(
        result
            .get("activeGeneration")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
    );
    ui.previous_generation.replace(
        result
            .get("previousGeneration")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
    );
    ui.generation_current.set(
        result
            .get("generationCurrent")
            .and_then(Value::as_bool)
            .unwrap_or(true),
    );
    ui.generation_error.replace(
        result
            .get("generationError")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
    );
    ui.bypass_version_check.set(
        result
            .get("bypassVersionCheck")
            .and_then(Value::as_bool)
            .unwrap_or(false),
    );
    ui.mods_enabled.set(
        !result
            .get("modsDisabled")
            .and_then(Value::as_bool)
            .unwrap_or(false),
    );
    ui.restart_required.set(
        result
            .get("restartRequired")
            .and_then(Value::as_bool)
            .unwrap_or(false),
    );
    ui.loaded.set(true);
}

/// `ModsService.request` (:50-70): busy guard, clears the three message
/// fields, then applies the status (or the error) and fires the optional
/// success hook. `requires_restart` latches the banner only when the daemon
/// payload leaves `restartRequired` undefined.
pub(super) fn request(
    ui: &Rc<ModsUi>,
    method: &'static str,
    params: Value,
    success_message_key: &str,
    requires_restart: bool,
    on_success: Rc<dyn Fn(&Value)>,
) {
    if ui.busy.get() {
        return;
    }
    ui.busy.set(true);
    ui.error_message.replace(String::new());
    ui.status_message.replace(String::new());
    ui.status_message_key.replace(String::new());
    sync_action_buttons(ui);
    let ui2 = Rc::clone(ui);
    let success_key = success_message_key.to_string();
    crate::shell::backend::async_call(method, params, move |result| {
        ui2.busy.set(false);
        match result {
            Err(err) => {
                ui2.error_message.replace(err);
            }
            Ok(value) => {
                apply_status(&ui2, &value);
                ui2.status_message_key.replace(success_key.clone());
                if requires_restart && value.get("restartRequired").is_none() {
                    ui2.restart_required.set(true);
                }
                on_success(&value);
            }
        }
        sync_action_buttons(&ui2);
        rebuild_all(&ui2);
    });
}

/// `ModsService.refresh` (:72-74).
pub(super) fn op_refresh(ui: &Rc<ModsUi>) {
    request(
        ui,
        "mods.status",
        serde_json::json!({}),
        "",
        false,
        Rc::new(|_| {}),
    );
}

/// `ModsService.install` (:76-79) + `Connections.onInstalled` (panel :249-255):
/// a successful install clears the source input when it still matches.
pub(super) fn op_install(ui: &Rc<ModsUi>, source: &str) {
    let ui2 = Rc::clone(ui);
    let source2 = source.to_string();
    request(
        ui,
        "mods.install",
        serde_json::json!({ "source": source }),
        "mods.status_installed",
        false,
        Rc::new(move |_| {
            if let Some(entry) = ui2.source_input.borrow().as_ref()
                && entry.text().trim() == source2.as_str()
            {
                entry.set_text("");
            }
        }),
    );
}

/// `ModsService.installDependencies` (:81-83).
pub(super) fn op_install_dependencies(ui: &Rc<ModsUi>, id: &str) {
    request(
        ui,
        "mods.installDependencies",
        serde_json::json!({ "id": id }),
        "mods.status_dependencies_installed",
        true,
        Rc::new(|_| {}),
    );
}

/// `ModsService.setEnabled` (:85-87).
pub(super) fn op_set_enabled(ui: &Rc<ModsUi>, id: &str, enabled: bool) {
    let key = if enabled {
        "mods.status_enabled"
    } else {
        "mods.status_disabled"
    };
    request(
        ui,
        "mods.setEnabled",
        serde_json::json!({ "id": id, "enabled": enabled }),
        key,
        true,
        Rc::new(|_| {}),
    );
}

/// `ModsService.update` (:89-91).
pub(super) fn op_update(ui: &Rc<ModsUi>, id: &str, enabled: bool) {
    request(
        ui,
        "mods.update",
        serde_json::json!({ "id": id }),
        "mods.status_updated",
        enabled,
        Rc::new(|_| {}),
    );
}

/// `ModsService.remove` (:93-95).
pub(super) fn op_remove(ui: &Rc<ModsUi>, id: &str, enabled: bool) {
    request(
        ui,
        "mods.remove",
        serde_json::json!({ "id": id }),
        "mods.status_removed",
        enabled,
        Rc::new(|_| {}),
    );
}

/// `ModsService.move` (:97-99). The daemon contract carries `"up"`/`"down"`
/// ±1 is dropped by the daemon, so the Rust panel sends the canonical form.
pub(super) fn op_move(ui: &Rc<ModsUi>, id: &str, direction: &str) {
    let requires_restart = !ui.active_generation.borrow().is_empty();
    request(
        ui,
        "mods.move",
        serde_json::json!({ "id": id, "direction": direction }),
        "mods.status_order_updated",
        requires_restart,
        Rc::new(|_| {}),
    );
}

/// `ModsService.moveTo` (:101-103) — drag reorder landing position.
pub(super) fn op_move_to(ui: &Rc<ModsUi>, id: &str, position: i32) {
    let requires_restart = !ui.active_generation.borrow().is_empty();
    request(
        ui,
        "mods.move",
        serde_json::json!({ "id": id, "position": position }),
        "mods.status_order_updated",
        requires_restart,
        Rc::new(|_| {}),
    );
}

/// `ModsService.rebuild` (:105-107).
pub(super) fn op_rebuild(ui: &Rc<ModsUi>) {
    request(
        ui,
        "mods.rebuild",
        serde_json::json!({}),
        "mods.status_rebuilt",
        true,
        Rc::new(|_| {}),
    );
}

/// `ModsService.setBypassVersionCheck` (:109-111).
pub(super) fn op_set_bypass(ui: &Rc<ModsUi>, enabled: bool) {
    request(
        ui,
        "mods.setBypassVersionCheck",
        serde_json::json!({ "enabled": enabled }),
        "mods.status_bypass_saved",
        false,
        Rc::new(|_| {}),
    );
}

/// `ModsService.setModsEnabled` (:113-119) — the restart banner is latched
/// locally because the daemon always serializes `restartRequired: false`.
pub(super) fn op_set_mods_enabled(ui: &Rc<ModsUi>, enabled: bool) {
    let ui2 = Rc::clone(ui);
    request(
        ui,
        "mods.setModsEnabled",
        serde_json::json!({ "enabled": enabled }),
        "mods.status_mods_toggled",
        false,
        Rc::new(move |_| {
            ui2.restart_required.set(true);
        }),
    );
}

/// `ModsService.rollback` (:121-123).
pub(super) fn op_rollback(ui: &Rc<ModsUi>) {
    request(
        ui,
        "mods.rollback",
        serde_json::json!({}),
        "mods.status_rolled_back",
        true,
        Rc::new(|_| {}),
    );
}
