use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

const EXCLUDED: &[&str] = &["system.json", "prefix.json", "weather.json", "info.json"];

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct PresetInfo {
    #[serde(default)]
    pub author: String,
    #[serde(default, rename = "authorUrl", alias = "author_url")]
    pub author_url: String,
}

#[derive(Debug, Clone)]
pub struct Preset {
    pub name: String,
    pub path: PathBuf,
    pub official: bool,
    pub files: Vec<String>,
    pub author: String,
    pub author_url: String,
}

pub fn parse_preset_load_name(data: &serde_json::Value) -> Option<String> {
    data.get("name")
        .and_then(serde_json::Value::as_str)
        .filter(|name| !name.is_empty())
        .map(str::to_string)
}

pub struct PresetService {
    config: PathBuf,
    user: PathBuf,
    assets: PathBuf,
}

impl PresetService {
    pub fn new() -> Self {
        let base = std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
            .unwrap_or_else(|| PathBuf::from("/tmp"))
            .join("wiredos");
        let manifest_assets =
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("resources/assets/presets");
        let assets = std::env::var_os("WIREDOS_SHELL")
            .map(|p| PathBuf::from(p).join("assets/presets"))
            .filter(|p| p.is_dir())
            .or_else(|| manifest_assets.is_dir().then(|| manifest_assets.clone()))
            .or_else(|| {
                let installed = PathBuf::from("/usr/share/wiredos/resources/assets/presets");
                installed.is_dir().then_some(installed)
            })
            .unwrap_or(manifest_assets);
        Self {
            config: base.join("config"),
            user: base.join("presets"),
            assets,
        }
    }
    pub fn presets_dir(&self) -> &Path {
        &self.user
    }
    pub fn ensure_presets_dir(&self) -> Result<(), String> {
        fs::create_dir_all(&self.user).map_err(|e| e.to_string())
    }
    pub fn is_official_name(&self, name: &str) -> bool {
        self.list().iter().any(|p| p.official && p.name == name)
    }
    fn normalize_json_file_name(file: &str) -> Option<String> {
        let normalized = file
            .strip_suffix(".js")
            .map(|stem| format!("{stem}.json"))
            .unwrap_or_else(|| file.to_string());
        if EXCLUDED.contains(&normalized.as_str())
            || Path::new(&normalized).file_name().and_then(|x| x.to_str()) != Some(&normalized)
            || !normalized.ends_with(".json")
        {
            return None;
        }
        Some(normalized)
    }
    fn valid_name(name: &str) -> bool {
        let n = Path::new(name);
        !name.trim().is_empty()
            && name.trim() == name
            && n.components().count() == 1
            && !name.starts_with('.')
            && name.chars().all(|c| {
                c.is_alphanumeric() || c == ' ' || c == '-' || c == '_' || c == '(' || c == ')'
            })
    }
    fn scan_dir(root: &Path, official: bool, out: &mut Vec<Preset>) {
        let Ok(entries) = fs::read_dir(root) else {
            return;
        };
        for ent in entries.flatten() {
            let path = ent.path();
            if !path.is_dir() {
                continue;
            }
            let Some(name) = path.file_name().and_then(|s| s.to_str()) else {
                continue;
            };
            let mut files = Vec::new();
            if let Ok(items) = fs::read_dir(&path) {
                for f in items.flatten() {
                    let p = f.path();
                    let Some(file) = p.file_name().and_then(|s| s.to_str()) else {
                        continue;
                    };
                    if p.extension().is_some_and(|e| e == "json") && !EXCLUDED.contains(&file) {
                        files.push(file.to_string());
                    }
                }
            }
            if files.is_empty() {
                continue;
            }
            files.sort();
            let meta: PresetInfo = fs::read(path.join("info.json"))
                .ok()
                .and_then(|b| serde_json::from_slice(&b).ok())
                .unwrap_or_default();
            out.push(Preset {
                name: name.into(),
                path,
                official,
                files,
                author: if meta.author.is_empty() {
                    "Unknown".into()
                } else {
                    meta.author
                },
                author_url: meta.author_url,
            });
        }
    }
    pub fn list(&self) -> Vec<Preset> {
        let mut v = Vec::new();
        Self::scan_dir(&self.assets, true, &mut v);
        Self::scan_dir(&self.user, false, &mut v);
        v.sort_by(|a, b| {
            let a_default = a.official && a.name == "WiredOS Default";
            let b_default = b.official && b.name == "WiredOS Default";
            b_default
                .cmp(&a_default)
                .then_with(|| b.official.cmp(&a.official))
                .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
        });
        v
    }
    pub fn active(&self) -> String {
        fs::read_to_string(self.user.join("active_preset"))
            .unwrap_or_default()
            .trim()
            .to_string()
    }
    pub fn find(&self, name: &str) -> Option<Preset> {
        self.list().into_iter().find(|p| p.name == name)
    }
    pub fn list_payload(&self) -> serde_json::Value {
        let active = self.active();
        let presets: Vec<serde_json::Value> = self
            .list()
            .into_iter()
            .map(|p| {
                serde_json::json!({
                    "name": p.name,
                    "official": p.official,
                    "author": p.author,
                    "authorUrl": p.author_url,
                    "files": p.files,
                    "active": p.name == active,
                })
            })
            .collect();
        serde_json::json!({
            "active": active,
            "presets": presets,
        })
    }
    pub fn config_files(&self) -> Vec<String> {
        let mut v = Vec::new();
        if let Ok(es) = fs::read_dir(&self.config) {
            for e in es.flatten() {
                let p = e.path();
                if p.extension().is_some_and(|x| x == "json")
                    && let Some(n) = p.file_name().and_then(|s| s.to_str())
                    && !EXCLUDED.contains(&n)
                {
                    v.push(n.to_string())
                }
            }
        }
        v.sort();
        v
    }
    fn deep_merge_json(base: &mut serde_json::Value, overlay: serde_json::Value) {
        match (base, overlay) {
            (serde_json::Value::Object(base_obj), serde_json::Value::Object(over_obj)) => {
                for (k, v) in over_obj {
                    match base_obj.get_mut(&k) {
                        Some(existing) if existing.is_object() && v.is_object() => {
                            Self::deep_merge_json(existing, v);
                        }
                        _ => {
                            base_obj.insert(k, v);
                        }
                    }
                }
            }
            (slot, other) => *slot = other,
        }
    }
    pub fn apply(&self, name: &str) -> Result<(), String> {
        let p = self.find(name).ok_or("Preset not found")?;
        fs::create_dir_all(&self.config).map_err(|e| e.to_string())?;
        // Reset missing keys cleanly from `WiredOS Default` so zero state from
        // the previous preset contaminates the newly applied preset.
        let default_dir = self.assets.join("WiredOS Default");
        let use_default_base = name != "WiredOS Default" && default_dir.is_dir();
        for f in &p.files {
            let preset_bytes = fs::read(p.path.join(f)).map_err(|e| e.to_string())?;
            let out_bytes = if use_default_base && default_dir.join(f).is_file() {
                if let (Ok(mut base_val), Ok(over_val)) = (
                    fs::read(default_dir.join(f))
                        .ok()
                        .and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok())
                        .ok_or(()),
                    serde_json::from_slice::<serde_json::Value>(&preset_bytes),
                ) {
                    Self::deep_merge_json(&mut base_val, over_val);
                    serde_json::to_vec_pretty(&base_val).unwrap_or(preset_bytes)
                } else {
                    preset_bytes
                }
            } else {
                preset_bytes
            };
            fs::write(self.config.join(f), out_bytes).map_err(|e| e.to_string())?;
        }
        fs::create_dir_all(&self.user).map_err(|e| e.to_string())?;
        fs::write(self.user.join("active_preset"), name).map_err(|e| e.to_string())
    }
    pub fn save(&self, name: &str, files: &[String]) -> Result<(), String> {
        if !Self::valid_name(name) {
            return Err("Invalid preset name".into());
        }
        if self.is_official_name(name) {
            return Err("Name reserved by an official preset".into());
        }
        if files.is_empty() {
            return Err("Select at least one configuration file".into());
        }
        let dest = self.user.join(name);
        if dest.exists() {
            return Err("Preset already exists".into());
        }
        fs::create_dir_all(&dest).map_err(|e| e.to_string())?;
        for f in files {
            let Some(json_file) = Self::normalize_json_file_name(f) else {
                continue;
            };
            let src = self.config.join(&json_file);
            if src.is_file() {
                fs::copy(src, dest.join(&json_file)).map_err(|e| e.to_string())?;
            }
        }
        let info = serde_json::to_string_pretty(&serde_json::json!({
            "author": "User",
            "authorUrl": ""
        }))
        .map_err(|e| e.to_string())?;
        fs::write(dest.join("info.json"), info).map_err(|e| e.to_string())?;
        Ok(())
    }
    pub fn rename(&self, old: &str, new: &str) -> Result<(), String> {
        if !Self::valid_name(new) {
            return Err("Invalid preset name".into());
        }
        let p = self.find(old).ok_or("Preset not found")?;
        if p.official {
            return Err("Official presets cannot be renamed".into());
        }
        if self.is_official_name(new) || self.user.join(new).exists() {
            return Err("Name is already in use".into());
        }
        fs::rename(p.path, self.user.join(new)).map_err(|e| e.to_string())?;
        if self.active() == old {
            fs::write(self.user.join("active_preset"), new).map_err(|e| e.to_string())?
        }
        Ok(())
    }
    pub fn delete(&self, name: &str) -> Result<(), String> {
        let p = self.find(name).ok_or("Preset not found")?;
        if p.official {
            return Err("Official presets cannot be deleted".into());
        }
        fs::remove_dir_all(p.path).map_err(|e| e.to_string())?;
        if self.active() == name {
            let _ = fs::remove_file(self.user.join("active_preset"));
        }
        Ok(())
    }
    pub fn update(&self, name: &str, files: &[String]) -> Result<(), String> {
        if files.is_empty() {
            return Err("Select at least one configuration file".into());
        }
        let p = self.find(name).ok_or("Preset not found")?;
        if p.official {
            return self.save(&format!("{name} (Custom)"), files);
        }
        let dest = p.path;
        for f in files {
            let Some(json_file) = Self::normalize_json_file_name(f) else {
                continue;
            };
            fs::copy(self.config.join(&json_file), dest.join(&json_file))
                .map_err(|e| e.to_string())?;
        }
        Ok(())
    }
}

#[cfg(test)]
#[path = "../../test/presets/tests.rs"]
mod tests;
