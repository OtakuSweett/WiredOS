use gtk4::gdk_pixbuf::Pixbuf;
use gtk4::gio::prelude::*;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DesktopPosition {
    pub x: i32,
    pub y: i32,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DesktopItem {
    pub name: String,
    pub path: String,
    #[serde(rename = "type")]
    pub item_type: String,
    pub icon: String,
    #[serde(rename = "isDesktopFile")]
    pub is_desktop_file: bool,
    #[serde(rename = "gridX")]
    pub grid_x: i32,
    #[serde(rename = "gridY")]
    pub grid_y: i32,
    #[serde(rename = "isPlaceholder")]
    pub is_placeholder: bool,
}

pub struct DesktopManager {
    desktop_dir: PathBuf,
    positions_file: PathBuf,
    positions: HashMap<String, DesktopPosition>,
}

impl DesktopManager {
    pub fn default_desktop_dir() -> PathBuf {
        let home = crate::shared::paths::home_dir();
        std::env::var_os("XDG_DESKTOP_DIR")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| home.join("Desktop"))
    }

    pub fn default_positions_file() -> PathBuf {
        let base = std::env::var_os("XDG_DATA_HOME")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| crate::shared::paths::home_dir().join(".local/share"));
        base.join("wiredos/desktop-positions.json")
    }

    pub fn default_thumbnails_cache_dir() -> PathBuf {
        crate::shared::paths::home_dir().join(".cache/wiredos/desktop_thumbnails")
    }

    pub fn new() -> Self {
        Self::from_paths(Self::default_desktop_dir(), Self::default_positions_file())
    }

    pub fn from_paths(desktop_dir: PathBuf, positions_file: PathBuf) -> Self {
        let mut mgr = Self {
            desktop_dir,
            positions_file,
            positions: HashMap::new(),
        };
        mgr.load_positions();
        mgr
    }

    pub fn desktop_dir(&self) -> &Path {
        &self.desktop_dir
    }

    pub fn load_positions(&mut self) {
        if let Ok(data) = fs::read_to_string(&self.positions_file)
            && let Ok(parsed) = serde_json::from_str::<HashMap<String, DesktopPosition>>(&data)
        {
            self.positions = parsed;
        }
    }

    pub fn save_positions(
        &self,
        positions: HashMap<String, DesktopPosition>,
    ) -> std::io::Result<()> {
        if let Some(parent) = self.positions_file.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let json = serde_json::to_string_pretty(&positions)?;
        fs::write(&self.positions_file, json)
    }

    pub fn update_positions_map(&mut self, positions: HashMap<String, DesktopPosition>) {
        self.positions = positions;
        let _ = self.save_positions(self.positions.clone());
    }

    pub fn get_positions(&self) -> &HashMap<String, DesktopPosition> {
        &self.positions
    }

    /// Returns column-first linear grid slots with `is_placeholder: true` padding, matching
    pub fn build_grid_slots(&self, max_rows: usize, max_cols: usize) -> Vec<DesktopItem> {
        let rows = max_rows.max(1);
        let cols = max_cols.max(1);
        let raw_items = self.scan_items(rows);
        let min_slots = rows * cols;
        let mut placed: HashMap<usize, DesktopItem> = HashMap::new();
        let mut max_slot = 0usize;

        for mut item in raw_items {
            let mut slot =
                (item.grid_x.max(0) as usize) * rows + (item.grid_y.max(0) as usize).min(rows - 1);
            while placed.contains_key(&slot) {
                slot += 1;
            }
            item.grid_x = (slot / rows) as i32;
            item.grid_y = (slot % rows) as i32;
            max_slot = max_slot.max(slot);
            placed.insert(slot, item);
        }

        let total = if placed.is_empty() {
            min_slots
        } else {
            min_slots.max(max_slot + 1)
        };
        (0..total)
            .map(|idx| {
                if let Some(item) = placed.remove(&idx) {
                    item
                } else {
                    DesktopItem {
                        name: String::new(),
                        path: String::new(),
                        item_type: "placeholder".to_owned(),
                        icon: String::new(),
                        is_desktop_file: false,
                        grid_x: (idx / rows) as i32,
                        grid_y: (idx % rows) as i32,
                        is_placeholder: true,
                    }
                }
            })
            .collect()
    }

    /// Moves a desktop grid item onto another slot, persisting coordinates to
    /// `desktop-positions.json` (`DesktopService.moveItem` + `saveAllPositions`).
    ///
    /// Empty target: the item takes the slot and the source cell empties.
    /// Occupied target: `ListModel.move` semantics — every item between the two
    /// slots shifts one position toward the source and the dragged item lands on
    /// rebuild from the new model order).
    pub fn move_grid_item(
        &mut self,
        from_index: usize,
        to_index: usize,
        max_rows: usize,
        max_cols: usize,
    ) -> bool {
        if from_index == to_index {
            return false;
        }
        let rows = max_rows.max(1);
        let slots = self.build_grid_slots(rows, max_cols);
        let Some(src) = slots.get(from_index) else {
            return false;
        };
        if src.is_placeholder || src.path.is_empty() {
            return false;
        }
        // `DesktopService.moveItem:194-196`: out-of-range targets clamp to the
        // last slot.
        let to_index = to_index.min(slots.len().saturating_sub(1));
        let coord = |idx: usize| DesktopPosition {
            x: (idx / rows) as i32,
            y: (idx % rows) as i32,
        };
        let is_filled = |idx: usize| {
            slots
                .get(idx)
                .map(|it| !it.is_placeholder && !it.path.is_empty())
                .unwrap_or(false)
        };

        // `saveAllPositions` seed: every item keeps its current slot coords
        // until the move rewrites it.
        let mut next: HashMap<String, DesktopPosition> = HashMap::new();
        for (idx, item) in slots.iter().enumerate() {
            if !item.is_placeholder && !item.path.is_empty() {
                next.insert(item.path.clone(), coord(idx));
            }
        }

        if !is_filled(to_index) {
            // Placeholder target: item moves into the empty slot.
            next.insert(src.path.clone(), coord(to_index));
        } else {
            // Occupied target: shift the items between the slots one cell
            // toward the source, then drop the dragged item on the target.
            if to_index > from_index {
                for s in (from_index + 1..=to_index).rev() {
                    if is_filled(s)
                        && let Some(item) = slots.get(s)
                    {
                        next.insert(item.path.clone(), coord(s - 1));
                    }
                }
            } else {
                for s in to_index..from_index {
                    if is_filled(s)
                        && let Some(item) = slots.get(s)
                    {
                        next.insert(item.path.clone(), coord(s + 1));
                    }
                }
            }
            next.insert(src.path.clone(), coord(to_index));
        }

        self.positions = next.clone();
        let _ = self.save_positions(next);
        true
    }

    pub fn scan_items(&self, max_rows: usize) -> Vec<DesktopItem> {
        let mut items = Vec::new();
        if !self.desktop_dir.exists() {
            let _ = fs::create_dir_all(&self.desktop_dir);
            return items;
        }

        let max_rows = if max_rows == 0 { 15 } else { max_rows };
        let entries = match fs::read_dir(&self.desktop_dir) {
            Ok(e) => e,
            Err(_) => return items,
        };

        let mut files: Vec<PathBuf> = entries
            .flatten()
            .map(|e| e.path())
            .filter(|p| {
                if let Some(name) = p.file_name().and_then(|n| n.to_str()) {
                    !name.starts_with('.')
                } else {
                    false
                }
            })
            .collect();

        // Sort alphabetically
        files.sort_by(|a, b| {
            let na = a.file_name().unwrap_or_default().to_string_lossy();
            let nb = b.file_name().unwrap_or_default().to_string_lossy();
            na.to_lowercase().cmp(&nb.to_lowercase())
        });

        // Track occupied grid spots
        let mut occupied: HashMap<(i32, i32), bool> = HashMap::new();
        for pos in self.positions.values() {
            occupied.insert((pos.x, pos.y), true);
        }

        let mut next_auto_x = 0i32;
        let mut next_auto_y = 0i32;

        for path in files {
            let path_str = path.to_string_lossy().to_string();
            let file_name = path
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_default();

            let is_dir = path.is_dir();
            let is_desktop = path.extension().and_then(|e| e.to_str()) == Some("desktop");

            let (name, item_type, icon) = if is_dir {
                (
                    file_name.clone(),
                    "folder".to_string(),
                    "folder".to_string(),
                )
            } else if is_desktop {
                let parsed = Self::parse_desktop_entry(&path);
                let display_name = parsed
                    .0
                    .unwrap_or_else(|| file_name.trim_end_matches(".desktop").to_string());
                let icon_name = parsed
                    .1
                    .unwrap_or_else(|| "application-x-executable".to_string());
                (display_name, "desktop".to_string(), icon_name)
            } else {
                let itype = Self::classify_file(&file_name);
                let iicon = Self::icon_for_type(&itype);
                (file_name.clone(), itype, iicon)
            };

            let (gx, gy) = if let Some(pos) = self.positions.get(&path_str) {
                (pos.x, pos.y)
            } else {
                // Find next unoccupied grid cell
                while occupied.contains_key(&(next_auto_x, next_auto_y)) {
                    next_auto_y += 1;
                    if next_auto_y >= max_rows as i32 {
                        next_auto_y = 0;
                        next_auto_x += 1;
                    }
                }
                let found = (next_auto_x, next_auto_y);
                occupied.insert(found, true);
                next_auto_y += 1;
                if next_auto_y >= max_rows as i32 {
                    next_auto_y = 0;
                    next_auto_x += 1;
                }
                found
            };

            items.push(DesktopItem {
                name,
                path: path_str,
                item_type,
                icon,
                is_desktop_file: is_desktop,
                grid_x: gx,
                grid_y: gy,
                is_placeholder: false,
            });
        }

        items
    }

    fn parse_desktop_entry(path: &Path) -> (Option<String>, Option<String>) {
        if let Ok(content) = fs::read_to_string(path) {
            let mut in_entry = false;
            let mut name = None;
            let mut icon = None;
            for line in content.lines() {
                let line = line.trim();
                if line.starts_with('[') {
                    in_entry = line == "[Desktop Entry]";
                    continue;
                }
                if !in_entry || line.starts_with('#') {
                    continue;
                }
                if let Some((k, v)) = line.split_once('=') {
                    match k.trim() {
                        "Name" if name.is_none() => name = Some(v.trim().to_string()),
                        "Icon" if icon.is_none() => icon = Some(v.trim().to_string()),
                        _ => {}
                    }
                }
            }
            return (name, icon);
        }
        (None, None)
    }

    /// Generates JPEG thumbnails (`$HOME/.cache/wiredos/desktop_thumbnails/<fileName>.jpg`)
    pub fn generate_thumbnails_in(desktop_dir: &Path, cache_dir: &Path) -> usize {
        if !desktop_dir.is_dir() || fs::create_dir_all(cache_dir).is_err() {
            return 0;
        }
        let Ok(entries) = fs::read_dir(desktop_dir) else {
            return 0;
        };
        let mut expected_names = HashSet::new();
        let mut generated = 0usize;

        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_file() {
                continue;
            }
            let Some(file_name) = path.file_name().and_then(|n| n.to_str()) else {
                continue;
            };
            if file_name.starts_with('.') {
                continue;
            }
            let ext = path
                .extension()
                .and_then(|e| e.to_str())
                .map(str::to_ascii_lowercase)
                .unwrap_or_default();
            let is_image = matches!(
                ext.as_str(),
                "jpg" | "jpeg" | "png" | "webp" | "gif" | "bmp" | "tif" | "tiff" | "svg"
            );
            let is_video = matches!(ext.as_str(), "mp4" | "webm" | "mov" | "avi" | "mkv");
            if !is_image && !is_video {
                continue;
            }

            let thumb_name = format!("{file_name}.jpg");
            expected_names.insert(thumb_name.clone());
            let dest = cache_dir.join(&thumb_name);

            if is_thumb_up_to_date(&path, &dest) {
                continue;
            }

            let ok = if is_image {
                generate_image_thumbnail(&path, &dest)
            } else {
                generate_video_thumbnail(&path, &dest)
            };
            if ok {
                generated += 1;
            }
        }

        // Remove orphaned thumbnails whose source file was deleted/trashed.
        if let Ok(cached) = fs::read_dir(cache_dir) {
            for entry in cached.flatten() {
                let p = entry.path();
                if let Some(name) = p.file_name().and_then(|n| n.to_str())
                    && name.ends_with(".jpg")
                    && !expected_names.contains(name)
                {
                    let _ = fs::remove_file(p);
                }
            }
        }

        generated
    }

    fn classify_file(name: &str) -> String {
        let ext = name.split('.').next_back().unwrap_or("").to_lowercase();
        match ext.as_str() {
            "jpg" | "jpeg" | "png" | "gif" | "webp" | "svg" | "bmp" => "image".to_string(),
            "mp4" | "webm" | "mov" | "avi" | "mkv" | "mp3" | "wav" | "ogg" | "flac" => {
                "media".to_string()
            }
            "pdf" => "pdf".to_string(),
            "txt" | "md" | "log" | "rs" | "qml" | "js" | "json" | "toml" => "text".to_string(),
            "zip" | "tar" | "gz" | "rar" | "7z" | "bz2" | "xz" => "archive".to_string(),
            "doc" | "docx" | "odt" | "xls" | "xlsx" | "ppt" | "pptx" => "document".to_string(),
            _ => "file".to_string(),
        }
    }

    fn icon_for_type(item_type: &str) -> String {
        match item_type {
            "folder" => "folder".to_string(),
            "image" => "image-x-generic".to_string(),
            "media" => "video-x-generic".to_string(),
            "pdf" => "application-pdf".to_string(),
            "text" => "text-x-generic".to_string(),
            "archive" => "package-x-generic".to_string(),
            "document" => "x-office-document".to_string(),
            _ => "text-x-generic".to_string(),
        }
    }

    pub fn open_file(path: &str) -> std::io::Result<()> {
        let uri = crate::shared::app_launch::file_uri(path);
        Self::open_uri(&uri)
    }

    pub fn execute_desktop_file(path: &str) -> std::io::Result<()> {
        if let Ok(content) = fs::read_to_string(path) {
            let mut in_entry = false;
            let mut name = String::new();
            let mut exec = String::new();
            let mut url = String::new();
            let mut terminal = false;
            for line in content.lines() {
                let trimmed = line.trim();
                if trimmed.starts_with('[') {
                    in_entry = trimmed == "[Desktop Entry]";
                    continue;
                }
                if !in_entry || trimmed.starts_with('#') {
                    continue;
                }
                if let Some((k, v)) = trimmed.split_once('=') {
                    let key = k.trim();
                    let val = v.trim();
                    match key {
                        "Name" if name.is_empty() => name = val.to_owned(),
                        "Exec" if exec.is_empty() => exec = val.to_owned(),
                        "URL" if url.is_empty() => url = val.to_owned(),
                        "Terminal" => terminal = val.eq_ignore_ascii_case("true"),
                        _ => {}
                    }
                }
            }
            if !exec.is_empty() {
                let app_name = if name.is_empty() {
                    "Desktop App"
                } else {
                    &name
                };
                return crate::shared::app_launch::launch_exec(&exec, app_name, terminal);
            }
            if !url.is_empty() {
                return Self::open_uri(&url);
            }
        }
        Self::open_file(path)
    }

    pub fn open_uri(uri: &str) -> std::io::Result<()> {
        crate::shared::app_launch::open_uri(uri)
    }

    pub fn trash_file(path: &str) -> std::io::Result<()> {
        gtk4::gio::File::for_path(path)
            .trash(None::<&gtk4::gio::Cancellable>)
            .map_err(|error| std::io::Error::other(error.to_string()))
    }
}

