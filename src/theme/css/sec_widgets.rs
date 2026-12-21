//! Secciones CSS — componentes sueltos: LainAmbientPanel, Outline, PaneRect, SearchInput, SegmentedSwitch, Separator, Shadow, StyledSlider, StyledToolTip, Overview & Popups.
//! que usa, tomados de `CssCtx`.

use super::CssCtx;

pub(super) fn sec_46_lainambientpanel_ui_modules(ctx: &CssCtx) -> String {
    format!(
        r#"/* LainAmbientPanel (`ui/modules/components/LainAmbientPanel.qml` 1:1) */
.lain-panel-card {{
    background: {sr_popup_bg};
    border: {sr_popup_border_w}px solid {sr_popup_border};
    border-radius: {radius_p8}px;
    opacity: {lain_panel_opacity};
}}

.lain-panel-icon {{
    font-family: 'Phosphor-Bold', sans-serif;
    font-size: {font_size}px;
    color: {primary};
}}

.lain-panel-clock {{
    font-family: '{mono_font}', monospace;
    font-size: {font_size_p1}px;
    font-weight: 700;
    color: {primary};
}}

.lain-panel-uplink {{
    font-family: '{mono_font}', monospace;
    font-size: {font_size_m1}px;
    color: {over_surface_variant};
}}

.lain-panel-uplink.online {{
    color: {primary};
}}

.lain-panel-node {{
    font-family: '{mono_font}', monospace;
    font-size: {font_size_m2}px;
    color: {over_surface_variant};
}}

"#,
        sr_popup_bg = ctx.sr_popup_bg,
        sr_popup_border_w = ctx.sr_popup_border_w,
        sr_popup_border = ctx.sr_popup_border,
        radius_p8 = ctx.radius_p8,
        lain_panel_opacity = ctx.lain_panel_opacity,
        font_size = ctx.font_size,
        primary = ctx.primary,
        mono_font = ctx.mono_font,
        font_size_p1 = ctx.font_size_p1,
        font_size_m1 = ctx.font_size_m1,
        over_surface_variant = ctx.over_surface_variant,
        font_size_m2 = ctx.font_size_m2,
    )
}

pub(super) fn sec_47_outline_ui_modules(ctx: &CssCtx) -> String {
    format!(
        r#"/* Outline (`ui/modules/components/Outline.qml` 1:1) */
.outline-effect {{
    border: 1px solid {sr_bg_border_color};
    box-shadow: 0px 0px 0px 1px {sr_bg_border_color};
}}

"#,
        sr_bg_border_color = ctx.sr_bg_border_color,
    )
}

pub(super) fn sec_48_panerect_ui_modules(ctx: &CssCtx) -> String {
    format!(
        r#"/* PaneRect (`ui/modules/components/PaneRect.qml` 1:1) */
.pane-rect {{
    border-radius: {radius_0}px;
    border: 0px solid {surface_bright};
    background-image: {pane_gradient_css};
}}

"#,
        radius_0 = ctx.radius_0,
        surface_bright = ctx.surface_bright,
        pane_gradient_css = ctx.pane_gradient_css,
    )
}

pub(super) fn sec_49_searchinput_ui_modules(ctx: &CssCtx) -> String {
    format!(
        r#"/* SearchInput (`ui/modules/components/SearchInput.qml` 1:1) */
.search-input-pane {{
    background: {sr_pane_bg};
    border: {sr_pane_border_w}px solid {sr_pane_border};
    border-radius: {radius_p4}px;
    min-height: 48px;
    padding: 8px;
}}

.search-input-icon {{
    font-family: 'Phosphor-Bold', sans-serif;
    font-size: 20px;
    color: {sr_overprimary};
}}

.search-input-prefix-pill {{
    background: {sr_primary_bg};
    border-radius: {radius_m4}px;
    min-width: 32px;
    min-height: 32px;
}}

.search-input-prefix-icon {{
    font-family: 'Phosphor-Bold', sans-serif;
    font-size: 18px;
    color: {sr_primary_fg};
}}

.search-input-prefix-text {{
    font-family: '{font}', sans-serif;
    font-size: {font_size_m1}px;
    color: {sr_primary_fg};
}}

entry.search-input-entry {{
    background: transparent;
    border: none;
    box-shadow: none;
    font-family: '{font}', sans-serif;
    font-size: {font_size}px;
    color: {over_background};
}}

entry.search-input-entry > text > placeholder {{
    color: {outline};
}}

"#,
        sr_pane_bg = ctx.sr_pane_bg,
        sr_pane_border_w = ctx.sr_pane_border_w,
        sr_pane_border = ctx.sr_pane_border,
        radius_p4 = ctx.radius_p4,
        sr_overprimary = ctx.sr_overprimary,
        sr_primary_bg = ctx.sr_primary_bg,
        radius_m4 = ctx.radius_m4,
        sr_primary_fg = ctx.sr_primary_fg,
        font = ctx.font,
        font_size_m1 = ctx.font_size_m1,
        font_size = ctx.font_size,
        over_background = ctx.over_background,
        outline = ctx.outline,
    )
}

