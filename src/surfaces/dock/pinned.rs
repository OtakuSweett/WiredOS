//! Apps fijadas: lectura/escritura de pinned ids, heurística de lookup
//! de .desktop y toggle de pin.

use super::*;

impl DockSurface {
    fn pinned_config_path() -> PathBuf {
        crate::shared::paths::home_dir().join(".config/wiredos/dock_pinned.json")
    }

    pub(crate) fn heuristic_lookup_desktop_app<'a>(
        desktop_apps: &'a [DesktopApp],
        app_id: &str,
    ) -> Option<&'a DesktopApp> {
        let needle = app_id.trim().to_lowercase();
        if needle.is_empty() {
            return None;
        }
        let stem = needle.strip_suffix(".desktop").unwrap_or(&needle);
        desktop_apps
            .iter()
            .find(|app| {
                let id_l = app.id.to_lowercase();
                id_l == needle || id_l.strip_suffix(".desktop").unwrap_or(&id_l) == stem
            })
            .or_else(|| {
                desktop_apps.iter().find(|app| {
                    app.exec_string
                        .split_whitespace()
                        .next()
                        .and_then(|cmd| std::path::Path::new(cmd).file_name())
                        .and_then(|name| name.to_str())
                        .is_some_and(|bin| bin.eq_ignore_ascii_case(stem))
                })
            })
            .or_else(|| {
                desktop_apps.iter().find(|app| {
                    app.id.to_lowercase().contains(stem) || app.name.eq_ignore_ascii_case(stem)
                })
            })
    }

    pub(crate) fn build_pinned_items_from_ids(
        ids: &[String],
        desktop_apps: &[DesktopApp],
    ) -> Vec<DockItem> {
        let mut seen = HashSet::new();
        let mut out = Vec::with_capacity(ids.len());
        for raw_id in ids {
            let trimmed = raw_id.trim();
            if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("SEPARATOR") {
                continue;
            }
            let key = trimmed.to_lowercase();
            if !seen.insert(key.clone()) {
                continue;
            }
            let stem = key.strip_suffix(".desktop").unwrap_or(&key).to_string();
            if let Some(app) = Self::heuristic_lookup_desktop_app(desktop_apps, trimmed) {
                let icon_name = if app.icon.is_empty() {
                    crate::surfaces::resolve_gtk_icon_for_class(desktop_apps, trimmed)
                } else {
                    app.icon.clone()
                };
                out.push(DockItem {
                    id: app.id.clone(),
                    name: app.name.clone(),
                    icon_name,
                    exec_cmd: app.exec_string.clone(),
                    class_match: stem,
                    is_pinned: true,
                    is_running: false,
                    is_focused: false,
                    window_addresses: Vec::new(),
                });
            } else {
                out.push(DockItem {
                    id: trimmed.to_string(),
                    name: trimmed
                        .strip_suffix(".desktop")
                        .unwrap_or(trimmed)
                        .to_string(),
                    icon_name: crate::surfaces::resolve_gtk_icon_for_class(desktop_apps, trimmed),
                    exec_cmd: trimmed
                        .strip_suffix(".desktop")
                        .unwrap_or(trimmed)
                        .to_string(),
                    class_match: stem,
                    is_pinned: true,
                    is_running: false,
                    is_focused: false,
                    window_addresses: Vec::new(),
                });
            }
        }
        out
    }

    pub(crate) fn load_pinned_apps() -> Vec<DockItem> {
        Self::load_pinned_apps_with(&[])
    }

    pub(crate) fn load_pinned_apps_with(desktop_apps: &[DesktopApp]) -> Vec<DockItem> {
        if crate::shell::config::WiredConfig::pinned_apps_file_exists() {
            let ids = crate::shell::config::WiredConfig::load_pinned_apps_ids();
            return Self::build_pinned_items_from_ids(&ids, desktop_apps);
        }
        let config_path = Self::pinned_config_path();
        if let Ok(content) = fs::read_to_string(&config_path)
            && let Ok(entries) = serde_json::from_str::<Vec<serde_json::Value>>(&content)
        {
            let mut custom = Vec::new();
            for entry in entries {
                let id = entry
                    .get("id")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                let name = entry
                    .get("name")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                let icon_name = entry
                    .get("icon")
                    .or_else(|| entry.get("icon_name"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("application-x-executable")
                    .to_string();
                let exec_cmd = entry
                    .get("exec")
                    .or_else(|| entry.get("exec_cmd"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                let class_match = entry
                    .get("class")
                    .and_then(|v| v.as_str())
                    .unwrap_or(&exec_cmd)
                    .to_lowercase();
                if id == "SEPARATOR" || class_match == "separator" {
                    custom.push(DockItem {
                        id: "SEPARATOR".into(),
                        name: String::new(),
                        icon_name: String::new(),
                        exec_cmd: String::new(),
                        class_match: "separator".into(),
                        is_pinned: true,
                        is_running: false,
                        is_focused: false,
                        window_addresses: Vec::new(),
                    });
                } else if !name.is_empty() && !exec_cmd.is_empty() {
                    custom.push(DockItem {
                        id: if id.is_empty() {
                            class_match.clone()
                        } else {
                            id
                        },
                        name,
                        icon_name,
                        exec_cmd,
                        class_match,
                        is_pinned: true,
                        is_running: false,
                        is_focused: false,
                        window_addresses: Vec::new(),
                    });
                }
            }
            if !custom.is_empty() {
                return custom;
            }
        }

        // it with the JsonAdapter schema default `apps: []` — i.e. NO pinned
        // apps. The Rust mirror must not invent pins either (the previous
        vec![]
    }

    pub(crate) fn toggle_pin_for_item(item: &DockItem, current_pinned: &[DockItem]) {
        if item.id == "SEPARATOR" {
            return;
        }
        let legacy_path = Self::pinned_config_path();
        if crate::shell::config::WiredConfig::pinned_apps_file_exists() || !legacy_path.is_file() {
            let existing_ids = if crate::shell::config::WiredConfig::pinned_apps_file_exists() {
                crate::shell::config::WiredConfig::load_pinned_apps_ids()
            } else {
                current_pinned
                    .iter()
                    .filter(|p| p.id != "SEPARATOR")
                    .map(|p| p.id.clone())
                    .collect()
            };
            let match_key = if existing_ids
                .iter()
                .any(|id| id.eq_ignore_ascii_case(&item.id))
            {
                item.id.clone()
            } else if let Some(found) = existing_ids.iter().find(|id| {
                id.trim()
                    .strip_suffix(".desktop")
                    .unwrap_or(id.trim())
                    .eq_ignore_ascii_case(&item.class_match)
            }) {
                found.clone()
            } else if !item.id.is_empty() {
                item.id.clone()
            } else {
                item.class_match.clone()
            };
            let next =
                crate::shell::config::WiredConfig::toggle_pinned_app_id(&existing_ids, &match_key);
            let _ = crate::shell::config::WiredConfig::save_pinned_apps_ids(&next);
            return;
        }
        let path = legacy_path;
        let mut entries: Vec<serde_json::Value> = if path.is_file() {
            fs::read_to_string(&path)
                .ok()
                .and_then(|raw| serde_json::from_str(&raw).ok())
                .unwrap_or_default()
        } else {
            current_pinned
                .iter()
                .map(|p| {
                    serde_json::json!({
                        "id": p.id,
                        "name": p.name,
                        "icon": p.icon_name,
                        "exec": p.exec_cmd,
                        "class": p.class_match,
                    })
                })
                .collect()
        };

        let target_class = item.class_match.to_lowercase();
        let before = entries.len();
        entries.retain(|entry| {
            let eid = entry
                .get("id")
                .and_then(serde_json::Value::as_str)
                .unwrap_or("");
            let ecls = entry
                .get("class")
                .and_then(serde_json::Value::as_str)
                .unwrap_or("")
                .to_lowercase();
            let matches =
                (!eid.is_empty() && eid == item.id) || (!ecls.is_empty() && ecls == target_class);
            !matches
        });
        if entries.len() == before {
            entries.push(serde_json::json!({
                "id": item.id,
                "name": item.name,
                "icon": item.icon_name,
                "exec": item.exec_cmd,
                "class": item.class_match,
            }));
        }

        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        if let Ok(bytes) = serde_json::to_vec_pretty(&entries) {
            let temp = path.with_extension("json.tmp");
            if fs::write(&temp, bytes).is_ok() {
                let _ = fs::rename(temp, path);
            }
        }
    }
}
