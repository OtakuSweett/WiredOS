//! Resolves `Config.system.language` (`"auto"` -> `LC_MESSAGES` / `LC_ALL` / `LANG`),
//! looks up keys in the embedded translation tables with English fallback and
//! `humanize(key)` as the final fallback.

use serde_json::Value;
use std::collections::HashMap;
use std::sync::OnceLock;

const LANGUAGES_JSON: &str = include_str!("../../resources/translations/languages.json");
const EN_JSON: &str = include_str!("../../resources/translations/en.json");
const ES_JSON: &str = include_str!("../../resources/translations/es.json");
const RU_JSON: &str = include_str!("../../resources/translations/ru.json");

struct Tables {
    available: HashMap<String, String>,
    /// `Object.keys(I18n.availableLanguages)` order = languages.json file
    /// order (en, ru, es). `serde_json`'s `Map` is a `BTreeMap`, so the
    available_ordered: Vec<(String, String)>,
    en: HashMap<String, String>,
    es: HashMap<String, String>,
    ru: HashMap<String, String>,
}

fn parse_map(raw: &str) -> HashMap<String, String> {
    serde_json::from_str::<HashMap<String, Value>>(raw)
        .unwrap_or_default()
        .into_iter()
        .filter_map(|(k, v)| v.as_str().map(|s| (k, s.to_owned())))
        .collect()
}

/// Flat `"key": "value"` pairs in file order (languages.json has no nesting
/// and no escapes; a hand-rolled scan is enough and keeps insertion order).
fn parse_ordered_map(raw: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut rest = raw;
    while let Some(start) = rest.find('"') {
        let after_key = &rest[start + 1..];
        let Some(key_end) = after_key.find('"') else {
            break;
        };
        let key = after_key[..key_end].to_owned();
        let Some(colon) = after_key[key_end + 1..].find(':') else {
            break;
        };
        let after_colon = &after_key[key_end + 1 + colon + 1..];
        let Some(q_open) = after_colon.find('"') else {
            break;
        };
        let after_q = &after_colon[q_open + 1..];
        let Some(q_close) = after_q.find('"') else {
            break;
        };
        out.push((key, after_q[..q_close].to_owned()));
        rest = &after_q[q_close + 1..];
    }
    out
}

fn tables() -> &'static Tables {
    static TABLES: OnceLock<Tables> = OnceLock::new();
    TABLES.get_or_init(|| Tables {
        available: parse_map(LANGUAGES_JSON),
        available_ordered: parse_ordered_map(LANGUAGES_JSON),
        en: parse_map(EN_JSON),
        es: parse_map(ES_JSON),
        ru: parse_map(RU_JSON),
    })
}

fn detect_system_language_from(sources: &[Option<&str>]) -> String {
    for src in sources.iter().flatten() {
        if src.len() >= 2 {
            let code: String = src.chars().take(2).collect::<String>().to_ascii_lowercase();
            if code != "c" && code != "c." && code != "po" {
                return code;
            }
        }
    }
    "en".to_owned()
}

pub fn resolve_language() -> String {
    let configured =
        crate::shell::config::WiredConfig::qml_module_string("system", "language", "auto");
    let lc_messages = std::env::var("LC_MESSAGES").ok();
    let lc_all = std::env::var("LC_ALL").ok();
    let lang_env = std::env::var("LANG").ok();
    resolve_language_with(
        &configured,
        &[
            lc_messages.as_deref(),
            lc_all.as_deref(),
            lang_env.as_deref(),
        ],
    )
}

fn resolve_language_with(configured: &str, env_sources: &[Option<&str>]) -> String {
    let candidate = if configured == "auto" {
        detect_system_language_from(env_sources)
    } else {
        configured.to_ascii_lowercase()
    };
    if tables().available.contains_key(&candidate) {
        candidate
    } else {
        "en".to_owned()
    }
}

/// `I18n.availableLanguages` — code → display name pairs in languages.json
/// order).
pub fn available_languages() -> &'static [(String, String)] {
    &tables().available_ordered
}

/// `I18n.detectSystemLanguage()` — raw environment detection ignoring
/// `Config.system.language` (the panel calls it while the language may be
/// `resolve_language()` convention and reads `LC_MESSAGES` / `LC_ALL` /
/// `LANG` only.
pub fn detect_system_language() -> String {
    let lc_messages = std::env::var("LC_MESSAGES").ok();
    let lc_all = std::env::var("LC_ALL").ok();
    let lang_env = std::env::var("LANG").ok();
    detect_system_language_from(&[
        lc_messages.as_deref(),
        lc_all.as_deref(),
        lang_env.as_deref(),
    ])
}

pub fn humanize(key: &str) -> String {
    let segment = key.rsplit('.').next().unwrap_or(key).replace('_', " ");
    let mut chars = segment.chars();
    match chars.next() {
        Some(first) => format!("{}{}", first.to_uppercase(), chars.as_str()),
        None => String::new(),
    }
}

pub fn t_for_lang(lang: &str, key: &str) -> String {
    let tbl = tables();
    let map = match lang {
        "es" => &tbl.es,
        "ru" => &tbl.ru,
        _ => &tbl.en,
    };
    map.get(key)
        .or_else(|| tbl.en.get(key))
        .cloned()
        .unwrap_or_else(|| humanize(key))
}

pub fn t(key: &str) -> String {
    t_for_lang(&resolve_language(), key)
}

/// current-language `strings` table or the English `fallback` table carries
/// it; otherwise the panel uses its own English `fallbackText` map. Mirrors
/// the `strings[key] !== undefined || base[key] !== undefined` check.
pub fn has(key: &str) -> bool {
    let tbl = tables();
    let lang = resolve_language();
    let map = match lang.as_str() {
        "es" => &tbl.es,
        "ru" => &tbl.ru,
        _ => &tbl.en,
    };
    map.contains_key(key) || tbl.en.contains_key(key)
}

#[cfg(test)]
#[path = "../../test/i18n/tests.rs"]
mod tests;
