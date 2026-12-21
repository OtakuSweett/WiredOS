//! que usa, tomados de `CssCtx`.

use super::CssCtx;

pub(super) fn sec_06_clipboardtab_qml_port(ctx: &CssCtx) -> String {
    format!(
        r#"/* --- ClipboardTab.qml port (launcher tab 1, surfaces/clipboard_tab.rs) ---
   Dynamic label colors follow the codebase convention: state-driven CSS
   classes (theme variables), never per-widget providers. */
.clip-search-entry {{
    font-family: '{font}', sans-serif;
    font-size: {font_size}px;
    color: {over_background};
    background: transparent;
    border: none;
    box-shadow: none;
}}

.clip-search-entry text {{
    color: {over_background};
}}

.clip-search-entry text placeholder {{
    color: {outline};
}}

.clip-search-glyph {{
    font-family: 'Phosphor-Bold', sans-serif;
    font-size: 18px;
    color: {sr_primary_fg};
}}

.clip-clear-label {{
    font-family: '{font}', sans-serif;
    font-size: {font_size}px;
    font-weight: 700;
    color: {over_error};
}}

.clip-clear-icon-normal {{
    color: {sr_overprimary};
}}

.clip-clear-icon-confirm {{
    color: {sr_error_fg};
}}

"#,
        font = ctx.font,
        font_size = ctx.font_size,
        over_background = ctx.over_background,
        outline = ctx.outline,
        sr_primary_fg = ctx.sr_primary_fg,
        over_error = ctx.over_error,
        sr_overprimary = ctx.sr_overprimary,
        sr_error_fg = ctx.sr_error_fg,
    )
}

/// Plantilla CSS (línea 1775-1799): `/* Phosphor glyph sizes (icon slots across the tab). */`
#[allow(clippy::useless_format)] // Fragmento sin `{placeholders}`: el `format!` sólo procesa los escapes `{{`/`}}` de las llaves CSS; output byte-idéntico al monolito.
pub(super) fn sec_07_phosphor_glyph_sizes(_ctx: &CssCtx) -> String {
    format!(
        r#"/* Phosphor glyph sizes (icon slots across the tab). */
.clip-glyph {{
    font-family: 'Phosphor-Bold', sans-serif;
}}

.clip-glyph-8 {{
    font-size: 8px;
}}

.clip-glyph-14 {{
    font-size: 14px;
}}

.clip-glyph-16 {{
    font-size: 16px;
}}

.clip-glyph-20 {{
    font-size: 20px;
}}

.clip-glyph-48 {{
    font-size: 48px;
}}

"#,
    )
}

/// Plantilla CSS (línea 1800-1876): `/* Icon-slot colors = StyledRect variant item colors per row state. */`
pub(super) fn sec_08_icon_slot_colors(ctx: &CssCtx) -> String {
    format!(
        r#"/* Icon-slot colors = StyledRect variant item colors per row state. */
.clip-glyph-common {{
    color: {sr_common_fg};
}}

.clip-glyph-primary {{
    color: {sr_primary_fg};
}}

.clip-glyph-overprimary {{
    color: {sr_overprimary};
}}

.clip-glyph-oversecondary {{
    color: {sr_oversecondary};
}}

.clip-glyph-overerror {{
    color: {sr_overerror};
}}

.clip-glyph-error {{
    color: {sr_error_fg};
}}

.clip-pin-badge {{
    background: {sr_overprimary};
    border-radius: 7px;
}}

.clip-pin-glyph {{
    color: {over_primary};
}}

.clip-row-title {{
    font-family: '{font}', sans-serif;
    font-size: {font_size}px;
    font-weight: 700;
}}

.clip-title-normal {{
    color: {over_surface};
}}

.clip-title-error {{
    color: {sr_error_fg};
}}

.clip-title-pane {{
    color: {sr_pane_fg};
}}

.clip-title-primary {{
    color: {sr_primary_fg};
}}

.clip-row-time {{
    font-family: '{font}', sans-serif;
    font-size: {font_size_special}px;
}}

.clip-time-normal {{
    color: {outline};
}}

.clip-time-error {{
    color: {over_error};
}}

.clip-time-expanded {{
    color: {over_background};
}}

.clip-time-primary {{
    color: {sr_primary_fg};
}}

"#,
        sr_common_fg = ctx.sr_common_fg,
        sr_primary_fg = ctx.sr_primary_fg,
        sr_overprimary = ctx.sr_overprimary,
        sr_oversecondary = ctx.sr_oversecondary,
        sr_overerror = ctx.sr_overerror,
        sr_error_fg = ctx.sr_error_fg,
        over_primary = ctx.over_primary,
        font = ctx.font,
        font_size = ctx.font_size,
        over_surface = ctx.over_surface,
        sr_pane_fg = ctx.sr_pane_fg,
        font_size_special = ctx.font_size_special,
        outline = ctx.outline,
        over_error = ctx.over_error,
        over_background = ctx.over_background,
    )
}

