//! Tests del theme — port 1:1 del bloque `mod tests` inline.
//! `super` resuelve a `theme` (mod.rs), por lo que las rutas `super::` se
//! conservan tal cual vía los re-exports del orquestador.

use super::ThemePalette;

/// Regression guard: every `{token}` in the template must be consumed by
/// the `format!` call. A double-braced token (`{{sr_overerror}}`) once
/// leaked a literal placeholder into the CSS → GTK "Expected a valid
/// color" parser errors at lines 564/679.
#[test]
fn generated_css_has_no_unsubstituted_tokens() {
    let css = super::generate_css();
    // No `{token}` placeholders may survive: property lines must never
    // contain a brace (only selectors/openers legitimately do).
    for (i, line) in css.lines().enumerate() {
        // Property lines are indented; selectors sit at column 0 and may
        // legitimately contain ':' (pseudo-classes) and '{'.
        if line.starts_with(' ')
            && line.trim_end().ends_with(';')
            && (line.contains('{') || line.contains('}'))
        {
            assert!(
                !line.contains('{') && !line.contains('}'),
                "unsubstituted token at CSS line {}: {line}",
                i + 1
            );
        }
    }
    // The two rules that carried the literal {sr_overerror} must resolve.
    assert!(css.contains(".clip-glyph-overerror {\n    color: #"));
    assert!(css.contains(".clip-mode-btn-active {\n    background: "));
}

#[test]
fn light_fallback_uses_inverse_roles_and_light_surfaces() {
    let mut palette = ThemePalette {
        background: "#0e0c10".into(),
        inverse_surface: "#e8e0e8".into(),
        inverse_on_surface: "#332f35".into(),
        inverse_primary: "#6f528a".into(),
        ..ThemePalette::default()
    };
    palette.apply_light_fallback();

    assert_eq!(palette.background, "#e8e0e8");
    assert_eq!(palette.over_surface, "#332f35");
    assert_eq!(palette.primary, "#6f528a");
    assert!(palette.luminance(&palette.background) > 0.8);
    assert!(palette.luminance(&palette.over_surface) < 0.25);

    let dark = ThemePalette::default();
    assert_eq!(dark.sr_item("overprimary"), dark.primary);
    assert_eq!(dark.sr_item("primary"), dark.over_primary);
    assert_eq!(dark.sr_item("secondary"), dark.over_secondary);
    assert_eq!(dark.sr_item("error"), dark.over_error);
}

