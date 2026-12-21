//! Secciones CSS — plantilla base: reset universal, scrollbars, Top Bar, SearchInput, WallpapersTab, EmojiTab.
//! que usa, tomados de `CssCtx`.

use super::CssCtx;

/// Plantilla CSS base (líneas 1256-1278): reset universal + scrollbars.
pub(super) fn sec_00_base(ctx: &CssCtx) -> String {
    format!(
        r#"
* {{
    all: unset;
    font-family: 'Roboto Condensed', 'JetBrainsMono Nerd Font', sans-serif;
    font-size: 13px;
    color: {over_surface};
}}

window.background {{
    background-color: transparent;
}}

popover,
popover.background,
popover > contents,
popover.background > contents {{
    background: transparent;
    border: none;
    box-shadow: none;
    padding: 0px;
    transition: none;
    animation: none;
}}

"#,
        over_surface = ctx.over_surface,
    )
}

/// Plantilla CSS (línea 1279-1486): `/* Top Bar Styling */`
pub(super) fn sec_01_top_bar_styling(ctx: &CssCtx) -> String {
    format!(
        r#"/* Top Bar Styling */
.top-bar {{
    background-color: transparent;
}}

.bar-pill {{
    background-color: {surface};
    border: 1px solid alpha({outline_variant}, 0.35);
    border-radius: 15px;
    padding: 0px 6px;
    min-height: 30px;
    transition: all {motion_long}ms cubic-bezier(0.2, 0.0, 0.0, 1.0);
}}

.bar-pill:hover {{
    border-color: {primary};
}}

.bar-circle-btn {{
    background-color: {surface};
    border: 1px solid alpha({outline_variant}, 0.35);
    border-radius: 999px;
    min-width: 30px;
    min-height: 30px;
    padding: 0px;
    font-size: 20px;
    color: {over_surface};
    transition: all {motion_long}ms cubic-bezier(0.2, 0.0, 0.0, 1.0);
}}

.bar-circle-btn label {{
    font-size: 20px;
    padding: 0px;
    margin: 0px;
}}

.bar-circle-btn:hover {{
    border-color: {primary};
    background-color: {surface_container_high};
}}

.ws-pill {{
    background-color: {surface};
    border: 1px solid {outline_variant};
    border-radius: 15px;
    padding: 0px 4px;
}}

.ws-btn {{
    background: transparent;
    border: none;
    min-width: 28px;
    min-height: 28px;
    padding: 0px;
    margin: 0px;
}}

.ws-btn label {{
    font-family: '{mono_font}', '{font}', sans-serif;
    font-size: 13px;
    font-weight: 700;
    color: {over_background_ws_dim};
}}

.ws-btn.occupied label {{
    color: {primary};
}}

.ws-btn.active label {{
    color: {over_primary};
}}

.ws-special-btn {{
    background-color: {primary};
    border: none;
    border-radius: {radius_0_or_8}px;
    padding: 0px 6px;
    margin: 2px;
}}

.ws-special-star {{
    font-size: {font_size}px;
    color: {background};
}}

.ws-special-name {{
    font-family: '{font}', sans-serif;
    font-size: {font_size_special}px;
    font-weight: 700;
    color: {background};
}}

.qml-action-btn {{
    background: transparent;
    border: none;
    padding: 0px;
    margin: 0px;
}}

.qml-action-icon {{
    font-family: 'Phosphor-Bold', sans-serif;
    font-size: 20px;
    color: {over_background};
    transition: color {motion_half}ms cubic-bezier(0.165, 0.84, 0.44, 1.0);
}}

.qml-action-text {{
    font-family: '{font}', sans-serif;
    font-size: 14px;
    font-weight: 600;
    color: {over_background};
    transition: color {motion_half}ms cubic-bezier(0.165, 0.84, 0.44, 1.0);
}}

.qml-action-icon.sel,
.qml-action-text.sel {{
    color: {over_primary};
}}

.qml-action-icon.sel-focus {{
    color: {over_background};
}}

.qml-action-icon.lg {{
    font-size: 24px;
}}

.qml-action-icon.sel-err,
.qml-action-text.sel-err {{
    color: {over_error};
}}

.screenrecord-controls-bar {{
    background-color: {background};
    border: 1px solid {surface};
    border-radius: {radius_p20}px;
    padding: 16px;
}}

popover.color-picker-popup {{
    background: transparent;
}}

popover.color-picker-popup > contents {{
    background-color: {surface};
    border: 1px solid {outline_variant};
    border-radius: {radius_p4}px;
    padding: 12px;
}}

.color-picker-title {{
    font-family: '{font}', sans-serif;
    font-size: 11px;
    font-weight: 700;
    color: {primary_fixed};
}}

.color-picker-preview-text {{
    font-family: monospace;
    font-size: 12px;
    font-weight: 700;
}}

.color-picker-ch-r {{
    font-weight: 700;
    color: #ff5555;
}}

.color-picker-ch-g {{
    font-weight: 700;
    color: #55ff55;
}}

.color-picker-ch-b {{
    font-weight: 700;
    color: #5599ff;
}}

.color-picker-val {{
    font-family: monospace;
    color: {over_background};
}}

.color-picker-hex-lbl {{
    font-weight: 700;
    color: {over_background};
}}

.color-picker-hex-entry {{
    font-family: monospace;
    color: {over_background};
    background-color: {surface_container_high};
    border: 1px solid {outline_variant};
    border-radius: 4px;
    padding: 4px 8px;
}}

.color-picker-apply {{
    background-color: {primary_fixed};
    border-radius: 4px;
    padding: 8px 12px;
}}

.color-picker-apply label {{
    font-weight: 700;
    color: {surface};
}}

"#,
        surface = ctx.surface,
        outline_variant = ctx.outline_variant,
        motion_long = ctx.motion_long,
        primary = ctx.primary,
        over_surface = ctx.over_surface,
        surface_container_high = ctx.surface_container_high,
        mono_font = ctx.mono_font,
        font = ctx.font,
        over_background_ws_dim = ctx.over_background_ws_dim,
        over_primary = ctx.over_primary,
        radius_0_or_8 = ctx.radius_0_or_8,
        font_size = ctx.font_size,
        background = ctx.background,
        font_size_special = ctx.font_size_special,
        over_background = ctx.over_background,
        motion_half = ctx.motion_half,
        over_error = ctx.over_error,
        radius_p20 = ctx.radius_p20,
        radius_p4 = ctx.radius_p4,
        primary_fixed = ctx.primary_fixed,
    )
}

