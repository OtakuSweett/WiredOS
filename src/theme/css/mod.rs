//! `generate_css()` 1:1 — plantilla CSS completa del shell (port de
//! 94 args) se divide en 60 secciones (un `format!` por sección, un archivo
//! por grupo temático). `generate_css()` concatena las secciones en el mismo
//! orden, por lo que el output es byte-identical al original.

mod sec_base;
mod sec_clipboard;
mod sec_clock;
mod sec_desktop;
mod sec_player;
mod sec_pomo;
mod sec_popup;
mod sec_widgets;

use super::palette::{ThemePalette, parse_hex_rgb};

use sec_base::{
    sec_00_base, sec_01_top_bar_styling, sec_02_qml_searchinput_qml, sec_03_wallpaperstab_qml_645,
    sec_04_emojitab_qml_439, sec_05_emojitab_qml_492,
};
use sec_clipboard::{
    sec_06_clipboardtab_qml_port, sec_07_phosphor_glyph_sizes, sec_08_icon_slot_colors,
    sec_09_expanded_options_list, sec_10_delete_alias_mode,
};
use sec_clock::{
    sec_28_clock_cards_use, sec_29_clock_qml_361, sec_30_weatherwidget_weatherwidget_qml,
    sec_31_weatherwidget_qml_956, sec_32_clock_qml_576, sec_33_clockindicator_qml_1,
};
use sec_desktop::{
    sec_56_sliders, sec_57_desktop_notification_popup, sec_58_desktopicon_ui_modules,
    sec_59_notchnotificationview_ui_modules,
};
use sec_player::{
    sec_23_compactplayer_qml_167, sec_24_la_gota_organic, sec_25_compactplayer_qml_185,
    sec_26_animated_dock, sec_27_layoutselectorbutton_qml_153,
};
use sec_pomo::{
    sec_34_pomodoro_qml_1, sec_35_pomodoro_qml_552, sec_36_weather_qml_1, sec_37_systray_qml_1,
    sec_38_systrayitem_qml_1, sec_39_actiongrid_qml_1, sec_40_actiongrid_qml_275,
    sec_41_barpopup_ui_modules, sec_42_barpopup_qml_variant, sec_43_bgshadow_ui_modules,
    sec_44_circularcontrol_ui_modules, sec_45_contextmenu_optionsmenu_ui,
};
use sec_popup::{
    sec_11_g7_external_scrollbar, sec_12_g16_qml_rename, sec_13_g13_the_active,
    sec_14_screenshotoverlay_qml_96, sec_15_screenshotoverlay_qml_176,
    sec_16_screenshotoverlay_qml_391, sec_17_screenshotoverlay_qml_462,
    sec_18_screenshotoverlay_qml_266, sec_19_screenshotoverlay_qml_245,
    sec_20_screenshotoverlay_qml_266_2, sec_21_screenshotoverlay_qml_245_2,
    sec_22_separator_qml_2x20,
};
use sec_widgets::{
    sec_46_lainambientpanel_ui_modules, sec_47_outline_ui_modules, sec_48_panerect_ui_modules,
    sec_49_searchinput_ui_modules, sec_50_segmentedswitch_ui_modules, sec_51_separator_ui_modules,
    sec_52_shadow_ui_modules, sec_53_styledslider_tooltip_ui, sec_54_styledtooltip_ui_modules,
    sec_55_overview_popups,
};

