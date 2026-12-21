//! Secciones CSS — Sliders, superficies de desktop, DesktopIcon y NotchNotificationView.
//! que usa, tomados de `CssCtx`.

use super::CssCtx;

/// Plantilla CSS (línea 3776-3782): `/* Sliders */`
pub(super) fn sec_56_sliders(ctx: &CssCtx) -> String {
    format!(
        r#"/* Sliders */
scale trough {{
    background-color: {surface_container_highest};
    border-radius: 6px;
    min-height: 6px;
}}

"#,
        surface_container_highest = ctx.surface_container_highest,
    )
}

pub(super) fn sec_57_desktop_notification_popup(ctx: &CssCtx) -> String {
    format!(
        r#"/* Desktop & notification popup surfaces (`Desktop.qml`, `NotificationPopup.qml` 1:1) */
window.desktop-surface,
window.notif-popup-surface {{
    background-color: transparent;
}}

.desktop-loading-card {{
    background-color: rgba(0, 0, 0, 0.7);
    border-radius: {radius_0}px;
}}

.desktop-loading-text {{
    color: #ffffff;
    font-family: "{font}";
    font-size: {font_size}px;
}}

.desktop-drop-cell {{
    background-color: transparent;
    border: 2px solid {sr_overprimary};
    border-radius: {radius_0_half}px;
}}

"#,
        radius_0 = ctx.radius_0,
        font = ctx.font,
        font_size = ctx.font_size,
        sr_overprimary = ctx.sr_overprimary,
        radius_0_half = ctx.radius_0_half,
    )
}

pub(super) fn sec_58_desktopicon_ui_modules(ctx: &CssCtx) -> String {
    format!(
        r#"/* DesktopIcon (`ui/modules/desktop/DesktopIcon.qml` 1:1) */
.desktop-tile-bg {{
    background: {sr_overprimary};
    border-radius: {radius_0}px;
    opacity: 0.0;
    transition: opacity {motion_half}ms cubic-bezier(0.22, 1, 0.36, 1);
}}

.desktop-tile-bg.hovered {{
    opacity: 0.25;
}}

.desktop-tile-icon {{
    -gtk-icon-shadow: {sh_x}px {sh_y}px {theme_shadow_blur_px}px {theme_shadow_rgba};
}}

.desktop-tile-label {{
    font-family: "{font}";
    font-size: {font_size}px;
    font-weight: 700;
    text-shadow: {sh_x}px {sh_y}px {theme_shadow_blur_px}px {theme_shadow_rgba};
}}

.desktop-icon-fallback {{
    background-color: transparent;
    border: 1px solid {outline};
    border-radius: 4px;
}}

"#,
        sr_overprimary = ctx.sr_overprimary,
        radius_0 = ctx.radius_0,
        motion_half = ctx.motion_half,
        sh_x = ctx.sh_x,
        sh_y = ctx.sh_y,
        theme_shadow_blur_px = ctx.theme_shadow_blur_px,
        theme_shadow_rgba = ctx.theme_shadow_rgba,
        font = ctx.font,
        font_size = ctx.font_size,
        outline = ctx.outline,
    )
}

