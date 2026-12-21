use super::*;

pub(super) const PANEL_WIDTH: i32 = 400;
pub(super) const PANEL_HEIGHT: i32 = 7 * 48 + 56; // 392px matching PresetsTab.qml line 394
pub(super) const ROW_HEIGHT: i32 = 48;
pub(super) const OPTION_HEIGHT: i32 = 36;

pub const AVAILABLE_CONFIG_FILES: &[&str] = &[
    "bar.json",
    "desktop.json",
    "dock.json",
    "compositor.json",
    "lockscreen.json",
    "notch.json",
    "overview.json",
    "performance.json",
    "theme.json",
    "workspaces.json",
];

pub(super) fn format_i18n_arg(key: &str, arg: &str) -> String {
    i18n::t(key).replace("%1", arg)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum ListEntry {
    CreateNew { label: String },
    CreateSpecific { label: String, target_name: String },
    PresetItem(BoxPreset),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct BoxPreset {
    pub(super) name: String,
    pub(super) official: bool,
    pub(super) files: Vec<String>,
    pub(super) author: String,
    pub(super) author_url: String,
}

impl From<&Preset> for BoxPreset {
    fn from(p: &Preset) -> Self {
        Self {
            name: p.name.clone(),
            official: p.official,
            files: p.files.clone(),
            author: p.author.clone(),
            author_url: p.author_url.clone(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ContextAction {
    VisitAuthor,
    Rename,
    Update,
    Delete,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct OptionDef {
    pub(super) action: ContextAction,
    pub(super) icon: &'static str,
    pub(super) label: String,
    pub(super) variant_css: &'static str,
}

pub(super) fn preset_options(preset: &BoxPreset) -> Vec<OptionDef> {
    let mut opts = Vec::new();
    if !preset.author_url.is_empty() {
        opts.push(OptionDef {
            action: ContextAction::VisitAuthor,
            icon: icons::GLOBE,
            label: i18n::t("presets.visit_author"),
            variant_css: "opt-primary",
        });
    }
    if !preset.official {
        opts.push(OptionDef {
            action: ContextAction::Rename,
            icon: icons::EDIT,
            label: i18n::t("common.rename"),
            variant_css: "opt-secondary",
        });
    }
    opts.push(OptionDef {
        action: ContextAction::Update,
        icon: icons::ARROW_COUNTER_CLOCKWISE,
        label: i18n::t("presets.update"),
        variant_css: "opt-tertiary",
    });
    if !preset.official {
        opts.push(OptionDef {
            action: ContextAction::Delete,
            icon: icons::TRASH,
            label: i18n::t("common.delete"),
            variant_css: "opt-error",
        });
    }
    opts
}

pub(super) fn build_filtered_entries(
    presets: &[Preset],
    search: &str,
    in_modal_mode: bool,
) -> Vec<ListEntry> {
    let q = search.to_lowercase();
    let mut entries = Vec::new();
    if !in_modal_mode {
        let exact = !search.is_empty() && presets.iter().any(|p| p.name.to_lowercase() == q);
        if !exact && !search.is_empty() {
            entries.push(ListEntry::CreateSpecific {
                label: format_i18n_arg("presets.create_specific", search),
                target_name: search.to_string(),
            });
        } else {
            entries.push(ListEntry::CreateNew {
                label: i18n::t("presets.create_new"),
            });
        }
    }
    for p in presets {
        if search.is_empty() || p.name.to_lowercase().contains(&q) {
            entries.push(ListEntry::PresetItem(BoxPreset::from(p)));
        }
    }
    entries
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum ActiveMode {
    Normal,
    Rename,
    Delete,
    Update,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum PresetFeedback<'a> {
    Loaded { name: &'a str, ok: bool },
    Saved { name: &'a str, ok: bool },
    ReservedSave { name: &'a str },
    Renamed { new_name: &'a str, ok: bool },
    ReservedRename { new_name: &'a str },
    Updated { name: &'a str, ok: bool },
    Deleted { name: &'a str, ok: bool },
}

pub(super) fn preset_notification_copy(event: PresetFeedback<'_>) -> (&'static str, String, bool) {
    match event {
        PresetFeedback::Loaded { name, ok: true } => (
            "Preset Loaded",
            format!("Preset \"{name}\" loaded successfully."),
            false,
        ),
        PresetFeedback::Loaded { name, ok: false } => {
            ("Error", format!("Failed to load preset \"{name}\"."), true)
        }
        PresetFeedback::Saved { name, ok: true } => (
            "Preset Saved",
            format!("Preset \"{name}\" saved successfully."),
            false,
        ),
        PresetFeedback::Saved { name, ok: false } => {
            ("Error", format!("Failed to save preset \"{name}\"."), true)
        }
        PresetFeedback::ReservedSave { name } => (
            "Error",
            format!("Cannot use reserved official name \"{name}\"."),
            true,
        ),
        PresetFeedback::Renamed { new_name, ok: true } => (
            "Preset Renamed",
            format!("Preset renamed to \"{new_name}\"."),
            false,
        ),
        PresetFeedback::Renamed { ok: false, .. } => {
            ("Error", "Failed to rename preset.".to_string(), true)
        }
        PresetFeedback::ReservedRename { new_name } => (
            "Error",
            format!("Cannot rename to reserved official name \"{new_name}\"."),
            true,
        ),
        PresetFeedback::Updated { name, ok: true } => (
            "Preset Updated",
            format!("Preset \"{name}\" updated successfully."),
            false,
        ),
        PresetFeedback::Updated { name, ok: false } => (
            "Error",
            format!("Failed to update preset \"{name}\"."),
            true,
        ),
        PresetFeedback::Deleted { name, ok: true } => (
            "Preset Deleted",
            format!("Preset \"{name}\" deleted."),
            false,
        ),
        PresetFeedback::Deleted { name, ok: false } => (
            "Error",
            format!("Failed to delete preset \"{name}\"."),
            true,
        ),
    }
}

pub(super) fn notify_preset(event: PresetFeedback<'_>) {
    let (summary, body, critical) = preset_notification_copy(event);
    crate::surfaces::notifications::notify_internal(
        crate::surfaces::notifications::InternalNotificationRequest {
            app_name: "Presets",
            summary,
            body: &body,
            urgency: if critical { 2 } else { 1 },
            history_priority: 0,
            expire_timeout: -1,
            replace_key: "",
            actions: &[],
            on_action: std::sync::Arc::new(|_| {}),
        },
    );
}
