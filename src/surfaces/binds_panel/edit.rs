//! open/close/save, toggles, páginas de teclas/acciones y fade.

use super::*;

/// `openEditDialog` (:230-285) — initialize the edit form state and show the
/// edit view. `bind` is the source document object (WiredOS: the `{modifiers,
/// key, action}` entry; custom: the whole `{name, keys, actions, enabled}`
/// bind or the `addNewBind` template).
#[allow(clippy::too_many_arguments)]
pub(super) fn open_edit(
    ui: &Rc<BindsUi>,
    bind: Value,
    path: String,
    name: String,
    index: i32,
    is_wiredos: bool,
) {
    ui.editing_index.set(index);
    ui.editing_wiredos.set(is_wiredos);
    *ui.edit_path.borrow_mut() = path;
    *ui.edit_bind_name.borrow_mut() = name;

    if is_wiredos {
        // :236-249 — WiredOS binds keep the old format (single key).
        *ui.edit_name.borrow_mut() = String::new();
        *ui.edit_keys.borrow_mut() = vec![json!({
            "modifiers": bind.get("modifiers").and_then(Value::as_array).cloned().unwrap_or_default(),
            "key": bind.get("key").and_then(Value::as_str).unwrap_or(""),
        })];
        // `ensureAction(bindData.action || bindData)` (JS truthiness: a null
        // `action` falls back to the bind object itself).
        let source = bind.get("action").filter(|v| !v.is_null()).unwrap_or(&bind);
        let mut action = ensure_action(source).unwrap_or(Value::Null);
        // `Object.assign({ layouts: [] }, action)`.
        if let Some(obj) = action.as_object_mut() {
            obj.insert("layouts".to_string(), json!([]));
        }
        *ui.edit_actions.borrow_mut() = vec![action];
    } else {
        *ui.edit_name.borrow_mut() = bind
            .get("name")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        if bind.get("keys").is_some() && bind.get("actions").is_some() {
            // :254-261 — new format: deep clone + `ensureAction` + layouts.
            *ui.edit_keys.borrow_mut() = bind
                .get("keys")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();
            let mut actions = Vec::new();
            if let Some(list) = bind.get("actions").and_then(Value::as_array) {
                for action in list {
                    let mut fixed = ensure_action(action).unwrap_or_else(|| json!({}));
                    let layouts = action.get("layouts").cloned().unwrap_or_else(|| json!([]));
                    if let Some(obj) = fixed.as_object_mut() {
                        obj.insert("layouts".to_string(), layouts);
                    }
                    actions.push(fixed);
                }
            }
            *ui.edit_actions.borrow_mut() = actions;
        } else {
            // :262-274 — old format fallback.
            *ui.edit_keys.borrow_mut() = vec![json!({
                "modifiers": bind.get("modifiers").and_then(Value::as_array).cloned().unwrap_or_default(),
                "key": bind.get("key").and_then(Value::as_str).unwrap_or(""),
            })];
            let mut action = ensure_action(&bind).unwrap_or(Value::Null);
            if let Some(obj) = action.as_object_mut() {
                obj.insert("layouts".to_string(), json!([]));
            }
            *ui.edit_actions.borrow_mut() = vec![action];
        }
    }

    // :277-284 — reset pagers + scroll, then show.
    ui.current_key_page.set(0);
    ui.current_action_page.set(0);
    ui.edit_mode.set(true);
    rebuild_edit_view(ui);
    if let Some(edit) = ui.edit_container.borrow().as_ref() {
        edit.set_visible(true);
    }
    set_edit_mode_fade(ui, true);
}

/// `closeEditDialog` (:287-292) — discard without saving.
pub(super) fn close_edit(ui: &Rc<BindsUi>) {
    ui.edit_mode.set(false);
    ui.creating_new.set(false);
    ui.current_key_page.set(0);
    ui.current_action_page.set(0);
    set_edit_mode_fade(ui, false);
}

/// `addNewBind` (:473-501) — default custom bind template, switch category,
/// scroll to bottom (50ms timer), open the editor as "creating new".
pub(super) fn add_new_bind(ui: &Rc<BindsUi>) {
    let new_bind = json!({
        "name": "",
        "keys": [{ "modifiers": ["SUPER"], "key": "" }],
        "actions": [{ "id": "command.run", "args": default_args("command.run"), "layouts": [] }],
        "enabled": true
    });
    ui.category.set(Category::Custom);
    rebuild_list(ui);
    // `scrollToBottomTimer` (:523-529) — 50ms delayed scroll of the (soon
    // hidden) list to its bottom.
    let ui_c = Rc::clone(ui);
    glib::timeout_add_local_once(Duration::from_millis(50), move || {
        if let Some(scroller) = ui_c.list_scroller.borrow().as_ref() {
            let adj = scroller.vadjustment();
            adj.set_value(adj.upper() - adj.page_size());
        }
    });
    ui.creating_new.set(true);
    open_edit(ui, new_bind, String::new(), String::new(), -1, false);
}