/// Plantilla CSS (línea 1877-1924): `/* Expanded options list rows. */`
pub(super) fn sec_09_expanded_options_list(ctx: &CssCtx) -> String {
    format!(
        r#"/* Expanded options list rows. */
.clip-opt-row {{
    border-radius: {radius_0}px;
}}

.clip-opt-row.hl-primary {{
    background: {sr_primary_bg};
}}

.clip-opt-row.hl-secondary {{
    background: {sr_secondary_bg};
}}

.clip-opt-row.hl-error {{
    background-color: {error};
}}

.clip-opt-icon {{
    font-family: 'Phosphor-Bold', sans-serif;
    font-size: 14px;
    font-weight: 700;
}}

.clip-opt-label {{
    font-family: '{font}', sans-serif;
    font-size: {font_size}px;
}}

.clip-opt-label-current {{
    font-weight: 700;
}}

.clip-opt-primary {{
    color: {sr_primary_fg};
}}

.clip-opt-secondary {{
    color: {sr_secondary_fg};
}}

.clip-opt-error {{
    color: {sr_error_fg};
}}

.clip-opt-normal {{
    color: {over_surface};
}}

"#,
        radius_0 = ctx.radius_0,
        sr_primary_bg = ctx.sr_primary_bg,
        sr_secondary_bg = ctx.sr_secondary_bg,
        error = ctx.error,
        font = ctx.font,
        font_size = ctx.font_size,
        sr_primary_fg = ctx.sr_primary_fg,
        sr_secondary_fg = ctx.sr_secondary_fg,
        sr_error_fg = ctx.sr_error_fg,
        over_surface = ctx.over_surface,
    )
}

