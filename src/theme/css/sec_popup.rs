//! Secciones CSS — PresetsPopup (scrollbar/rename/highlight), ScreenshotOverlay y Separator.
//! que usa, tomados de `CssCtx`.

use super::CssCtx;

pub(super) fn sec_11_g7_external_scrollbar(ctx: &CssCtx) -> String {
    format!(
        r#"/* G7: external scrollbar container (PresetsPopup.qml:148-219) — 32px wide,
   bg variant, radius(0), `Shadow {{}}` layer (theme-driven, see .theme-shadow). */
.presets-sb-container {{
    background-color: transparent;
    border-radius: {radius_p0}px;
    box-shadow: {sh_x}px {sh_y}px {theme_shadow_blur_px}px {theme_shadow_rgba};
}}

.presets-row {{
    border-radius: {radius_p4}px;
    background-color: transparent;
}}

.presets-row.selected {{
    background-color: transparent;
}}

.presets-row.expanded {{
    background-color: transparent;
}}

.presets-row.delete-mode {{
    background-color: transparent;
}}

.presets-row.rename-mode {{
    background-color: transparent;
}}

.presets-row.update-mode {{
    background-color: transparent;
}}

.presets-row-title {{
    font-family: '{font}', sans-serif;
    font-size: {font_size}px;
    font-weight: 700;
    color: {over_surface};
    transition: color {motion_half}ms cubic-bezier(0.33, 1.0, 0.68, 1.0);
}}

.presets-row.create-generic .presets-row-title {{
    font-weight: 500;
}}

.presets-row.selected .presets-row-title {{
    color: {over_primary};
}}

.presets-row.expanded .presets-row-title {{
    color: {over_background};
}}

.presets-row.delete-mode .presets-row-title {{
    color: {over_error};
}}

.presets-row.rename-mode .presets-row-title {{
    color: {over_secondary};
}}

.presets-row.update-mode .presets-row-title {{
    color: {over_tertiary};
}}

.presets-row-sub {{
    font-family: '{font}', sans-serif;
    font-size: {font_size_m2}px;
    color: {outline};
    opacity: 0.7;
}}

.presets-row.selected .presets-row-sub {{
    color: {over_primary};
}}

.presets-icon-pill {{
    border-radius: {radius_m4}px;
    min-width: 32px;
    min-height: 32px;
    background-color: {surface};
}}

.presets-icon-glyph {{
    font-family: 'Phosphor-Bold', sans-serif;
    font-size: 16px;
    color: {over_background};
}}

.presets-row.is-create .presets-icon-pill {{
    background-color: {primary};
}}

.presets-row.is-create .presets-icon-glyph {{
    color: {over_primary};
}}

.presets-row.selected .presets-icon-pill {{
    background-color: {over_primary};
}}

.presets-row.selected .presets-icon-glyph {{
    color: {primary};
}}

.presets-row.delete-mode .presets-icon-pill {{
    background-color: {over_error};
}}

.presets-row.delete-mode .presets-icon-glyph {{
    color: {error};
}}

.presets-row.rename-mode .presets-icon-pill {{
    background-color: {over_secondary};
}}

.presets-row.rename-mode .presets-icon-glyph {{
    color: {secondary};
}}

.presets-row.update-mode .presets-icon-pill {{
    background-color: {over_tertiary};
}}

.presets-row.update-mode .presets-icon-glyph {{
    color: {tertiary};
}}

.presets-badge-official {{
    background-color: {surface};
    border-radius: 10px;
    min-width: 65px;
    min-height: 20px;
}}

.presets-badge-official label {{
    font-family: '{font}', sans-serif;
    font-size: 10px;
    font-weight: 700;
    color: {over_background};
}}

.presets-badge-active {{
    background-color: {primary};
    border-radius: 10px;
    min-width: 60px;
    min-height: 20px;
}}

.presets-badge-active label {{
    font-family: '{font}', sans-serif;
    font-size: 10px;
    font-weight: 700;
    color: {over_primary};
}}

.presets-row.selected .presets-badge-active {{
    background-color: {over_primary};
}}

.presets-row.selected .presets-badge-active label {{
    color: {primary};
}}

.presets-rename-entry {{
    font-family: '{font}', sans-serif;
    font-size: {font_size}px;
    font-weight: 700;
    color: {over_secondary};
    background-color: transparent;
    border: none;
    padding: 0px;
}}

"#,
        radius_p0 = ctx.radius_p0,
        sh_x = ctx.sh_x,
        sh_y = ctx.sh_y,
        theme_shadow_blur_px = ctx.theme_shadow_blur_px,
        theme_shadow_rgba = ctx.theme_shadow_rgba,
        radius_p4 = ctx.radius_p4,
        motion_half = ctx.motion_half,
        primary = ctx.primary,
        surface = ctx.surface,
        error = ctx.error,
        secondary = ctx.secondary,
        tertiary = ctx.tertiary,
        font = ctx.font,
        font_size = ctx.font_size,
        over_surface = ctx.over_surface,
        over_primary = ctx.over_primary,
        over_background = ctx.over_background,
        over_error = ctx.over_error,
        over_secondary = ctx.over_secondary,
        over_tertiary = ctx.over_tertiary,
        font_size_m2 = ctx.font_size_m2,
        outline = ctx.outline,
        radius_m4 = ctx.radius_m4,
    )
}

