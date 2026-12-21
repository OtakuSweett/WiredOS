use super::*;

pub(super) fn placeholder_page() -> Box {
    let container = Box::new(Orientation::Vertical, 0);
    container.set_size_request(-1, 300);
    container.set_hexpand(true);

    let column = Box::new(Orientation::Vertical, 16);
    column.set_halign(gtk4::Align::Center);
    column.set_valign(gtk4::Align::Center);
    column.set_hexpand(true);
    column.set_vexpand(true);

    let clock = text_label(
        icons::CLOCK,
        PHOSPHOR_FAMILY,
        64,
        None,
        &theme_common::resolve_color("surfaceVariant"),
    );
    clock.set_halign(gtk4::Align::Center);
    column.append(&clock);

    let title = text_label(
        &crate::shell::i18n::t("common.coming_soon"),
        &ui_font(),
        font_size(2),
        Some(700),
        &theme_common::resolve_color("overBackground"),
    );
    title.set_halign(gtk4::Align::Center);
    column.append(&title);

    let text = text_label(
        &crate::shell::i18n::t("compositor.coming_soon_text"),
        &ui_font(),
        font_size(0),
        None,
        &theme_common::resolve_color("overSurfaceVariant"),
    );
    text.set_halign(gtk4::Align::Center);
    text.set_wrap(true);
    text.set_justify(gtk4::Justification::Center);
    column.append(&text);

    container.append(&column);
    container
}
