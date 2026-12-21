//! Secciones CSS — CompactPlayer, La Gota (notch orgánico), Animated Dock y LayoutSelector.
//! que usa, tomados de `CssCtx`.

use super::CssCtx;

pub(super) fn sec_23_compactplayer_qml_167(ctx: &CssCtx) -> String {
    format!(
        r#"/* CompactPlayer.qml:167-171 — StyledRect "common": border width 0,
   radius Styling.radius(-4) = roundness - 4 (12 at default roundness 16).
   No own capsule: the blurred wallpaper fills the pill. */
.notch-title-pill {{
    background-color: transparent;
    border: none;
    border-radius: 12px;
    padding: 0px;
}}

.notch-status-icon {{
    font-family: 'Phosphor-Bold', sans-serif;
    font-size: 13px;
    color: {primary};
    padding: 0px 2px;
}}

.notch-bell-plain,
.notch-bell-plain label {{
    font-family: 'Phosphor-Bold', sans-serif;
    font-size: 14px;
    color: {tertiary};
    background: transparent;
    border: none;
    padding: 0px 4px;
}}

.notch-bell-plain label {{
    padding: 0px;
}}

.layout-btn {{
    background-color: {surface};
    border: 1px solid {outline_variant};
    border-radius: 18px;
    min-width: 36px;
    min-height: 36px;
    padding: 0px;
    color: {primary};
}}

.layout-icon {{
    font-size: 16px;
    color: {primary};
}}

.layout-btn:hover {{
    border-color: {primary};
    background-color: {surface_container_high};
}}

.tray-pill {{
    padding: 0px 10px;
}}

.tray-icon {{
    font-size: 14px;
    margin: 0px 4px;
    color: {secondary};
}}

.tray-dot-red {{
    font-size: 16px;
    color: {error};
    margin-left: -2px;
    margin-right: 2px;
}}

.tray-icon.chev-icon {{
    font-size: 11px;
    color: {tertiary};
}}

.clock-pill {{
    font-weight: 600;
    font-size: 13px;
    color: {over_surface};
    padding: 0px 14px;
}}

.power-btn {{
    color: {primary};
    font-size: 17px;
}}

"#,
        primary = ctx.primary,
        tertiary = ctx.tertiary,
        surface = ctx.surface,
        outline_variant = ctx.outline_variant,
        surface_container_high = ctx.surface_container_high,
        secondary = ctx.secondary,
        error = ctx.error,
        over_surface = ctx.over_surface,
    )
}

/// Plantilla CSS (línea 2751-2765): `/* La Gota (Organic Concave Top Notch) */`
pub(super) fn sec_24_la_gota_organic(ctx: &CssCtx) -> String {
    format!(
        r#"/* La Gota (Organic Concave Top Notch) */
.notch-gota-content {{
    padding: 0px;
}}

.notch-avatar-badge {{
    background-color: {primary_container};
    border: 1px solid {primary};
    border-radius: 999px;
    min-width: 28px;
    min-height: 28px;
    color: {over_surface};
    font-size: 14px;
}}

"#,
        primary_container = ctx.primary_container,
        primary = ctx.primary,
        over_surface = ctx.over_surface,
    )
}

pub(super) fn sec_25_compactplayer_qml_185(ctx: &CssCtx) -> String {
    format!(
        r#"/* CompactPlayer.qml:185-189 — Styling.fontSize(0)=14, bold, Colors.overBackground. */
.notch-title {{
    font-size: 14px;
    font-weight: 700;
    color: {over_background};
}}

.notch-sub {{
    font-size: 10px;
    color: {over_surface_variant};
}}

.notch-bell-btn {{
    background-color: {surface_container};
    border: 1px solid {outline_variant};
    border-radius: 999px;
    min-width: 28px;
    min-height: 28px;
    color: {tertiary};
    font-family: 'Phosphor-Bold', sans-serif;
    font-size: 13px;
    transition: all {motion_short}ms cubic-bezier(0.2, 0.0, 0.0, 1.0);
}}

.notch-bell-btn label {{
    font-family: 'Phosphor-Bold', sans-serif;
    font-size: 13px;
    color: inherit;
}}

.notch-bell-btn:hover {{
    border-color: {primary};
    background-color: {primary_container};
    color: {over_surface};
}}

.notch-media-drawer {{
    background-color: {surface_container_low};
    border: 1px solid {outline_variant};
    border-radius: 14px;
    padding: 6px 12px;
    margin: 2px 24px 8px 24px;
}}

"#,
        over_background = ctx.over_background,
        over_surface_variant = ctx.over_surface_variant,
        surface_container = ctx.surface_container,
        outline_variant = ctx.outline_variant,
        tertiary = ctx.tertiary,
        motion_short = ctx.motion_short,
        primary = ctx.primary,
        primary_container = ctx.primary_container,
        over_surface = ctx.over_surface,
        surface_container_low = ctx.surface_container_low,
    )
}