pub(super) fn sec_50_segmentedswitch_ui_modules(ctx: &CssCtx) -> String {
    format!(
        r#"/* SegmentedSwitch (`ui/modules/components/SegmentedSwitch.qml` 1:1) */
.segmented-switch-root {{
    background: {sr_common_bg};
    border: {sr_common_border_w}px solid {sr_common_border};
    border-radius: {radius_m4}px;
}}

.segmented-switch-btn {{
    background-color: transparent;
    border: none;
    box-shadow: none;
    padding: 0px 8px;
}}

.segmented-switch-icon {{
    font-family: 'Phosphor-Bold', sans-serif;
    font-size: 14px;
    color: {over_background};
    transition: color {motion_half}ms cubic-bezier(0.33, 1.0, 0.68, 1.0);
}}

.segmented-switch-label {{
    font-family: '{font}', sans-serif;
    font-size: 14px;
    font-weight: 400;
    color: {over_background};
    transition: color {motion_half}ms cubic-bezier(0.33, 1.0, 0.68, 1.0);
}}

.segmented-switch-btn.active .segmented-switch-icon,
.segmented-switch-btn.active .segmented-switch-label {{
    color: {sr_overprimary};
}}

.segmented-switch-btn.active .segmented-switch-label {{
    font-weight: 600;
}}

"#,
        sr_common_bg = ctx.sr_common_bg,
        sr_common_border_w = ctx.sr_common_border_w,
        sr_common_border = ctx.sr_common_border,
        radius_m4 = ctx.radius_m4,
        over_background = ctx.over_background,
        motion_half = ctx.motion_half,
        font = ctx.font,
        sr_overprimary = ctx.sr_overprimary,
    )
}

pub(super) fn sec_51_separator_ui_modules(ctx: &CssCtx) -> String {
    format!(
        r#"/* Separator (`ui/modules/components/Separator.qml` 1:1) */
.styled-separator {{
    background-color: {over_background_sep};
    border-radius: {radius_0}px;
}}

"#,
        over_background_sep = ctx.over_background_sep,
        radius_0 = ctx.radius_0,
    )
}

pub(super) fn sec_52_shadow_ui_modules(ctx: &CssCtx) -> String {
    format!(
        r#"/* Shadow (`ui/modules/components/Shadow.qml` 1:1) */
.theme-shadow {{
    box-shadow: {sh_x}px {sh_y}px {theme_shadow_blur_px}px {theme_shadow_rgba};
}}

"#,
        sh_x = ctx.sh_x,
        sh_y = ctx.sh_y,
        theme_shadow_blur_px = ctx.theme_shadow_blur_px,
        theme_shadow_rgba = ctx.theme_shadow_rgba,
    )
}

pub(super) fn sec_53_styledslider_tooltip_ui(ctx: &CssCtx) -> String {
    format!(
        r#"/* StyledSlider tooltip (`ui/modules/components/StyledSlider.qml` 1:1) */
popover.styled-slider-tooltip > contents {{
    background: {sr_popup_bg};
    border: {sr_popup_border_w}px solid {sr_popup_border};
    border-radius: {radius_m4}px;
    padding: 4px 8px;
}}

.styled-slider-tooltip-label {{
    font-family: '{font}', sans-serif;
    font-size: {font_size_m1}px;
    font-weight: 600;
    color: {over_background};
}}

"#,
        sr_popup_bg = ctx.sr_popup_bg,
        sr_popup_border_w = ctx.sr_popup_border_w,
        sr_popup_border = ctx.sr_popup_border,
        radius_m4 = ctx.radius_m4,
        font = ctx.font,
        font_size_m1 = ctx.font_size_m1,
        over_background = ctx.over_background,
    )
}

