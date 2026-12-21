//! Secciones menu y prefixes.

use super::*;

pub(super) fn build_menu(ui: &Rc<Ui>, content: &Box) {
    let column = Box::new(Orientation::Vertical, 8);
    column.set_hexpand(true);
    for (label_key, section) in [
        ("settings.system.prefixes", "prefixes"),
        ("settings.system.weather", "weather"),
        ("settings.system.language", "language"),
        ("settings.system.performance", "performance"),
        ("settings.system.resources", "system"),
        ("settings.system.idle", "idle"),
    ] {
        column.append(&section_button(ui, &crate::shell::i18n::t(label_key), section).overlay);
    }
    column.append(&section_button(ui, "Terminal", "terminal").overlay);
    column.append(&section_button(ui, "Clipboard", "clipboard").overlay);
    content.append(&column);
}

pub(super) fn build_prefixes(_ui: &Rc<Ui>, content: &Box) {
    let column = Box::new(Orientation::Vertical, 8);
    column.set_hexpand(true);
    column.append(&section_header(&crate::shell::i18n::t(
        "settings.system.prefixes",
    )));
    column.append(&description_label(
        &crate::shell::i18n::t("system.prefixes.description"),
        false,
    ));
    for key in ["clipboard", "emoji", "tmux", "wallpapers", "notes"] {
        column.append(&prefix_row(&format!("system.prefixes.{key}"), key));
    }
    content.append(&column);
}
