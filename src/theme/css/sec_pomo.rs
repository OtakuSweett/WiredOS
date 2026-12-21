//! Secciones CSS — Pomodoro, Weather, SysTray, ActionGrid, BarPopup, BgShadow, CircularControl, ContextMenu.
//! que usa, tomados de `CssCtx`.

use super::CssCtx;

pub(super) fn sec_34_pomodoro_qml_1(ctx: &CssCtx) -> String {
    format!(
        r#"/* `Pomodoro.qml` 1:1 (`300px` inside `BarPopup` card) */
.pomodoro-pill-btn {{
    min-width: 110px;
    min-height: 28px;
    padding: 0px 8px;
    border-radius: {radius_m4}px;
    background-color: {surface};
}}

.pomodoro-pill-btn:disabled {{
    opacity: 1.0;
}}

.pomodoro-pill-btn label {{
    font-family: '{font}', sans-serif;
    font-size: {font_size_m1}px;
    font-weight: 700;
    color: {over_background};
}}

.pomodoro-pill-btn:not(:disabled):hover label {{
    color: {primary};
}}

.pomodoro-reset-btn {{
    min-width: 28px;
    min-height: 28px;
    padding: 0px;
    border-radius: {radius_m4}px;
    background-color: {surface};
}}

.pomodoro-reset-btn label {{
    font-family: 'Phosphor-Bold', sans-serif;
    font-size: 14px;
    color: {over_background};
}}

.pomodoro-timer-input {{
    min-width: 60px;
    background: transparent;
    border: none;
    box-shadow: none;
    padding: 0px;
    font-family: '{mono_font}', monospace;
    font-size: {font_size_p8}px;
    font-weight: 700;
    color: {over_background};
}}

.pomodoro-timer-input text {{
    color: {over_background};
}}

.pomodoro-timer-input.alarm-blink,
.pomodoro-timer-input.alarm-blink text {{
    color: {primary};
}}

.pomodoro-colon {{
    font-family: '{font}', sans-serif;
    font-size: {font_size_p8}px;
    font-weight: 700;
    color: {over_background};
    margin-top: -6px;
}}

.pomodoro-colon.alarm {{
    color: {primary};
}}

.pomodoro-ctrl-btn {{
    min-width: 44px;
    min-height: 40px;
    padding: 0px;
    border-radius: {radius_m4}px;
    background-color: {surface};
}}

"#,
        radius_m4 = ctx.radius_m4,
        surface = ctx.surface,
        font = ctx.font,
        font_size_m1 = ctx.font_size_m1,
        over_background = ctx.over_background,
        primary = ctx.primary,
        mono_font = ctx.mono_font,
        font_size_p8 = ctx.font_size_p8,
    )
}

pub(super) fn sec_35_pomodoro_qml_552(ctx: &CssCtx) -> String {
    format!(
        r#"/* `Pomodoro.qml:552-558` (`ControlBtn`): no `font.weight` → default 400. */
.pomodoro-ctrl-btn label {{
    font-family: '{font}', sans-serif;
    font-size: {font_size_m1}px;
    font-weight: 400;
    color: {over_background};
}}

.pomodoro-ctrl-btn:hover label {{
    color: {primary};
}}

.pomodoro-play-btn {{
    min-height: 40px;
    padding: 0px 10px;
    border-radius: {radius_0}px;
    background-color: {surface};
}}

.pomodoro-play-btn label {{
    font-family: '{font}', sans-serif;
    font-size: {font_size}px;
    font-weight: 900;
    letter-spacing: 1px;
    color: {over_background};
}}

.pomodoro-play-btn.running {{
    background-color: {surface_bright};
}}

.pomodoro-play-btn.alarm {{
    background-color: {primary};
}}

.pomodoro-play-btn.alarm label {{
    color: {over_primary};
}}

.pomodoro-setting-label {{
    font-family: '{font}', sans-serif;
    font-size: {font_size_m1}px;
    color: {outline};
}}

"#,
        font = ctx.font,
        font_size_m1 = ctx.font_size_m1,
        over_background = ctx.over_background,
        primary = ctx.primary,
        radius_0 = ctx.radius_0,
        surface = ctx.surface,
        font_size = ctx.font_size,
        surface_bright = ctx.surface_bright,
        over_primary = ctx.over_primary,
        outline = ctx.outline,
    )
}

pub(super) fn sec_36_weather_qml_1(ctx: &CssCtx) -> String {
    format!(
        r#"/* `Weather.qml` 1:1 (`16px` bold symbol w/ shadow, `fontSize` bold temp, `Colors.overBackground`) */
.bar-weather-symbol {{
    font-family: '{font}', sans-serif;
    font-size: 16px;
    font-weight: 700;
    color: {over_background};
    text-shadow: 0px 1px 3px rgba(0, 0, 0, 0.45);
}}

.bar-weather-temp {{
    font-family: '{font}', sans-serif;
    font-size: {font_size}px;
    font-weight: 700;
    color: {over_background};
}}

"#,
        font = ctx.font,
        over_background = ctx.over_background,
        font_size = ctx.font_size,
    )
}