pub(super) fn sec_02_qml_searchinput_qml(ctx: &CssCtx) -> String {
    format!(
        r#"/* QML `SearchInput.qml`: 48px TOTAL box. `min-height` constrains the content
   box, so 32 + 2x8 padding = 48; keeping 48 here would yield a 64px box and
   shrink the results viewport to 4.66 rows (clipped row), breaking the 1:1
   five-row compact list (296 - 48 - 8 = 240 = 5 x 48). */
.launcher-panel {{
    background: {sr_panel_bg};
    border-radius: 16px;
}}

"#,
        sr_panel_bg = ctx.sr_panel_bg,
    )
}

pub(super) fn sec_03_wallpaperstab_qml_645(ctx: &CssCtx) -> String {
    format!(
        r#"/* `WallpapersTab.qml:645-770` tint toggle: pane box + background label area. */
.wall-tint-box {{
    background: {sr_pane_bg};
    border-radius: {radius_p4}px;
}}

.wall-tint-label-wrap {{
    background-color: {background};
}}

.wall-tint-label {{
    font-family: '{font}', sans-serif;
    font-size: {font_size}px;
    font-weight: 500;
    color: {over_surface};
    padding-left: 8px;
}}

.launcher-search-box {{
    background: {sr_pane_bg};
    border: {sr_pane_border_w}px solid {sr_pane_border};
    border-radius: {pill_48}px;
    min-height: 32px;
    padding: 8px;
}}

.launcher-prefix-pill {{
    background: {sr_primary_bg};
    border-radius: {pill_32}px;
    min-width: 32px;
    min-height: 32px;
}}

.launcher-prefix-label {{
    font-family: 'Phosphor-Bold', sans-serif;
    font-size: 18px;
    color: {sr_primary_fg};
}}

.launcher-entry {{
    font-family: '{font}', sans-serif;
    font-size: {font_size}px;
    color: {over_background};
    background-color: transparent;
    border: none;
    box-shadow: none;
    min-height: 0px;
    padding: 0px;
}}

.launcher-entry text placeholder {{
    color: {outline};
}}

.launcher-row {{
    border-radius: {pill_48}px;
    background-color: transparent;
    padding: 0px;
}}

.launcher-row.selected {{
    background: {sr_primary_bg};
}}

.launcher-row.expanded {{
    background: {sr_pane_bg};
}}

.launcher-row-title {{
    font-family: '{font}', sans-serif;
    font-size: {font_size}px;
    font-weight: 700;
    color: {over_background};
    transition: color {motion_half}ms cubic-bezier(0.33, 1.0, 0.68, 1.0);
}}

.launcher-row.selected .launcher-row-title {{
    color: {sr_primary_fg};
}}

.launcher-row.expanded .launcher-row-title {{
    color: {over_background};
}}

.launcher-row-comment {{
    font-family: '{font}', sans-serif;
    font-size: {font_size_m2}px;
    color: {outline};
    transition: color {motion_half}ms cubic-bezier(0.33, 1.0, 0.68, 1.0);
}}

.launcher-row.selected .launcher-row-comment {{
    color: {sr_primary_fg};
}}

.launcher-row.expanded .launcher-row-comment {{
    color: {over_background};
}}

.launcher-options-box {{
    background-color: {background};
    border-radius: {radius_0}px;
    padding: 0px;
}}

.launcher-opt-row {{
    border-radius: {radius_0}px;
    min-height: 36px;
    background-color: transparent;
    transition: background-color {motion_half}ms cubic-bezier(0.16, 1.0, 0.3, 1.0);
}}

.launcher-opt-row.opt-primary {{
    background-color: {primary};
}}

.launcher-opt-row.opt-tertiary {{
    background-color: {tertiary};
}}

.launcher-opt-row.opt-error {{
    background-color: {error};
}}

.launcher-opt-row.opt-secondary {{
    background-color: {secondary};
}}

.launcher-opt-icon {{
    font-family: 'Phosphor-Bold', sans-serif;
    font-size: 14px;
    font-weight: 700;
    color: {over_surface};
    transition: color {motion_half}ms cubic-bezier(0.16, 1.0, 0.3, 1.0);
}}

.launcher-opt-text {{
    font-family: '{font}', sans-serif;
    font-size: {font_size}px;
    font-weight: 400;
    color: {over_surface};
    transition: color {motion_half}ms cubic-bezier(0.16, 1.0, 0.3, 1.0);
}}

.launcher-opt-row.active .launcher-opt-text {{
    font-weight: 700;
}}

.launcher-opt-row.opt-primary .launcher-opt-icon,
.launcher-opt-row.opt-primary .launcher-opt-text {{
    color: {over_primary};
}}

.launcher-opt-row.opt-tertiary .launcher-opt-icon,
.launcher-opt-row.opt-tertiary .launcher-opt-text {{
    color: {over_tertiary};
}}

.launcher-opt-row.opt-error .launcher-opt-icon,
.launcher-opt-row.opt-error .launcher-opt-text {{
    color: {over_error};
}}

.launcher-opt-row.opt-secondary .launcher-opt-icon,
.launcher-opt-row.opt-secondary .launcher-opt-text {{
    color: {over_secondary};
}}

"#,
        sr_pane_bg = ctx.sr_pane_bg,
        radius_p4 = ctx.radius_p4,
        background = ctx.background,
        font = ctx.font,
        font_size = ctx.font_size,
        over_surface = ctx.over_surface,
        pill_48 = ctx.pill_48,
        primary = ctx.primary,
        pill_32 = ctx.pill_32,
        over_primary = ctx.over_primary,
        sr_pane_border = ctx.sr_pane_border,
        sr_pane_border_w = ctx.sr_pane_border_w,
        sr_primary_bg = ctx.sr_primary_bg,
        sr_primary_fg = ctx.sr_primary_fg,
        over_background = ctx.over_background,
        outline = ctx.outline,
        motion_half = ctx.motion_half,
        font_size_m2 = ctx.font_size_m2,
        radius_0 = ctx.radius_0,
        tertiary = ctx.tertiary,
        error = ctx.error,
        secondary = ctx.secondary,
        over_tertiary = ctx.over_tertiary,
        over_error = ctx.over_error,
        over_secondary = ctx.over_secondary,
    )
}

