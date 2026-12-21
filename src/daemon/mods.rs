//! Persists installed mod metadata, ordering, generations, bypass flags, and per-mod settings
//! atomically at `$XDG_DATA_HOME/wiredos/mods/registry.json`.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ModRecord {
    pub id: String,
    pub name: String,
    pub version: String,
    pub description: String,
    pub author: String,
    pub source: String,
    pub enabled: bool,
    pub dependencies: Vec<String>,
    pub settings_fields: Vec<serde_json::Value>,
    pub settings_values: HashMap<String, serde_json::Value>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ModsStatusPayload {
    pub mods: Vec<ModRecord>,
    pub base_path: String,
    pub base_version: String,
    pub base_revision: String,
    pub active_generation: String,
    pub previous_generation: String,
    pub generation_current: bool,
    pub generation_error: String,
    pub bypass_version_check: bool,
    pub mods_disabled: bool,
    pub restart_required: bool,
}

impl Default for ModsStatusPayload {
    fn default() -> Self {
        Self {
            mods: Vec::new(),
            base_path: String::new(),
            base_version: env!("CARGO_PKG_VERSION").to_string(),
            base_revision: String::new(),
            active_generation: String::new(),
            previous_generation: String::new(),
            generation_current: true,
            generation_error: String::new(),
            bypass_version_check: false,
            mods_disabled: false,
            restart_required: false,
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct StoredModsState {
    pub mods: Vec<ModRecord>,
    pub active_generation: String,
    pub previous_generation: String,
    pub generation_seq: u64,
    pub generation_current: bool,
    pub generation_error: String,
    pub bypass_version_check: bool,
    pub mods_disabled: bool,
    pub restart_required: bool,
}

pub fn default_mods_registry_path() -> PathBuf {
    let base = std::env::var_os("XDG_DATA_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| crate::shared::paths::home_dir().join(".local/share"));
    base.join("wiredos/mods/registry.json")
}

#[derive(Debug)]
pub struct ModsManager {
    registry_path: PathBuf,
    base_path: String,
    state: StoredModsState,
}

impl ModsManager {
    pub fn open_default(base_path: String) -> Self {
        Self::open_at(default_mods_registry_path(), base_path)
    }

    pub fn open_at(registry_path: PathBuf, base_path: String) -> Self {
        let state = fs::read_to_string(&registry_path)
            .ok()
            .and_then(|raw| serde_json::from_str::<StoredModsState>(&raw).ok())
            .unwrap_or(StoredModsState {
                generation_current: true,
                ..StoredModsState::default()
            });
        Self {
            registry_path,
            base_path,
            state,
        }
    }

    pub fn status(&self) -> ModsStatusPayload {
        ModsStatusPayload {
            mods: self.state.mods.clone(),
            base_path: self.base_path.clone(),
            base_version: env!("CARGO_PKG_VERSION").to_string(),
            base_revision: String::new(),
            active_generation: self.state.active_generation.clone(),
            previous_generation: self.state.previous_generation.clone(),
            generation_current: self.state.generation_current,
            generation_error: self.state.generation_error.clone(),
            bypass_version_check: self.state.bypass_version_check,
            mods_disabled: self.state.mods_disabled,
            restart_required: self.state.restart_required,
        }
    }

    pub fn install(&mut self, source: &str) -> Result<ModsStatusPayload, String> {
        let trimmed = source.trim();
        if trimmed.is_empty() {
            return Err("mod source must not be empty".to_string());
        }
        let mut record = load_manifest_or_fallback(trimmed);
        record.enabled = false;
        if let Some(existing) = self.state.mods.iter_mut().find(|m| m.id == record.id) {
            record.settings_values = existing.settings_values.clone();
            *existing = record;
        } else {
            self.state.mods.push(record);
        }
        self.persist()?;
        Ok(self.status())
    }

    pub fn install_dependencies(&mut self, id: &str) -> Result<ModsStatusPayload, String> {
        let deps = self
            .state
            .mods
            .iter()
            .find(|m| m.id == id)
            .map(|m| m.dependencies.clone())
            .ok_or_else(|| format!("unknown mod: {id}"))?;
        for dep in deps {
            if let Some(existing) = self.state.mods.iter_mut().find(|m| m.id == dep) {
                existing.enabled = true;
            }
        }
        self.state.restart_required = true;
        self.persist()?;
        Ok(self.status())
    }

    pub fn set_enabled(&mut self, id: &str, enabled: bool) -> Result<ModsStatusPayload, String> {
        let Some(entry) = self.state.mods.iter_mut().find(|m| m.id == id) else {
            return Err(format!("unknown mod: {id}"));
        };
        entry.enabled = enabled;
        self.state.restart_required = true;
        self.persist()?;
        Ok(self.status())
    }

    pub fn update(&mut self, id: &str) -> Result<ModsStatusPayload, String> {
        let Some(idx) = self.state.mods.iter().position(|m| m.id == id) else {
            return Err(format!("unknown mod: {id}"));
        };
        let src = self.state.mods[idx].source.clone();
        let was_enabled = self.state.mods[idx].enabled;
        let saved_values = self.state.mods[idx].settings_values.clone();
        let mut refreshed = load_manifest_or_fallback(&src);
        refreshed.id = id.to_string();
        refreshed.enabled = was_enabled;
        refreshed.settings_values = saved_values;
        self.state.mods[idx] = refreshed;
        if was_enabled {
            self.state.restart_required = true;
        }
        self.persist()?;
        Ok(self.status())
    }

    pub fn remove(&mut self, id: &str) -> Result<ModsStatusPayload, String> {
        let Some(idx) = self.state.mods.iter().position(|m| m.id == id) else {
            return Err(format!("unknown mod: {id}"));
        };
        let was_enabled = self.state.mods[idx].enabled;
        self.state.mods.remove(idx);
        if was_enabled {
            self.state.restart_required = true;
        }
        self.persist()?;
        Ok(self.status())
    }

    pub fn move_mod(
        &mut self,
        id: &str,
        direction: Option<&str>,
        position: Option<usize>,
    ) -> Result<ModsStatusPayload, String> {
        let Some(idx) = self.state.mods.iter().position(|m| m.id == id) else {
            return Err(format!("unknown mod: {id}"));
        };
        let len = self.state.mods.len();
        let target = if let Some(pos) = position {
            pos.min(len.saturating_sub(1))
        } else {
            match direction {
                Some("up") => idx.saturating_sub(1),
                Some("down") => (idx + 1).min(len.saturating_sub(1)),
                _ => idx,
            }
        };
        if target != idx && len > 1 {
            let item = self.state.mods.remove(idx);
            self.state.mods.insert(target, item);
            if !self.state.active_generation.is_empty() {
                self.state.restart_required = true;
            }
            self.persist()?;
        }
        Ok(self.status())
    }

    pub fn rebuild(&mut self) -> Result<ModsStatusPayload, String> {
        self.state.previous_generation = self.state.active_generation.clone();
        self.state.generation_seq = self.state.generation_seq.saturating_add(1);
        self.state.active_generation = format!("gen-{}", self.state.generation_seq);
        self.state.generation_current = true;
        self.state.generation_error.clear();
        self.state.restart_required = true;
        self.persist()?;
        Ok(self.status())
    }

    pub fn rollback(&mut self) -> Result<ModsStatusPayload, String> {
        if self.state.previous_generation.is_empty() {
            return Err("no previous generation available".to_string());
        }
        std::mem::swap(
            &mut self.state.active_generation,
            &mut self.state.previous_generation,
        );
        self.state.generation_current = true;
        self.state.generation_error.clear();
        self.state.restart_required = true;
        self.persist()?;
        Ok(self.status())
    }

    pub fn set_bypass_version_check(&mut self, enabled: bool) -> Result<ModsStatusPayload, String> {
        self.state.bypass_version_check = enabled;
        self.persist()?;
        Ok(self.status())
    }

    pub fn set_mods_enabled(&mut self, enabled: bool) -> Result<ModsStatusPayload, String> {
        self.state.mods_disabled = !enabled;
        self.state.restart_required = false;
        self.persist()?;
        Ok(self.status())
    }

    pub fn clear_restart_required(&mut self) -> Result<ModsStatusPayload, String> {
        self.state.restart_required = false;
        self.persist()?;
        Ok(self.status())
    }

    pub fn settings(&self, id: &str) -> Result<serde_json::Value, String> {
        let Some(entry) = self.state.mods.iter().find(|m| m.id == id) else {
            return Err(format!("unknown mod: {id}"));
        };
        Ok(serde_json::json!({
            "fields": entry.settings_fields,
            "values": entry.settings_values,
        }))
    }

    pub fn set_setting(
        &mut self,
        id: &str,
        key: &str,
        value: serde_json::Value,
    ) -> Result<serde_json::Value, String> {
        if key.trim().is_empty() {
            return Err("setting key must not be empty".to_string());
        }
        let (fields, values, enabled) = {
            let Some(entry) = self.state.mods.iter_mut().find(|m| m.id == id) else {
                return Err(format!("unknown mod: {id}"));
            };
            entry.settings_values.insert(key.to_string(), value);
            (
                entry.settings_fields.clone(),
                entry.settings_values.clone(),
                entry.enabled,
            )
        };
        if enabled {
            self.state.restart_required = true;
        }
        self.persist()?;
        Ok(serde_json::json!({
            "fields": fields,
            "values": values,
            "restartRequired": enabled,
        }))
    }

    fn persist(&self) -> Result<(), String> {
        atomic_write_json(&self.registry_path, &self.state).map_err(|e| e.to_string())
    }
}

fn load_manifest_or_fallback(source: &str) -> ModRecord {
    let path = Path::new(source);
    let manifest_path = if path.is_dir() {
        Some(path.join("manifest.json"))
    } else if path.is_file() && path.file_name().and_then(|n| n.to_str()) == Some("manifest.json") {
        Some(path.to_path_buf())
    } else {
        None
    };

    if let Some(mpath) = manifest_path
        && let Ok(raw) = fs::read_to_string(mpath)
        && let Ok(val) = serde_json::from_str::<serde_json::Value>(&raw)
    {
        let derived_id = val
            .get("id")
            .and_then(serde_json::Value::as_str)
            .filter(|s| !s.trim().is_empty())
            .map(str::to_string)
            .unwrap_or_else(|| derive_id_from_source(source));
        let deps = val
            .get("dependencies")
            .and_then(serde_json::Value::as_array)
            .map(|arr| {
                arr.iter()
                    .filter_map(|v| v.as_str().map(str::to_string))
                    .collect()
            })
            .unwrap_or_default();
        let fields = val
            .get("settings")
            .and_then(serde_json::Value::as_array)
            .cloned()
            .unwrap_or_default();
        return ModRecord {
            id: derived_id.clone(),
            name: val
                .get("name")
                .and_then(serde_json::Value::as_str)
                .unwrap_or(&derived_id)
                .to_string(),
            version: val
                .get("version")
                .and_then(serde_json::Value::as_str)
                .unwrap_or("0.1.0")
                .to_string(),
            description: val
                .get("description")
                .and_then(serde_json::Value::as_str)
                .unwrap_or("")
                .to_string(),
            author: val
                .get("author")
                .and_then(serde_json::Value::as_str)
                .unwrap_or("")
                .to_string(),
            source: source.to_string(),
            enabled: false,
            dependencies: deps,
            settings_fields: fields,
            settings_values: HashMap::new(),
        };
    }

    let id = derive_id_from_source(source);
    ModRecord {
        id: id.clone(),
        name: id,
        version: "0.1.0".to_string(),
        source: source.to_string(),
        ..ModRecord::default()
    }
}

fn derive_id_from_source(source: &str) -> String {
    let tail = source
        .trim_end_matches('/')
        .rsplit('/')
        .next()
        .unwrap_or(source)
        .trim_end_matches(".git")
        .trim_end_matches(".json");
    let clean: String = tail
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.') {
                c
            } else {
                '-'
            }
        })
        .collect();
    if clean.is_empty() {
        "mod".to_string()
    } else {
        clean
    }
}

fn atomic_write_json<T: Serialize>(path: &Path, value: &T) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let bytes = serde_json::to_vec_pretty(value)
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
    let tmp = path.with_extension("json.tmp");
    let mut f = OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(true)
        .open(&tmp)?;
    f.write_all(&bytes)?;
    f.sync_all()?;
    drop(f);
    fs::rename(&tmp, path)
}

#[cfg(test)]
#[path = "../../test/mods/tests.rs"]
mod tests;
