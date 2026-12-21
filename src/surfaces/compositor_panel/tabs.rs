use super::*;

pub(super) fn tab_button(
    ui: &Rc<Ui>,
    label: &str,
    image: Option<&str>,
    icon: Option<&str>,
    selected: bool,
    tab: u8,
) -> StyledRect {
    let rect = StyledRect::new(if selected { "primary" } else { "common" });
    rect.set_radius(if selected {
        crate::theme::styling_radius(0) / 2.0
    } else {
        crate::theme::styling_radius(0)
    });
    rect.overlay.set_size_request(140, 36);

    let item_hex = rect.item_color();
    let row = Box::new(Orientation::Horizontal, 8);
    row.set_halign(gtk4::Align::Center);
    row.set_valign(gtk4::Align::Center);

    // `colorization`, `sourceSize: Qt.size(32, 32)`).
    let pixbuf = image.and_then(|rel| {
        Pixbuf::from_file_at_scale(crate::theme::resolve_ui_asset(rel), 32, 32, true).ok()
    });
    let image_widget = pixbuf.as_ref().map(|pb| {
        let tinted = tint_pixbuf_with_color(pb, &item_hex);
        let img = Image::from_pixbuf(Some(&tinted));
        img.set_pixel_size(16);
        img
    });
    if let Some(img) = &image_widget {
        row.append(img);
    }

    let icon_glyph = icon.unwrap_or("").to_string();
    let icon_label = if image.is_none() {
        let lbl = text_label(&icon_glyph, PHOSPHOR_FAMILY, 14, None, &item_hex);
        Some(lbl)
    } else {
        None
    };
    if let Some(lbl) = &icon_label {
        row.append(lbl);
    }

    let label_text = label.to_string();
    let text = text_label(&label_text, &ui_font(), font_size(0), Some(700), &item_hex);
    row.append(&text);
    rect.set_child(&row);

    // and every item-colored widget re-sync.
    {
        let motion = gtk4::EventControllerMotion::new();
        let rect2 = rect.clone();
        let text2 = text.clone();
        let icon2 = icon_label.clone();
        let img2 = image_widget.clone();
        let pb2 = pixbuf.clone();
        let selected2 = selected;
        let label_text2 = label_text.clone();
        let icon_glyph2 = icon_glyph.clone();
        motion.connect_enter(move |_, _, _| {
            // only unselected tabs flip to focus on hover.
            let variant = if selected2 { "primary" } else { "focus" };
            rect2.set_variant(variant);
            rect2.set_radius(if selected2 {
                crate::theme::styling_radius(0) / 2.0
            } else {
                crate::theme::styling_radius(0)
            });
            let hex = rect2.item_color();
            text2.set_markup(&markup(
                &label_text2,
                &ui_font(),
                font_size(0),
                Some(700),
                &hex,
            ));
            if let Some(icon2) = &icon2 {
                icon2.set_markup(&markup(&icon_glyph2, PHOSPHOR_FAMILY, 14, None, &hex));
            }
            if let (Some(img2), Some(pb2)) = (&img2, &pb2) {
                img2.set_from_pixbuf(Some(&tint_pixbuf_with_color(pb2, &hex)));
            }
        });
        let rect3 = rect.clone();
        let text3 = text.clone();
        let icon3 = icon_label.clone();
        let img3 = image_widget.clone();
        let pb3 = pixbuf.clone();
        let selected3 = selected;
        let label_text3 = label_text.clone();
        let icon_glyph3 = icon_glyph.clone();
        motion.connect_leave(move |_| {
            let variant = if selected3 { "primary" } else { "common" };
            rect3.set_variant(variant);
            rect3.set_radius(if selected3 {
                crate::theme::styling_radius(0) / 2.0
            } else {
                crate::theme::styling_radius(0)
            });
            let hex = rect3.item_color();
            text3.set_markup(&markup(
                &label_text3,
                &ui_font(),
                font_size(0),
                Some(700),
                &hex,
            ));
            if let Some(icon3) = &icon3 {
                icon3.set_markup(&markup(&icon_glyph3, PHOSPHOR_FAMILY, 14, None, &hex));
            }
            if let (Some(img3), Some(pb3)) = (&img3, &pb3) {
                img3.set_from_pixbuf(Some(&tint_pixbuf_with_color(pb3, &hex)));
            }
        });
        rect.overlay.add_controller(motion);
    }
    {
        let gesture = gtk4::GestureClick::new();
        let ui = Rc::clone(ui);
        gesture.connect_released(move |g, _, _, _| {
            if g.current_button() == gdk::BUTTON_PRIMARY {
                set_tab(&ui, tab);
            }
        });
        rect.overlay.add_controller(gesture);
    }
    rect
}