pub(super) fn sec_37_systray_qml_1(ctx: &CssCtx) -> String {
    format!(
        r#"/* `SysTray.qml` 1:1 */
.systray-overflow-empty {{
    font-family: '{font}', sans-serif;
    font-size: {font_size_m1}px;
    color: {outline};
}}

"#,
        font = ctx.font,
        font_size_m1 = ctx.font_size_m1,
        outline = ctx.outline,
    )
}

pub(super) fn sec_38_systrayitem_qml_1(ctx: &CssCtx) -> String {
    format!(
        r#"/* `SysTrayItem.qml` 1:1 (`20×20`, `0.3` dragging opacity `animDuration/2`, `220×<=400` menu popup) */
.systray-item-btn {{
    min-width: 20px;
    min-height: 20px;
    padding: 0px;
    margin: 0px;
    background: transparent;
    border: none;
    box-shadow: none;
}}

.systray-item-img {{
    opacity: 1.0;
    transition: opacity {motion_half}ms linear;
}}

.systray-item-img.dragging {{
    opacity: 0.3;
}}

.systray-menu-item {{
    min-width: 200px;
    min-height: 36px;
    padding: 0px;
    border-radius: {radius_0}px;
    background: transparent;
}}

.systray-menu-item:hover:not(:disabled) {{
    background-color: {primary};
}}

.systray-menu-item label {{
    font-family: '{font}', sans-serif;
    font-size: {font_size}px;
    color: {over_background};
}}

.systray-menu-item:hover:not(:disabled) label {{
    color: {over_primary};
}}

.systray-menu-item image {{
    color: {over_background};
}}

.systray-menu-item:hover:not(:disabled) image {{
    color: {over_primary};
    filter: invert(1);
}}

.systray-menu-item:disabled label {{
    color: {outline};
}}

.systray-menu-sep-wrap {{
    min-width: 200px;
    min-height: 10px;
}}

.systray-menu-sep {{
    min-height: 1px;
    background-color: {surface_bright};
    margin: 0px 8px;
}}

"#,
        motion_half = ctx.motion_half,
        radius_0 = ctx.radius_0,
        primary = ctx.primary,
        font = ctx.font,
        font_size = ctx.font_size,
        over_background = ctx.over_background,
        over_primary = ctx.over_primary,
        outline = ctx.outline,
        surface_bright = ctx.surface_bright,
    )
}

pub(super) fn sec_39_actiongrid_qml_1(ctx: &CssCtx) -> String {
    format!(
        r#"/* `ActionGrid.qml` 1:1 (`radius(4)` highlight, `0.5` disabled opacity, `OutQuart` color transitions) */
.action-grid-btn {{
    background: transparent;
    border: none;
    box-shadow: none;
    padding: 0px;
    margin: 0px;
    border-radius: {radius_p4}px;
}}

.action-grid-btn:disabled {{
    opacity: 0.5;
}}

.action-grid-icon {{
    font-family: 'Phosphor-Bold', sans-serif;
    font-size: 20px;
    color: {over_background};
    transition: color {motion_half}ms cubic-bezier(0.16, 1.0, 0.3, 1.0);
}}

.action-grid-text {{
    font-family: '{font}', sans-serif;
    font-size: 14px;
    font-weight: 600;
    color: {over_background};
    transition: color {motion_half}ms cubic-bezier(0.16, 1.0, 0.3, 1.0);
}}

.action-grid-btn.selected .action-grid-icon,
.action-grid-btn.selected .action-grid-text {{
    color: {over_primary};
}}

.action-grid-btn.selected-err .action-grid-icon,
.action-grid-btn.selected-err .action-grid-text {{
    color: {over_error};
}}

"#,
        radius_p4 = ctx.radius_p4,
        over_background = ctx.over_background,
        motion_half = ctx.motion_half,
        font = ctx.font,
        over_primary = ctx.over_primary,
        over_error = ctx.over_error,
    )
}

pub(super) fn sec_40_actiongrid_qml_275(ctx: &CssCtx) -> String {
    format!(
        r#"/* `ActionGrid.qml:275/299` — pressed state uses `Styling.srItem("overprimary")`
   = `srOverPrimary.itemColor` = `primary` (defaults/theme.js:188), NOT the
   `over_primary` token (same resolution as the EmojiTab clear-icon fix). */
.action-grid-btn.pressed .action-grid-icon,
.action-grid-btn.pressed .action-grid-text {{
    color: {primary};
}}

.action-grid-sep {{
    background-color: {over_background_sep};
}}

"#,
        primary = ctx.primary,
        over_background_sep = ctx.over_background_sep,
    )
}

