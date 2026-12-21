use crate::shell::config::WiredConfig;
use crate::surfaces::notifications::{
    InternalNotificationRequest, has_notification_in_history, notify_internal_with_icon,
};
use gtk4::glib;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

pub const REPO_URL: &str = "https://api.github.com/repos/Axenide/WiredOS/tags";
pub const CHANGELOG_URL: &str = "https://axeni.de/wiredos/changelog";
pub const STARTUP_DELAY_MS: u64 = 2000;
pub const CHECK_INTERVAL_MS: u64 = 300_000;
pub const ONE_HOUR_MS: f64 = 3_600_000.0;
pub const EIGHT_HOURS_MS: f64 = 8.0 * ONE_HOUR_MS;

static CHECK_IN_FLIGHT: AtomicBool = AtomicBool::new(false);

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct UpdateCache {
    pub last_check_time: f64,
    pub next_check_time: f64,
    pub last_detected_version: String,
}

fn now_epoch_ms() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs_f64() * 1000.0)
        .unwrap_or(0.0)
}

pub fn cache_path() -> PathBuf {
    let base = std::env::var_os("XDG_CACHE_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| crate::shared::paths::home_dir().join(".cache"));
    base.join("wiredos/update_check.json")
}

pub fn current_version() -> String {
    let mut candidates = Vec::new();
    if let Some(root) = std::env::var_os("WIREDOS_SHELL") {
        candidates.push(PathBuf::from(root).join("version"));
    }
    candidates.push(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("resources/version"));
    candidates.push(PathBuf::from("/usr/share/wiredos/resources/version"));

    for path in candidates {
        if let Ok(raw) = fs::read_to_string(path) {
            let trimmed = raw.trim();
            if !trimmed.is_empty() {
                return trimmed.to_string();
            }
        }
    }
    "0.0.0".to_string()
}

pub fn load_cache_at(path: &Path, now_ms: f64) -> UpdateCache {
    if let Ok(raw) = fs::read_to_string(path)
        && !raw.trim().is_empty()
        && let Ok(parsed) = serde_json::from_str::<UpdateCache>(&raw)
    {
        return parsed;
    }
    UpdateCache {
        last_check_time: 0.0,
        next_check_time: now_ms,
        last_detected_version: String::new(),
    }
}

pub fn save_cache_at(path: &Path, cache: &UpdateCache) {
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    if let Ok(bytes) = serde_json::to_vec(cache) {
        let tmp = path.with_extension("json.tmp");
        if fs::write(&tmp, bytes).is_ok() {
            let _ = fs::rename(&tmp, path);
        }
    }
}

pub fn is_newer_version(latest: &str, current: &str) -> bool {
    let parse_parts = |raw: &str| -> Vec<u64> {
        raw.trim()
            .trim_start_matches('v')
            .split('.')
            .map(|seg| seg.trim().parse::<u64>().unwrap_or(0))
            .collect()
    };
    let l = parse_parts(latest);
    let c = parse_parts(current);
    let len = l.len().max(c.len());
    for i in 0..len {
        let lv = l.get(i).copied().unwrap_or(0);
        let cv = c.get(i).copied().unwrap_or(0);
        if lv > cv {
            return true;
        }
        if lv < cv {
            return false;
        }
    }
    false
}

pub fn extract_latest_tag_from_github_json(body: &str) -> Option<String> {
    let parsed: serde_json::Value = serde_json::from_str(body).ok()?;
    let first = parsed.as_array()?.first()?;
    let name = first.get("name")?.as_str()?;
    Some(name.trim_start_matches('v').to_string())
}

pub fn evaluate_update_check(
    cache: &mut UpdateCache,
    fetched_tag: Option<&str>,
    current: &str,
    notif_in_history: bool,
    now_ms: f64,
) -> Option<String> {
    let mut notify_version = None;
    if let Some(latest_tag) = fetched_tag
        && !latest_tag.is_empty()
        && is_newer_version(latest_tag, current)
        && (latest_tag != cache.last_detected_version || !notif_in_history)
    {
        cache.last_detected_version = latest_tag.to_string();
        notify_version = Some(latest_tag.to_string());
    }
    cache.last_check_time = now_ms;
    if cache.next_check_time <= now_ms {
        cache.next_check_time = now_ms + ONE_HOUR_MS;
    }
    notify_version
}

fn fetch_latest_tag() -> Option<String> {
    let agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(10)))
        .build()
        .new_agent();
    let mut response = agent
        .get(REPO_URL)
        .header("User-Agent", "WiredOS-Shell")
        .header("Accept", "application/vnd.github+json")
        .call()
        .ok()?;
    if response.status().as_u16() != 200 {
        return None;
    }
    let text = response.body_mut().read_to_string().ok()?;
    extract_latest_tag_from_github_json(&text)
}