#[test]
fn colors_qml_98_tokens_oled_surface_tint_and_picker_list_match_1_to_1() {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let path = std::env::temp_dir().join(format!("wiredos-colors-{nanos}.json"));
    let raw_colors = r##"{
        "background": "#1a1111",
        "blue": "#cebdfe",
        "blueContainer": "#4c3e76",
        "blueSource": "#0000ff",
        "blueValue": "#0000ff",
        "cyan": "#84d5c4",
        "cyanContainer": "#005045",
        "cyanSource": "#00ffff",
        "cyanValue": "#00ffff",
        "error": "#ffb4ab",
        "errorContainer": "#93000a",
        "green": "#b7d085",
        "greenContainer": "#3a4d10",
        "greenSource": "#00ff00",
        "greenValue": "#00ff00",
        "inverseOnSurface": "#382e2d",
        "inversePrimary": "#904a46",
        "inverseSurface": "#f1dedd",
        "lightBlue": "#cebdfe",
        "lightCyan": "#84d5c4",
        "lightGreen": "#b7d085",
        "lightMagenta": "#fcb0d5",
        "lightRed": "#ffb4ab",
        "lightYellow": "#dec56e",
        "magenta": "#fcb0d5",
        "magentaContainer": "#6c3353",
        "magentaSource": "#ff00ff",
        "magentaValue": "#ff00ff",
        "overBackground": "#f1dedd",
        "overBlue": "#35275e",
        "overBlueContainer": "#e8ddff",
        "overCyan": "#00382f",
        "overCyanContainer": "#9ff2e0",
        "overError": "#690005",
        "overErrorContainer": "#ffdad6",
        "overGreen": "#253600",
        "overGreenContainer": "#d3ec9e",
        "overMagenta": "#521d3c",
        "overMagentaContainer": "#ffd8e8",
        "overPrimary": "#571d1c",
        "overPrimaryContainer": "#ffdad7",
        "overPrimaryFixed": "#3b0809",
        "overPrimaryFixedVariant": "#733331",
        "overRed": "#561e19",
        "overRedContainer": "#ffdad6",
        "overSecondary": "#442928",
        "overSecondaryContainer": "#ffdad7",
        "overSecondaryFixed": "#2c1514",
        "overSecondaryFixedVariant": "#5d3f3d",
        "overSurface": "#f1dedd",
        "overSurfaceVariant": "#d8c2c0",
        "overTertiary": "#402d04",
        "overTertiaryContainer": "#ffdea7",
        "overTertiaryFixed": "#271900",
        "overTertiaryFixedVariant": "#594319",
        "overWhite": "#00363d",
        "overWhiteContainer": "#9eeffd",
        "overYellow": "#3b2f00",
        "overYellowContainer": "#fce186",
        "outline": "#a08c8b",
        "outlineVariant": "#534342",
        "primary": "#ffb3ae",
        "primaryContainer": "#733331",
        "primaryFixed": "#ffdad7",
        "primaryFixedDim": "#ffb3ae",
        "red": "#ffb4ab",
        "redContainer": "#73332e",
        "redSource": "#ff0000",
        "redValue": "#ff0000",
        "scrim": "#000000",
        "secondary": "#e7bdb9",
        "secondaryContainer": "#5d3f3d",
        "secondaryFixed": "#ffdad7",
        "secondaryFixedDim": "#e7bdb9",
        "shadow": "#000000",
        "surface": "#1a1111",
        "surfaceBright": "#423736",
        "surfaceContainer": "#271d1d",
        "surfaceContainerHigh": "#322827",
        "surfaceContainerHighest": "#3d3231",
        "surfaceContainerLow": "#231919",
        "surfaceContainerLowest": "#140c0c",
        "surfaceDim": "#1a1111",
        "surfaceTint": "#ffb3ae",
        "surfaceVariant": "#534342",
        "tertiary": "#e2c28c",
        "tertiaryContainer": "#594319",
        "tertiaryFixed": "#ffdea7",
        "tertiaryFixedDim": "#e2c28c",
        "white": "#82d3e0",
        "whiteContainer": "#004f58",
        "whiteSource": "#ffffff",
        "whiteValue": "#ffffff",
        "yellow": "#dec56e",
        "yellowContainer": "#554500",
        "yellowSource": "#ffff00",
        "yellowValue": "#ffff00",
        "sourceColor": "#7f2424"
    }"##;
    std::fs::write(&path, raw_colors).unwrap();

    let normal = ThemePalette::load_from_path_with_flags(&path, false, false);
    assert_eq!(normal.background, "#1a1111");
    // surface = Qt.tint(#1a1111, rgba(#f1dedd, 0.1)) -> #302625
    assert_eq!(normal.surface, "#302625");
    // surfaceBright = Qt.tint(#1a1111, rgba(#f1dedd, 0.2)) -> #453a3a
    assert_eq!(normal.surface_bright, "#453a3a");

    // All 98 tokens resolve accurately (no silent fallback to surface_bright for containers/white/scrim/sources)
    assert_eq!(normal.resolve_color("white"), "#82d3e0");
    assert_eq!(normal.resolve_color("whiteContainer"), "#004f58");
    assert_eq!(normal.resolve_color("overWhite"), "#00363d");
    assert_eq!(normal.resolve_color("overWhiteContainer"), "#9eeffd");
    assert_eq!(normal.resolve_color("blueContainer"), "#4c3e76");
    assert_eq!(normal.resolve_color("errorContainer"), "#93000a");
    assert_eq!(normal.resolve_color("surfaceTint"), "#ffb3ae");
    assert_eq!(normal.resolve_color("surfaceVariant"), "#534342");
    assert_eq!(normal.resolve_color("scrim"), "#000000");
    assert_eq!(normal.resolve_color("warning"), normal.yellow);
    assert_eq!(normal.resolve_color("success"), normal.green);
    assert_eq!(normal.resolve_color("criticalText"), super::CRITICAL_TEXT);
    assert_eq!(normal.resolve_color("criticalRed"), super::CRITICAL_RED);

    // OLED overrides background to #000000 while keeping 0.1 / 0.2 Qt.tint surface ladder
    let oled = ThemePalette::load_from_path_with_flags(&path, false, true);
    assert_eq!(oled.background, "#000000");
    assert_eq!(
        oled.surface,
        super::blend_hex("#000000", &oled.over_background, 0.1)
    );
    assert_eq!(
        oled.surface_bright,
        super::blend_hex("#000000", &oled.over_background, 0.2)
    );

    assert_eq!(super::AVAILABLE_COLOR_NAMES.len(), 83);
    let _ = std::fs::remove_file(path);
}

