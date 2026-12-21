//! Secciones del panel: general, colores, sombras y blur.

use super::*;

// ── Sections ──

pub(super) fn build_general(content: &Box) {
    let column = Box::new(Orientation::Vertical, 8);
    column.set_hexpand(true);
    column.append(&section_header(&crate::shell::i18n::t(
        "compositor.general",
    )));
    column.append(&toggle_row(
        "compositor.sync_border_size",
        "syncBorderWidth",
        false,
    ));
    let sync_border_width = comp_bool("syncBorderWidth", false);
    column.append(&number_row(
        "settings.compositor.border_size",
        "borderSize",
        comp_int("borderSize", 2),
        0,
        999,
        "px",
        !sync_border_width,
    ));
    column.append(&toggle_row(
        "compositor.sync_rounding",
        "syncRoundness",
        true,
    ));
    let sync_roundness = comp_bool("syncRoundness", true);
    column.append(&number_row(
        "compositor.rounding",
        "rounding",
        comp_int("rounding", 16),
        0,
        999,
        "px",
        !sync_roundness,
    ));
    column.append(&number_row(
        "compositor.gaps_in",
        "gapsIn",
        comp_int("gapsIn", 5),
        0,
        50,
        "px",
        true,
    ));
    column.append(&number_row(
        "compositor.gaps_out",
        "gapsOut",
        comp_int("gapsOut", 10),
        0,
        50,
        "px",
        true,
    ));
    column.append(&number_row(
        "compositor.border_angle",
        "borderAngle",
        comp_int("borderAngle", 45),
        0,
        360,
        "deg",
        true,
    ));
    column.append(&number_row(
        "compositor.inactive_angle",
        "inactiveBorderAngle",
        comp_int("inactiveBorderAngle", 45),
        0,
        360,
        "deg",
        true,
    ));
    content.append(&column);
}

pub(super) fn build_colors(ui: &Rc<Ui>, content: &Box) {
    let column = Box::new(Orientation::Vertical, 8);
    column.set_hexpand(true);
    column.append(&section_header(&crate::shell::i18n::t("compositor.colors")));
    column.append(&toggle_row(
        "compositor.sync_border_color",
        "syncBorderColor",
        false,
    ));
    let sync_border_color = comp_bool("syncBorderColor", false);
    column.append(&gradient_row(
        ui,
        "compositor.active_border",
        "activeBorderColor",
        comp_strings("activeBorderColor", &["primary"]),
        "Edit Active Border Color",
        !sync_border_color,
    ));
    column.append(&gradient_row(
        ui,
        "compositor.inactive_border",
        "inactiveBorderColor",
        comp_strings("inactiveBorderColor", &["surface"]),
        "Edit Inactive Border Color",
        true,
    ));
    content.append(&column);
}

