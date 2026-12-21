use super::*;
use gtk4::prelude::{IsA, WidgetExt};

pub fn layout_selector_icon(layout: &str) -> &'static str {
    match layout {
        "master" => icons::MASTER,
        "scrolling" => icons::SCROLLING,
        "monocle" => icons::MONOCLE,
        _ => icons::DWINDLE,
    }
}

/// Contrast tokens for a `LayoutSelector` popup row (`(background, foreground)`).
/// Selected row uses `onPrimary` (`overPrimary`) over `primary` for crisp readability.
#[cfg_attr(not(test), allow(dead_code))]
pub fn layout_popup_row_colors(is_selected: bool) -> (&'static str, &'static str) {
    if is_selected {
        ("primary", "overPrimary")
    } else {
        ("surface", "overBackground")
    }
}

pub fn layout_selector_display_name(layout: &str) -> &str {
    match layout {
        "dwindle" => "Dwindle",
        "master" => "Master",
        "scrolling" => "Scrolling",
        "monocle" => "Monocle",
        other => other,
    }
}

pub fn layout_selector_button_tooltip(layout: &str) -> String {
    i18n::t("bar.tooltip.layout").replace("%1", layout_selector_display_name(layout))
}

/// — the popup row width is the label width (bold, theme `font` at theme
/// `fontSize`) plus 48, independent of the icon width (the icon+label
/// RowLayout is centered inside). Measured with Pango so the BarPopup card
/// width matches `layoutColumn.implicitWidth + popupPadding * 2` 1:1.
pub fn layout_popup_row_width(anchor: &impl IsA<gtk4::Widget>, label: &str) -> i32 {
    let font = WiredConfig::qml_theme_string("font", "Roboto Condensed");
    let font_size = WiredConfig::qml_theme_integer("fontSize", 14).max(8) as f64;
    // Contexto del widget ancla: un `Context::new()` suelto no tiene font map
    // (Pango-CRITICAL en cada itemize) y mediría con la fuente de fallback.
    let ctx = anchor.pango_context();
    let layout = gtk4::pango::Layout::new(&ctx);
    let mut desc = gtk4::pango::FontDescription::new();
    desc.set_family(&font);
    desc.set_absolute_size(font_size * f64::from(gtk4::pango::SCALE));
    desc.set_weight(gtk4::pango::Weight::Bold);
    layout.set_font_description(Some(&desc));
    layout.set_text(label);
    let (w, _) = layout.pixel_size();
    w + 48
}

#[cfg_attr(not(test), allow(dead_code))]
pub fn layout_popup_button_radii(
    is_selected: bool,
    is_first: bool,
    is_last: bool,
    radius_p0: f64,
) -> (f64, f64, f64, f64) {
    if !is_selected {
        return (radius_p0, radius_p0, radius_p0, radius_p0);
    }
    let selected_r = radius_p0 / 2.0;
    let top_r = if is_first { radius_p0 } else { selected_r };
    let bot_r = if is_last { radius_p0 } else { selected_r };
    (top_r, top_r, bot_r, bot_r)
}

#[cfg_attr(not(test), allow(dead_code))]
/// Generic segmented bar pill order (`vertical` reverses display list).
pub fn layout_selector_display_list(items: &[String], is_vertical: bool) -> Vec<String> {
    if is_vertical {
        items.iter().rev().cloned().collect()
    } else {
        items.to_vec()
    }
}

#[cfg_attr(not(test), allow(dead_code))]
/// Generic segmented bar pill size (`buttonSize: 32`, `spacing: 2`, `padding: 2`).
pub fn compute_layout_selector_dimensions(count: usize, is_vertical: bool) -> (i32, i32) {
    let n = count as i32;
    let primary = if n <= 0 { 4 } else { n * 32 + (n - 1) * 2 + 4 };
    if is_vertical {
        (36, primary)
    } else {
        (primary, 36)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layout_selector_selected_row_uses_on_primary_contrast() {
        assert_eq!(layout_popup_row_colors(true), ("primary", "overPrimary"));
        assert_eq!(
            layout_popup_row_colors(false),
            ("surface", "overBackground")
        );
    }
}