/// Contexto de la plantilla: los 91 args nombrados del `format!` original +
/// las 3 capturas implícitas (`pill_32`, `pill_48`, `sr_panel_bg`).
struct CssCtx {
    pub surface: String,
    pub background: String,
    pub surface_container_low: String,
    pub surface_container: String,
    pub surface_container_high: String,
    pub surface_container_highest: String,
    pub surface_bright: String,
    pub primary: String,
    pub primary_fixed: String,
    pub over_primary: String,
    pub primary_container: String,
    pub secondary: String,
    pub over_secondary: String,
    pub over_secondary_container: String,
    pub over_error_container: String,
    pub tertiary: String,
    pub over_tertiary: String,
    pub outline: String,
    pub outline_variant: String,
    pub over_background: String,
    pub over_background_sep: String,
    pub over_background_dot: String,
    pub over_background_ws_dim: String,
    pub radius_0_or_8: i32,
    pub font_size_special: i32,
    pub over_surface: String,
    pub over_surface_variant: String,
    pub error: String,
    pub over_error: String,
    pub font: String,
    pub mono_font: String,
    pub font_size: i32,
    pub font_size_m1: i32,
    pub font_size_m2: i32,
    pub font_size_p1: i32,
    pub font_size_p2: i32,
    pub font_size_p4: i32,
    pub font_size_p10: i32,
    pub font_size_p8: i32,
    pub lain_panel_opacity: String,
    pub radius_0: i32,
    pub radius_0_half: i32,
    pub radius_m8: i32,
    pub radius_m6: i32,
    pub radius_m4: i32,
    pub radius_m2: i32,
    pub radius_p0: i32,
    pub radius_p4: i32,
    pub radius_p8: i32,
    #[allow(dead_code)]
    pub radius_p12: i32,
    pub radius_p20: i32,
    pub motion_half: u32,
    pub motion_third: u32,
    pub motion_short: u32,
    pub motion_long: u32,
    pub motion_full: u32,
    pub sr_popup_bg: String,
    pub sr_popup_border: String,
    pub sr_popup_border_w: i32,
    pub sr_pane_bg: String,
    pub sr_pane_border: String,
    pub sr_pane_border_w: i32,
    pub sr_primary_bg: String,
    pub sr_primary_fg: String,
    pub sr_primary_focus_bg: String,
    pub sr_primary_focus_fg: String,
    pub sr_overprimary: String,
    pub sr_common_bg: String,
    pub sr_common_fg: String,
    pub sr_common_border: String,
    pub sr_common_border_w: i32,
    pub sr_focus_bg: String,
    pub sr_focus_fg: String,
    pub sr_error_bg: String,
    pub sr_error_fg: String,
    pub sr_overerror: String,
    pub sr_secondary_bg: String,
    pub sr_secondary_fg: String,
    pub sr_oversecondary: String,
    pub sr_pane_fg: String,
    pub sr_internal_bg: String,
    pub sr_internal_border: String,
    pub sr_internal_border_w: i32,
    pub sr_bg_border_color: String,
    pub bg_shadow_color: String,
    pub shadow_hex: String,
    pub sh_x: i32,
    pub sh_y: i32,
    pub theme_shadow_blur_px: i32,
    pub theme_shadow_rgba: String,
    pub pane_gradient_css: String,
    pub pill_32: i32,
    pub pill_48: i32,
    pub sr_panel_bg: String,
}

