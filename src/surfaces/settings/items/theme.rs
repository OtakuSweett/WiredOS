use super::*;

pub(super) fn push_theme(
    items: &mut Vec<IndexItem>,
    theme: &str,
    theme_general: &str,
    theme_shadow: &str,
    theme_colors: &str,
) {
    // --- Theme (4) ---
    items.push(item(
        &i18n::t("settings.theme"),
        "appearance look style customize",
        4,
        "",
        theme,
        icons::PAINT_BRUSH,
        true,
    ));
    // Theme > General
    items.push(item(
        &i18n::t("settings.theme.wallpapers"),
        "background image picture desktop",
        4,
        "general",
        theme_general,
        icons::IMAGE,
        true,
    ));
    items.push(item(
        &i18n::t("settings.theme.tint_icons"),
        "color icons tint monochrome",
        4,
        "general",
        theme_general,
        icons::PALETTE,
        true,
    ));
    items.push(item(
        &i18n::t("settings.theme.enable_corners"),
        "rounded corners radius screen",
        4,
        "general",
        theme_general,
        icons::CORNERS_OUT,
        true,
    ));
    items.push(item(
        &i18n::t("settings.theme.animation_duration"),
        "speed fast slow transition",
        4,
        "general",
        theme_general,
        icons::CLOCK,
        true,
    ));
    items.push(item(
        &i18n::t("settings.theme.ui_font"),
        "typography text family size",
        4,
        "general",
        theme_general,
        icons::TEXT_T,
        true,
    ));
    items.push(item(
        &i18n::t("settings.theme.roundness"),
        "radius border curve",
        4,
        "general",
        theme_general,
        icons::CIRCLE,
        true,
    ));
    // Theme > Shadow
    items.push(item(
        &i18n::t("settings.theme.shadow_opacity"),
        "darkness alpha transparency",
        4,
        "shadow",
        theme_shadow,
        icons::DROP,
        true,
    ));
    items.push(item(
        &i18n::t("settings.theme.shadow_blur"),
        "softness diffusion",
        4,
        "shadow",
        theme_shadow,
        icons::DROP,
        true,
    ));
    items.push(item(
        &i18n::t("settings.theme.shadow_offset"),
        "position x y direction",
        4,
        "shadow",
        theme_shadow,
        icons::ARROWS_OUT_SIMPLE,
        true,
    ));
    // Theme > Colors
    items.push(item(
        &i18n::t("settings.theme.color_scheme"),
        "palette variant light dark",
        4,
        "colors",
        theme_colors,
        icons::PALETTE,
        true,
    ));
    items.push(item(
        &i18n::t("settings.theme.color_variant"),
        "background popup internal bar pane",
        4,
        "colors",
        theme_colors,
        icons::PALETTE,
        true,
    ));
    items.push(item(
        &i18n::t("settings.theme.background_variant"),
        "wallpaper desktop color",
        4,
        "colors",
        theme_colors,
        icons::PALETTE,
        true,
    ));
    items.push(item(
        &i18n::t("settings.theme.popup_variant"),
        "dialog modal color",
        4,
        "colors",
        theme_colors,
        icons::PALETTE,
        true,
    ));
    items.push(item(
        &i18n::t("settings.theme.internal_bg_variant"),
        "inside background color",
        4,
        "colors",
        theme_colors,
        icons::PALETTE,
        true,
    ));
    items.push(item(
        &i18n::t("settings.theme.bar_bg_variant"),
        "taskbar panel color",
        4,
        "colors",
        theme_colors,
        icons::PALETTE,
        true,
    ));
    items.push(item(
        &i18n::t("settings.theme.pane_variant"),
        "sidebar panel color",
        4,
        "colors",
        theme_colors,
        icons::PALETTE,
        true,
    ));
    items.push(item(
        &i18n::t("theme.gradient_mode"),
        "linear radial halftone",
        4,
        "colors",
        theme_colors,
        icons::PALETTE,
        true,
    ));
    items.push(item(
        &i18n::t("theme.item_color"),
        "overbackground surface",
        4,
        "colors",
        theme_colors,
        icons::PALETTE,
        true,
    ));
    items.push(item(
        &i18n::t("settings.theme.color_opacity"),
        "alpha transparency",
        4,
        "colors",
        theme_colors,
        icons::PALETTE,
        true,
    ));
    items.push(item(
        &i18n::t("settings.theme.color_border"),
        "stroke outline",
        4,
        "colors",
        theme_colors,
        icons::PALETTE,
        true,
    ));
    items.push(item(
        &i18n::t("theme.gradient_stops"),
        "color position stops",
        4,
        "colors",
        theme_colors,
        icons::PALETTE,
        true,
    ));
    items.push(item(
        &i18n::t("settings.theme.gradient_angle"),
        "direction rotation degrees",
        4,
        "colors",
        theme_colors,
        icons::PALETTE,
        true,
    ));
}