pub(super) fn sec_12_g16_qml_rename(ctx: &CssCtx) -> String {
    format!(
        r#"/* G16: QML rename TextField sets selectionColor: Colors.overSecondary and
   selectedTextColor: Colors.secondary (PresetsTab.qml:1248-1249). */
.presets-rename-entry selection {{
    background-color: {over_secondary};
    color: {secondary};
}}

.presets-act-btn {{
    min-width: 32px;
    min-height: 32px;
    border-radius: {radius_m4}px;
    background-color: transparent;
}}

.presets-act-glyph {{
    font-family: 'Phosphor-Bold', sans-serif;
    font-size: 14px;
}}

.presets-row.rename-mode .presets-act-glyph {{
    color: {over_secondary};
}}

"#,
        over_secondary = ctx.over_secondary,
        secondary = ctx.secondary,
        radius_m4 = ctx.radius_m4,
    )
}

/// Plantilla CSS (línea 2299-2506): `/* G13: the active highlight is the 28×28 inset layer (.presets-act-hl),`
pub(super) fn sec_13_g13_the_active(ctx: &CssCtx) -> String {
    format!(
        r#"/* G13: the active highlight is the 28×28 inset layer (.presets-act-hl),
   not the full 32×32 button (QML renameHighlight :903-933). */
.presets-row.rename-mode .presets-act-btn.active .presets-act-hl {{
    background-color: {over_secondary};
    border-radius: {radius_m4}px;
}}

.presets-row.rename-mode .presets-act-btn.active .presets-act-glyph {{
    color: {over_secondary_container};
}}

.presets-row.delete-mode .presets-act-glyph {{
    color: {over_error};
}}

.presets-row.delete-mode .presets-act-btn.active .presets-act-hl {{
    background-color: {over_error};
    border-radius: {radius_m4}px;
}}

.presets-row.delete-mode .presets-act-btn.active .presets-act-glyph {{
    color: {over_error_container};
}}

.presets-update-overlay {{
    background-color: {background};
    border-radius: 20px;
    padding: 16px;
}}

.presets-update-pill {{
    background-color: {over_tertiary};
    border-radius: {radius_m4}px;
    min-width: 32px;
    min-height: 32px;
}}

.presets-update-pill label {{
    font-family: 'Phosphor-Bold', sans-serif;
    font-size: 16px;
    color: {tertiary};
}}

.presets-update-title {{
    font-family: '{font}', sans-serif;
    font-size: {font_size_p2}px;
    font-weight: 700;
    color: {over_surface};
}}

.presets-update-sub {{
    font-family: '{font}', sans-serif;
    font-size: {font_size_m1}px;
    color: {outline};
}}

.presets-check-box {{
    min-width: 18px;
    min-height: 18px;
    border-radius: 4px;
    border: 1px solid {outline};
    background-color: {surface};
}}

.presets-check-box.checked {{
    border: none;
    background-color: {tertiary};
}}

.presets-check-glyph {{
    font-family: 'Phosphor-Bold', sans-serif;
    font-size: 12px;
    color: {over_tertiary};
}}

.presets-file-label {{
    font-family: '{font}', sans-serif;
    font-size: {font_size_m1}px;
    color: {outline};
}}

.presets-file-label.checked {{
    color: {over_surface};
}}

.presets-btn-cancel {{
    min-height: 36px;
    border-radius: 4px;
    background-color: {surface};
}}

.presets-btn-cancel label {{
    font-family: '{font}', sans-serif;
    color: {over_surface};
}}

.presets-btn-update {{
    min-height: 36px;
    border-radius: 4px;
    background-color: {tertiary};
}}

.presets-btn-update label {{
    font-family: '{font}', sans-serif;
    font-weight: 700;
    color: {over_tertiary};
}}

.presets-btn-update.disabled {{
    opacity: 0.5;
}}

.osd-card {{
    background-color: {surface_container_highest};
    border: 1px solid {outline};
    border-radius: 9999px;
    min-width: 276px;
    min-height: 52px;
    padding: 8px 18px 8px 16px;
    box-shadow: 0 10px 28px rgba(0, 0, 0, 0.36);
}}

.osd-icon {{
    font-family: '{font}', 'Phosphor-Bold', sans-serif;
    font-size: 20px;
    color: {over_surface};
}}

.osd-icon.muted {{
    color: {outline};
}}

.osd-icon.boost {{
    color: {error};
}}

.osd-title {{
    font-family: '{font}', sans-serif;
    font-size: 11px;
    font-weight: 700;
    letter-spacing: 0.04em;
    color: {over_surface};
}}

.osd-percent {{
    font-family: '{font}', sans-serif;
    font-size: 13px;
    font-weight: 800;
    color: {over_surface};
}}

.osd-percent.boost {{
    color: {error};
}}

.mirror-btn {{
    background-color: {surface};
    border-radius: 20px;
    min-width: 40px;
    min-height: 40px;
    padding: 0;
}}

.mirror-btn label {{
    font-family: 'Phosphor-Bold', sans-serif;
    font-size: 20px;
    color: {over_background};
}}

.mirror-btn-close {{
    background-color: {error};
    border-radius: 20px;
    min-width: 40px;
    min-height: 40px;
    padding: 0;
}}

.mirror-btn-close label {{
    font-family: 'Phosphor-Bold', sans-serif;
    font-size: 20px;
    color: {over_error};
}}

.qml-action-btn:active .qml-action-icon,
.qml-action-btn:active .qml-action-text {{
    color: {over_primary};
}}

tooltip.background {{
    background-color: {background};
    border: 2px solid {surface_container_highest};
    border-radius: {radius_m8}px;
    padding: 6px 10px;
}}

tooltip.background label {{
    font-family: '{font}', sans-serif;
    font-size: {font_size}px;
    font-weight: 700;
    color: {over_background};
}}

popover.control-slider-tooltip > contents {{
    background-color: {background};
    border: 2px solid {surface_container_highest};
    border-radius: {radius_m8}px;
    padding: 4px 8px;
    box-shadow: none;
}}

popover.control-slider-tooltip label {{
    font-family: '{font}', sans-serif;
    font-size: {font_size}px;
    font-weight: 700;
    color: {over_background};
}}

"#,
        over_secondary = ctx.over_secondary,
        radius_m4 = ctx.radius_m4,
        over_secondary_container = ctx.over_secondary_container,
        over_error = ctx.over_error,
        over_error_container = ctx.over_error_container,
        background = ctx.background,
        over_tertiary = ctx.over_tertiary,
        tertiary = ctx.tertiary,
        font = ctx.font,
        font_size_p2 = ctx.font_size_p2,
        over_surface = ctx.over_surface,
        font_size_m1 = ctx.font_size_m1,
        outline = ctx.outline,
        surface = ctx.surface,
        over_background = ctx.over_background,
        error = ctx.error,
        over_primary = ctx.over_primary,
        surface_container_highest = ctx.surface_container_highest,
        radius_m8 = ctx.radius_m8,
        font_size = ctx.font_size,
    )
}

