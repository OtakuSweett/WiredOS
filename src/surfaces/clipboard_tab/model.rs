//! Modelo de datos — `ClipItem` (formas `clipboard.list`/`clipboard.search`)
//! y helpers puros: geometría de fila, formateo de tiempo/tamaño, variantes
//! de icono/fondo, URIs y búsqueda.

use super::*;

pub const LEFT_PANEL_WIDTH: i32 = 300;
pub(super) const ROW_BASE: i32 = 48;
pub(super) const OPT_H: i32 = 36;
pub(super) const SEARCH_H: i32 = 48;

// Data model

/// One clipboard history entry as delivered by the daemon `clipboard.*` RPCs.
/// Tolerates both the `clipboard.list` shape (`mime`, `hash`, `size`) and the
/// `clipboard.search` shape (`icon`, `mimeType`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ClipItem {
    pub id: String,
    pub preview: String,
    pub is_image: bool,
    pub is_file: bool,
    /// Daemon-precomputed kind: "image" | "file" | "link" | "clip" (empty in
    /// `clipboard.list` responses — derived from the other fields then).
    pub icon: String,
    pub mime: String,
    pub hash: String,
    pub size: u64,
    pub pinned: bool,
    pub alias: String,
    /// Creation time in milliseconds since epoch.
    pub created_at: i64,
    pub display_index: i32,
}

impl ClipItem {
    pub fn from_json(v: &serde_json::Value) -> Option<Self> {
        Some(Self {
            id: v.get("id")?.as_str()?.to_string(),
            preview: v
                .get("preview")
                .and_then(|x| x.as_str())
                .unwrap_or("")
                .to_string(),
            is_image: v.get("isImage").and_then(|x| x.as_bool()).unwrap_or(false),
            is_file: v.get("isFile").and_then(|x| x.as_bool()).unwrap_or(false),
            icon: v
                .get("icon")
                .and_then(|x| x.as_str())
                .unwrap_or("")
                .to_string(),
            mime: v
                .get("mimeType")
                .or_else(|| v.get("mime"))
                .and_then(|x| x.as_str())
                .unwrap_or("")
                .to_string(),
            hash: v
                .get("hash")
                .and_then(|x| x.as_str())
                .unwrap_or("")
                .to_string(),
            size: v.get("size").and_then(|x| x.as_u64()).unwrap_or(0),
            pinned: v.get("pinned").and_then(|x| x.as_bool()).unwrap_or(false),
            alias: v
                .get("alias")
                .and_then(|x| x.as_str())
                .unwrap_or("")
                .to_string(),
            created_at: v.get("createdAt").and_then(|x| x.as_i64()).unwrap_or(0),
            display_index: v.get("displayIndex").and_then(|x| x.as_i64()).unwrap_or(0) as i32,
        })
    }

    pub fn display_text(&self, in_delete_mode: bool) -> String {
        let head = |s: &str| s.replace('\n', " ").replace('\r', "");
        if in_delete_mode {
            let full = if !self.alias.is_empty() {
                head(&self.alias)
            } else {
                head(&self.preview)
            };
            let truncated: String = full.chars().take(20).collect();
            let suffix = if full.chars().count() > 20 { "..." } else { "" };
            format!("Delete \"{truncated}{suffix}\"?")
        } else if self.is_image {
            if !self.alias.is_empty() {
                self.alias.clone()
            } else {
                "Image".to_string()
            }
        } else if !self.alias.is_empty() {
            head(&self.alias)
        } else {
            head(&self.preview)
        }
    }

    /// `item.icon` in `clipboard.search`; derived here as fallback).
    pub fn glyph(&self) -> &'static str {
        match self.icon.as_str() {
            "image" => icons::IMAGE,
            "file" => icons::FILE,
            "link" => icons::GLOBE,
            _ => {
                if self.is_image {
                    icons::IMAGE
                } else if self.is_file {
                    icons::FILE
                } else if self.is_url() {
                    icons::GLOBE
                } else {
                    icons::CLIPBOARD
                }
            }
        }
    }

    /// preview.
    pub fn is_url(&self) -> bool {
        self.preview.starts_with("http://") || self.preview.starts_with("https://")
    }
}

/// `3·36` option slots (the option count is ≥ 4 for every item), so the
/// expanded height is constant 168.
pub fn row_height(expanded: bool) -> i32 {
    if expanded {
        ROW_BASE + 4 + OPT_H * 3 + 8
    } else {
        ROW_BASE
    }
}

