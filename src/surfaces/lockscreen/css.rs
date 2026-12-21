//! thread-local, radio de cápsula y `refresh_lock_css`.

use super::*;

thread_local! {
    static LOCK_CSS_PROVIDER: RefCell<Option<CssProvider>> = const { RefCell::new(None) };
}

pub fn lockscreen_capsule_radius(height: f64, roundness: i32) -> f64 {
    if roundness > 0 {
        (height / 2.0) * (roundness as f64 / 16.0)
    } else {
        0.0
    }
}

/// Generates the LockScreen CSS from the active `ThemePalette` and its
/// `StyledRect` variant configs (`bg`, `pane`, `primary`, `focus`, `error`).
/// Containers `.lock-capsule` and `.lock-field-wrap` stay transparent so the
/// underlying `StyledRect` Cairo layers paint multi-stop gradients, halftone /
/// dot-grid textures, outlines, shadows, and radii faithfully for every preset.
pub fn lockscreen_css_for_palette(p: &ThemePalette, roundness: i32) -> String {
    let font = WiredConfig::qml_theme_string("font", "Roboto Condensed");
    let font_size = WiredConfig::qml_theme_integer("fontSize", 14).max(8);
    let anim_ms = Motion::load().duration(1.0);
    let capsule_r = lockscreen_capsule_radius(96.0, roundness).round() as i32;
    let field_r = lockscreen_capsule_radius(48.0, roundness).round() as i32;
    let sr_bg = p.styled_rect_config("bg");
    let sr_pane = p.styled_rect_config("pane");
    let sr_primary = p.styled_rect_config("primary");
    let sr_focus = p.styled_rect_config("focus");
    let bg_fg = &sr_bg.item_color;
    let pane_fg = &sr_pane.item_color;
    let primary_css = sr_primary
        .gradient_stops
        .first()
        .map(|(c, _)| c.as_str())
        .unwrap_or(&p.primary);
    let primary_fg_css = &sr_primary.item_color;
    let focus_css = sr_focus
        .gradient_stops
        .first()
        .map(|(c, _)| c.as_str())
        .unwrap_or(&p.surface_bright);
    let focus_fg_css = &sr_focus.item_color;
    let (pf_r, pf_g, pf_b) = parse_hex_rgb(pane_fg);
    let (oe_r, oe_g, oe_b) = parse_hex_rgb(&p.over_error);
    let pane_half = format!(
        "rgba({}, {}, {}, 0.55)",
        (pf_r * 255.0).round() as u8,
        (pf_g * 255.0).round() as u8,
        (pf_b * 255.0).round() as u8,
    );
    let oe_half = format!(
        "rgba({}, {}, {}, 0.55)",
        (oe_r * 255.0).round() as u8,
        (oe_g * 255.0).round() as u8,
        (oe_b * 255.0).round() as u8,
    );
    let btn_r = field_r.min(8);

    format!(
        r#"
.lock-capsule {{
    background: transparent;
    border-radius: {capsule_r}px;
    border: none;
    box-shadow: none;
}}

.lock-field-wrap {{
    background: transparent;
    border-radius: {field_r}px;
    border: none;
    min-height: 48px;
    transition: background-color {anim_ms}ms ease-out;
}}

.lock-field-wrap.error {{
    background-color: {error};
}}

entry.lock-pass-entry {{
    background: transparent;
    border: none;
    box-shadow: none;
    font-family: '{font}', sans-serif;
    font-size: {font_size}px;
    color: {pane_fg};
    caret-color: {pane_fg};
    transition: color {anim_ms}ms ease-out;
}}

entry.lock-pass-entry text {{
    color: {pane_fg};
}}

entry.lock-pass-entry text placeholder {{
    color: {pane_half};
    opacity: 1.0;
}}

.lock-field-wrap.error entry.lock-pass-entry,
.lock-field-wrap.error entry.lock-pass-entry text {{
    color: {over_error};
    caret-color: {over_error};
}}

.lock-field-wrap.error entry.lock-pass-entry text placeholder {{
    color: {oe_half};
    opacity: 1.0;
}}

.lock-player-title {{
    font-family: '{font}', sans-serif;
    font-size: {font_size}px;
    font-weight: 700;
    color: {bg_fg};
}}

.lock-player-artist {{
    font-family: '{font}', sans-serif;
    font-size: {font_size}px;
    color: {bg_fg};
    opacity: 0.78;
}}

.lock-media-btn,
.lock-media-btn label {{
    padding: 0px 2px;
    margin: 0px;
    min-width: 22px;
    min-height: 22px;
    border-radius: {btn_r}px;
    background: transparent;
    border: none;
    color: {bg_fg};
    font-family: 'Phosphor-Bold', 'Symbols Nerd Font', 'JetBrainsMono Nerd Font', sans-serif;
    font-size: 20px;
    transition: color {anim_ms}ms ease-out, background-color {anim_ms}ms ease-out;
}}

.lock-media-btn:hover,
.lock-media-btn:hover label {{
    background-color: {focus};
    color: {focus_fg};
}}

.lock-media-btn:active,
.lock-media-btn:active label {{
    background-color: {primary};
    color: {over_primary};
}}

.lock-media-btn.dim {{
    opacity: 0.35;
}}

.lock-player-menu-row {{
    padding: 6px 10px;
    border-radius: {btn_r}px;
    background: transparent;
    color: {bg_fg};
}}

.lock-player-menu-row:hover {{
    background-color: {primary};
    color: {over_primary};
}}

.lock-player-menu-row:hover label {{
    color: {over_primary};
}}

.lock-player-menu-row:active {{
    background-color: {focus};
    color: {focus_fg};
}}

.lock-player-menu-row:active label {{
    color: {focus_fg};
}}
"#,
        bg_fg = bg_fg,
        pane_fg = pane_fg,
        pane_half = pane_half,
        primary = primary_css,
        over_primary = primary_fg_css,
        focus = focus_css,
        focus_fg = focus_fg_css,
        error = p.error,
        over_error = p.over_error,
        oe_half = oe_half,
        capsule_r = capsule_r,
        field_r = field_r,
        btn_r = btn_r,
        font = font,
        font_size = font_size,
        anim_ms = anim_ms,
    )
}

pub fn refresh_lock_css() {
    let p = ThemePalette::load();
    refresh_lock_css_for_palette(&p, false);
}

pub(super) fn refresh_lock_css_for_palette(p: &ThemePalette, include_greeter: bool) {
    let roundness = WiredConfig::qml_theme_integer("roundness", 16);
    let mut css = lockscreen_css_for_palette(p, roundness);
    if include_greeter {
        css.push('\n');
        css.push_str(&greeter_power_css(p, roundness));
    }
    LOCK_CSS_PROVIDER.with(|slot| {
        let mut borrow = slot.borrow_mut();
        let provider = borrow.get_or_insert_with(|| {
            let prov = CssProvider::new();
            crate::theme::add_css_provider(&prov, gtk4::STYLE_PROVIDER_PRIORITY_APPLICATION + 1);
            prov
        });
        provider.load_from_data(&css);
    });
}