pub(super) fn sec_14_screenshotoverlay_qml_96(ctx: &CssCtx) -> String {
    format!(
        r#"/* ScreenshotOverlay.qml:96-124 — ClippingRectangle radius Styling.radius(4),
   border 2px primaryFixed. */
.screenshot-preview-image {{
    border: 2px solid {primary_fixed};
    border-radius: {radius_p4}px;
}}

"#,
        primary_fixed = ctx.primary_fixed,
        radius_p4 = ctx.radius_p4,
    )
}

pub(super) fn sec_15_screenshotoverlay_qml_176(ctx: &CssCtx) -> String {
    format!(
        r#"/* ScreenshotOverlay.qml:176-196 — hover grab-hand icon: 32x32 circle,
   Colors.background, overBackground glyph, opacity 0.8 on image hover.
   QML Text carries no pixelSize (system default font); 16px is the
   documented approximation. */
.screenshot-preview-grab {{
    font-family: 'Phosphor-Bold', sans-serif;
    font-size: 16px;
    color: {over_background};
    background-color: {background};
    border-radius: 16px;
    min-width: 32px;
    min-height: 32px;
}}

.screenshot-editor-window {{
    background-color: {background};
}}

"#,
        over_background = ctx.over_background,
        background = ctx.background,
    )
}