pub fn send_update_notification(new_version: &str, installed_version: &str) {
    let summary = "WiredOS update available!";
    let body = format!("{new_version} available! (Installed {installed_version})");
    notify_internal_with_icon(
        InternalNotificationRequest {
            app_name: "WiredOS Update",
            summary,
            body: &body,
            urgency: 1,
            history_priority: 0,
            expire_timeout: -1,
            replace_key: "wiredos-update-available",
            actions: &[
                ("changelog", "Changelog"),
                ("later", "Maybe later"),
                ("update", "Update"),
            ],
            on_action: Arc::new(|action| match action {
                "changelog" => {
                    let _ = crate::shared::app_launch::open_uri(CHANGELOG_URL);
                }
                "later" => {
                    let path = cache_path();
                    let now_ms = now_epoch_ms();
                    let mut cache = load_cache_at(&path, now_ms);
                    cache.next_check_time = now_ms + EIGHT_HOURS_MS;
                    save_cache_at(&path, &cache);
                }
                "update" => {
                    let _ = crate::shared::app_launch::exec_terminal_detached(
                        "wiredos update; exec $SHELL",
                    );
                }
                _ => {}
            }),
        },
        "system-software-update",
    );
}

pub fn check_updates_async() {
    if CHECK_IN_FLIGHT.swap(true, Ordering::AcqRel) {
        return;
    }
    let notif_in_history = has_notification_in_history("WiredOS Update");
    let current = current_version();
    let (tx, rx) = std::sync::mpsc::channel::<Option<(String, String)>>();
    std::thread::spawn(move || {
        let fetched = fetch_latest_tag();
        let now_ms = now_epoch_ms();
        let path = cache_path();
        let mut cache = load_cache_at(&path, now_ms);
        let to_notify = evaluate_update_check(
            &mut cache,
            fetched.as_deref(),
            &current,
            notif_in_history,
            now_ms,
        );
        save_cache_at(&path, &cache);
        CHECK_IN_FLIGHT.store(false, Ordering::Release);
        let _ = tx.send(to_notify.map(|v| (v, current)));
    });
    glib::timeout_add_local(Duration::from_millis(80), move || match rx.try_recv() {
        Ok(Some((new_ver, current_ver))) => {
            send_update_notification(&new_ver, &current_ver);
            glib::ControlFlow::Break
        }
        Ok(None) | Err(std::sync::mpsc::TryRecvError::Disconnected) => glib::ControlFlow::Break,
        Err(std::sync::mpsc::TryRecvError::Empty) => glib::ControlFlow::Continue,
    });
}

pub fn start_update_service() {
    glib::timeout_add_local_once(Duration::from_millis(STARTUP_DELAY_MS), || {
        if WiredConfig::update_service_enabled() {
            check_updates_async();
        }
        glib::timeout_add_local(Duration::from_millis(CHECK_INTERVAL_MS), || {
            if !WiredConfig::update_service_enabled() {
                return glib::ControlFlow::Continue;
            }
            let now_ms = now_epoch_ms();
            let cache = load_cache_at(&cache_path(), now_ms);
            if now_ms >= cache.next_check_time {
                check_updates_async();
            }
            glib::ControlFlow::Continue
        });
    });
}

#[cfg(test)]
#[path = "../../test/updates/tests.rs"]
mod tests;