/// Custom delegate `onToggleEnabled` (:764-779) — deep clone + invert
/// `enabled` (`!isEnabled` where `isEnabled = enabled !== false`).
pub(super) fn toggle_enabled(ui: &Rc<BindsUi>, index: usize) {
    let updated = {
        let doc = ui.doc.borrow();
        let Some(bind) = doc
            .get("custom")
            .and_then(Value::as_array)
            .and_then(|a| a.get(index))
        else {
            return;
        };
        let enabled = bind.get("enabled") != Some(&json!(false));
        let mut updated = bind.clone();
        if let Some(obj) = updated.as_object_mut() {
            obj.insert("enabled".to_string(), json!(!enabled));
        }
        updated
    };
    {
        let mut doc = ui.doc.borrow_mut();
        if let Some(custom) = doc.get_mut("custom").and_then(Value::as_array_mut)
            && index < custom.len()
        {
            custom[index] = updated;
        }
    }
    let _ = save_binds_doc(&ui.doc.borrow());
    rebuild_list(ui);
}

/// `deleteBind` (:503-521) — unbind via hyprctl, remove from `custom`, save,
/// leave edit mode.
pub(super) fn delete_bind(ui: &Rc<BindsUi>) {
    let index = ui.editing_index.get();
    if index < 0 {
        return;
    }
    let index = index as usize;
    let bind_to_delete = {
        let doc = ui.doc.borrow();
        doc.get("custom")
            .and_then(Value::as_array)
            .and_then(|a| a.get(index))
            .cloned()
    };
    let Some(bind) = bind_to_delete else { return };
    unbind_keybind(&bind);
    {
        let mut doc = ui.doc.borrow_mut();
        if let Some(custom) = doc.get_mut("custom").and_then(Value::as_array_mut)
            && index < custom.len()
        {
            custom.remove(index);
        }
    }
    let _ = save_binds_doc(&ui.doc.borrow());
    ui.edit_mode.set(false);
    set_edit_mode_fade(ui, false);
    rebuild_list(ui);
}

/// `saveEdit` (:319-384) — WiredOS: only the FIRST key + FIRST action are
/// create: push `{name, keys, actions, enabled: true}`; custom update:
/// replace at `editingIndex` preserving `enabled !== false`.
pub(super) fn save_edit(ui: &Rc<BindsUi>) {
    let keys = ui.edit_keys.borrow().clone();
    let actions = ui.edit_actions.borrow().clone();
    if ui.editing_wiredos.get() {
        // :320-345.
        let path = ui.edit_path.borrow().clone();
        let parts: Vec<&str> = path.split('.').collect();
        let first_key = keys
            .first()
            .cloned()
            .unwrap_or_else(|| json!({ "modifiers": [], "key": "" }));
        let modifiers = first_key
            .get("modifiers")
            .cloned()
            .unwrap_or_else(|| json!([]));
        let key = first_key.get("key").cloned().unwrap_or_else(|| json!(""));
        let first_action = actions.first().cloned();
        let mut doc = ui.doc.borrow_mut();
        let target = match parts.len() {
            2 => doc.pointer_mut(&format!("/wiredos/{}", parts[1])),
            3 => doc.pointer_mut(&format!("/wiredos/{}/{}", parts[1], parts[2])),
            _ => None,
        };
        if let Some(bind) = target
            && let Some(obj) = bind.as_object_mut()
        {
            obj.insert("modifiers".to_string(), modifiers);
            obj.insert("key".to_string(), key);
            match &first_action {
                Some(action) => {
                    obj.insert("action".to_string(), action.clone());
                }
                None => {
                    obj.remove("action");
                }
            }
        }
        drop(doc);
        let _ = save_binds_doc(&ui.doc.borrow());
    } else if ui.creating_new.get() {
        // :346-357.
        let mut doc = ui.doc.borrow_mut();
        if doc.get("custom").is_none()
            && let Some(obj) = doc.as_object_mut()
        {
            obj.insert("custom".to_string(), json!([]));
        }
        if let Some(custom) = doc.get_mut("custom").and_then(Value::as_array_mut) {
            custom.push(json!({
                "name": ui.edit_name.borrow().clone(),
                "keys": keys,
                "actions": actions,
                "enabled": true,
            }));
        }
        drop(doc);
        let _ = save_binds_doc(&ui.doc.borrow());
    } else {
        // :358-378.
        let index = ui.editing_index.get();
        if index >= 0 {
            let index = index as usize;
            let mut doc = ui.doc.borrow_mut();
            if let Some(custom) = doc.get_mut("custom").and_then(Value::as_array_mut)
                && let Some(bind) = custom.get(index)
            {
                let enabled = bind.get("enabled") != Some(&json!(false));
                let updated = json!({
                    "name": ui.edit_name.borrow().clone(),
                    "keys": keys,
                    "actions": actions,
                    "enabled": enabled,
                });
                if index < custom.len() {
                    custom[index] = updated;
                }
            }
            drop(doc);
            let _ = save_binds_doc(&ui.doc.borrow());
        }
    }
    // :380-383.
    ui.edit_mode.set(false);
    ui.creating_new.set(false);
    ui.current_key_page.set(0);
    ui.current_action_page.set(0);
    set_edit_mode_fade(ui, false);
    rebuild_list(ui);
}

