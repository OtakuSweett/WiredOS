//! Datos del overview: `WinInfo`, `parse_clients`, matching
//! fuzzy (`overview_fuzzy_*`, `overview_matching_indices`) y
//! `lockscreen_frame_path` (wallpapers de celda).

use super::*;

/// file; videos/GIFs use the cached `~/.cache/wiredos/lockscreen/<name>.jpg`
/// frame (when the cache file exists).
pub(super) fn lockscreen_frame_path(path: &Path) -> Option<std::path::PathBuf> {
    let ext = path.extension()?.to_string_lossy().to_lowercase();
    if matches!(ext.as_str(), "mp4" | "mkv" | "webm" | "mov" | "avi" | "gif") {
        let file_name = path.file_name()?;
        let home = std::env::var("HOME").ok()?;
        let cache = std::path::Path::new(&home)
            .join(".cache/wiredos/lockscreen")
            .join(format!("{}.jpg", file_name.to_string_lossy()));
        if cache.exists() { Some(cache) } else { None }
    } else if path.exists() {
        Some(path.to_path_buf())
    } else {
        None
    }
}

fn overview_fuzzy_match(query: &str, target: &str) -> bool {
    if query.is_empty() {
        return true;
    }
    if target.is_empty() {
        return false;
    }
    let q_chars: Vec<char> = query.chars().collect();
    let mut query_idx = 0usize;
    for ch in target.chars() {
        if query_idx >= q_chars.len() {
            break;
        }
        if ch == q_chars[query_idx] {
            query_idx += 1;
        }
    }
    query_idx == q_chars.len()
}

/// word-boundary bonuses (+10) plus max-consecutive ×5; −1 when no match.
fn overview_fuzzy_score(query: &str, target: &str) -> i32 {
    if query.is_empty() {
        return 0;
    }
    if target.is_empty() {
        return -1;
    }
    if target.contains(query) {
        return 1000 + (100 - target.chars().count() as i32);
    }
    let q_chars: Vec<char> = query.chars().collect();
    let t_chars: Vec<char> = target.chars().collect();
    let mut query_idx = 0usize;
    let mut consecutive = 0i32;
    let mut max_consecutive = 0i32;
    let mut score = 0i32;
    for i in 0..t_chars.len() {
        if query_idx >= q_chars.len() {
            break;
        }
        if t_chars[i] == q_chars[query_idx] {
            query_idx += 1;
            consecutive += 1;
            max_consecutive = max_consecutive.max(consecutive);
            let boundary = i == 0 || matches!(t_chars[i - 1], ' ' | '-' | '_');
            if boundary {
                score += 10;
            }
        } else {
            consecutive = 0;
        }
    }
    if query_idx != q_chars.len() {
        return -1;
    }
    score + max_consecutive * 5
}

// ── Window data ────────────────────────────────────────────────────────────

#[derive(Clone)]
pub(super) struct WinInfo {
    pub(super) address: String,
    pub(super) class: String,
    pub(super) title: String,
    pub(super) workspace_id: i32,
    pub(super) monitor_id: i64,
    pub(super) at: (f64, f64),
    pub(super) size: (f64, f64),
    pub(super) floating: bool,
    pub(super) xwayland: bool,
}

pub(super) fn parse_clients(clients_json: &[serde_json::Value]) -> Vec<WinInfo> {
    clients_json
        .iter()
        .filter_map(|c| {
            let address = c.get("address")?.as_str()?.to_string();
            if address.is_empty() {
                return None;
            }
            let workspace_id = c
                .get("workspace")
                .and_then(|w| w.get("id"))
                .and_then(|v| v.as_i64())
                .unwrap_or(0) as i32;
            let at = c.get("at").and_then(|v| v.as_array());
            let size = c.get("size").and_then(|v| v.as_array());
            Some(WinInfo {
                address,
                class: c
                    .get("class")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string(),
                title: c
                    .get("title")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string(),
                workspace_id,
                monitor_id: c.get("monitor").and_then(|v| v.as_i64()).unwrap_or(0),
                at: (
                    at.and_then(|a| a.first())
                        .and_then(|v| v.as_f64())
                        .unwrap_or(0.0),
                    at.and_then(|a| a.get(1))
                        .and_then(|v| v.as_f64())
                        .unwrap_or(0.0),
                ),
                size: (
                    size.and_then(|s| s.first())
                        .and_then(|v| v.as_f64())
                        .unwrap_or(100.0),
                    size.and_then(|s| s.get(1))
                        .and_then(|v| v.as_f64())
                        .unwrap_or(100.0),
                ),
                floating: c.get("floating").and_then(|v| v.as_bool()).unwrap_or(false),
                xwayland: c.get("xwayland").and_then(|v| v.as_bool()).unwrap_or(false),
            })
        })
        .collect()
}

/// title/class, score = max(score(title), score(class)), sort desc (stable),
/// selection 0 when matches exist else −1. Returns indices into `windows`.
pub(super) fn overview_matching_indices(windows: &[WinInfo], query: &str) -> Vec<usize> {
    if query.is_empty() {
        return Vec::new();
    }
    let q = query.to_lowercase();
    let mut scored: Vec<(usize, i32)> = Vec::new();
    for (idx, win) in windows.iter().enumerate() {
        let title = win.title.to_lowercase();
        let class = win.class.to_lowercase();
        if overview_fuzzy_match(&q, &title) || overview_fuzzy_match(&q, &class) {
            let score = overview_fuzzy_score(&q, &title).max(overview_fuzzy_score(&q, &class));
            scored.push((idx, score));
        }
    }
    scored.sort_by_key(|(_, score)| std::cmp::Reverse(*score));
    scored.into_iter().map(|(idx, _)| idx).collect()
}
