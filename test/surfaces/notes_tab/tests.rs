//! Tests de `notes_tab` — port 1:1 del bloque `mod tests` inline.
//! `super` resuelve a `notes_tab` (mod.rs), por lo que el `use super::*`
//! se conserva tal cual.

use super::*;

fn sample_note(id: &str, title: &str, is_create: bool) -> NoteEntry {
    NoteEntry {
        id: id.to_string(),
        title: title.to_string(),
        preview: String::new(),
        modified: String::new(),
        is_markdown: false,
        is_create_button: is_create,
        note_name_to_create: String::new(),
    }
}

#[test]
fn notes_tab_geometry_matches_qml_invariants() {
    assert_eq!(LEFT_PANEL_WIDTH_EXPANDED, 300);
    assert_eq!(PANEL_SPACING, 8);
    assert_eq!(SEARCH_INPUT_HEIGHT, 48);
    assert_eq!(PREFIX_PILL_SIZE, 32);
    assert_eq!(SEPARATOR_WIDTH, 2);
    assert_eq!(LIST_TOP_MARGIN, 8);
    assert_eq!(ROW_HEIGHT, 48);
}

#[test]
fn empty_state_visible_only_without_active_note() {
    assert!(empty_state_visible(""));
    assert!(!empty_state_visible("note_123"));
}

#[test]
fn create_button_never_opens_editor_while_note_row_does() {
    let entries = vec![
        sample_note("__create__", "Create new note", true),
        sample_note("note_1", "Shopping", false),
    ];
    assert!(!selected_note_opens_editor(-1, &entries));
    assert!(!selected_note_opens_editor(0, &entries));
    assert!(selected_note_opens_editor(1, &entries));
    assert!(!selected_note_opens_editor(2, &entries));
}

#[test]
fn filter_notes_matches_title_case_insensitively() {
    let entries = vec![
        sample_note("note_1", "Wayland Notes", false),
        sample_note("note_2", "Grocery List", false),
    ];
    assert_eq!(filter_notes(&entries, "").len(), 2);
    let hits = filter_notes(&entries, "wayland");
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].id, "note_1");
}