pub(super) fn build_shadows(content: &Box) {
    let column = Box::new(Orientation::Vertical, 8);
    column.set_hexpand(true);
    column.append(&section_header(&crate::shell::i18n::t(
        "compositor.shadows",
    )));
    column.append(&toggle_row(
        "settings.compositor.shadows_enabled",
        "shadowEnabled",
        true,
    ));
    column.append(&toggle_row(
        "settings.compositor.sync_shadow_color",
        "syncShadowColor",
        false,
    ));
    column.append(&toggle_row(
        "settings.compositor.sync_shadow_opacity",
        "syncShadowOpacity",
        false,
    ));
    column.append(&number_row(
        "settings.compositor.shadow_range",
        "shadowRange",
        comp_int("shadowRange", 4),
        0,
        100,
        "px",
        true,
    ));
    let offset =
        crate::shell::config::WiredConfig::qml_module_string("compositor", "shadowOffset", "0 0");
    // `shadowOffset` string `"x y"` (each preserving the other component read
    // live at commit), NOT a bare number.
    column.append(&number_row_with(
        "compositor.offset_x",
        shadow_offset_part(&offset, 0),
        -50,
        50,
        "px",
        true,
        Rc::new(|new_x: i32| {
            let cur = crate::shell::config::WiredConfig::qml_module_string(
                "compositor",
                "shadowOffset",
                "0 0",
            );
            let mut parts: Vec<String> = cur.split(' ').map(|s| s.to_string()).collect();
            parts.resize(2, "0".to_string());
            parts[0] = new_x.to_string();
            write_comp("shadowOffset", Value::String(parts.join(" ")));
        }),
    ));
    column.append(&number_row_with(
        "compositor.offset_y",
        shadow_offset_part(&offset, 1),
        -50,
        50,
        "px",
        true,
        Rc::new(|new_y: i32| {
            let cur = crate::shell::config::WiredConfig::qml_module_string(
                "compositor",
                "shadowOffset",
                "0 0",
            );
            let mut parts: Vec<String> = cur.split(' ').map(|s| s.to_string()).collect();
            parts.resize(2, "0".to_string());
            parts[1] = new_y.to_string();
            write_comp("shadowOffset", Value::String(parts.join(" ")));
        }),
    ));
    column.append(&number_row(
        "settings.compositor.shadow_power",
        "shadowRenderPower",
        comp_int("shadowRenderPower", 3),
        1,
        4,
        "",
        true,
    ));
    column.append(&decimal_row(
        "settings.compositor.shadow_scale",
        "shadowScale",
        comp_f64("shadowScale", 1.0),
        0.0,
        1.0,
        true,
    ));
    let sync_shadow_opacity = comp_bool("syncShadowOpacity", false);
    column.append(&decimal_row(
        "compositor.opacity",
        "shadowOpacity",
        comp_f64("shadowOpacity", 0.5),
        0.0,
        1.0,
        !sync_shadow_opacity,
    ));
    column.append(&toggle_row("compositor.sharp", "shadowSharp", false));
    column.append(&toggle_row(
        "compositor.ignore_window",
        "shadowIgnoreWindow",
        true,
    ));
    content.append(&column);
}

pub(super) fn build_blur(content: &Box) {
    let column = Box::new(Orientation::Vertical, 8);
    column.set_hexpand(true);
    column.append(&section_header(&crate::shell::i18n::t("compositor.blur")));
    column.append(&toggle_row(
        "settings.compositor.blur_enabled",
        "blurEnabled",
        true,
    ));
    column.append(&number_row(
        "settings.compositor.blur_size",
        "blurSize",
        comp_int("blurSize", 8),
        0,
        20,
        "",
        true,
    ));
    column.append(&number_row(
        "settings.compositor.blur_passes",
        "blurPasses",
        comp_int("blurPasses", 1),
        0,
        4,
        "",
        true,
    ));
    column.append(&toggle_row(
        "settings.compositor.blur_xray",
        "blurXray",
        false,
    ));
    column.append(&toggle_row(
        "settings.compositor.blur_new_optimizations",
        "blurNewOptimizations",
        true,
    ));
    column.append(&toggle_row(
        "settings.compositor.blur_ignore_opacity",
        "blurIgnoreOpacity",
        true,
    ));
    let explicit_alpha = comp_bool("blurExplicitIgnoreAlpha", false);
    column.append(&toggle_row(
        "settings.compositor.blur_ignorealpha",
        "blurExplicitIgnoreAlpha",
        false,
    ));
    column.append(&decimal_row(
        "settings.compositor.blur_ignorealpha_value",
        "blurIgnoreAlphaValue",
        comp_f64("blurIgnoreAlphaValue", 0.2),
        0.0,
        1.0,
        explicit_alpha,
    ));
    column.append(&decimal_row(
        "settings.compositor.blur_noise",
        "blurNoise",
        comp_f64("blurNoise", 0.01),
        0.0,
        1.0,
        true,
    ));
    column.append(&decimal_row(
        "settings.compositor.blur_contrast",
        "blurContrast",
        comp_f64("blurContrast", 0.89),
        0.0,
        2.0,
        true,
    ));
    column.append(&decimal_row(
        "settings.compositor.blur_brightness",
        "blurBrightness",
        comp_f64("blurBrightness", 0.81),
        0.0,
        2.0,
        true,
    ));
    column.append(&decimal_row(
        "settings.compositor.blur_vibrancy",
        "blurVibrancy",
        comp_f64("blurVibrancy", 0.17),
        0.0,
        1.0,
        true,
    ));
    content.append(&column);
}