pub(super) fn sec_16_screenshotoverlay_qml_391(ctx: &CssCtx) -> String {
    format!(
        r#"/* ScreenshotOverlay.qml:391-398/753-760 — toolbar/footer StyledRect variant
   "bg" (srBg: background, border width 0), radius Styling.radius(4),
   height 48, itemColor overBackground. */
.screenshot-editor-toolbar {{
    background-color: {background};
    border: none;
    border-radius: {radius_p4}px;
    min-height: 48px;
    padding: 0 12px;
    color: {over_background};
}}

"#,
        background = ctx.background,
        radius_p4 = ctx.radius_p4,
        over_background = ctx.over_background,
    )
}

pub(super) fn sec_17_screenshotoverlay_qml_462(ctx: &CssCtx) -> String {
    format!(
        r#"/* ScreenshotOverlay.qml:462-466 — separator Rectangle 1x24 outlineVariant. */
.screenshot-editor-sep {{
    min-width: 1px;
    min-height: 24px;
    background-color: {outline_variant};
}}

"#,
        outline_variant = ctx.outline_variant,
    )
}

pub(super) fn sec_18_screenshotoverlay_qml_266(ctx: &CssCtx) -> String {
    format!(
        r#"/* ScreenshotOverlay.qml:266-301 — ActionButton: StyledRect radius
   Styling.radius(0), variant common (surface) / hover focus (surfaceBright) /
   pressed primary (icon overPrimary). */
.screenshot-editor-tool-btn {{
    background-color: {surface};
    border: none;
    border-radius: {radius_0}px;
    min-width: 36px;
    min-height: 36px;
    padding: 0;
}}

.screenshot-editor-tool-btn:hover {{
    background-color: {surface_bright};
}}

.screenshot-editor-tool-btn:active {{
    background-color: {primary};
}}

.screenshot-editor-tool-btn:active .qml-action-icon {{
    color: {over_primary};
}}

.screenshot-editor-tool-btn.selected {{
    background-color: {primary};
}}

.screenshot-editor-tool-btn.selected .qml-action-icon {{
    color: {over_primary};
}}

"#,
        surface = ctx.surface,
        radius_0 = ctx.radius_0,
        surface_bright = ctx.surface_bright,
        primary = ctx.primary,
        over_primary = ctx.over_primary,
    )
}

