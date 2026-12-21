//! Stores `{ provider -> { api_key, endpoint, custom_curl } }` atomically with `0o600` permissions
//! at `$XDG_DATA_HOME/wiredos/keystore.json`. Never logs key values.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct KeyEntry {
    pub provider: String,
    pub api_key: String,
    pub endpoint: String,
    pub custom_curl: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
struct StoredKeyValues {
    pub api_key: String,
    pub endpoint: String,
    pub custom_curl: String,
}

#[derive(Debug, Default)]
pub struct KeyStore {
    path: PathBuf,
    entries: BTreeMap<String, StoredKeyValues>,
}

pub fn default_keystore_path() -> PathBuf {
    let base = std::env::var_os("XDG_DATA_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| crate::shared::paths::home_dir().join(".local/share"));
    base.join("wiredos/keystore.json")
}

impl KeyStore {
    pub fn open_default() -> Self {
        Self::open_at(default_keystore_path())
    }

    pub fn open_at(path: PathBuf) -> Self {
        let mut store = Self {
            path,
            entries: BTreeMap::new(),
        };
        store.reload();
        store
    }

    pub fn reload(&mut self) {
        let Ok(raw) = fs::read_to_string(&self.path) else {
            return;
        };
        if let Ok(map) = serde_json::from_str::<BTreeMap<String, StoredKeyValues>>(&raw) {
            self.entries = map;
        }
    }

    pub fn list(&self) -> Vec<KeyEntry> {
        self.entries
            .iter()
            .map(|(provider, v)| KeyEntry {
                provider: provider.clone(),
                api_key: v.api_key.clone(),
                endpoint: v.endpoint.clone(),
                custom_curl: v.custom_curl.clone(),
            })
            .collect()
    }

    #[cfg_attr(not(test), allow(dead_code))]
    pub fn get_key(&self, provider: &str) -> &str {
        if provider.is_empty() {
            return "";
        }
        self.entries
            .get(provider)
            .map(|e| e.api_key.as_str())
            .unwrap_or("")
    }

    #[cfg_attr(not(test), allow(dead_code))]
    pub fn get_endpoint(&self, provider: &str) -> &str {
        if provider.is_empty() {
            return "";
        }
        self.entries
            .get(provider)
            .map(|e| e.endpoint.as_str())
            .unwrap_or("")
    }

    #[cfg_attr(not(test), allow(dead_code))]
    pub fn get_custom_curl(&self, provider: &str) -> &str {
        if provider.is_empty() {
            return "";
        }
        self.entries
            .get(provider)
            .map(|e| e.custom_curl.as_str())
            .unwrap_or("")
    }

    #[cfg_attr(not(test), allow(dead_code))]
    pub fn has_key(&self, provider: &str) -> bool {
        !self.get_key(provider).is_empty()
    }

    pub fn set_key(
        &mut self,
        provider: &str,
        api_key: &str,
        endpoint: &str,
        custom_curl: &str,
    ) -> io::Result<()> {
        let trimmed = provider.trim();
        if trimmed.is_empty() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "provider must not be empty",
            ));
        }
        self.entries.insert(
            trimmed.to_string(),
            StoredKeyValues {
                api_key: api_key.to_string(),
                endpoint: endpoint.to_string(),
                custom_curl: custom_curl.to_string(),
            },
        );
        self.persist()
    }

    pub fn delete_key(&mut self, provider: &str) -> io::Result<bool> {
        let trimmed = provider.trim();
        if trimmed.is_empty() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "provider must not be empty",
            ));
        }
        let existed = self.entries.remove(trimmed).is_some();
        self.persist()?;
        Ok(existed)
    }

    fn persist(&self) -> io::Result<()> {
        persist_private_json(&self.path, &self.entries)
    }
}

fn persist_private_json<T: Serialize>(path: &Path, value: &T) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let payload = serde_json::to_vec_pretty(value)
        .map_err(|err| io::Error::new(io::ErrorKind::InvalidData, err))?;
    let tmp = path.with_extension("json.tmp");
    let mut file = OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(true)
        .mode(0o600)
        .open(&tmp)?;
    file.set_permissions(fs::Permissions::from_mode(0o600))?;
    file.write_all(&payload)?;
    file.sync_all()?;
    drop(file);
    fs::rename(&tmp, path)?;
    Ok(())
}

#[cfg(test)]
#[path = "../../test/keystore/tests.rs"]
mod tests;
