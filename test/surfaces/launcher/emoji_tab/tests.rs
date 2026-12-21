use super::{
    CLEAR_BTN_CONFIRM_WIDTH, CLEAR_BTN_IDLE_WIDTH, COMPACT_LIST_HEIGHT, EmojiNavKey, EmojiNavState,
    EmojiRowSpec, ICON_PILL_SIZE, PREFIX_PILL_SIZE, ROW_BASE_HEIGHT, SEARCH_BAR_HEIGHT, SKIN_TONES,
    apply_emoji_nav, clear_button_size, extract_emoji_row_spec, row_total_height, skin_tone_name,
};

#[test]
fn emoji_geometry_invariants_match_qml_five_row_compact_panel() {
    // Total compact launcher height is 296px: 48px search row + 8px gap + 240px list = 5 * 48px rows.
    assert_eq!(SEARCH_BAR_HEIGHT, 48);
    assert_eq!(ROW_BASE_HEIGHT, 48);
    assert_eq!(COMPACT_LIST_HEIGHT, 240);
    assert_eq!(SEARCH_BAR_HEIGHT + 8 + COMPACT_LIST_HEIGHT, 296);
    assert_eq!(COMPACT_LIST_HEIGHT / ROW_BASE_HEIGHT, 5);

    // Prefix pill and row icon pill are fixed 32x32 squares (never wide stretched pills).
    assert_eq!(PREFIX_PILL_SIZE, 32);
    assert_eq!(ICON_PILL_SIZE, 32);

    // Clear button matches 48x48 idle and 140x48 confirm.
    assert_eq!(clear_button_size(false), (CLEAR_BTN_IDLE_WIDTH, 48));
    assert_eq!(clear_button_size(true), (CLEAR_BTN_CONFIRM_WIDTH, 48));
    assert_eq!(clear_button_size(false), (48, 48));
    assert_eq!(clear_button_size(true), (140, 48));

    // Unexpanded rows are strictly 48px; expanded skin-tone rows add 4 + 3*36 + 8 = 120px.
    assert_eq!(row_total_height(false, false), 48);
    assert_eq!(row_total_height(false, true), 48);
    assert_eq!(row_total_height(true, false), 48);
    assert_eq!(row_total_height(true, true), 168);
}

#[test]
fn emoji_row_spec_renders_uniform_rows_and_skips_empty_glyphs() {
    let valid = serde_json::json!({
        "emoji": "😀",
        "name": "grinning face",
        "search": "grinning face grinning_face",
        "skin_tone_support": false
    });
    assert_eq!(
        extract_emoji_row_spec(&valid),
        Some(EmojiRowSpec {
            symbol: "😀",
            label: "grinning face grinning_face",
            supports_tones: false,
        })
    );

    let fallback_name = serde_json::json!({
        "emoji": "👋",
        "name": "waving hand",
        "skin_tone_support": true
    });
    assert_eq!(
        extract_emoji_row_spec(&fallback_name),
        Some(EmojiRowSpec {
            symbol: "👋",
            label: "waving hand",
            supports_tones: true,
        })
    );

    let empty = serde_json::json!({
        "emoji": "",
        "search": "invalid"
    });
    assert_eq!(extract_emoji_row_spec(&empty), None);
}

#[test]
fn emoji_css_invariants_prevent_bloat_and_match_pill_radii() {
    let css = crate::theme::generate_css();
    assert!(
        css.contains(".emoji-clear-btn {\n    background-color:")
            && css.contains("min-width: 32px;\n    min-height: 32px;\n    padding: 8px;"),
        ".emoji-clear-btn must use 32x32 content + 8px padding = 48x48 total"
    );
    assert!(
        css.contains(".launcher-entry {\n") && css.contains("min-height: 0px;"),
        ".launcher-entry must reset GTK min-height to 0px"
    );
    assert!(
        css.contains(".emoji-icon-pill {\n")
            && css.contains("min-width: 32px;\n    min-height: 32px;"),
        ".emoji-icon-pill must stay 32x32"
    );
}

#[test]
fn emoji_navigation_covers_recent_horizontal_strip_and_skin_tone_expansion() {
    let mut nav = EmojiNavState {
        selected_index: -1,
        selected_recent_index: -1,
        expanded_item_index: -1,
        selected_option_index: 0,
    };
    assert!(apply_emoji_nav(
        &mut nav,
        EmojiNavKey::Down,
        5,
        true,
        4,
        false
    ));
    assert_eq!((nav.selected_index, nav.selected_recent_index), (0, 0));

    assert!(apply_emoji_nav(
        &mut nav,
        EmojiNavKey::Right,
        5,
        true,
        4,
        false
    ));
    assert_eq!(nav.selected_recent_index, 1);
    assert!(apply_emoji_nav(
        &mut nav,
        EmojiNavKey::Left,
        5,
        true,
        4,
        false
    ));
    assert_eq!(nav.selected_recent_index, 0);

    assert!(apply_emoji_nav(
        &mut nav,
        EmojiNavKey::Down,
        5,
        true,
        4,
        false
    ));
    assert_eq!((nav.selected_index, nav.selected_recent_index), (1, -1));

    nav.expanded_item_index = 1;
    for step in 1..SKIN_TONES.len() {
        assert!(apply_emoji_nav(
            &mut nav,
            EmojiNavKey::Down,
            5,
            true,
            4,
            true
        ));
        assert_eq!(nav.selected_option_index, step as i32);
    }
    assert!(!apply_emoji_nav(
        &mut nav,
        EmojiNavKey::Down,
        5,
        true,
        4,
        true
    ));
}

#[test]
fn skin_tone_names_match_emoji_tab_qml() {
    assert_eq!(skin_tone_name("🏻"), "light");
    assert_eq!(skin_tone_name("🏼"), "medium-light");
    assert_eq!(skin_tone_name("🏽"), "medium");
    assert_eq!(skin_tone_name("🏾"), "medium-dark");
    assert_eq!(skin_tone_name("🏿"), "dark");
}