/// Plantilla CSS (línea 2810-2968): `/* Animated Dock */`
pub(super) fn sec_26_animated_dock(ctx: &CssCtx) -> String {
    format!(
        r#"/* Animated Dock */
.dock-container {{
    background-color: {surface};
    border: 1px solid {outline_variant};
    border-radius: 22px;
    padding: 6px 10px;
    margin-bottom: 8px;
    box-shadow: 0 8px 24px rgba(0, 0, 0, 0.65);
}}

.dock-item {{
    border-radius: 14px;
    padding: 4px;
    margin: 0px 4px;
    transition: all {motion_short}ms cubic-bezier(0.2, 0.0, 0.0, 1.0);
}}

.dock-item.running {{
    border-bottom: 2px solid {primary};
}}

.dock-item.focused {{
    border-bottom: 2px solid {tertiary};
    background-color: {surface_container_high};
}}

.dock-app-btn {{
    border-radius: {radius_m2}px;
    padding: 0px;
    margin: 0px;
    background-color: transparent;
    transition: opacity {motion_half}ms linear, background-color {motion_half}ms linear;
}}

.dock-app-btn:hover {{
    background-color: {surface_container_highest};
    opacity: 0.7;
}}

.dock-app-btn:active {{
    background-color: {surface_container_highest};
    opacity: 1.0;
}}

.dock-dot {{
    border-radius: 2px;
    background-color: {over_background_dot};
    transition: background-color {motion_half}ms linear;
}}

.dock-dot.active {{
    background-color: {primary};
}}

.dock-ctrl-btn {{
    border-radius: {radius_m2}px;
    padding: 0px;
    margin: 0px;
    min-width: 32px;
    min-height: 32px;
    background-color: transparent;
    transition: background-color {motion_third}ms linear;
}}

.dock-ctrl-btn:hover {{
    background-color: {surface_container_highest};
}}

.dock-ctrl-btn.pinned,
.dock-ctrl-btn.pinned:hover {{
    background-color: {primary};
}}

.dock-overview-icon {{
    font-family: 'Phosphor-Bold', sans-serif;
    font-size: 18px;
    color: {over_background};
}}

.battery-details-card {{
    background-color: {surface};
    border-radius: {radius_0}px;
    padding: 8px 12px;
    min-height: 44px;
}}

.battery-details-title {{
    font-family: '{font}', sans-serif;
    font-size: {font_size}px;
    font-weight: 700;
    color: {over_background};
}}

.battery-details-sub {{
    font-family: '{font}', sans-serif;
    font-size: {font_size_m1}px;
    color: {over_background};
    opacity: 0.8;
}}

.battery-details-pct {{
    font-family: '{font}', sans-serif;
    font-size: {font_size_p2}px;
    font-weight: 700;
    opacity: 0.8;
}}

.battery-profile-btn {{
    min-width: 80px;
    min-height: 36px;
    border-radius: {radius_0}px;
    background-color: {surface};
    color: {over_background};
    font-family: 'Phosphor-Bold', sans-serif;
    font-size: 18px;
    transition: background-color {motion_half}ms ease-out, border-radius {motion_half}ms ease-out;
}}

.battery-profile-btn label {{
    font-family: 'Phosphor-Bold', sans-serif;
    font-size: 18px;
    color: {over_background};
}}

.battery-profile-btn:hover {{
    /* `BatteryIndicator.qml:300` hover variant "focus" → `Config.theme.srFocus`
       (Styling.qml:52-53): resolved srFocus gradient stop, not a fixed token. */
    background: {sr_focus_bg};
}}

.battery-profile-btn.selected {{
    background-color: {primary};
    color: {over_primary};
    border-radius: {radius_0_half}px;
}}

.battery-profile-btn.selected label {{
    color: {over_primary};
}}

.battery-profile-btn.selected.first {{
    border-top-left-radius: {radius_0}px;
    border-bottom-left-radius: {radius_0}px;
}}

.battery-profile-btn.selected.last {{
    border-top-right-radius: {radius_0}px;
    border-bottom-right-radius: {radius_0}px;
}}

.layout-popup-btn {{
    min-height: 36px;
    padding: 0px;
    border-radius: {radius_0}px;
    background: {sr_internal_bg};
    border: {sr_internal_border_w}px solid {sr_internal_border};
    color: {over_background};
    transition: background {motion_half}ms ease-out, border-radius {motion_half}ms ease-out;
}}

"#,
        sr_internal_bg = ctx.sr_internal_bg,
        sr_internal_border = ctx.sr_internal_border,
        sr_internal_border_w = ctx.sr_internal_border_w,
        surface = ctx.surface,
        outline_variant = ctx.outline_variant,
        motion_short = ctx.motion_short,
        primary = ctx.primary,
        tertiary = ctx.tertiary,
        surface_container_high = ctx.surface_container_high,
        radius_m2 = ctx.radius_m2,
        motion_half = ctx.motion_half,
        surface_container_highest = ctx.surface_container_highest,
        over_background_dot = ctx.over_background_dot,
        motion_third = ctx.motion_third,
        over_background = ctx.over_background,
        radius_0 = ctx.radius_0,
        font = ctx.font,
        font_size = ctx.font_size,
        font_size_m1 = ctx.font_size_m1,
        font_size_p2 = ctx.font_size_p2,
        sr_focus_bg = ctx.sr_focus_bg,
        over_primary = ctx.over_primary,
        radius_0_half = ctx.radius_0_half,
    )
}

