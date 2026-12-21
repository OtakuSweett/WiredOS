pub use crate::shared::app_search::{
    DesktopApp, fuzzy_query_apps, guess_icon_with, validate_icon_with,
};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

const MAX_BOOST_SCORE: f64 = 200.0;
const DAY_IN_MS: u64 = 86_400_000;
const PRUNE_AGE_MS: u64 = DAY_IN_MS * 90;

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
pub struct AppUsageRecord {
    pub count: u32,
    #[serde(rename = "lastUsed")]
    pub last_used: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct TopAppEntry {
    pub app_id: String,
    pub score: f64,
    pub count: u32,
    pub last_used: u64,
}

fn cache_usage_path() -> PathBuf {
    let base = std::env::var_os("XDG_CACHE_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| crate::shared::paths::home_dir().join(".cache"));
    base.join("wiredos/usage.json")
}

pub struct AppManager {
    apps: Vec<DesktopApp>,
    usage_path: PathBuf,
    usage_data: HashMap<String, AppUsageRecord>,
}

impl AppManager {
    pub fn new() -> Self {
        let mut manager = Self {
            apps: Vec::new(),
            usage_path: cache_usage_path(),
            usage_data: HashMap::new(),
        };
        manager.load_usage();
        manager.prune_old_entries();
        manager.rescan();
        manager
    }

    pub fn load_usage(&mut self) {
        if let Ok(data) = fs::read_to_string(&self.usage_path)
            && let Ok(parsed) = serde_json::from_str::<HashMap<String, AppUsageRecord>>(&data)
        {
            self.usage_data = parsed;
        }
    }

    pub fn save_usage(&self) {
        if let Some(parent) = self.usage_path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        if let Ok(json) = serde_json::to_string_pretty(&self.usage_data) {
            let tmp = self.usage_path.with_extension("json.tmp");
            if fs::write(&tmp, json).is_ok() {
                let _ = fs::rename(&tmp, &self.usage_path);
            }
        }
    }

    fn now_epoch_ms() -> u64 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis() as u64)
            .unwrap_or(0)
    }

    fn sort_apps(&mut self) {
        self.apps.sort_by(|a, b| {
            if b.usage_score != a.usage_score {
                b.usage_score.cmp(&a.usage_score)
            } else {
                a.name.to_lowercase().cmp(&b.name.to_lowercase())
            }
        });
    }

    pub fn record_usage(&mut self, app_id: &str) {
        if app_id.is_empty() {
            return;
        }
        let now = Self::now_epoch_ms();

        let entry = self.usage_data.entry(app_id.to_string()).or_default();
        entry.count += 1;
        entry.last_used = now;
        let score = Self::calculate_score(entry, now);
        self.save_usage();

        for app in &mut self.apps {
            if app.id == app_id {
                app.usage_score = score;
                break;
            }
        }
        self.sort_apps();
    }

    /// `200 * e^(-days/7) + ln(count + 1) * 20`.
    pub fn calculate_score_f64(record: &AppUsageRecord, now: u64) -> f64 {
        if record.last_used == 0 {
            return 0.0;
        }
        let days_since_last_use = now.saturating_sub(record.last_used) as f64 / DAY_IN_MS as f64;
        let time_boost = MAX_BOOST_SCORE * (-days_since_last_use / 7.0).exp();
        let frequency_score = ((record.count as f64) + 1.0).ln() * 20.0;
        time_boost + frequency_score
    }

    fn calculate_score(record: &AppUsageRecord, now: u64) -> i32 {
        Self::calculate_score_f64(record, now).round() as i32
    }

    pub fn top_apps(&self, limit: usize) -> Vec<TopAppEntry> {
        self.top_apps_at(limit, Self::now_epoch_ms())
    }

    pub fn top_apps_at(&self, limit: usize, now: u64) -> Vec<TopAppEntry> {
        let mut entries: Vec<TopAppEntry> = self
            .usage_data
            .iter()
            .map(|(app_id, rec)| TopAppEntry {
                app_id: app_id.clone(),
                score: Self::calculate_score_f64(rec, now),
                count: rec.count,
                last_used: rec.last_used,
            })
            .collect();
        entries.sort_by(|a, b| b.score.total_cmp(&a.score));
        entries.truncate(limit);
        entries
    }

    pub fn prune_old_entries(&mut self) -> bool {
        self.prune_old_entries_at(Self::now_epoch_ms())
    }

    fn prune_old_entries_at(&mut self, now: u64) -> bool {
        let before = self.usage_data.len();
        self.usage_data
            .retain(|_, rec| now.saturating_sub(rec.last_used) <= PRUNE_AGE_MS);
        let changed = self.usage_data.len() != before;
        if changed {
            self.save_usage();
        }
        changed
    }

    pub fn rescan(&mut self) {
        let now = Self::now_epoch_ms();

        let mut new_apps = crate::shared::app_search::scan_desktop_apps();
        for app in &mut new_apps {
            if let Some(rec) = self.usage_data.get(&app.id) {
                app.usage_score = Self::calculate_score(rec, now);
            }
        }

        self.apps = new_apps;
        self.sort_apps();
    }

    pub fn list(&self) -> &[DesktopApp] {
        &self.apps
    }

    pub fn search(&self, query: &str) -> Vec<DesktopApp> {
        fuzzy_query_apps(&self.apps, query)
    }

    pub fn launch(&mut self, app_id: &str, custom_exec: Option<&str>) -> std::io::Result<()> {
        let custom_exec = custom_exec.map(str::trim).filter(|s| !s.is_empty());
        let matched = self.apps.iter().find(|app| app.id == app_id);
        let (exec, application_name, needs_terminal) = match (custom_exec, matched) {
            (Some(custom), Some(app)) => (custom.to_owned(), app.name.clone(), app.run_in_terminal),
            (Some(custom), None) => (custom.to_owned(), app_id.to_owned(), false),
            (None, Some(app)) => (
                app.exec_string.clone(),
                app.name.clone(),
                app.run_in_terminal,
            ),
            (None, None) => {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::NotFound,
                    "App not found",
                ));
            }
        };
        crate::shared::app_launch::launch_exec(&exec, &application_name, needs_terminal)?;
        self.record_usage(app_id);
        Ok(())
    }
}

#[cfg(test)]
#[path = "../../test/apps/tests.rs"]
mod tests;
