//! Tests 1:1 del índice de ajustes: fuzzy match/score, orden del modelo
//! de secciones, 137 entradas estáticas y filtrado por secciones.

use super::items::static_items;
use super::search::{filtered_sections, fuzzy_match, fuzzy_score};
use super::sections::section_model;
use crate::shell::icons;

#[test]
fn fuzzy_match_is_an_ordered_subsequence_case_insensitive() {
    assert!(fuzzy_match("", "anything"));
    assert!(!fuzzy_match("abc", ""));
    assert!(fuzzy_match("abc", "axbxc"));
    assert!(fuzzy_match("ABC", "axbxc"));
    assert!(!fuzzy_match("cab", "axbxc"));
}

#[test]
fn fuzzy_score_matches_qml_substring_boundary_and_consecutive_rules() {
    assert_eq!(fuzzy_score("", "x"), 0);
    assert_eq!(fuzzy_score("x", ""), -1);
    // Substring bonus: 1000 + (100 - len).
    assert_eq!(fuzzy_score("net", "network"), 1000 + (100 - 7));
    // Not a subsequence.
    assert_eq!(fuzzy_score("ax", "banana"), -1);
    // Boundary (+10 at start / after space) + consecutive run (+5 per char):
    // "a b c": a@0 (+10), b@2 after space (+10), c@4 after space (+10);
    // spaces reset the run, so maxConsecutive = 1 -> +5. Total 35.
    assert_eq!(fuzzy_score("abc", "a b c"), 35);
}

#[test]
fn section_model_order_and_icons_match_qml() {
    let model = section_model();
    assert_eq!(model.len(), 11);
    let sections: Vec<u8> = model.iter().map(|m| m.section).collect();
    assert_eq!(sections, vec![0, 10, 1, 2, 3, 4, 5, 6, 7, 9, 8]);
    assert!(model.iter().all(|m| !m.label.is_empty()));
    let fw = model.iter().find(|m| m.section == 10).unwrap();
    assert_eq!(fw.label, "Firewall");
    let mods = model.iter().find(|m| m.section == 9).unwrap();
    assert_eq!(mods.label, "Mods");
    let wiredos = model.iter().find(|m| m.section == 8).unwrap();
    assert!(!wiredos.is_icon);
    assert!(wiredos.icon.ends_with("wiredos-icon.svg") || !wiredos.icon.is_empty());
}

#[test]
fn static_items_cover_all_sections_with_137_entries() {
    let items = static_items();
    assert_eq!(items.len(), 137);
    for section in 0..=9u8 {
        assert!(
            items.iter().any(|i| i.section == section),
            "section {section} missing from index"
        );
    }
    assert!(items.iter().all(|i| !i.keywords.is_empty()));
    assert!(items.iter().any(|i| i.sub_label.contains(" > ")));
    let empty_icons: Vec<&str> = items
        .iter()
        .filter(|i| i.is_icon && i.icon.is_empty())
        .map(|i| i.label.as_str())
        .collect();
    assert_eq!(empty_icons.len(), 6);
}

#[test]
fn filtered_sections_use_section_icon_and_sort_by_score() {
    let model = section_model();
    let items = static_items();
    // "wifi" matches the Network item through its keywords.
    let hits = filtered_sections("wifi", &items, &model);
    assert!(!hits.is_empty());
    assert!(hits.iter().all(|h| {
        h.section == 0
            || fuzzy_match("wifi", &h.label)
            || items
                .iter()
                .any(|i| i.label == h.label && i.keywords.contains("wifi"))
    }));
    // Sorted by score descending.
    let windows = hits.windows(2).all(|w| w[0].score >= w[1].score);
    assert!(windows);
    // Icon comes from the section metadata, not the item.
    let theme_hits = filtered_sections("appearance", &items, &model);
    let theme_row = theme_hits.iter().find(|h| h.section == 4).unwrap();
    assert_eq!(theme_row.icon, icons::PAINT_BRUSH);
    assert!(filtered_sections("", &items, &model).len() <= items.len());
}
