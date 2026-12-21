//! (94 lines): reusable `StyledRect` "pane" button with a colour preview,
//! optional label and a caret-right affordance. Clicking emits the
//! `openColorPicker(colorNames, currentColor, dialogTitle)` signal — in Rust
//! the parent receives `(current_color, dialog_title)` and owns the palette
//! (`theme_common::available_color_names`).

use crate::components::StyledRect;
use crate::shell::icons;
use crate::surfaces::theme_common;
use gtk4::gdk;
use gtk4::glib;
use gtk4::prelude::*;
use gtk4::{Box, Label, Orientation};
use std::rc::Rc;

/// `compact`, `dialogTitle` + the two signals).
pub struct ColorButtonArgs<'a> {
    /// `currentColor` — token or `#RRGGBB`.
    pub current_color: &'a str,
    /// `label` — small caption above the display name ("" hides it).
    pub label: &'a str,
    /// `circlePreview` — circular preview (halftone dot colours).
    pub circle_preview: bool,
    /// `compact` — 36 px high, tighter margins (kept for 1:1 property
    /// parity; the theme stack uses the default mode).
    pub compact: bool,
    /// `dialogTitle` forwarded with the `openColorPicker` signal.
    pub dialog_title: &'a str,
    /// `openColorPicker(colorNames, currentColor, dialogTitle)` signal.
    pub on_open: Rc<dyn Fn(String, String)>,
}

/// `radius(-1)`, h 56/36) + preview + label column + caret + click area.
pub fn build_color_button(args: &ColorButtonArgs<'_>) -> StyledRect {
    let compact = args.compact;
    let rect = StyledRect::new("pane");
    rect.set_radius(crate::theme::styling_radius(-1));
    rect.overlay
        .set_size_request(-1, if compact { 36 } else { 56 });

    // `root.item` — text colour of the pane variant.
    let item = rect.item_color();

    // `RowLayout { anchors.margins: compact ? 6 : 8; spacing: compact ? 6 : 8 }`
    let row = Box::new(Orientation::Horizontal, if compact { 6 } else { 8 });
    row.set_margin_start(if compact { 6 } else { 8 });
    row.set_margin_end(if compact { 6 } else { 8 });
    row.set_margin_top(if compact { 6 } else { 8 });
    row.set_margin_bottom(if compact { 6 } else { 8 });

    // `circlePreview`, `resolveColor(currentColor)`, 1 px `outline` border.
    let preview_size = if compact { 24.0 } else { 32.0 };
    let preview_radius = if args.circle_preview {
        if compact { 12.0 } else { 16.0 }
    } else {
        crate::theme::styling_radius(-4)
    };
    let preview = theme_common::color_swatch(
        preview_size,
        preview_radius,
        args.current_color,
        1.0,
        "outline",
    );
    preview.set_valign(gtk4::Align::Center);
    row.append(&preview);

    // when compact without a label.
    let column = Box::new(Orientation::Vertical, if compact { 0 } else { 2 });
    column.set_hexpand(true);
    column.set_valign(gtk4::Align::Center);
    column.set_visible(!compact || !args.label.is_empty());

    if !args.label.is_empty() {
        // Caption: `fontSize(-2)`, bold, item colour, opacity 0.6.
        let label = Label::new(None);
        label.add_css_class("tp-caption");
        label.set_halign(gtk4::Align::Start);
        label.set_opacity(0.6);
        label.set_markup(&format!(
            "<span foreground=\"{item}\" font_weight=\"700\">{}</span>",
            glib::markup_escape_text(args.label)
        ));
        column.append(&label);
    }

    // token; `fontSize(0)`, bold, item colour, elided.
    let display_name = if args.current_color.is_empty() {
        String::new()
    } else if args.current_color.starts_with('#') {
        crate::shell::i18n::t("theme.custom")
    } else {
        args.current_color.to_string()
    };
    let name = Label::new(None);
    name.add_css_class("tp-body");
    name.set_halign(gtk4::Align::Start);
    name.set_ellipsize(gtk4::pango::EllipsizeMode::End);
    name.set_hexpand(true);
    name.set_markup(&format!(
        "<span foreground=\"{item}\" font_weight=\"700\">{}</span>",
        glib::markup_escape_text(&display_name)
    ));
    column.append(&name);
    row.append(&column);

    // colour, opacity 0.5.
    let caret = Label::new(None);
    caret.add_css_class("phosphor-icon");
    caret.add_css_class(if compact { "tp-caret-sm" } else { "tp-caret" });
    caret.set_opacity(0.5);
    caret.set_valign(gtk4::Align::Center);
    caret.set_markup(&format!(
        "<span foreground=\"{item}\">{}</span>",
        icons::CARET_RIGHT
    ));
    row.append(&caret);

    rect.set_child(&row);

    {
        let gesture = gtk4::GestureClick::new();
        let on_open = Rc::clone(&args.on_open);
        let current = args.current_color.to_string();
        let title = args.dialog_title.to_string();
        gesture.connect_released(move |g, _, _, _| {
            if g.current_button() != gdk::BUTTON_PRIMARY {
                return;
            }
            on_open(current.clone(), title.clone());
        });
        rect.overlay.add_controller(gesture);
        // whole button; same `set_cursor_from_name("pointer")` pattern as bar.rs.
        rect.overlay.set_cursor_from_name(Some("pointer"));
    }

    rect
}

#[cfg(test)]
#[path = "../../../test/surfaces/theme_edit/color_button/tests.rs"]
mod tests;