/// `addKeyPage` (:176-184).
pub(super) fn add_key_page(ui: &Rc<BindsUi>) {
    let mut keys = ui.edit_keys.borrow_mut();
    keys.push(json!({ "modifiers": ["SUPER"], "key": "" }));
    ui.current_key_page.set(keys.len() - 1);
    drop(keys);
    rebuild_edit_view(ui);
}

/// `removeKeyPage` (:187-200) — rejected while a single page remains.
pub(super) fn remove_key_page(ui: &Rc<BindsUi>) {
    let mut keys = ui.edit_keys.borrow_mut();
    if keys.len() <= 1 {
        return;
    }
    let page = ui.current_key_page.get().min(keys.len() - 1);
    keys.remove(page);
    if ui.current_key_page.get() >= keys.len() {
        ui.current_key_page.set(keys.len() - 1);
    }
    drop(keys);
    rebuild_edit_view(ui);
}

/// `addActionPage` (:203-212).
pub(super) fn add_action_page(ui: &Rc<BindsUi>) {
    let mut actions = ui.edit_actions.borrow_mut();
    actions.push(json!({
        "id": "command.run",
        "args": default_args("command.run"),
        "layouts": [],
    }));
    ui.current_action_page.set(actions.len() - 1);
    drop(actions);
    rebuild_edit_view(ui);
}

/// `removeActionPage` (:215-228).
pub(super) fn remove_action_page(ui: &Rc<BindsUi>) {
    let mut actions = ui.edit_actions.borrow_mut();
    if actions.len() <= 1 {
        return;
    }
    let page = ui.current_action_page.get().min(actions.len() - 1);
    actions.remove(page);
    if ui.current_action_page.get() >= actions.len() {
        ui.current_action_page.set(actions.len() - 1);
    }
    drop(actions);
    rebuild_edit_view(ui);
}

/// `toggleModifier` (:299-317) — remove when present, else append.
pub(super) fn toggle_modifier(ui: &Rc<BindsUi>, modifier: &str) {
    let page = ui.current_key_page.get();
    let mut keys = ui.edit_keys.borrow_mut();
    let Some(key_obj) = keys.get_mut(page) else {
        return;
    };
    let mut mods = string_vec(key_obj.get("modifiers"));
    let mut found = false;
    mods.retain(|m| {
        if m == modifier {
            found = true;
            false
        } else {
            true
        }
    });
    if !found {
        mods.push(modifier.to_string());
    }
    let key = key_obj.get("key").cloned().unwrap_or_else(|| json!(""));
    if let Some(obj) = key_obj.as_object_mut() {
        obj.insert("modifiers".to_string(), json!(mods));
        obj.insert("key".to_string(), key);
    }
    drop(keys);
    rebuild_edit_view(ui);
}

/// `setCurrentAction` (:128-131) — new id + `defaultArgs`, layouts preserved.
pub(super) fn set_current_action(ui: &Rc<BindsUi>, action_id: &str) {
    let page = ui.current_action_page.get();
    let mut actions = ui.edit_actions.borrow_mut();
    let Some(action) = actions.get_mut(page) else {
        return;
    };
    let layouts = action.get("layouts").cloned().unwrap_or_else(|| json!([]));
    if let Some(obj) = action.as_object_mut() {
        obj.insert("id".to_string(), json!(action_id));
        obj.insert("args".to_string(), json!(default_args(action_id)));
        obj.insert("layouts".to_string(), layouts);
    }
    drop(actions);
    rebuild_edit_view(ui);
}

