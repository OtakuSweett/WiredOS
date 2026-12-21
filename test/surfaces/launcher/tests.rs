//! navegación de teclado y anclado al dock.

use super::{
    NavKey, NavState, PrefixSet, apply_nav_key, detect_prefix, is_pinned_app_at, tab_dimensions,
    toggle_pinned_app_at,
};
use crate::shared::app_search::DesktopApp;
use std::fs;
use std::time::{SystemTime, UNIX_EPOCH};

fn test_prefixes() -> PrefixSet {
    PrefixSet {
        clipboard: "cc".to_string(),
        emoji: "ee".to_string(),
        tmux: "tt".to_string(),
        notes: "nn".to_string(),
    }
}

#[test]
fn compact_vs_expanded_dimensions_and_prefix_state_machine_match_qml() {
    assert_eq!(tab_dimensions(0), (464, 296));
    assert_eq!(tab_dimensions(2), (464, 296));
    assert_eq!(tab_dimensions(1), (900, 392));
    assert_eq!(tab_dimensions(3), (900, 392));
    assert_eq!(tab_dimensions(4), (900, 392));

    let p = test_prefixes();
    let mut disabled = false;
    assert_eq!(detect_prefix("cc ", &p, &mut disabled), 1);
    assert_eq!(detect_prefix("ee ", &p, &mut disabled), 2);
    assert_eq!(detect_prefix("tt ", &p, &mut disabled), 3);
    assert_eq!(detect_prefix("nn ", &p, &mut disabled), 4);
    assert_eq!(detect_prefix("cc", &p, &mut disabled), 0);

    disabled = true;
    assert_eq!(detect_prefix("cc ", &p, &mut disabled), 0);
    assert!(disabled);
    assert_eq!(detect_prefix("fire", &p, &mut disabled), 0);
    assert!(!disabled);
    assert_eq!(detect_prefix("cc ", &p, &mut disabled), 1);
}

#[test]
fn keyboard_navigation_preserves_minus_one_empty_and_expanded_option_bounds() {
    let mut nav = NavState {
        selected_index: -1,
        expanded_item_index: -1,
        selected_option_index: 0,
    };
    assert!(apply_nav_key(&mut nav, NavKey::Down, 10, true, 240));
    assert_eq!(nav.selected_index, 0);
    assert!(apply_nav_key(&mut nav, NavKey::Up, 10, true, 240));
    assert_eq!(nav.selected_index, -1);

    assert!(apply_nav_key(&mut nav, NavKey::Down, 10, false, 240));
    assert!(!apply_nav_key(&mut nav, NavKey::Up, 10, false, 240));
    assert_eq!(nav.selected_index, 0);

    assert!(apply_nav_key(&mut nav, NavKey::PageDown, 10, false, 144));
    assert_eq!(nav.selected_index, 3);
    assert!(apply_nav_key(&mut nav, NavKey::End, 10, false, 144));
    assert_eq!(nav.selected_index, 9);
    assert!(apply_nav_key(&mut nav, NavKey::Home, 10, false, 144));
    assert_eq!(nav.selected_index, 0);

    nav.expanded_item_index = 0;
    assert!(apply_nav_key(&mut nav, NavKey::Down, 10, false, 144));
    assert_eq!(nav.selected_option_index, 1);
    assert!(apply_nav_key(&mut nav, NavKey::Down, 10, false, 144));
    assert!(!apply_nav_key(&mut nav, NavKey::Down, 10, false, 144));
    assert_eq!(nav.selected_option_index, 2);
    assert!(apply_nav_key(&mut nav, NavKey::Up, 10, false, 144));
    assert_eq!(nav.selected_option_index, 1);
}

#[test]
fn toggle_pinned_persists_and_removes_entry_in_dock_pinned_json() {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let path = std::env::temp_dir().join(format!("wiredos-pin-{nanos}.json"));
    let app = DesktopApp {
        id: "kitty.desktop".into(),
        name: "Kitty".into(),
        icon: "kitty".into(),
        comment: "Terminal".into(),
        generic_name: String::new(),
        exec_string: "kitty".into(),
        categories: vec![],
        keywords: vec![],
        run_in_terminal: false,
        usage_score: 0,
        score: None,
    };
    assert!(!is_pinned_app_at(&path, &app));
    assert!(toggle_pinned_app_at(&path, &app));
    assert!(is_pinned_app_at(&path, &app));
    assert!(!toggle_pinned_app_at(&path, &app));
    assert!(!is_pinned_app_at(&path, &app));
    let _ = fs::remove_file(path);
}

#[test]
fn launcher_tab_dimensions_match_qml_contract() {
    assert_eq!(tab_dimensions(0), (464, 296));
    assert_eq!(tab_dimensions(2), (464, 296));
    assert_eq!(tab_dimensions(1), (900, 392));
    assert_eq!(tab_dimensions(3), (900, 392));
    assert_eq!(tab_dimensions(4), (900, 392));
    assert_ne!(tab_dimensions(0), (896, 350));
}

#[test]
fn clipboard_open_and_closable_never_depend_on_cc_prefix() {
    let mod_src = include_str!("../../../src/surfaces/launcher/mod.rs");
    let prepare_block = mod_src
        .split("pub fn prepare_clipboard(&self)")
        .nth(1)
        .and_then(|s| s.split("pub fn clipboard_search_is_closable").next())
        .expect("prepare_clipboard block missing");
    assert!(prepare_block.contains("switch_tab(&self.inner, 1, Some(\"\"))"));
    assert!(!prepare_block.contains("prefix_with_space"));

    let closable_block = mod_src
        .split("pub fn clipboard_search_is_closable(&self)")
        .nth(1)
        .and_then(|s| s.split("pub fn current_tab").next())
        .expect("clipboard_search_is_closable block missing");
    assert!(closable_block.contains("clip_entry.text().is_empty()"));
    assert!(!closable_block.contains("prefix_with_space"));
}