fn build_ctx() -> CssCtx {
    let p = ThemePalette::load();
    let roundness = crate::shell::config::WiredConfig::qml_theme_integer("roundness", 16);
    let radius_0 = if roundness > 0 { roundness.max(0) } else { 0 };
    let radius_0_half = radius_0 / 2;
    let radius_m8 = if roundness > 0 {
        (roundness - 8).max(0)
    } else {
        0
    };
    let radius_m6 = if roundness > 6 { roundness - 6 } else { 0 };
    let radius_m4 = if roundness > 0 {
        (roundness - 4).max(0)
    } else {
        0
    };
    let radius_m2 = if roundness > 0 {
        (roundness - 2).max(0)
    } else {
        0
    };
    let radius_p0 = if roundness > 0 { roundness } else { 0 };
    let radius_p4 = if roundness > 0 { roundness + 4 } else { 0 };
    let radius_p8 = if roundness > 0 { roundness + 8 } else { 0 };
    let radius_p12 = if roundness > 0 { roundness + 12 } else { 0 };
    let radius_p20 = if roundness > 0 { roundness + 20 } else { 0 };
    let pill_48 = if roundness > 0 { 24 } else { 0 };
    let pill_32 = if roundness > 0 { 16 } else { 0 };
    let font = crate::shell::config::WiredConfig::qml_theme_string("font", "Roboto Condensed");
    let mono_font =
        crate::shell::config::WiredConfig::qml_theme_string("monoFont", "Iosevka Nerd Font Mono");
    let font_size = crate::shell::config::WiredConfig::qml_theme_integer("fontSize", 14).max(8);
    let font_size_m2 = (font_size - 2).max(8);
    let font_size_m1 = (font_size - 1).max(8);
    let font_size_p1 = font_size + 1;
    let font_size_p2 = font_size + 2;
    let font_size_p4 = font_size + 4;
    let font_size_p8 = font_size + 8;
    let font_size_p10 = font_size + 10;
    let lain_panel = crate::shell::config::WiredConfig::load_lain_panel();
    let lain_panel_opacity = format!("{:.2}", lain_panel.opacity.clamp(0.0, 1.0));
    let sr_css_bg = |variant: &str| -> String {
        super::palette::styled_rect_to_css_background(&p.styled_rect_config(variant))
    };
    let sr_popup = p.sr_popup();
    let sr_popup_bg = sr_css_bg("popup");
    let sr_popup_border = sr_popup.border_color;
    let sr_popup_border_w = sr_popup.border_width.round().max(0.0) as i32;
    // Launcher panel fill: same `srBg` style the notch silhouette uses, so the
    // launcher root is transparent and sits on top of the morph backdrop).
    let sr_panel_bg = sr_css_bg("bg");
    let sr_pane = p.sr_pane();
    let sr_pane_bg = sr_css_bg("pane");
    let sr_pane_border = sr_pane.border_color;
    let sr_pane_border_w = sr_pane.border_width.round().max(0.0) as i32;
    let sr_primary_bg = sr_css_bg("primary");
    let sr_primary_fg = p.sr_item("primary");
    let sr_primary_focus_bg = sr_css_bg("primaryfocus");
    let sr_primary_focus_fg = p.sr_item("primaryfocus");
    let sr_overprimary = p.sr_item("overprimary");
    let sr_common = p.sr_style("srCommon", "surface", 1.0);
    let sr_common_bg = sr_css_bg("common");
    let sr_common_fg = p.sr_item("common");
    let sr_common_border = sr_common.border_color;
    let sr_common_border_w = sr_common.border_width.round().max(0.0) as i32;
    let sr_focus_bg = sr_css_bg("focus");
    let sr_focus_fg = p.sr_item("focus");
    let sr_error_bg = sr_css_bg("error");
    let sr_error_fg = p.sr_item("error");
    let sr_overerror = p.sr_item("overerror");
    // Clipboard tab port: item/bg colors for the secondary/pane variants
    // (option highlights, row titles, icon glyphs).
    let sr_secondary_bg = sr_css_bg("secondary");
    let sr_secondary_fg = p.sr_item("secondary");
    let sr_oversecondary = p.sr_item("oversecondary");
    let sr_pane_fg = p.sr_item("pane");
    let sr_internal_bg_style = p.sr_style("srInternalBg", "surfaceDim", 1.0);
    let sr_internal_bg = sr_css_bg("internalbg");
    let sr_internal_border = sr_internal_bg_style.border_color;
    let sr_internal_border_w = sr_internal_bg_style.border_width.round().max(0.0) as i32;
    let (sr_bg_border_color, _) = p.sr_bg_border();
    let bg_shadow_color = p.shadow_color();
    let (sh_x, sh_y, sh_blur, sh_op, sh_col) = p.theme_shadow_params();
    let theme_shadow_blur_px = (sh_blur * 24.0).round() as i32;
    let css_color_with_opacity = |hex: &str, opacity: f64| -> String {
        if opacity >= 0.999 {
            hex.to_owned()
        } else {
            let (r, g, b) = parse_hex_rgb(hex);
            format!(
                "rgba({}, {}, {}, {:.3})",
                (r * 255.0).round() as u8,
                (g * 255.0).round() as u8,
                (b * 255.0).round() as u8,
                opacity.clamp(0.0, 1.0)
            )
        }
    };
    let theme_shadow_rgba = css_color_with_opacity(&sh_col, sh_op);
    let (pane_horiz, pane_stops) = p.pane_gradient();
    let pane_dir = if pane_horiz { "to right" } else { "to bottom" };
    let pane_stop_strs: Vec<String> = pane_stops
        .iter()
        .map(|(col, pos)| format!("{col} {:.1}%", pos * 100.0))
        .collect();
    let pane_gradient_css = format!("linear-gradient({pane_dir}, {})", pane_stop_strs.join(", "));
    let (ob_r, ob_g, ob_b) = parse_hex_rgb(&p.over_background);
    let over_background_sep = format!(
        "rgba({}, {}, {}, 0.1)",
        (ob_r * 255.0).round() as u8,
        (ob_g * 255.0).round() as u8,
        (ob_b * 255.0).round() as u8,
    );
    let over_background_dot = format!(
        "rgba({}, {}, {}, 0.4)",
        (ob_r * 255.0).round() as u8,
        (ob_g * 255.0).round() as u8,
        (ob_b * 255.0).round() as u8,
    );
    let over_background_ws_dim = format!(
        "rgba({}, {}, {}, 0.45)",
        (ob_r * 255.0).round() as u8,
        (ob_g * 255.0).round() as u8,
        (ob_b * 255.0).round() as u8,
    );

    CssCtx {
        surface: p.surface,
        background: p.background,
        surface_container_low: p.surface_container_low,
        surface_container: p.surface_container,
        surface_container_high: p.surface_container_high,
        surface_container_highest: p.surface_bright.clone(),
        surface_bright: p.surface_bright,
        primary: p.primary,
        primary_fixed: p.primary_fixed,
        over_primary: p.over_primary,
        primary_container: p.primary_container,
        secondary: p.secondary,
        over_secondary: p.over_secondary,
        over_secondary_container: p.over_secondary_container,
        over_error_container: p.over_error_container,
        tertiary: p.tertiary,
        over_tertiary: p.over_tertiary,
        outline: p.outline,
        outline_variant: p.outline_variant,
        over_background: p.over_background,
        over_background_sep,
        over_background_dot,
        over_background_ws_dim,
        radius_0_or_8: if radius_0 > 0 { radius_0 } else { 8 },
        font_size_special: (font_size - 2).max(9),
        over_surface: p.over_surface,
        over_surface_variant: p.over_surface_variant,
        error: p.error,
        over_error: p.over_error,
        font,
        mono_font,
        font_size,
        font_size_m1,
        font_size_m2,
        font_size_p1,
        font_size_p2,
        font_size_p4,
        font_size_p10,
        font_size_p8,
        lain_panel_opacity,
        radius_0,
        radius_0_half,
        radius_m8,
        radius_m6,
        radius_m4,
        radius_m2,
        radius_p0,
        radius_p4,
        radius_p8,
        radius_p12,
        radius_p20,
        motion_half: crate::shell::animation::Motion::load().duration(0.5),
        motion_third: crate::shell::animation::Motion::load().duration(1.0 / 3.0),
        motion_short: crate::shell::animation::Motion::load().duration(0.5),
        motion_long: crate::shell::animation::Motion::load().duration(0.6),
        motion_full: crate::shell::animation::Motion::load().duration(1.0),
        sr_popup_bg,
        sr_popup_border,
        sr_popup_border_w,
        sr_pane_bg,
        sr_pane_border,
        sr_pane_border_w,
        sr_primary_bg,
        sr_primary_fg,
        sr_primary_focus_bg,
        sr_primary_focus_fg,
        sr_overprimary,
        sr_common_bg,
        sr_common_fg,
        sr_common_border,
        sr_common_border_w,
        sr_focus_bg,
        sr_focus_fg,
        sr_error_bg,
        sr_error_fg,
        sr_overerror,
        sr_secondary_bg,
        sr_secondary_fg,
        sr_oversecondary,
        sr_pane_fg,
        sr_internal_bg,
        sr_internal_border,
        sr_internal_border_w,
        sr_bg_border_color,
        bg_shadow_color,
        shadow_hex: p.shadow,
        sh_x,
        sh_y,
        theme_shadow_blur_px,
        theme_shadow_rgba,
        pane_gradient_css,
        pill_32,
        pill_48,
        sr_panel_bg,
    }
}