pub(super) fn sec_54_styledtooltip_ui_modules(ctx: &CssCtx) -> String {
    format!(
        r#"/* StyledToolTip (`ui/modules/components/StyledToolTip.qml` 1:1) */
popover.styled-tooltip > contents {{
    background: {sr_popup_bg};
    border: {sr_popup_border_w}px solid {sr_popup_border};
    border-radius: {radius_m8}px;
    padding: 6px 10px;
}}

.styled-tooltip-title {{
    font-family: '{font}', sans-serif;
    font-size: {font_size}px;
    font-weight: 700;
    color: {over_background};
}}

.styled-tooltip-desc {{
    font-family: '{font}', sans-serif;
    font-size: {font_size_m2}px;
    color: {over_background};
}}

"#,
        sr_popup_bg = ctx.sr_popup_bg,
        sr_popup_border_w = ctx.sr_popup_border_w,
        sr_popup_border = ctx.sr_popup_border,
        radius_m8 = ctx.radius_m8,
        font = ctx.font,
        font_size = ctx.font_size,
        over_background = ctx.over_background,
        font_size_m2 = ctx.font_size_m2,
    )
}

/// Plantilla CSS (línea 3696-3775): `/* Overview & Popups */`
pub(super) fn sec_55_overview_popups(ctx: &CssCtx) -> String {
    format!(
        r#"/* Overview & Popups */
.popup-card {{
    background-color: {surface};
    border: 1px solid {outline_variant};
    border-radius: 18px;
    padding: 16px;
    box-shadow: 0 12px 36px rgba(0, 0, 0, 0.80);
}}

popover.popup-card {{
    background: transparent;
    border: none;
    border-radius: 0px;
    padding: 0px;
    box-shadow: none;
}}

popover.popup-card > contents {{
    background: {sr_popup_bg};
    border: {sr_popup_border_w}px solid {sr_popup_border};
    border-radius: {radius_p8}px;
    padding: 16px;
    box-shadow: none;
}}
.critical-notification .notch-title,
.critical-notification .notch-sub {{
    color: #FF6B08;
}}
.critical-notification {{
    border-color: #FF0028;
}}

.emoji-glyph {{
    font-size: 28px;
    min-width: 38px;
}}

.tool-btn {{
    background-color: {surface_container};
    border: 1px solid {outline_variant};
    border-radius: 14px;
    padding: 8px;
    transition: all {motion_short}ms cubic-bezier(0.2, 0.0, 0.0, 1.0);
}}

.tool-btn:hover {{
    background-color: {primary_container};
    border-color: {primary};
}}

.tool-icon {{
    font-size: 24px;
    color: {primary};
}}

.tool-label {{
    font-size: 11px;
    font-weight: 600;
    color: {over_surface};
}}

.control-btn {{
    background-color: {surface_container};
    border: 1px solid {outline_variant};
    border-radius: 10px;
    padding: 6px 10px;
    color: {over_surface};
    font-weight: 600;
}}

.control-btn.active {{
    background-color: {primary};
    color: {over_primary};
}}

.control-btn:hover {{
    background-color: {primary_container};
    border-color: {primary};
}}

"#,
        surface = ctx.surface,
        outline_variant = ctx.outline_variant,
        sr_popup_bg = ctx.sr_popup_bg,
        sr_popup_border_w = ctx.sr_popup_border_w,
        sr_popup_border = ctx.sr_popup_border,
        radius_p8 = ctx.radius_p8,
        surface_container = ctx.surface_container,
        motion_short = ctx.motion_short,
        primary_container = ctx.primary_container,
        primary = ctx.primary,
        over_surface = ctx.over_surface,
        over_primary = ctx.over_primary,
    )
}
