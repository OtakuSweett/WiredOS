//! Uses D-Bus (`io.github.wwmm.easyeffects` / `com.github.wwmm.easyeffects`), GSettings when present,
//! `~/.config/easyeffects/db/easyeffectsrc`, and preset `.json` directories directly.

use serde::Serialize;
use std::collections::BTreeSet;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use zbus::zvariant::Value;

#[derive(Debug, Clone, Serialize, PartialEq, Eq, Default)]
#[serde(rename_all = "camelCase")]
pub struct EasyEffectsState {
    pub available: bool,
    pub bypassed: bool,
    pub output_presets: Vec<String>,
    pub input_presets: Vec<String>,
    pub active_output_preset: String,
    pub active_input_preset: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct EasyEffectsRcData {
    pub bypassed: Option<bool>,
    pub active_output_preset: Option<String>,
    pub active_input_preset: Option<String>,
    pub used_output_presets: Vec<String>,
}

const DBUS_NAMES: [&str; 2] = ["io.github.wwmm.easyeffects", "com.github.wwmm.easyeffects"];
const DBUS_PATHS: [&str; 2] = [
    "/io/github/wwmm/easyeffects",
    "/com/github/wwmm/easyeffects",
];

fn config_dir() -> PathBuf {
    std::env::var_os("XDG_CONFIG_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| crate::shared::paths::home_dir().join(".config"))
        .join("easyeffects")
}

fn data_dir() -> PathBuf {
    std::env::var_os("XDG_DATA_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| crate::shared::paths::home_dir().join(".local/share"))
        .join("easyeffects")
}

pub fn easyeffectsrc_path() -> PathBuf {
    config_dir().join("db/easyeffectsrc")
}

/// Checks `$PATH` executability (1:1 `which easyeffects`) or active EasyEffects session D-Bus name.
pub fn is_available() -> bool {
    let in_path = std::env::var_os("PATH")
        .map(|paths| {
            std::env::split_paths(&paths).any(|dir| {
                let candidate = dir.join("easyeffects");
                fs::metadata(&candidate)
                    .map(|m| m.is_file() && (m.permissions().mode() & 0o111) != 0)
                    .unwrap_or(false)
            })
        })
        .unwrap_or(false);
    if in_path {
        return true;
    }
    dbus_service_active().is_some()
}

fn dbus_service_active() -> Option<&'static str> {
    let conn = zbus::blocking::Connection::session().ok()?;
    let bus = zbus::blocking::fdo::DBusProxy::new(&conn).ok()?;
    for name in DBUS_NAMES {
        if let Ok(owned_name) = name.try_into()
            && bus.name_has_owner(owned_name).unwrap_or(false)
        {
            return Some(name);
        }
    }
    None
}

/// Parses INI-style `~/.config/easyeffects/db/easyeffectsrc` values natively.
pub fn parse_easyeffectsrc(content: &str) -> EasyEffectsRcData {
    let mut out = EasyEffectsRcData::default();
    let mut section = "";
    for raw in content.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') || line.starts_with(';') {
            continue;
        }
        if let Some(sec) = line.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
            section = sec.trim();
            continue;
        }
        let Some((k, v)) = line.split_once('=') else {
            continue;
        };
        let key = k.trim();
        let val = v.trim();
        match (section, key) {
            ("EffectsPipelines", "bypass") => {
                out.bypassed = Some(val.eq_ignore_ascii_case("true") || val == "1");
            }
            ("Presets", "lastLoadedOutputPreset") if !val.is_empty() => {
                out.active_output_preset = Some(val.to_string());
            }
            ("Presets", "lastLoadedInputPreset") if !val.is_empty() => {
                out.active_input_preset = Some(val.to_string());
            }
            ("StreamOutputs", "usedPresets") => {
                for entry in val.split(',') {
                    let name = entry.split(':').next().unwrap_or("").trim();
                    if !name.is_empty() && !out.used_output_presets.iter().any(|x| x == name) {
                        out.used_output_presets.push(name.to_string());
                    }
                }
            }
            ("StreamOutputs", "mostUsedPresets") => {
                for entry in val.split(',') {
                    let name = entry.trim();
                    if !name.is_empty() && !out.used_output_presets.iter().any(|x| x == name) {
                        out.used_output_presets.push(name.to_string());
                    }
                }
            }
            _ => {}
        }
    }
    out.used_output_presets.sort();
    out
}

/// Collects preset names from `.json` files in EasyEffects preset directories (`output` / `input`).
pub fn collect_presets_in_dirs(dirs: &[PathBuf], kind: &str) -> Vec<String> {
    let mut names = BTreeSet::new();
    for base in dirs {
        let dir = base.join(kind);
        let Ok(entries) = fs::read_dir(dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) == Some("json")
                && let Some(stem) = path.file_stem().and_then(|s| s.to_str())
            {
                let trimmed = stem.trim();
                if !trimmed.is_empty() {
                    names.insert(trimmed.to_string());
                }
            }
        }
    }
    names.into_iter().collect()
}