pub(super) fn sec_59_notchnotificationview_ui_modules(ctx: &CssCtx) -> String {
    format!(
        r#"/* NotchNotificationView (`ui/modules/notch/NotchNotificationView.qml` 1:1) */
.notch-notif-popup-content {{
    padding: 4px 8px;
}}

.notch-notif-summary {{
    font-family: "{font}";
    font-size: {font_size}px;
    font-weight: 700;
    color: {sr_overprimary};
}}

.notch-notif-summary.critical {{
    color: #FF6B08;
}}

.notch-notif-summary.critical-hover {{
    color: #FF6B08;
    text-decoration-line: underline;
}}

.notch-notif-meta {{
    font-family: "{font}";
    font-size: {font_size}px;
    font-weight: 700;
    color: {outline};
}}

.notch-notif-meta.critical {{
    color: #FF6B08;
}}

.notch-notif-body {{
    font-family: "{font}";
    font-size: {font_size}px;
    font-weight: 400;
    color: {over_background};
}}

.notch-notif-body.critical {{
    font-weight: 700;
    color: #FF6B08;
}}

.notch-notif-dismiss {{
    min-width: 24px;
    min-height: 24px;
    padding: 0;
    border-radius: {radius_p4}px;
    background: {sr_common_bg};
    color: {error};
    font-family: "Phosphor-Bold";
    font-size: 16px;
    transition: background-color {motion_full}ms ease, color {motion_full}ms ease;
}}

.notch-notif-dismiss:hover {{
    background: {sr_focus_bg};
    color: {error};
}}

.notch-notif-dismiss:active {{
    background: {sr_error_bg};
    color: {over_error};
}}

.notch-notif-dismiss.critical {{
    background-color: #FF0028;
    color: {shadow_hex};
}}

.notch-notif-dismiss.critical:hover {{
    background-color: #FF4C68;
    color: {shadow_hex};
}}

.notch-notif-dismiss.critical:active {{
    background-color: #FF0028;
    color: {shadow_hex};
}}

.notch-notif-action {{
    min-height: 32px;
    padding: 0 10px;
    border-radius: {radius_p4}px;
    background: {sr_common_bg};
    font-family: "{font}";
    font-size: {font_size}px;
    font-weight: 700;
    color: {sr_common_fg};
    transition: background-color {motion_full}ms ease, color {motion_full}ms ease;
}}

.notch-notif-action:hover {{
    background: {sr_focus_bg};
    color: {sr_focus_fg};
}}

.notch-notif-action:active {{
    background: {sr_primary_bg};
    color: {sr_primary_fg};
}}

.notch-notif-action.critical {{
    background-color: #FF0028;
    color: {shadow_hex};
}}

.notch-notif-action.critical:hover {{
    background-color: #FF4C68;
    color: {shadow_hex};
}}

.notch-notif-action.critical:active {{
    background-color: #FF0028;
    color: {shadow_hex};
}}

.notif-destroying {{
    transform: scale(0.8);
    transition: transform {motion_full}ms cubic-bezier(0.25, 0.46, 0.45, 0.94);
}}

.notif-app-icon {{
    border-radius: 9999px;
}}

.notif-app-icon.r4,
.notif-app-icon-fallback.r4 {{
    border-radius: {radius_p4}px;
}}

.notif-app-icon-fallback {{
    background: {sr_common_bg};
    border-radius: 9999px;
}}

.notif-delegate-app-name {{
    font-family: "{font}";
    font-size: {font_size_m2}px;
    font-weight: 700;
    color: {over_background};
    opacity: 0.82;
}}

.notif-delegate-app-name.critical {{
    color: #FF6B08;
}}

.notif-group-bg {{
    background: {sr_internal_bg};
    border: {sr_internal_border_w}px solid {sr_internal_border};
    border-radius: {radius_0}px;
    padding: 8px;
    transition: opacity 220ms cubic-bezier(0.33, 1, 0.68, 1), transform 220ms cubic-bezier(0.33, 1, 0.68, 1);
}}

.notif-group-bg.dismissing {{
    opacity: 0;
    transform: translateX(48px);
}}

.notif-group-bg.compact {{
    min-height: 56px;
}}

.notif-group-header-icon {{
    font-family: 'Phosphor-Bold', sans-serif;
    font-size: 16px;
    color: {over_background};
}}

.notif-group-header-icon.multi {{
    color: {over_background};
    opacity: 0.82;
}}

.notif-group-app-name {{
    font-family: "{font}";
    font-size: {font_size}px;
    font-weight: 700;
    color: {over_background};
}}

.notif-group-app-name.multi {{
    color: {over_background};
    opacity: 0.82;
}}

.notif-group-time {{
    font-family: "{font}";
    font-size: {font_size}px;
    color: {over_background};
    margin-right: 10px;
}}

.notif-group-expand-btn {{
    min-height: 24px;
    padding: 0 6px;
    border-radius: {radius_0}px;
    background: {sr_common_bg};
    color: {sr_common_fg};
    transition: background-color {motion_full}ms ease, color {motion_full}ms ease;
}}

.notif-group-expand-btn:hover {{
    background: {sr_focus_bg};
    color: {sr_focus_fg};
}}

.notif-group-expand-btn.expanded {{
    background: {sr_primary_bg};
    color: {sr_primary_fg};
}}

.notif-group-expand-btn.expanded:hover {{
    background: {sr_primary_focus_bg};
    color: {sr_primary_focus_fg};
}}

.notif-group-expand-count {{
    font-family: "{font}";
    font-size: {font_size}px;
    font-weight: 700;
    color: inherit;
}}

.notif-group-expand-caret {{
    font-family: 'Phosphor-Bold', sans-serif;
    font-size: {font_size}px;
    color: inherit;
}}

.notif-app-icon-fallback.critical {{
    background-color: {shadow_hex};
    border: 2px solid #FF0028;
}}

.notif-app-icon-glyph {{
    font-family: 'Phosphor-Bold', sans-serif;
    color: {sr_common_fg};
}}

.notif-app-icon-glyph.critical {{
    color: #FF6B08;
}}

.notif-history-pane {{
    background: {sr_pane_bg};
    border: {sr_pane_border_w}px solid {sr_pane_border};
    border-radius: {radius_p4}px;
    padding: 4px;
}}

.notif-history-title {{
    background: {sr_internal_bg};
    border: {sr_internal_border_w}px solid {sr_internal_border};
    border-radius: {radius_0}px;
    min-height: 32px;
    padding: 0 8px;
}}

.notif-history-title-label {{
    font-family: "{font}";
    font-size: {font_size}px;
    font-weight: 700;
    color: {over_background};
}}

.notif-history-dnd,
.notif-history-clear {{
    background: {sr_internal_bg};
    border: {sr_internal_border_w}px solid {sr_internal_border};
    border-radius: {radius_0}px;
    min-width: 32px;
    min-height: 32px;
    padding: 0;
    font-family: 'Phosphor-Bold', sans-serif;
    font-size: 18px;
}}

.notif-history-dnd {{
    color: {over_background};
}}

.notif-history-dnd label,
.notif-history-clear label {{
    font-family: 'Phosphor-Bold', sans-serif;
    font-size: 18px;
    color: inherit;
}}

.notif-history-dnd:hover,
.notif-history-clear:hover {{
    background: {sr_focus_bg};
    color: {sr_focus_fg};
}}

.notif-history-dnd.silent {{
    background: {sr_primary_bg};
    color: {sr_primary_fg};
    border-radius: {radius_m4}px;
}}

.notif-history-clear {{
    color: {sr_overerror};
}}

.notif-history-clear:active {{
    background: {sr_error_bg};
    color: {sr_error_fg};
}}

.notif-history-clip {{
    border-radius: {radius_0}px;
    background: transparent;
}}

scale highlight {{
    background: {sr_primary_bg};
    border-radius: 6px;
    min-height: 6px;
}}

scale slider {{
    background: {sr_secondary_bg};
    border-radius: 50%;
    min-width: 14px;
    min-height: 14px;
}}
"#,
        font = ctx.font,
        font_size = ctx.font_size,
        sr_overprimary = ctx.sr_overprimary,
        outline = ctx.outline,
        over_background = ctx.over_background,
        radius_p4 = ctx.radius_p4,
        sr_common_bg = ctx.sr_common_bg,
        error = ctx.error,
        motion_full = ctx.motion_full,
        sr_focus_bg = ctx.sr_focus_bg,
        sr_error_bg = ctx.sr_error_bg,
        over_error = ctx.over_error,
        shadow_hex = ctx.shadow_hex,
        sr_common_fg = ctx.sr_common_fg,
        sr_focus_fg = ctx.sr_focus_fg,
        sr_primary_bg = ctx.sr_primary_bg,
        sr_primary_fg = ctx.sr_primary_fg,
        font_size_m2 = ctx.font_size_m2,
        sr_internal_bg = ctx.sr_internal_bg,
        sr_internal_border_w = ctx.sr_internal_border_w,
        sr_internal_border = ctx.sr_internal_border,
        radius_0 = ctx.radius_0,
        sr_primary_focus_bg = ctx.sr_primary_focus_bg,
        sr_primary_focus_fg = ctx.sr_primary_focus_fg,
        sr_pane_bg = ctx.sr_pane_bg,
        sr_pane_border_w = ctx.sr_pane_border_w,
        sr_pane_border = ctx.sr_pane_border,
        radius_m4 = ctx.radius_m4,
        sr_overerror = ctx.sr_overerror,
        sr_error_fg = ctx.sr_error_fg,
        sr_secondary_bg = ctx.sr_secondary_bg,
    )
}