pub(super) fn sec_04_emojitab_qml_439(ctx: &CssCtx) -> String {
    format!(
        r#"/* `EmojiTab.qml:439-443`: 48x48 idle, 140x48 confirm, radius matches
   `searchInput.radius` (`pill_48`). Content min-size is 32x32 + 2*8 padding = 48x48. */
.emoji-clear-btn {{
    background-color: {surface};
    border-radius: {pill_48}px;
    min-width: 32px;
    min-height: 32px;
    padding: 8px;
    transition: all {motion_half}ms cubic-bezier(0.16, 1.0, 0.3, 1.0);
}}

.emoji-clear-btn.focus {{
    background-color: {surface_container_highest};
}}

.emoji-clear-btn.confirm {{
    background-color: {error};
    min-width: 124px;
}}

"#,
        surface = ctx.surface,
        pill_48 = ctx.pill_48,
        motion_half = ctx.motion_half,
        surface_container_highest = ctx.surface_container_highest,
        error = ctx.error,
    )
}

pub(super) fn sec_05_emojitab_qml_492(ctx: &CssCtx) -> String {
    format!(
        r#"/* `EmojiTab.qml:492` — idle glyph uses `Styling.srItem("overprimary")`
   which resolves to `srOverPrimary.itemColor` = `primary` (defaults/theme.js),
   NOT the `over_primary` token. The confirm-state glyph is overridden by
   `.emoji-clear-btn.confirm .emoji-clear-icon` (over_error). */
.emoji-clear-icon {{
    font-family: 'Phosphor-Bold', sans-serif;
    font-size: 20px;
    color: {primary};
}}

.emoji-clear-btn.confirm .emoji-clear-icon {{
    color: {over_error};
}}

.emoji-clear-text {{
    font-family: '{font}', sans-serif;
    font-size: {font_size}px;
    font-weight: 700;
    color: {over_error};
}}

.emoji-icon-pill {{
    background-color: {surface};
    border-radius: {radius_m4}px;
    min-width: 32px;
    min-height: 32px;
}}

.emoji-list {{
    background-color: transparent;
}}

.emoji-list-row {{
    background-color: transparent;
    padding: 0px;
    margin: 0px;
}}

.launcher-row.selected .emoji-icon-pill {{
    background-color: {over_primary};
}}

.emoji-glyph-24 {{
    font-size: 24px;
    color: {over_surface};
}}

.launcher-row.selected .emoji-glyph-24 {{
    color: {primary};
}}

"#,
        primary = ctx.primary,
        over_error = ctx.over_error,
        font = ctx.font,
        font_size = ctx.font_size,
        surface = ctx.surface,
        radius_m4 = ctx.radius_m4,
        over_primary = ctx.over_primary,
        over_surface = ctx.over_surface,
    )
}