fn preset_search_roots() -> Vec<PathBuf> {
    vec![
        config_dir(),
        data_dir(),
        PathBuf::from("/etc/easyeffects"),
        PathBuf::from("/usr/share/easyeffects"),
    ]
}

fn set_ini_key(content: &str, target_section: &str, target_key: &str, value: &str) -> String {
    let mut out = Vec::new();
    let mut in_target = false;
    let mut found_section = false;
    let mut updated_key = false;

    for raw in content.lines() {
        let trimmed = raw.trim();
        if let Some(sec) = trimmed.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
            if in_target && !updated_key {
                out.push(format!("{target_key}={value}"));
                updated_key = true;
            }
            in_target = sec.trim() == target_section;
            if in_target {
                found_section = true;
            }
            out.push(raw.to_string());
            continue;
        }
        if in_target
            && let Some((k, _)) = trimmed.split_once('=')
            && k.trim() == target_key
        {
            out.push(format!("{target_key}={value}"));
            updated_key = true;
            continue;
        }
        out.push(raw.to_string());
    }

    if !found_section {
        if !out.is_empty() && !out.last().is_some_and(String::is_empty) {
            out.push(String::new());
        }
        out.push(format!("[{target_section}]"));
        out.push(format!("{target_key}={value}"));
    } else if in_target && !updated_key {
        out.push(format!("{target_key}={value}"));
    }

    let mut result = out.join("\n");
    result.push('\n');
    result
}

fn activate_gtk_action(action: &str, param: Option<Value<'_>>) -> bool {
    let Ok(conn) = zbus::blocking::Connection::session() else {
        return false;
    };
    let params: Vec<Value<'_>> = param.into_iter().collect();
    let empty_platform: std::collections::HashMap<&str, Value<'_>> =
        std::collections::HashMap::new();
    for (bus_name, obj_path) in DBUS_NAMES.iter().zip(DBUS_PATHS.iter()) {
        let Ok(proxy) = zbus::blocking::Proxy::new(&conn, *bus_name, *obj_path, "org.gtk.Actions")
        else {
            continue;
        };
        if proxy
            .call_method("Activate", &(action, &params, &empty_platform))
            .is_ok()
        {
            return true;
        }
    }
    false
}

pub fn query_state() -> EasyEffectsState {
    let available = is_available();
    let rc_data = fs::read_to_string(easyeffectsrc_path())
        .ok()
        .map(|s| parse_easyeffectsrc(&s))
        .unwrap_or_default();

    let roots = preset_search_roots();
    let mut output_presets = collect_presets_in_dirs(&roots, "output");
    if output_presets.is_empty() && !rc_data.used_output_presets.is_empty() {
        output_presets = rc_data.used_output_presets.clone();
    }
    let input_presets = collect_presets_in_dirs(&roots, "input");

    EasyEffectsState {
        available,
        bypassed: rc_data.bypassed.unwrap_or(false),
        output_presets,
        input_presets,
        active_output_preset: rc_data.active_output_preset.unwrap_or_default(),
        active_input_preset: rc_data.active_input_preset.unwrap_or_default(),
    }
}

pub fn set_bypass(enabled: bool) -> EasyEffectsState {
    let _ = activate_gtk_action("bypass", Some(Value::Bool(enabled)));
    let rc_path = easyeffectsrc_path();
    if rc_path.is_file()
        && let Ok(content) = fs::read_to_string(&rc_path)
    {
        let updated = set_ini_key(
            &content,
            "EffectsPipelines",
            "bypass",
            if enabled { "true" } else { "false" },
        );
        let _ = fs::write(&rc_path, updated);
    }
    query_state()
}

pub fn load_preset(name: &str, preset_type: Option<&str>) -> EasyEffectsState {
    let trimmed = name.trim();
    if !trimmed.is_empty() {
        let _ = activate_gtk_action("load-preset", Some(Value::from(trimmed)));
        let rc_path = easyeffectsrc_path();
        if rc_path.is_file()
            && let Ok(content) = fs::read_to_string(&rc_path)
        {
            let key = if preset_type == Some("input") {
                "lastLoadedInputPreset"
            } else {
                "lastLoadedOutputPreset"
            };
            let updated = set_ini_key(&content, "Presets", key, trimmed);
            let _ = fs::write(&rc_path, updated);
        }
    }
    query_state()
}

pub fn open_app() -> std::io::Result<()> {
    crate::shared::app_launch::launch_exec("easyeffects", "EasyEffects", false)
}

#[cfg(test)]
#[path = "../../test/easyeffects/tests.rs"]
mod tests;
