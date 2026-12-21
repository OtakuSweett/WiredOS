//! `tr` / `tr_arg` sobre las tablas de traducción.

/// strings. Used only for keys the translator tables do not carry.
pub(super) const FALLBACK: &[(&str, &str)] = &[
    ("common.cancel", "Cancel"),
    ("common.off", "Off"),
    ("common.on", "On"),
    ("common.save", "Save"),
    ("mods.active", "Active"),
    ("mods.affected_files", "Affected files"),
    ("mods.author", "Author"),
    ("mods.base", "Base"),
    ("mods.bypass_title", "Bypass WiredOS version check"),
    (
        "mods.bypass_description",
        "Let mods enable even when their declared WiredOS range does not include this release. They keep showing as incompatible. Applies from the next build.",
    ),
    ("mods.status_bypass_saved", "Version check bypass updated."),
    ("mods.toggle_title", "Enable mods"),
    (
        "mods.toggle_description",
        "Run the base shell directly, ignoring every mod and generation. Mods keep their install and enabled state. Applies after a restart.",
    ),
    ("mods.status_mods_toggled", "Mods preference updated."),
    (
        "mods.restart_base_required",
        "Restart WiredOS to run the base shell.",
    ),
    (
        "mods.confirm_enable_body",
        "Enabling rebuilds the shell with this package's source changes. Its code then runs with your user permissions, like the rest of WiredOS. Read the patch and check who wrote it first.",
    ),
    ("mods.confirm_enable_title", "Do you trust this mod?"),
    (
        "mods.confirm_install_body",
        "Installing downloads the package and leaves it disabled. Nothing from it runs until you enable it, which is the moment to have read the code.",
    ),
    ("mods.confirm_install_title", "Install from this source?"),
    ("mods.confirm_remove", "Confirm remove"),
    ("mods.conflicts", "Conflicts"),
    ("mods.dependency_disabled", "Disabled"),
    ("mods.dependency_missing", "Missing"),
    ("mods.dependency_ready", "Ready"),
    ("mods.disable", "Disable"),
    ("mods.disabled", "Disabled"),
    ("mods.drag_order", "Drag to change load order"),
    (
        "mods.empty",
        "No mods installed yet. Paste a package source above.",
    ),
    ("mods.enable", "Enable"),
    ("mods.enabled", "Enabled"),
    ("mods.hide_files", "Hide"),
    ("mods.homepage", "Mod page"),
    ("mods.incompatible", "Incompatible"),
    ("mods.install", "Install"),
    ("mods.install_dependencies", "Install required mods"),
    ("mods.installed_count", "Installed · %1"),
    ("mods.invalid_number", "Enter a valid number."),
    ("mods.license", "License"),
    ("mods.load_order", "Load order"),
    ("mods.loading_settings", "Loading settings…"),
    ("mods.move_down", "Move down"),
    ("mods.move_up", "Move up"),
    ("mods.no_matches", "No installed mods match this search."),
    ("mods.none", "None"),
    ("mods.open_link", "Open"),
    ("mods.package_error", "Package error"),
    ("mods.package_source", "Package source"),
    ("mods.package_status", "Package status"),
    ("mods.permissions", "Declared permissions"),
    ("mods.rebuild", "Rebuild"),
    ("mods.rebuild_required", "Rebuild required: %1"),
    ("mods.refresh", "Refresh mod state"),
    ("mods.remove", "Remove"),
    ("mods.required_mods", "Required mods"),
    ("mods.requirements", "Required commands"),
    ("mods.restart_now", "Restart now"),
    (
        "mods.restart_required",
        "Restart WiredOS to load the active generation.",
    ),
    ("mods.revision", "Revision"),
    ("mods.rollback", "Rollback"),
    ("mods.search", "Search installed mods…"),
    ("mods.select", "Select"),
    (
        "mods.select_hint",
        "Select a mod to inspect its package details.",
    ),
    ("mods.settings", "Settings"),
    ("mods.show_files", "Show %1"),
    ("mods.sort_load_order", "Sort: Load order"),
    ("mods.sort_name", "Sort: Name"),
    ("mods.sort_state", "Sort: State"),
    ("mods.source", "Source"),
    (
        "mods.source_placeholder",
        "Local directory, package archive, or Git URL",
    ),
    (
        "mods.status_dependencies_installed",
        "Required mods installed and enabled.",
    ),
    ("mods.status_disabled", "Mod disabled."),
    ("mods.status_enabled", "Mod enabled."),
    (
        "mods.status_installed",
        "Mod installed in the disabled state.",
    ),
    ("mods.status_order_updated", "Load order updated."),
    ("mods.status_rebuilt", "Generation rebuilt."),
    ("mods.status_removed", "Mod removed."),
    ("mods.status_rolled_back", "Previous generation restored."),
    ("mods.status_setting_saved", "Setting saved."),
    ("mods.status_updated", "Mod updated."),
    ("mods.title", "Mods"),
    (
        "mods.trust_warning",
        "Packages run with your user permissions. Install code only from sources you trust.",
    ),
    ("mods.unknown", "Unknown"),
    ("mods.unknown_error", "Unknown error"),
    ("mods.unknown_version", "Unknown version"),
    (
        "mods.unknown_fields",
        "Manifest keys this WiredOS does not know: %1",
    ),
    ("mods.untested_base", "%1. You can still enable it."),
    ("mods.update", "Update"),
    ("mods.working", "Working…"),
];

pub(super) fn fallback_text(key: &str) -> &str {
    FALLBACK
        .iter()
        .find(|(k, _)| *k == key)
        .map(|(_, v)| *v)
        .unwrap_or(key)
}

/// `root.tr(key)` (:127-146) — the translator only answers keys its tables
/// carry (`i18nActive` gate ≡ `strings[key] || base[key]`); everything else
/// falls back to the panel's own English map, then to the bare key.
pub(super) fn tr(key: &str) -> String {
    if crate::shell::i18n::has(key) {
        crate::shell::i18n::t(key)
    } else {
        fallback_text(key).to_string()
    }
}

/// `root.tr(key, argument)` — `%1` substitution (≡ `I18n.t(key, arg)`).
pub(super) fn tr_arg(key: &str, argument: &str) -> String {
    tr(key).replace("%1", argument)
}
