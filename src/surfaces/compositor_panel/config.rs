//! Plumbing de config del compositor (`config/compositor.json` + dirty state).

use super::*;

// ── Config plumbing (`config/compositor.json` + dirty state) ──

pub(super) fn comp_bool(key: &str, default: bool) -> bool {
    crate::shell::config::WiredConfig::qml_module_bool("compositor", key, default)
}

pub(super) fn comp_int(key: &str, default: i32) -> i32 {
    crate::shell::config::WiredConfig::qml_module_integer("compositor", key, default)
}

pub(super) fn comp_f64(key: &str, default: f64) -> f64 {
    crate::shell::config::WiredConfig::qml_module_value("compositor", key)
        .and_then(|v| v.as_f64())
        .unwrap_or(default)
}

pub(super) fn comp_strings(key: &str, default: &[&str]) -> Vec<String> {
    crate::shell::config::WiredConfig::qml_module_string_list("compositor", key, default)
}

/// `parseInt(...) || 0` (lines 893/907).
pub(super) fn shadow_offset_part(offset: &str, index: usize) -> i32 {
    offset
        .split(' ')
        .nth(index)
        .and_then(|part| {
            let trimmed = part.trim();
            let digits = trimmed.trim_start_matches(['-', '+']).chars();
            let mut num = String::new();
            for c in digits {
                if !c.is_ascii_digit() {
                    break;
                }
                num.push(c);
            }
            if num.is_empty() {
                return None;
            }
            let negative = trimmed.starts_with('-');
            num.parse::<i32>()
                .ok()
                .map(|v| if negative { -v } else { v })
        })
        .unwrap_or(0)
}

pub(super) fn compositor_dirty() -> bool {
    crate::shell::global_states::GlobalStatesCoordinator::shared()
        .state()
        .borrow()
        .compositor_has_changes
}

/// `GlobalStates.markCompositorChanged()` — snapshot before the first edit.
fn mark_compositor_changed() {
    if let Some(dir) = crate::shell::config::WiredConfig::qml_config_dir() {
        crate::shell::global_states::GlobalStatesCoordinator::shared()
            .state()
            .borrow_mut()
            .mark_compositor_changed_at(&dir);
    }
}

/// One edit: snapshot + persist `config/compositor.json` + live apply
pub(super) fn write_comp(key: &str, value: Value) {
    mark_compositor_changed();
    let _ = crate::shell::config::WiredConfig::set_qml_module_value("compositor", key, value);
    crate::shell::backend::notify("compositor.apply", json!({}));
}

/// `GlobalStates.applyCompositorChanges()` → `Config.saveCompositor()`.
pub(super) fn apply_changes() {
    if let Some(dir) = crate::shell::config::WiredConfig::qml_config_dir() {
        let _ = crate::shell::global_states::GlobalStatesCoordinator::shared()
            .state()
            .borrow_mut()
            .apply_compositor_changes_at(&dir);
    }
}

/// `GlobalStates.discardCompositorChanges()` — restore the snapshot; the
/// mirrored here with one explicit RPC.
pub(super) fn discard_changes() {
    if let Some(dir) = crate::shell::config::WiredConfig::qml_config_dir() {
        let _ = crate::shell::global_states::GlobalStatesCoordinator::shared()
            .state()
            .borrow_mut()
            .discard_compositor_changes_at(&dir);
    }
    crate::shell::backend::notify("compositor.apply", json!({}));
}
