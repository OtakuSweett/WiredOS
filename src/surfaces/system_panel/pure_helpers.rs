//! Helpers puros con tests de unidad.

// ── Pure helpers (unit-tested) ──

/// raw text differs from the current value and the trim is non-empty.
pub(super) fn commit_trimmed(raw: &str, current: &str) -> Option<String> {
    let trimmed = raw.trim();
    if raw != current && !trimmed.is_empty() {
        Some(trimmed.to_owned())
    } else {
        None
    }
}

pub(super) fn detected_language_name(detected: &str) -> String {
    crate::shell::i18n::available_languages()
        .iter()
        .find(|(code, _)| code == detected)
        .map(|(_, name)| name.clone())
        .unwrap_or_else(|| detected.to_owned())
}
