use super::*;

#[test]
fn icons_qml_constants_and_aliases_match_1_to_1() {
    assert_eq!(FONT, "Phosphor-Bold");
    assert_eq!(PLAYER_SYMBOL_FONT, "Symbols Nerd Font");
    assert_eq!(POWER, "");
    assert_eq!(PALETTE, PAINT_BRUSH);
    assert_eq!(CORNERS_OUT, ARROWS_OUT);
    assert_eq!(DROP, SPARKLE);
    assert_eq!(ARROWS_OUT_SIMPLE, ARROWS_OUT);
    assert_eq!(SQUARES_FOUR, LAYOUT);
    assert_eq!(MAP_PIN, GLOBE);
    assert_eq!(THERMOMETER, TEMPERATURE);
    assert_eq!(WINDOWS_LOGO, TERMINAL_WINDOW);
    assert_eq!(FRAME_CORNERS, CROP);
}

#[test]
fn glyph_font_matches_qml_font_wrapper_for_player_icons() {
    assert_eq!(glyph_font(SPOTIFY), PLAYER_SYMBOL_FONT);
    assert_eq!(glyph_font(FIREFOX), PLAYER_SYMBOL_FONT);
    assert_eq!(glyph_font(CHROMIUM), PLAYER_SYMBOL_FONT);
    assert_eq!(glyph_font(TELEGRAM), PLAYER_SYMBOL_FONT);
    // Everything else stays Phosphor-Bold (e.g. the generic player glyph).
    assert_eq!(glyph_font(PLAYER), FONT);
    assert_eq!(glyph_font(PLAY), FONT);
    assert_eq!(glyph_font(""), FONT);
}
