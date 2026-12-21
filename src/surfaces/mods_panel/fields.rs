//! estado, filtrado y selección.

use super::*;

pub(super) fn mod_str(m: &Value, key: &str) -> String {
    m.get(key).and_then(Value::as_str).unwrap_or("").to_string()
}

pub(super) fn mod_bool(m: &Value, key: &str) -> bool {
    m.get(key).and_then(Value::as_bool).unwrap_or(false)
}

pub(super) fn mod_arr(m: &Value, key: &str) -> Vec<Value> {
    m.get(key)
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default()
}

/// `root.dependenciesReady` (:148-150) — every dependency enabled.
pub(super) fn dependencies_ready(m: &Value) -> bool {
    mod_arr(m, "dependencyState")
        .iter()
        .all(|d| d.get("enabled").and_then(Value::as_bool).unwrap_or(false))
}

/// `root.stateLabel` (:152-160) — `null` mod renders as "".
pub(super) fn state_label(m: Option<&Value>) -> String {
    let Some(m) = m else {
        return String::new();
    };
    if !mod_bool(m, "valid") {
        return tr("mods.package_error");
    }
    if !mod_bool(m, "compatible") {
        return tr("mods.incompatible");
    }
    if mod_bool(m, "enabled") {
        tr("mods.enabled")
    } else {
        tr("mods.disabled")
    }
}

/// `root.stateColor` (:162-168) — `Colors.success` ≡ palette `green`,
/// `Colors.warning` ≡ palette `yellow` (`ThemePalette::resolve_color`).
pub(super) fn state_color(m: Option<&Value>) -> String {
    let pal = ThemePalette::load();
    let Some(m) = m else {
        return pal.error.clone();
    };
    if !mod_bool(m, "valid") || !mod_bool(m, "compatible") {
        return pal.error.clone();
    }
    if mod_bool(m, "untested") && mod_bool(m, "enabled") {
        return pal.yellow.clone();
    }
    if mod_bool(m, "enabled") {
        pal.green.clone()
    } else {
        pal.error.clone()
    }
}

/// `root.filteredMods` (:195-211) — search filter + sort. Sort order:
/// `loadOrder` → `order` asc; `state` → enabled first *only when the flags
/// returns early only on the mismatch); default → `(name ?? id)` ascending
/// (`??` keeps an empty-string name, so the field presence decides, not
/// emptiness).
pub(super) fn filtered_mods(mods: &[Value], query: &str, sort_mode: &str) -> Vec<Value> {
    let query = query.trim().to_lowercase();
    let mut items: Vec<Value> = if query.is_empty() {
        mods.to_vec()
    } else {
        mods.iter()
            .filter(|m| {
                mod_str(m, "name").to_lowercase().contains(&query)
                    || mod_str(m, "id").to_lowercase().contains(&query)
                    || mod_str(m, "description").to_lowercase().contains(&query)
            })
            .cloned()
            .collect()
    };
    // `localeCompare` approximation: byte-wise ordering (documented).
    items.sort_by(|a, b| {
        if sort_mode == "loadOrder" {
            let ao = a.get("order").and_then(Value::as_i64).unwrap_or(0);
            let bo = b.get("order").and_then(Value::as_i64).unwrap_or(0);
            return ao.cmp(&bo);
        }
        if sort_mode == "state" {
            let ae = mod_bool(a, "enabled");
            let be = mod_bool(b, "enabled");
            if ae != be {
                return if ae {
                    std::cmp::Ordering::Less
                } else {
                    std::cmp::Ordering::Greater
                };
            }
        }
        let an = match a.get("name").and_then(Value::as_str) {
            Some(n) => n.to_string(),
            None => mod_str(a, "id"),
        };
        let bn = match b.get("name").and_then(Value::as_str) {
            Some(n) => n.to_string(),
            None => mod_str(b, "id"),
        };
        an.cmp(&bn)
    });
    items
}

/// `root.selectedMod` (:212-219) — id match, else first mod, else null.
pub(super) fn selected_mod(mods: &[Value], selected_id: &str) -> Option<Value> {
    mods.iter()
        .find(|m| m.get("id").and_then(Value::as_str) == Some(selected_id))
        .cloned()
        .or_else(|| mods.first().cloned())
}