/// only), Pin/Unpin, Alias, Delete. Highlight kind drives the current-row
/// variant (`primary`/`secondary`/`error`) and text color.
pub fn option_labels(item: &ClipItem) -> Vec<(&'static str, &'static str, &'static str)> {
    // (i18n key, icon glyph, highlight kind)
    let mut opts = vec![("common.copy", icons::COPY, "primary")];
    if item.is_file || item.is_url() {
        opts.push(("common.open", icons::POP_OPEN, "primary"));
    }
    if item.pinned {
        opts.push(("clipboard.unpin", icons::UNPIN, "primary"));
    } else {
        opts.push(("clipboard.pin", icons::PIN, "primary"));
    }
    opts.push(("clipboard.alias", icons::EDIT, "secondary"));
    opts.push(("common.delete", icons::TRASH, "error"));
    opts
}

pub fn relative_time(created_at_ms: i64, now_ms: i64) -> String {
    if created_at_ms <= 0 {
        return String::new();
    }
    let diff_ms = (now_ms - created_at_ms).max(0);
    let diff_secs = diff_ms / 1000;
    let diff_mins = diff_secs / 60;
    let diff_hours = diff_mins / 60;
    let diff_days = diff_hours / 24;
    if diff_mins < 1 {
        return i18n::t("clipboard.just_now");
    }
    if diff_mins < 60 {
        return i18n::t("clipboard.min_ago").replace("%1", &diff_mins.to_string());
    }
    if diff_hours < 24 {
        return i18n::t("clipboard.hours_ago").replace("%1", &diff_hours.to_string());
    }
    if diff_days < 7 {
        return i18n::t("clipboard.days_ago").replace("%1", &diff_days.to_string());
    }
    format_date(created_at_ms)
}

/// `<month> <day>, <year> <12h>:<mm>:<ss> <AM/PM>` with i18n month names.
pub fn format_date(created_at_ms: i64) -> String {
    if created_at_ms <= 0 {
        return i18n::t("player.unknown");
    }
    use chrono::{Datelike, TimeZone, Timelike};
    let secs = created_at_ms / 1000;
    let Some(dt) = chrono::Local.timestamp_opt(secs, 0).single() else {
        return i18n::t("player.unknown");
    };
    let month_key = format!(
        "calendar.month.{}",
        [
            "january",
            "february",
            "march",
            "april",
            "may",
            "june",
            "july",
            "august",
            "september",
            "october",
            "november",
            "december"
        ][(dt.month() - 1).clamp(0, 11) as usize]
    );
    format!(
        "{} {} {} {:02}:{:02}:{:02} {}",
        i18n::t(&month_key),
        dt.day(),
        dt.year(),
        dt.hour12_hour(),
        dt.minute(),
        dt.second(),
        if dt.hour() < 12 { "AM" } else { "PM" }
    )
}

pub(super) trait Hour12 {
    fn hour12_hour(&self) -> u32;
}

impl Hour12 for chrono::DateTime<chrono::Local> {
    fn hour12_hour(&self) -> u32 {
        let h = chrono::Timelike::hour(self) % 12;
        if h == 0 { 12 } else { h }
    }
}

pub fn item_matches(item: &ClipItem, query_lc: &str) -> bool {
    if query_lc.is_empty() {
        return true;
    }
    item.preview.to_lowercase().contains(query_lc) || item.alias.to_lowercase().contains(query_lc)
}

pub fn icon_variant(
    in_delete: bool,
    in_alias: bool,
    expanded: bool,
    selected: bool,
) -> &'static str {
    if in_delete {
        "overerror"
    } else if in_alias {
        "oversecondary"
    } else if expanded {
        "primary"
    } else if selected {
        "overprimary"
    } else {
        "common"
    }
}

pub fn row_bg_variant(
    in_delete: bool,
    in_alias: bool,
    expanded: bool,
    selected: bool,
) -> &'static str {
    if !selected {
        "transparent"
    } else if in_delete {
        "error"
    } else if in_alias {
        "secondary"
    } else if expanded {
        "pane"
    } else {
        "primary"
    }
}

pub fn format_size(bytes: u64) -> String {
    if bytes < 1024 {
        format!("{bytes} B")
    } else if bytes < 1024 * 1024 {
        format!("{:.1} KB", bytes as f64 / 1024.0)
    } else {
        format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0))
    }
}

pub fn is_image_path(path: &str) -> bool {
    let ext = path.rsplit('.').next().unwrap_or("").to_lowercase();
    matches!(
        ext.as_str(),
        "jpg" | "jpeg" | "png" | "gif" | "bmp" | "webp" | "svg" | "ico"
    )
}

pub fn file_path_from_uri(content: &str) -> String {
    content
        .trim()
        .strip_prefix("file://")
        .unwrap_or(content.trim())
        .to_string()
}

pub(super) fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}