/// Plantilla CSS (línea 1925-2099): `/* Delete/alias mode action buttons (32x32, radius 6; active highlight uses`
pub(super) fn sec_10_delete_alias_mode(ctx: &CssCtx) -> String {
    format!(
        r#"/* Delete/alias mode action buttons (32x32, radius 6; active highlight uses
   the sliding overerror/secondary variant). */
.clip-mode-btn {{
    background: transparent;
    border-radius: 6px;
}}

.clip-mode-btn-active {{
    background: {sr_overerror};
    border-radius: {radius_m4}px;
}}

.clip-mode-btn-active.secondary {{
    background: {sr_secondary_bg};
}}

.clip-btn-error {{
    color: {over_error};
}}

.clip-btn-error-hl {{
    color: {over_error_container};
}}

.clip-btn-secondary {{
    color: {over_secondary};
}}

.clip-btn-secondary-hl {{
    color: {over_secondary_container};
}}

.clip-alias-entry {{
    font-family: '{font}', sans-serif;
    font-size: {font_size}px;
    font-weight: 700;
    color: {over_secondary};
    background: transparent;
    border: none;
    box-shadow: none;
}}

.clip-file-card {{
    background-color: {surface_bright};
    border-radius: {radius_p4}px;
}}

.clip-preview-text {{
    font-family: '{font}', sans-serif;
    font-size: {font_size}px;
    color: {over_background};
}}

.clip-preview-code {{
    font-family: monospace;
    font-size: {font_size_m2}px;
    color: {over_background};
}}

.clip-link-card {{
    background-color: {surface};
    border-radius: {radius_p4}px;
}}

.clip-link-accent {{
    background: {sr_overprimary};
    border-radius: 4px;
}}

.clip-link-site {{
    font-family: '{font}', sans-serif;
    font-size: {font_size_special}px;
    color: {outline};
}}

.clip-link-title {{
    font-family: '{font}', sans-serif;
    font-size: {font_size}px;
    font-weight: 700;
    color: {over_background};
}}

.clip-link-desc {{
    font-family: '{font}', sans-serif;
    font-size: {font_size_m2}px;
    color: {outline};
}}

.clip-link-url {{
    font-family: '{font}', sans-serif;
    font-size: {font_size_m2}px;
    color: {primary};
}}

.clip-meta-label {{
    font-family: '{font}', sans-serif;
    font-size: {font_size_special}px;
    color: {outline};
}}

.clip-meta-value {{
    font-family: '{font}', sans-serif;
    font-size: {font_size}px;
    color: {over_background};
}}

.clip-open-glyph-normal {{
    color: {over_background};
}}

.clip-open-glyph-hover {{
    color: {sr_overprimary};
}}

.clip-vsep {{
    background-color: {over_background};
    opacity: 0.1;
}}

.clip-hsep {{
    background-color: {over_background};
    opacity: 0.1;
}}

.clip-empty-title {{
    font-family: '{font}', sans-serif;
    font-size: {font_size}px;
    font-weight: 700;
    color: {over_background};
}}

.clip-empty-sub {{
    font-family: '{font}', sans-serif;
    font-size: {font_size_special}px;
    color: {outline};
}}

.clip-empty-glyph {{
    color: {surface_bright};
}}

.clip-cactus {{
    color: {surface_bright};
}}


.emoji-glyph-20 {{
    font-size: 20px;
}}

.emoji-recent-cell {{
    min-width: 56px;
    min-height: 48px;
    border-radius: {radius_p4}px;
    background-color: transparent;
}}

.emoji-recent-cell.selected {{
    background-color: {primary};
}}

.emoji-recent-cell.selected .emoji-glyph-24 {{
    color: {over_primary};
}}

.presets-popup {{
    background-color: transparent;
    border-radius: {radius_p20}px;
    padding: 0px;
    /* `PresetsPopup.qml:133-135`: presetsBackground StyledRect "bg" carries
       `layer.effect: Shadow {{}}` → theme-driven shadow (same params as
       `.theme-shadow`; the previous hardcoded 0 12px 36px matched no theme). */
    box-shadow: {sh_x}px {sh_y}px {theme_shadow_blur_px}px {theme_shadow_rgba};
}}
.presets-search-box {{
    background-color: transparent;
    border: none;
    box-shadow: none;
}}

"#,
        sr_overerror = ctx.sr_overerror,
        radius_m4 = ctx.radius_m4,
        sr_secondary_bg = ctx.sr_secondary_bg,
        over_error = ctx.over_error,
        over_error_container = ctx.over_error_container,
        over_secondary = ctx.over_secondary,
        over_secondary_container = ctx.over_secondary_container,
        font = ctx.font,
        font_size = ctx.font_size,
        surface_bright = ctx.surface_bright,
        radius_p4 = ctx.radius_p4,
        over_background = ctx.over_background,
        font_size_m2 = ctx.font_size_m2,
        surface = ctx.surface,
        sr_overprimary = ctx.sr_overprimary,
        font_size_special = ctx.font_size_special,
        outline = ctx.outline,
        primary = ctx.primary,
        over_primary = ctx.over_primary,
        radius_p20 = ctx.radius_p20,
        sh_x = ctx.sh_x,
        sh_y = ctx.sh_y,
        theme_shadow_blur_px = ctx.theme_shadow_blur_px,
        theme_shadow_rgba = ctx.theme_shadow_rgba,
    )
}
