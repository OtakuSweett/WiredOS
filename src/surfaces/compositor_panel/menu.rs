use super::*;

fn section_button(ui: &Rc<Ui>, text: &str, section: &str) -> StyledRect {
    let rect = StyledRect::new("pane");
    rect.set_radius(crate::theme::styling_radius(0));
    rect.overlay.set_size_request(-1, 56);
    rect.overlay.set_hexpand(true);
    rect.overlay.set_cursor_from_name(Some("pointer"));

    let row = Box::new(Orientation::Horizontal, 16);
    row.set_margin_start(16);
    row.set_margin_end(16);
    row.set_margin_top(16);
    row.set_margin_bottom(16);

    let label = text_label(
        text,
        &ui_font(),
        font_size(0),
        Some(700),
        &theme_common::resolve_color("overBackground"),
    );
    label.set_halign(gtk4::Align::Start);
    label.set_hexpand(true);
    row.append(&label);

    let caret = text_label(
        icons::CARET_RIGHT,
        PHOSPHOR_FAMILY,
        20,
        None,
        &theme_common::resolve_color("overSurfaceVariant"),
    );
    caret.set_valign(gtk4::Align::Center);
    row.append(&caret);
    rect.set_child(&row);

    {
        let motion = gtk4::EventControllerMotion::new();
        let rect2 = rect.clone();
        motion.connect_enter(move |_, _, _| rect2.set_variant("focus"));
        let rect3 = rect.clone();
        motion.connect_leave(move |_| rect3.set_variant("pane"));
        rect.overlay.add_controller(motion);
    }
    {
        let section = section.to_string();
        let ui = Rc::clone(ui);
        let gesture = gtk4::GestureClick::new();
        gesture.connect_released(move |g, _, _, _| {
            if g.current_button() == gdk::BUTTON_PRIMARY {
                set_section(&ui, &section);
            }
        });
        rect.overlay.add_controller(gesture);
    }
    rect
}

pub(super) fn build_menu(ui: &Rc<Ui>, content: &Box) {
    let column = Box::new(Orientation::Vertical, 8);
    column.set_hexpand(true);
    for (label_key, section) in [
        ("compositor.general", "general"),
        ("compositor.colors", "colors"),
        ("compositor.shadows", "shadows"),
        ("compositor.blur", "blur"),
    ] {
        column.append(&section_button(ui, &crate::shell::i18n::t(label_key), section).overlay);
    }
    content.append(&column);
}