pub(super) fn sec_19_screenshotoverlay_qml_245(ctx: &CssCtx) -> String {
    format!(
        r#"/* ScreenshotOverlay.qml:245-261/846-859 — trash ActionButton with
   hoverVariant "error" (srError: error bg, overError icon) and clickVariant
   "overerror" (srOverError: overError bg, error icon). */
.screenshot-editor-tool-btn.trash:hover {{
    background-color: {error};
}}

.screenshot-editor-tool-btn.trash:hover .qml-action-icon {{
    color: {over_error};
}}

.screenshot-editor-tool-btn.trash:active {{
    background-color: {over_error};
}}

.screenshot-editor-tool-btn.trash:active .qml-action-icon {{
    color: {error};
}}

.screenshot-editor-color-add {{
    background-color: transparent;
    border: 1px solid {primary_fixed};
    border-radius: 999px;
    color: {primary_fixed};
    min-width: 22px;
    min-height: 22px;
    padding: 0;
}}

"#,
        error = ctx.error,
        over_error = ctx.over_error,
        primary_fixed = ctx.primary_fixed,
    )
}

pub(super) fn sec_20_screenshotoverlay_qml_266_2(ctx: &CssCtx) -> String {
    format!(
        r#"/* ScreenshotOverlay.qml:266-301 — preview ActionButton: same state machine
   as the editor toolbar (common surface / hover focus surfaceBright /
   pressed primary). */
.screenshot-action-btn {{
    background: {sr_common_bg};
    border: none;
    border-radius: {radius_0}px;
    min-width: 36px;
    min-height: 36px;
    padding: 0;
}}

.screenshot-action-btn:hover {{
    background: {sr_focus_bg};
}}

.screenshot-action-btn:active {{
    background: {sr_primary_bg};
}}

.screenshot-action-btn:active .qml-action-icon {{
    color: {sr_primary_fg};
}}

"#,
        sr_common_bg = ctx.sr_common_bg,
        radius_0 = ctx.radius_0,
        sr_focus_bg = ctx.sr_focus_bg,
        sr_primary_bg = ctx.sr_primary_bg,
        sr_primary_fg = ctx.sr_primary_fg,
    )
}

pub(super) fn sec_21_screenshotoverlay_qml_245_2(ctx: &CssCtx) -> String {
    format!(
        r#"/* ScreenshotOverlay.qml:245-261 — trash button error states. */
.screenshot-action-btn.trash:hover {{
    background-color: {error};
}}

.screenshot-action-btn.trash:hover .qml-action-icon {{
    color: {over_error};
}}

.screenshot-action-btn.trash:active {{
    background-color: {over_error};
}}

.screenshot-action-btn.trash:active .qml-action-icon {{
    color: {error};
}}

.qml-sep {{
    background-color: {over_background_sep};
    border-radius: {radius_0}px;
}}

"#,
        error = ctx.error,
        over_error = ctx.over_error,
        over_background_sep = ctx.over_background_sep,
        radius_0 = ctx.radius_0,
    )
}

pub(super) fn sec_22_separator_qml_2x20(ctx: &CssCtx) -> String {
    format!(
        r#"/* Separator.qml: 2x20, overBackground @ 0.1, radius Styling.radius(0). */
.notch-sep {{
    min-width: 2px;
    min-height: 20px;
    background-color: {over_background_sep};
    border-radius: {radius_0}px;
}}

"#,
        over_background_sep = ctx.over_background_sep,
        radius_0 = ctx.radius_0,
    )
}
