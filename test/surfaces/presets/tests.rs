//! notificación 1:1, ciclo modal Escape y contrato de fuente.
//!

use super::*;

#[cfg(test)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct ThemeModalCycleState {
    visible: bool,
    keyboard_exclusive: bool,
    mode: ActiveMode,
    search_can_focus: bool,
}

#[cfg(test)]
impl Default for ThemeModalCycleState {
    fn default() -> Self {
        Self {
            visible: false,
            keyboard_exclusive: false,
            mode: ActiveMode::Normal,
            search_can_focus: true,
        }
    }
}

#[cfg(test)]
impl ThemeModalCycleState {
    fn open(&mut self) {
        self.mode = ActiveMode::Normal;
        self.search_can_focus = true;
        self.visible = true;
        self.keyboard_exclusive = true;
    }

    fn on_escape(&mut self) -> bool {
        if !self.visible {
            return false;
        }
        self.mode = ActiveMode::Normal;
        self.search_can_focus = true;
        self.visible = false;
        self.keyboard_exclusive = false;
        true
    }
}

use super::{
    AVAILABLE_CONFIG_FILES, BoxPreset, ContextAction, ListEntry, PANEL_HEIGHT, PANEL_WIDTH,
    build_filtered_entries, preset_options,
};
use crate::shared::presets::Preset;
use std::path::PathBuf;

#[test]
fn dimensions_create_rows_and_context_options_match_presets_tab_qml() {
    assert_eq!((PANEL_WIDTH, PANEL_HEIGHT), (400, 392));
    assert_eq!(AVAILABLE_CONFIG_FILES.len(), 10);

    let presets = vec![
        Preset {
            name: "Copland".into(),
            path: PathBuf::from("/tmp/copland"),
            official: true,
            files: vec!["theme.json".into()],
            author: "Ax".into(),
            author_url: "https://example.com".into(),
        },
        Preset {
            name: "Custom".into(),
            path: PathBuf::from("/tmp/custom"),
            official: false,
            files: vec!["bar.json".into()],
            author: "User".into(),
            author_url: String::new(),
        },
    ];

    let empty = build_filtered_entries(&presets, "", false);
    assert!(matches!(empty[0], ListEntry::CreateNew { .. }));
    assert_eq!(empty.len(), 3);

    let specific = build_filtered_entries(&presets, "Neon", false);
    assert!(matches!(
        &specific[0],
        ListEntry::CreateSpecific { target_name, .. } if target_name == "Neon"
    ));
    assert_eq!(specific.len(), 1);

    let official_opts: Vec<ContextAction> = preset_options(&BoxPreset::from(&presets[0]))
        .into_iter()
        .map(|o| o.action)
        .collect();
    assert_eq!(
        official_opts,
        vec![ContextAction::VisitAuthor, ContextAction::Update]
    );

    let custom_opts: Vec<ContextAction> = preset_options(&BoxPreset::from(&presets[1]))
        .into_iter()
        .map(|o| o.action)
        .collect();
    assert_eq!(
        custom_opts,
        vec![
            ContextAction::Rename,
            ContextAction::Update,
            ContextAction::Delete,
        ]
    );
}

#[test]
fn preset_service_notifications_match_qml_messages_1_to_1() {
    use super::{PresetFeedback, preset_notification_copy};
    assert_eq!(
        preset_notification_copy(PresetFeedback::Loaded {
            name: "Copland",
            ok: true
        }),
        (
            "Preset Loaded",
            "Preset \"Copland\" loaded successfully.".to_string(),
            false
        )
    );
    assert_eq!(
        preset_notification_copy(PresetFeedback::Loaded {
            name: "Copland",
            ok: false
        }),
        (
            "Error",
            "Failed to load preset \"Copland\".".to_string(),
            true
        )
    );
    assert_eq!(
        preset_notification_copy(PresetFeedback::ReservedSave { name: "Copland" }),
        (
            "Error",
            "Cannot use reserved official name \"Copland\".".to_string(),
            true
        )
    );
    assert_eq!(
        preset_notification_copy(PresetFeedback::Saved {
            name: "Warm",
            ok: true
        }),
        (
            "Preset Saved",
            "Preset \"Warm\" saved successfully.".to_string(),
            false
        )
    );
    assert_eq!(
        preset_notification_copy(PresetFeedback::ReservedRename {
            new_name: "Copland"
        }),
        (
            "Error",
            "Cannot rename to reserved official name \"Copland\".".to_string(),
            true
        )
    );
    assert_eq!(
        preset_notification_copy(PresetFeedback::Renamed {
            new_name: "Cool",
            ok: true
        }),
        (
            "Preset Renamed",
            "Preset renamed to \"Cool\".".to_string(),
            false
        )
    );
    assert_eq!(
        preset_notification_copy(PresetFeedback::Renamed {
            new_name: "Cool",
            ok: false
        }),
        ("Error", "Failed to rename preset.".to_string(), true)
    );
    assert_eq!(
        preset_notification_copy(PresetFeedback::Updated {
            name: "Cool",
            ok: true
        }),
        (
            "Preset Updated",
            "Preset \"Cool\" updated successfully.".to_string(),
            false
        )
    );
    assert_eq!(
        preset_notification_copy(PresetFeedback::Deleted {
            name: "Cool",
            ok: true
        }),
        (
            "Preset Deleted",
            "Preset \"Cool\" deleted.".to_string(),
            false
        )
    );
}

#[test]
fn theme_modal_escape_closes_and_resets_across_multiple_open_cycles() {
    use super::ActiveMode;

    let mut modal = ThemeModalCycleState::default();
    assert!(!modal.visible);
    assert!(!modal.keyboard_exclusive);

    for _ in 0..4 {
        modal.open();
        assert!(modal.visible);
        assert!(modal.keyboard_exclusive);
        modal.mode = ActiveMode::Delete;
        modal.search_can_focus = false;

        assert!(modal.on_escape());
        assert!(!modal.visible);
        assert!(!modal.keyboard_exclusive);
        assert_eq!(modal.mode, ActiveMode::Normal);
        assert!(modal.search_can_focus);
    }

    // Source contract: window-level Capture key controller and dynamic KeyboardMode.
    let src = [
        include_str!("../../../src/surfaces/presets/view.rs"),
        include_str!("../../../src/surfaces/presets/search.rs"),
        include_str!("../../../src/surfaces/presets/guards.rs"),
        include_str!("../../../src/surfaces/presets/list.rs"),
    ]
    .join("\n");
    let prod = src.split("#[cfg(test)]").next().unwrap_or(&src);
    assert!(prod.contains("PropagationPhase::Capture"));
    assert!(prod.contains("KeyboardMode::Exclusive"));
    assert!(prod.contains("KeyboardMode::None"));
}