/// `updateCurrentActionArg` (:115-126) — copy args, set one key (no rebuild:
/// nothing visual depends on it while typing).
/// Updates one action argument under edit. Returns `false` when the state
/// cell was temporarily borrowed by a re-entrant signal path so the caller
/// can defer to the next idle tick instead of panicking (zero
/// `BorrowMutError`).
pub(super) fn update_current_action_arg(ui: &Rc<BindsUi>, key: &str, value: &str) -> bool {
    let page = ui.current_action_page.get();
    let Ok(mut actions) = ui.edit_actions.try_borrow_mut() else {
        return false;
    };
    let Some(action) = actions.get_mut(page) else {
        return true;
    };
    let mut next_args: Map<String, Value> = action
        .get("args")
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();
    next_args.insert(key.to_string(), json!(value));
    if let Some(obj) = action.as_object_mut() {
        obj.insert("args".to_string(), Value::Object(next_args));
    }
    true
}

/// `toggleLayout` (:158-173).
pub(super) fn toggle_layout(ui: &Rc<BindsUi>, layout: &str) {
    let page = ui.current_action_page.get();
    let mut actions = ui.edit_actions.borrow_mut();
    let Some(action) = actions.get_mut(page) else {
        return;
    };
    let mut layouts = string_vec(action.get("layouts"));
    if let Some(pos) = layouts.iter().position(|l| l == layout) {
        layouts.remove(pos);
    } else {
        layouts.push(layout.to_string());
    }
    if let Some(obj) = action.as_object_mut() {
        obj.insert("layouts".to_string(), json!(layouts));
    }
    drop(actions);
    rebuild_edit_view(ui);
}

// ── Edit-mode fade (opacity only; Translate x not reproducible) ──

pub(super) fn set_edit_mode_fade(ui: &Rc<BindsUi>, open: bool) {
    // :540-560/:671-691/:807-828 — Behavior enabled while animDuration > 0,
    // duration animDuration/2, easing OutQuart.
    let anim = crate::shell::config::WiredConfig::qml_theme_integer("animDuration", 300).max(0);
    let duration_ms = if anim > 0 { (anim / 2) as u32 } else { 0 };
    let target = if open { 1.0 } else { 0.0 };
    let now = glib::monotonic_time();
    let needs_tick = ui
        .fade_track
        .borrow_mut()
        .set_target(target, duration_ms, now);
    // `interactive: !root.editMode` (:669).
    if let Some(scroller) = ui.list_scroller.borrow().as_ref() {
        scroller.set_sensitive(!open);
    }
    apply_fade(ui);
    if !needs_tick {
        if !open {
            remove_edit_container(ui);
        }
        return;
    }
    if ui.fade_ticking.get() {
        return;
    }
    ui.fade_ticking.set(true);
    let ui_c = Rc::clone(ui);
    let id = glib::timeout_add_local(Duration::from_millis(16), move || {
        let now = glib::monotonic_time();
        let running = ui_c.fade_track.borrow_mut().advance(now);
        apply_fade(&ui_c);
        if running {
            glib::ControlFlow::Continue
        } else {
            ui_c.fade_ticking.set(false);
            *ui_c.fade_timer.borrow_mut() = None;
            if ui_c.fade_track.borrow().target <= 0.0 {
                remove_edit_container(&ui_c);
            }
            glib::ControlFlow::Break
        }
    });
    *ui.fade_timer.borrow_mut() = Some(id);
}

pub(super) fn apply_fade(ui: &Rc<BindsUi>) {
    let t = ui.fade_track.borrow().current;
    if let Some(header) = ui.header_box.borrow().as_ref() {
        header.set_opacity(1.0 - t);
    }
    if let Some(scroller) = ui.list_scroller.borrow().as_ref() {
        scroller.set_opacity(1.0 - t);
    }
    if let Some(edit) = ui.edit_container.borrow().as_ref() {
        edit.set_opacity(t);
    }
}

pub(super) fn remove_edit_container(ui: &Rc<BindsUi>) {
    if let Some(overlay) = ui.root_overlay.borrow().as_ref().cloned()
        && let Some(old) = ui.edit_container.borrow_mut().take()
    {
        overlay.remove_overlay(&old);
    }
}

/// Rebuilds the edit container (structural changes: pager navigation, action
/// selection, tag toggles). Text inputs update state in place instead, so
/// typing never loses focus.
pub(super) fn rebuild_edit_view(ui: &Rc<BindsUi>) {
    let Some(overlay) = ui.root_overlay.borrow().as_ref().cloned() else {
        return;
    };
    if let Some(old) = ui.edit_container.borrow_mut().take() {
        overlay.remove_overlay(&old);
    }
    let opacity = ui.fade_track.borrow().current;
    let container = build_edit_view(ui);
    container.set_opacity(opacity);
    overlay.add_overlay(&container);
    *ui.edit_container.borrow_mut() = Some(container);
}