pub fn generate_css() -> String {
    let ctx = build_ctx();
    let mut css = String::with_capacity(64 * 1024);
    css.push_str(&sec_00_base(&ctx));
    css.push_str(&sec_01_top_bar_styling(&ctx));
    css.push_str(&sec_02_qml_searchinput_qml(&ctx));
    css.push_str(&sec_03_wallpaperstab_qml_645(&ctx));
    css.push_str(&sec_04_emojitab_qml_439(&ctx));
    css.push_str(&sec_05_emojitab_qml_492(&ctx));
    css.push_str(&sec_06_clipboardtab_qml_port(&ctx));
    css.push_str(&sec_07_phosphor_glyph_sizes(&ctx));
    css.push_str(&sec_08_icon_slot_colors(&ctx));
    css.push_str(&sec_09_expanded_options_list(&ctx));
    css.push_str(&sec_10_delete_alias_mode(&ctx));
    css.push_str(&sec_11_g7_external_scrollbar(&ctx));
    css.push_str(&sec_12_g16_qml_rename(&ctx));
    css.push_str(&sec_13_g13_the_active(&ctx));
    css.push_str(&sec_14_screenshotoverlay_qml_96(&ctx));
    css.push_str(&sec_15_screenshotoverlay_qml_176(&ctx));
    css.push_str(&sec_16_screenshotoverlay_qml_391(&ctx));
    css.push_str(&sec_17_screenshotoverlay_qml_462(&ctx));
    css.push_str(&sec_18_screenshotoverlay_qml_266(&ctx));
    css.push_str(&sec_19_screenshotoverlay_qml_245(&ctx));
    css.push_str(&sec_20_screenshotoverlay_qml_266_2(&ctx));
    css.push_str(&sec_21_screenshotoverlay_qml_245_2(&ctx));
    css.push_str(&sec_22_separator_qml_2x20(&ctx));
    css.push_str(&sec_23_compactplayer_qml_167(&ctx));
    css.push_str(&sec_24_la_gota_organic(&ctx));
    css.push_str(&sec_25_compactplayer_qml_185(&ctx));
    css.push_str(&sec_26_animated_dock(&ctx));
    css.push_str(&sec_27_layoutselectorbutton_qml_153(&ctx));
    css.push_str(&sec_28_clock_cards_use(&ctx));
    css.push_str(&sec_29_clock_qml_361(&ctx));
    css.push_str(&sec_30_weatherwidget_weatherwidget_qml(&ctx));
    css.push_str(&sec_31_weatherwidget_qml_956(&ctx));
    css.push_str(&sec_32_clock_qml_576(&ctx));
    css.push_str(&sec_33_clockindicator_qml_1(&ctx));
    css.push_str(&sec_34_pomodoro_qml_1(&ctx));
    css.push_str(&sec_35_pomodoro_qml_552(&ctx));
    css.push_str(&sec_36_weather_qml_1(&ctx));
    css.push_str(&sec_37_systray_qml_1(&ctx));
    css.push_str(&sec_38_systrayitem_qml_1(&ctx));
    css.push_str(&sec_39_actiongrid_qml_1(&ctx));
    css.push_str(&sec_40_actiongrid_qml_275(&ctx));
    css.push_str(&sec_41_barpopup_ui_modules(&ctx));
    css.push_str(&sec_42_barpopup_qml_variant(&ctx));
    css.push_str(&sec_43_bgshadow_ui_modules(&ctx));
    css.push_str(&sec_44_circularcontrol_ui_modules(&ctx));
    css.push_str(&sec_45_contextmenu_optionsmenu_ui(&ctx));
    css.push_str(&sec_46_lainambientpanel_ui_modules(&ctx));
    css.push_str(&sec_47_outline_ui_modules(&ctx));
    css.push_str(&sec_48_panerect_ui_modules(&ctx));
    css.push_str(&sec_49_searchinput_ui_modules(&ctx));
    css.push_str(&sec_50_segmentedswitch_ui_modules(&ctx));
    css.push_str(&sec_51_separator_ui_modules(&ctx));
    css.push_str(&sec_52_shadow_ui_modules(&ctx));
    css.push_str(&sec_53_styledslider_tooltip_ui(&ctx));
    css.push_str(&sec_54_styledtooltip_ui_modules(&ctx));
    css.push_str(&sec_55_overview_popups(&ctx));
    css.push_str(&sec_56_sliders(&ctx));
    css.push_str(&sec_57_desktop_notification_popup(&ctx));
    css.push_str(&sec_58_desktopicon_ui_modules(&ctx));
    css.push_str(&sec_59_notchnotificationview_ui_modules(&ctx));
    css
}

/// Adjunta un `CssProvider` al display del shell con la prioridad dada.
/// Helper compartido por los providers de CSS de las superficies
/// (dashboard/overview/lockscreen/settings_window/filter_bar) y por el tema
/// del shell: antes cada fichero repetía el `if let Some(display)` +
/// `style_context_add_provider_for_display` idéntico.
pub fn add_css_provider(provider: &gtk4::CssProvider, priority: u32) {
    if let Some(display) = gtk4::gdk::Display::default() {
        gtk4::style_context_add_provider_for_display(&display, provider, priority);
    }
}
