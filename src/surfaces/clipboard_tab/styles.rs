//! Helpers de estilo de widget — clases de estado guiadas por el CSS del
//! tema (`.clip-*` en theme.rs): glyph labels, clases de color y columna
//! icono+valor.

use super::*;

// Widget style helpers (state classes driven by theme CSS — theme.rs .clip-*)

/// Phosphor glyph label with size + color state classes (CSS-driven, theme
/// variables — see `.clip-glyph-*` in theme.rs; Pango carries no foreground
/// binding and per-widget CSS providers are not the codebase convention).
pub(super) fn glyph_label(text: &str, size_class: &str, color_class: &str) -> Label {
    let label = Label::new(Some(text));
    label.set_hexpand(true);
    label.set_vexpand(true);
    label.set_halign(gtk4::Align::Center);
    label.set_valign(gtk4::Align::Center);
    label.add_css_class("clip-glyph");
    if !size_class.is_empty() {
        label.add_css_class(size_class);
    }
    if !color_class.is_empty() {
        label.add_css_class(color_class);
    }
    label
}

pub(super) const GLYPH_COLOR_CLASSES: [&str; 6] = [
    "clip-glyph-common",
    "clip-glyph-primary",
    "clip-glyph-overprimary",
    "clip-glyph-oversecondary",
    "clip-glyph-overerror",
    "clip-glyph-error",
];

/// Swap a glyph's color state class (size class untouched).
pub(super) fn set_glyph_color(label: &Label, color_class: &str) {
    for c in GLYPH_COLOR_CLASSES {
        label.remove_css_class(c);
    }
    label.add_css_class(color_class);
}

pub(super) fn variant_glyph_class(variant: &str) -> &'static str {
    match variant {
        "primary" => "clip-glyph-primary",
        "overprimary" => "clip-glyph-overprimary",
        "oversecondary" => "clip-glyph-oversecondary",
        "overerror" => "clip-glyph-overerror",
        "error" => "clip-glyph-error",
        _ => "clip-glyph-common",
    }
}

pub(super) fn title_color_class(in_delete: bool, expanded: bool, selected: bool) -> &'static str {
    if in_delete {
        "clip-title-error"
    } else if expanded {
        "clip-title-pane"
    } else if selected {
        "clip-title-primary"
    } else {
        "clip-title-normal"
    }
}

/// Time color state class per row state.
pub(super) fn time_color_class(in_delete: bool, expanded: bool, selected: bool) -> &'static str {
    if in_delete {
        "clip-time-error"
    } else if expanded {
        "clip-time-expanded"
    } else if selected {
        "clip-time-primary"
    } else {
        "clip-time-normal"
    }
}

pub(super) fn swap_color_class(label: &Label, all: &[&str], new: &str) {
    for c in all {
        label.remove_css_class(c);
    }
    label.add_css_class(new);
}

pub(super) const TITLE_CLASSES: [&str; 4] = [
    "clip-title-normal",
    "clip-title-error",
    "clip-title-pane",
    "clip-title-primary",
];
pub(super) const TIME_CLASSES: [&str; 4] = [
    "clip-time-normal",
    "clip-time-error",
    "clip-time-expanded",
    "clip-time-primary",
];
pub(super) const OPT_COLOR_CLASSES: [&str; 4] = [
    "clip-opt-primary",
    "clip-opt-secondary",
    "clip-opt-error",
    "clip-opt-normal",
];
pub(super) const OPEN_GLYPH_CLASSES: [&str; 2] =
    ["clip-open-glyph-normal", "clip-open-glyph-hover"];

/// Metadata column: static label (fontSize(-2) outline) + dynamic value label
/// (fontSize overBackground). Returns the column and the value label handle.
pub(super) fn column(label_text: &str) -> (Box, Label) {
    let col = Box::new(Orientation::Vertical, 2);
    let l = Label::new(Some(label_text));
    l.set_halign(gtk4::Align::Start);
    l.add_css_class("clip-meta-label");
    let v = Label::new(None);
    v.set_halign(gtk4::Align::Start);
    v.set_ellipsize(gtk4::pango::EllipsizeMode::End);
    v.add_css_class("clip-meta-value");
    col.append(&l);
    col.append(&v);
    (col, v)
}