#[test]
fn light_vs_oled_matrix_prevents_black_bg_and_preserves_wcag_contrast() {
    let path = std::env::temp_dir().join(format!(
        "wiredos-oled-light-matrix-{}.json",
        std::process::id()
    ));
    let _ = std::fs::remove_file(&path); // force Default dark palette

    // 1. Dark (OLED OFF)
    let dark = ThemePalette::load_from_path_with_flags(&path, false, false);
    assert_ne!(dark.background, "#000000");
    assert!(dark.luminance(&dark.background) < 0.5);

    // 2. Light (OLED OFF)
    let light = ThemePalette::load_from_path_with_flags(&path, true, false);
    assert_ne!(light.background, "#000000");
    assert!(light.luminance(&light.background) > 0.5);
    assert!(
        super::palette::wcag_contrast_ratio(&light.over_background, &light.background) >= 4.5,
        "Light overBackground must meet WCAG AA"
    );
    assert!(
        super::palette::wcag_contrast_ratio(&light.over_surface, &light.surface) >= 4.5,
        "Light overSurface must meet WCAG AA"
    );
    assert!(
        super::palette::wcag_contrast_ratio(&light.over_primary, &light.primary) >= 4.5,
        "Light overPrimary must meet WCAG AA"
    );

    // 3. Dark (OLED ON)
    let dark_oled = ThemePalette::load_from_path_with_flags(&path, false, true);
    assert_eq!(dark_oled.background, "#000000");
    assert!(dark_oled.luminance(&dark_oled.over_background) > 0.5);

    // 4. Light (OLED ON) -> OLED MUST be suspended
    let light_oled = ThemePalette::load_from_path_with_flags(&path, true, true);
    assert_ne!(light_oled.background, "#000000");
    assert!(light_oled.luminance(&light_oled.background) > 0.5);
    assert_eq!(light_oled.background, light.background);
    assert!(
        super::palette::wcag_contrast_ratio(&light_oled.over_background, &light_oled.background)
            >= 4.5
    );
    assert!(
        super::palette::wcag_contrast_ratio(&light_oled.over_surface, &light_oled.surface) >= 4.5
    );
    assert!(
        super::palette::wcag_contrast_ratio(&light_oled.over_primary, &light_oled.primary) >= 4.5
    );

    // 5. Return to Dark (OLED ON) -> pure #000000 restored cleanly
    let dark_oled_again = ThemePalette::load_from_path_with_flags(&path, false, true);
    assert_eq!(dark_oled_again.background, "#000000");
    assert_eq!(dark_oled_again.over_background, dark_oled.over_background);
}

#[test]
fn nerdfont_launcher_glyph_routes_to_symbols_nerd_font() {
    assert_eq!(
        crate::shell::icons::glyph_font("\u{e70f}"),
        crate::shell::icons::PLAYER_SYMBOL_FONT
    );
    assert_eq!(
        crate::shell::icons::glyph_font(crate::shell::icons::BALANCED),
        crate::shell::icons::FONT
    );
    for bt in [
        crate::shell::icons::BLUETOOTH,
        crate::shell::icons::BLUETOOTH_CONNECTED,
        crate::shell::icons::BLUETOOTH_OFF,
    ] {
        assert_eq!(
            crate::shell::icons::glyph_font(bt),
            crate::shell::icons::FONT,
            "Bluetooth glyph must use Phosphor-Bold, not Symbols Nerd Font"
        );
    }
}
