use super::{
    PREVIEW_AUTO_HIDE_SECS, PreviewClickAction, preview_click_action, preview_dimensions,
    should_auto_hide_preview,
};
use std::time::{Duration, Instant};

#[test]
fn thumbnail_dimensions_follow_qml_ratio_branches_and_maximums() {
    assert_eq!(preview_dimensions(1920.0, 1080.0), (250, 141));
    assert_eq!(preview_dimensions(600.0, 900.0), (167, 250));
    assert_eq!(preview_dimensions(100.0, 50.0), (250, 125));
    assert_eq!(preview_dimensions(0.0, 50.0), (0, 0));
}

#[test]
fn preview_click_opens_editor_on_left_and_deletes_on_middle() {
    assert_eq!(
        preview_click_action(1),
        Some(PreviewClickAction::OpenEditor)
    );
    assert_eq!(preview_click_action(2), Some(PreviewClickAction::Delete));
    assert_eq!(preview_click_action(3), None);
}

#[test]
fn preview_timeout_matches_qml_and_pauses_only_while_hovered() {
    assert_eq!(PREVIEW_AUTO_HIDE_SECS, 5);
    let now = Instant::now();
    let deadline = now + Duration::from_secs(PREVIEW_AUTO_HIDE_SECS);
    assert!(!should_auto_hide_preview(false, Some(deadline), now));
    assert!(!should_auto_hide_preview(
        true,
        Some(deadline),
        deadline + Duration::from_secs(1)
    ));
    assert!(should_auto_hide_preview(
        false,
        Some(deadline),
        deadline + Duration::from_millis(1)
    ));
}
