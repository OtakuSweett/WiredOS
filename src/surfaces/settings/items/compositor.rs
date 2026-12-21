use super::*;

pub(super) fn push_compositor(items: &mut Vec<IndexItem>, compositor: &str, comp_axctl: &str) {
    // --- Compositor (7) ---
    items.push(item(
        &i18n::t("settings.compositor"),
        "compositor window manager wm",
        7,
        "",
        compositor,
        icons::COMPOSITOR,
        true,
    ));
    // Compositor > AxctlService > General
    items.push(item(
        &i18n::t("settings.compositor.border_size"),
        "width thickness stroke",
        7,
        "general",
        comp_axctl,
        icons::FRAME_CORNERS,
        true,
    ));
    items.push(item(
        &i18n::t("settings.compositor.window_gaps"),
        "spacing margin padding",
        7,
        "general",
        comp_axctl,
        icons::SQUARES_FOUR,
        true,
    ));
    // Compositor > AxctlService > Colors
    items.push(item(
        &i18n::t("settings.compositor.border_colors"),
        "active inactive focus",
        7,
        "colors",
        comp_axctl,
        icons::PALETTE,
        true,
    ));
    // Compositor > AxctlService > Shadows
    items.push(item(
        &i18n::t("settings.compositor.shadows_enabled"),
        "toggle on off",
        7,
        "shadows",
        comp_axctl,
        icons::DROP,
        true,
    ));
    items.push(item(
        &i18n::t("settings.compositor.sync_shadow_color"),
        "match border",
        7,
        "shadows",
        comp_axctl,
        icons::PALETTE,
        true,
    ));
    items.push(item(
        &i18n::t("settings.compositor.sync_shadow_opacity"),
        "match border alpha",
        7,
        "shadows",
        comp_axctl,
        icons::DROP,
        true,
    ));
    items.push(item(
        &i18n::t("settings.compositor.shadow_range"),
        "blur radius size",
        7,
        "shadows",
        comp_axctl,
        icons::CIRCLE,
        true,
    ));
    items.push(item(
        &i18n::t("settings.compositor.shadow_offset"),
        "position x y move",
        7,
        "shadows",
        comp_axctl,
        icons::ARROWS_OUT_SIMPLE,
        true,
    ));
    items.push(item(
        &i18n::t("settings.compositor.shadow_power"),
        "strength render intensity",
        7,
        "shadows",
        comp_axctl,
        icons::LIGHTNING,
        true,
    ));
    items.push(item(
        &i18n::t("settings.compositor.shadow_scale"),
        "zoom resize",
        7,
        "shadows",
        comp_axctl,
        icons::CORNERS_OUT,
        true,
    ));
    // Compositor > AxctlService > Blur
    items.push(item(
        &i18n::t("settings.compositor.blur_enabled"),
        "toggle on off transparency",
        7,
        "blur",
        comp_axctl,
        icons::DROP,
        true,
    ));
    items.push(item(
        &i18n::t("settings.compositor.blur_size"),
        "radius amount",
        7,
        "blur",
        comp_axctl,
        icons::CIRCLE,
        true,
    ));
    items.push(item(
        &i18n::t("settings.compositor.blur_passes"),
        "quality iterations",
        7,
        "blur",
        comp_axctl,
        icons::CIRCLE,
        true,
    ));
    items.push(item(
        &i18n::t("settings.compositor.blur_xray"),
        "transparency see through",
        7,
        "blur",
        comp_axctl,
        icons::DROP,
        true,
    ));
    items.push(item(
        &i18n::t("settings.compositor.blur_new_optimizations"),
        "performance speed",
        7,
        "blur",
        comp_axctl,
        icons::LIGHTNING,
        true,
    ));
    items.push(item(
        &i18n::t("settings.compositor.blur_ignore_opacity"),
        "transparency alpha",
        7,
        "blur",
        comp_axctl,
        icons::DROP,
        true,
    ));
    items.push(item(
        &i18n::t("settings.compositor.blur_ignorealpha"),
        "explicit transparency",
        7,
        "blur",
        comp_axctl,
        icons::DROP,
        true,
    ));
    items.push(item(
        &i18n::t("settings.compositor.blur_ignorealpha_value"),
        "threshold amount",
        7,
        "blur",
        comp_axctl,
        icons::DROP,
        true,
    ));
    items.push(item(
        &i18n::t("settings.compositor.blur_noise"),
        "grain texture static",
        7,
        "blur",
        comp_axctl,
        icons::DROP,
        true,
    ));
    items.push(item(
        &i18n::t("settings.compositor.blur_contrast"),
        "intensity difference",
        7,
        "blur",
        comp_axctl,
        icons::DROP,
        true,
    ));
    items.push(item(
        &i18n::t("settings.compositor.blur_brightness"),
        "light dark level",
        7,
        "blur",
        comp_axctl,
        icons::DROP,
        true,
    ));
    items.push(item(
        &i18n::t("settings.compositor.blur_vibrancy"),
        "saturation color",
        7,
        "blur",
        comp_axctl,
        icons::DROP,
        true,
    ));
}