pub(super) fn sec_41_barpopup_ui_modules(ctx: &CssCtx) -> String {
    format!(
        r#"/* BarPopup (`ui/modules/components/BarPopup.qml` 1:1) */
popover.bar-popup-pop > contents {{
    background: transparent;
    border: none;
    box-shadow: none;
    padding: 0px;
}}

.bar-popup-card {{
    background: {sr_popup_bg};
    border: {sr_popup_border_w}px solid {sr_popup_border};
    border-radius: {radius_p8}px;
    box-shadow: 0px 2px 16px {bg_shadow_color};
}}

.bar-popup-card.systray-single-circle {{
    border-radius: 9999px;
}}

"#,
        sr_popup_bg = ctx.sr_popup_bg,
        sr_popup_border_w = ctx.sr_popup_border_w,
        sr_popup_border = ctx.sr_popup_border,
        radius_p8 = ctx.radius_p8,
        bg_shadow_color = ctx.bg_shadow_color,
    )
}

#[allow(clippy::useless_format)] // Fragmento sin `{placeholders}`: el `format!` sólo procesa los escapes `{{`/`}}` de las llaves CSS; output byte-idéntico al monolito.
pub(super) fn sec_42_barpopup_qml_variant(_ctx: &CssCtx) -> String {
    format!(
        r#"/* `BarPopup.qml` variant "transparent" (`Clock.qml:162`): container paints
   nothing; inner cards keep their own "popup" variant styling. */
.bar-popup-card.bar-popup-card-transparent {{
    background-color: transparent;
    border: none;
    box-shadow: none;
}}

"#,
    )
}

pub(super) fn sec_43_bgshadow_ui_modules(ctx: &CssCtx) -> String {
    format!(
        r#"/* BgShadow (`ui/modules/components/BgShadow.qml` 1:1) */
.bg-shadow {{
    box-shadow: 0px 2px 16px {bg_shadow_color};
}}

"#,
        bg_shadow_color = ctx.bg_shadow_color,
    )
}

pub(super) fn sec_44_circularcontrol_ui_modules(ctx: &CssCtx) -> String {
    format!(
        r#"/* CircularControl (`ui/modules/components/CircularControl.qml` 1:1) */
.circular-control {{
    background: {sr_pane_bg};
    border: {sr_pane_border_w}px solid {sr_pane_border};
    border-radius: {radius_p4}px;
    min-width: 48px;
    min-height: 48px;
}}

.circular-control.no-bg {{
    background-color: transparent;
    border-color: transparent;
    border-width: 0px;
}}

"#,
        sr_pane_bg = ctx.sr_pane_bg,
        sr_pane_border_w = ctx.sr_pane_border_w,
        sr_pane_border = ctx.sr_pane_border,
        radius_p4 = ctx.radius_p4,
    )
}

pub(super) fn sec_45_contextmenu_optionsmenu_ui(ctx: &CssCtx) -> String {
    format!(
        r#"/* ContextMenu & OptionsMenu (`ui/modules/components/ContextMenu.qml` & `OptionsMenu.qml` 1:1) */
.options-menu-card,
.context-menu-card {{
    background-color: {background};
    border: 1px solid alpha({surface_bright}, 0.35);
    border-radius: {radius_0}px;
    padding: 8px;
}}

.options-menu-row,
.context-menu-row {{
    background-color: transparent;
    border: none;
    border-radius: {radius_m6}px;
    padding: 0px 8px;
    color: {over_background};
    transition: color {motion_half}ms cubic-bezier(0.16, 1.0, 0.3, 1.0);
}}

.options-menu-row.hovered,
.context-menu-row:hover {{
    color: {over_primary};
}}

.options-menu-row:disabled,
.context-menu-row:disabled {{
    opacity: 0.45;
}}

.options-menu-icon,
.context-menu-icon {{
    font-family: 'Phosphor-Bold', sans-serif;
    font-size: 14px;
    font-weight: 700;
}}

.options-menu-label,
.context-menu-label {{
    font-family: '{font}', sans-serif;
    font-size: {font_size}px;
    font-weight: 700;
}}

.options-menu-sep,
.context-menu-sep {{
    background-color: {surface};
    min-height: 2px;
    margin: 4px 0px;
}}

"#,
        background = ctx.background,
        surface_bright = ctx.surface_bright,
        radius_0 = ctx.radius_0,
        radius_m6 = ctx.radius_m6,
        over_background = ctx.over_background,
        motion_half = ctx.motion_half,
        over_primary = ctx.over_primary,
        font = ctx.font,
        font_size = ctx.font_size,
        surface = ctx.surface,
    )
}
