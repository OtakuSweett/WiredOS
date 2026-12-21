//! Secciones CSS — Clock cards/panes, WeatherWidget y ClockIndicator.
//! que usa, tomados de `CssCtx`.

use super::CssCtx;

/// Plantilla CSS (línea 3002-3010): `/* Clock cards use the SAME "popup" StyledRect variant as `BarPopup``
pub(super) fn sec_28_clock_cards_use(ctx: &CssCtx) -> String {
    format!(
        r#"/* Clock cards use the SAME "popup" StyledRect variant as `BarPopup`
   (`Clock.qml:182/329/617` → `Config.theme.srPopup`): same palette as
   `.bar-popup-card`, minus the shadow (`enableShadow: false`). */
.clock-popup-card {{
    background: {sr_popup_bg};
    border: {sr_popup_border_w}px solid {sr_popup_border};
    border-radius: {radius_p8}px;
}}

"#,
        sr_popup_bg = ctx.sr_popup_bg,
        sr_popup_border_w = ctx.sr_popup_border_w,
        sr_popup_border = ctx.sr_popup_border,
        radius_p8 = ctx.radius_p8,
    )
}

pub(super) fn sec_29_clock_qml_361(ctx: &CssCtx) -> String {
    format!(
        r#"/* `Clock.qml:361/450/472`: panes use StyledRect variant "pane" →
   `Config.theme.srPane` (default surface), not surface_container_high. */
.clock-pane {{
    background: {sr_pane_bg};
    border-radius: {radius_0}px;
}}

.clock-btn-day-text {{
    font-family: '{font}', sans-serif;
    font-size: {font_size}px;
    font-weight: 700;
    color: {over_background};
}}

.clock-btn-day-text.weather {{
    font-size: 16px;
    font-weight: 400;
}}

.clock-btn-time-text {{
    font-family: '{font}', sans-serif;
    font-size: {font_size}px;
    font-weight: 700;
    color: {over_background};
}}

.clock-btn.popup-open .clock-btn-day-text,
.clock-btn.popup-open .clock-btn-time-text {{
    color: {over_primary};
}}

.clock-cal-month {{
    font-family: '{font}', sans-serif;
    font-size: {font_size}px;
    font-weight: 500;
    color: {outline};
}}

.clock-cal-dayname {{
    font-family: '{font}', sans-serif;
    font-size: {font_size}px;
    font-weight: 500;
    color: {over_background};
}}

.clock-cal-num {{
    min-width: 28px;
    min-height: 28px;
    border-radius: {radius_0}px;
    font-family: '{font}', sans-serif;
    font-size: {font_size}px;
    font-weight: 400;
    color: {over_background};
}}

.clock-cal-num.today {{
    background-color: {primary};
    color: {background};
    font-weight: 700;
}}

.clock-forecast-day {{
    font-family: '{font}', sans-serif;
    font-size: {font_size}px;
    font-weight: 500;
    color: {over_background};
}}

.clock-forecast-emoji {{
    font-size: {font_size_p4}px;
}}

.clock-forecast-max {{
    font-family: '{font}', sans-serif;
    font-size: {font_size}px;
    font-weight: 700;
    color: {over_background};
}}

.clock-forecast-min {{
    font-family: '{font}', sans-serif;
    font-size: {font_size}px;
    font-weight: 400;
    color: {outline};
}}

"#,
        sr_pane_bg = ctx.sr_pane_bg,
        radius_0 = ctx.radius_0,
        font = ctx.font,
        font_size = ctx.font_size,
        over_background = ctx.over_background,
        over_primary = ctx.over_primary,
        outline = ctx.outline,
        primary = ctx.primary,
        background = ctx.background,
        font_size_p4 = ctx.font_size_p4,
    )
}

pub(super) fn sec_30_weatherwidget_weatherwidget_qml(ctx: &CssCtx) -> String {
    format!(
        r#"/* WeatherWidget (`WeatherWidget.qml:879-920`): temperature top-left and
   description top-right — "Noto Sans" hardcoded in the QML (not the theme
   font). The alert-icon fallback carries its own `font_desc` markup. */
.ww-temp {{
    font-family: 'Noto Sans', sans-serif;
    font-size: {font_size_p10}px;
    font-weight: 700;
    color: #FFFFFF;
}}

.ww-desc {{
    font-family: 'Noto Sans', sans-serif;
    font-size: {font_size_m2}px;
    font-weight: 700;
    color: rgba(255, 255, 255, 0.85);
}}

"#,
        font_size_p10 = ctx.font_size_p10,
        font_size_m2 = ctx.font_size_m2,
    )
}

#[allow(clippy::useless_format)] // Fragmento sin `{placeholders}`: el `format!` sólo procesa los escapes `{{`/`}}` de las llaves CSS; output byte-idéntico al monolito.
pub(super) fn sec_31_weatherwidget_qml_956(_ctx: &CssCtx) -> String {
    format!(
        r#"/* `WeatherWidget.qml:956-962`: the "D" debug-toggle glyph — 10px bold
   white, centred over the 20×20 toggle circle. */
.ww-debug-d {{
    font-size: 10px;
    font-weight: 700;
    color: #FFFFFF;
}}

"#,
    )
}

pub(super) fn sec_32_clock_qml_576(ctx: &CssCtx) -> String {
    format!(
        r#"/* `Clock.qml:576`: default variant "internalbg" → `Config.theme.srInternalBg`
   (default surfaceDim), hover variant "focus" → `Config.theme.srFocus`
   (default surfaceBright) — NOT fixed surface/surface_container_highest
   tokens. `Clock.qml:589`: emoji `font.pixelSize: 14`. */
.weather-debug-btn {{
    border-radius: {radius_0}px;
    background: {sr_internal_bg};
    padding: 0px;
    min-height: 28px;
    font-size: 14px;
}}

.weather-debug-btn:hover {{
    background: {sr_focus_bg};
}}

.weather-debug-btn.selected {{
    background-color: {primary};
    border-radius: {radius_0_half}px;
}}

.weather-debug-btn.selected.tl {{
    border-top-left-radius: {radius_0}px;
}}

.weather-debug-btn.selected.tr {{
    border-top-right-radius: {radius_0}px;
}}

.weather-debug-btn.selected.bl {{
    border-bottom-left-radius: {radius_0}px;
}}

.weather-debug-btn.selected.br {{
    border-bottom-right-radius: {radius_0}px;
}}

"#,
        radius_0 = ctx.radius_0,
        sr_internal_bg = ctx.sr_internal_bg,
        sr_focus_bg = ctx.sr_focus_bg,
        primary = ctx.primary,
        radius_0_half = ctx.radius_0_half,
    )
}

pub(super) fn sec_33_clockindicator_qml_1(ctx: &CssCtx) -> String {
    format!(
        r#"/* `ClockIndicator.qml` 1:1 (`text: Icons.clock`, `Colors.overBackground`, `20px`, `Icons.font`) */
.clock-indicator {{
    font-family: 'Phosphor-Bold', sans-serif;
    font-size: 20px;
    color: {over_background};
}}

"#,
        over_background = ctx.over_background,
    )
}