fn is_thumb_up_to_date(src: &Path, dest: &Path) -> bool {
    let Ok(src_meta) = fs::metadata(src) else {
        return false;
    };
    let Ok(dest_meta) = fs::metadata(dest) else {
        return false;
    };
    if dest_meta.len() == 0 {
        return false;
    }
    match (src_meta.modified(), dest_meta.modified()) {
        (Ok(s_t), Ok(d_t)) => d_t >= s_t,
        _ => false,
    }
}

fn generate_image_thumbnail(src: &Path, dest: &Path) -> bool {
    let Ok(pb) = Pixbuf::from_file_at_scale(src, 256, 256, true) else {
        return false;
    };
    let tmp = dest.with_extension("jpg.tmp");
    if pb.savev(&tmp, "jpeg", &[("quality", "85")]).is_err() {
        let _ = fs::remove_file(&tmp);
        return false;
    }
    if fs::rename(&tmp, dest).is_err() {
        let _ = fs::remove_file(&tmp);
        return false;
    }
    true
}

fn generate_video_thumbnail(src: &Path, dest: &Path) -> bool {
    std::process::Command::new(crate::shared::paths::helper_binary())
        .arg("video-thumb")
        .arg(src)
        .arg(dest)
        .arg("256")
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
        && dest.is_file()
}

#[cfg(test)]
#[path = "../../test/desktop/open_tests.rs"]
mod open_tests;