pub(super) fn sec_27_layoutselectorbutton_qml_153(ctx: &CssCtx) -> String {
    format!(
        r#"/* `LayoutSelectorButton.qml:153`: hover variant is "focus" (srFocus), not
   surface_container_highest. */
.layout-popup-btn:hover {{
    background: {sr_focus_bg};
    color: {sr_focus_fg};
}}

.layout-popup-btn.selected {{
    background: {sr_primary_bg};
    color: {sr_primary_fg};
    border-radius: {radius_0_half}px;
}}

.layout-popup-btn.selected label,
.layout-popup-btn.selected .layout-popup-icon,
.layout-popup-btn.selected .layout-popup-label {{
    color: {sr_primary_fg};
}}

.layout-popup-btn.selected.first {{
    border-top-left-radius: {radius_0}px;
    border-top-right-radius: {radius_0}px;
}}

.layout-popup-btn.selected.last {{
    border-bottom-left-radius: {radius_0}px;
    border-bottom-right-radius: {radius_0}px;
}}

.layout-popup-icon {{
    font-family: 'Phosphor-Bold', sans-serif;
    font-size: 14px;
    color: {over_background};
}}

.layout-popup-label {{
    font-family: '{font}', sans-serif;
    font-size: {font_size}px;
    font-weight: 700;
    color: {over_background};
}}

"#,
        sr_focus_bg = ctx.sr_focus_bg,
        sr_focus_fg = ctx.sr_focus_fg,
        sr_primary_bg = ctx.sr_primary_bg,
        sr_primary_fg = ctx.sr_primary_fg,
        over_background = ctx.over_background,
        radius_0_half = ctx.radius_0_half,
        radius_0 = ctx.radius_0,
        font = ctx.font,
        font_size = ctx.font_size,
    )
}
