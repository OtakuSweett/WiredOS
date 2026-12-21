//! Modelo puro del launcher: geometría de pestañas, detección de prefijos,
//! máquina de navegación de teclado y apps ancladas al dock.

use super::*;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct PrefixSet {
    pub(super) clipboard: String,
    pub(super) emoji: String,
    pub(super) tmux: String,
    pub(super) notes: String,
}

impl PrefixSet {
    pub(super) fn load() -> Self {
        Self {
            clipboard: WiredConfig::qml_module_string("prefix", "clipboard", "cc"),
            emoji: WiredConfig::qml_module_string("prefix", "emoji", "ee"),
            tmux: WiredConfig::qml_module_string("prefix", "tmux", "tt"),
            notes: WiredConfig::qml_module_string("prefix", "notes", "nn"),
        }
    }

    pub(super) fn prefix_with_space(&self, tab: usize) -> Option<String> {
        let base = match tab {
            1 => &self.clipboard,
            2 => &self.emoji,
            3 => &self.tmux,
            4 => &self.notes,
            _ => return None,
        };
        Some(format!("{base} "))
    }
}

pub(crate) fn tab_dimensions(tab: usize) -> (i32, i32) {
    let is_compact = tab == 0 || tab == 2;
    if is_compact {
        (COMPACT_WIDTH, COMPACT_HEIGHT)
    } else {
        (EXPANDED_WIDTH, EXPANDED_HEIGHT)
    }
}

pub(super) fn detect_prefix(text: &str, prefixes: &PrefixSet, prefix_disabled: &mut bool) -> usize {
    let clip_p = format!("{} ", prefixes.clipboard);
    let emoji_p = format!("{} ", prefixes.emoji);
    let tmux_p = format!("{} ", prefixes.tmux);
    let notes_p = format!("{} ", prefixes.notes);

    if *prefix_disabled {
        if text == clip_p || text == emoji_p || text == tmux_p || text == notes_p {
            return 0;
        }
        if !text.starts_with(&clip_p)
            && !text.starts_with(&emoji_p)
            && !text.starts_with(&tmux_p)
            && !text.starts_with(&notes_p)
        {
            *prefix_disabled = false;
        }
        return 0;
    }

    if text == clip_p {
        1
    } else if text == emoji_p {
        2
    } else if text == tmux_p {
        3
    } else if text == notes_p {
        4
    } else {
        0
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum NavKey {
    Up,
    Down,
    PageUp,
    PageDown,
    Home,
    End,
}

#[derive(Default)]
pub(super) struct NavState {
    pub(super) selected_index: i32,
    pub(super) expanded_item_index: i32,
    pub(super) selected_option_index: i32,
}

pub(super) fn apply_nav_key(
    state: &mut NavState,
    key: NavKey,
    item_count: usize,
    search_empty: bool,
    viewport_height: i32,
) -> bool {
    let count = item_count as i32;
    if state.expanded_item_index >= 0 {
        match key {
            NavKey::Down if state.selected_option_index < 2 => {
                state.selected_option_index += 1;
                return true;
            }
            NavKey::Up if state.selected_option_index > 0 => {
                state.selected_option_index -= 1;
                return true;
            }
            _ => return false,
        }
    }

    if count <= 0 {
        return false;
    }

    let visible_items = (viewport_height / ROW_BASE_HEIGHT).max(1);
    let prev = state.selected_index;
    match key {
        NavKey::Down => {
            if state.selected_index == -1 {
                state.selected_index = 0;
            } else if state.selected_index < count - 1 {
                state.selected_index += 1;
            }
        }
        NavKey::Up => {
            if state.selected_index > 0 {
                state.selected_index -= 1;
            } else if state.selected_index == 0 && search_empty {
                state.selected_index = -1;
            }
        }
        NavKey::PageDown => {
            state.selected_index = if state.selected_index == -1 {
                (visible_items - 1).min(count - 1)
            } else {
                (state.selected_index + visible_items).min(count - 1)
            };
        }
        NavKey::PageUp => {
            state.selected_index = if state.selected_index == -1 {
                (count - visible_items).max(0)
            } else {
                (state.selected_index - visible_items).max(0)
            };
        }
        NavKey::Home => state.selected_index = 0,
        NavKey::End => state.selected_index = count - 1,
    }
    state.selected_index != prev
}

pub(super) fn dock_pinned_path() -> PathBuf {
    crate::shared::paths::home_dir().join(".config/wiredos/dock_pinned.json")
}

fn exec_key(exec: &str) -> String {
    exec.split_whitespace().next().unwrap_or("").to_lowercase()
}

pub(super) fn is_pinned_app_at(path: &Path, app: &DesktopApp) -> bool {
    let Ok(raw) = fs::read_to_string(path) else {
        return false;
    };
    let Ok(entries) = serde_json::from_str::<Vec<serde_json::Value>>(&raw) else {
        return false;
    };
    let app_exec = exec_key(&app.exec_string);
    let id_stem = app
        .id
        .strip_suffix(".desktop")
        .unwrap_or(&app.id)
        .to_lowercase();
    entries.iter().any(|entry| {
        let entry_id = entry
            .get("id")
            .and_then(serde_json::Value::as_str)
            .unwrap_or("");
        let entry_class = entry
            .get("class")
            .and_then(serde_json::Value::as_str)
            .unwrap_or("")
            .to_lowercase();
        let entry_exec = exec_key(
            entry
                .get("exec")
                .or_else(|| entry.get("exec_cmd"))
                .and_then(serde_json::Value::as_str)
                .unwrap_or(""),
        );
        (!entry_id.is_empty() && entry_id == app.id)
            || (!entry_class.is_empty() && (entry_class == id_stem || entry_class == app_exec))
            || (!app_exec.is_empty() && entry_exec == app_exec)
    })
}

pub(super) fn toggle_pinned_app_at(path: &Path, app: &DesktopApp) -> bool {
    let mut entries: Vec<serde_json::Value> = fs::read_to_string(path)
        .ok()
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default();

    let app_exec = exec_key(&app.exec_string);
    let id_stem = app
        .id
        .strip_suffix(".desktop")
        .unwrap_or(&app.id)
        .to_lowercase();
    let before_len = entries.len();
    entries.retain(|entry| {
        let entry_id = entry
            .get("id")
            .and_then(serde_json::Value::as_str)
            .unwrap_or("");
        let entry_class = entry
            .get("class")
            .and_then(serde_json::Value::as_str)
            .unwrap_or("")
            .to_lowercase();
        let entry_exec = exec_key(
            entry
                .get("exec")
                .or_else(|| entry.get("exec_cmd"))
                .and_then(serde_json::Value::as_str)
                .unwrap_or(""),
        );
        let matches = (!entry_id.is_empty() && entry_id == app.id)
            || (!entry_class.is_empty() && (entry_class == id_stem || entry_class == app_exec))
            || (!app_exec.is_empty() && entry_exec == app_exec);
        !matches
    });

    let now_pinned = entries.len() == before_len;
    if now_pinned {
        entries.push(serde_json::json!({
            "id": app.id,
            "name": app.name,
            "icon": app.icon,
            "exec": app.exec_string,
            "class": if id_stem.is_empty() { app_exec } else { id_stem },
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
    now_pinned
}
