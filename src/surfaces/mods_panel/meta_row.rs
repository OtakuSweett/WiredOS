use super::*;

/// `MetaRow`: label column fixed 118px (fontSize(-2) outline, wrap, top
/// aligned) + value (fillWidth, fontSize(-2), mono? monoFont : font,
/// overBackground, wrap-anywhere, v-center, hidden when "") + trailing row
/// (spacing 6, v-center).
pub(super) fn meta_row(
    label_text: &str,
    value: &str,
    mono: bool,
    trailing: Vec<gtk4::Widget>,
) -> Box {
    let row = Box::new(Orientation::Horizontal, 10);
    row.set_hexpand(true);

    let label = markup_label(
        label_text,
        font_size(-2),
        None,
        &ThemePalette::load().outline,
    );
    label.set_size_request(118, -1);
    label.set_valign(gtk4::Align::Start);
    label.set_halign(gtk4::Align::Start);
    label.set_wrap(true);
    label.set_wrap_mode(pango::WrapMode::Word);
    label.set_xalign(0.0);
    row.append(&label);

    if !value.is_empty() {
        let value_label = if mono {
            mono_label(
                value,
                font_size(-2),
                None,
                &ThemePalette::load().over_background,
            )
        } else {
            markup_label(
                value,
                font_size(-2),
                None,
                &ThemePalette::load().over_background,
            )
        };
        value_label.set_hexpand(true);
        value_label.set_valign(gtk4::Align::Center);
        value_label.set_halign(gtk4::Align::Start);
        value_label.set_wrap(true);
        value_label.set_wrap_mode(pango::WrapMode::Char);
        value_label.set_xalign(0.0);
        row.append(&value_label);
    }

    if !trailing.is_empty() {
        let trailing_box = Box::new(Orientation::Horizontal, 6);
        trailing_box.set_valign(gtk4::Align::Center);
        for widget in trailing {
            trailing_box.append(&widget);
        }
        row.append(&trailing_box);
    }
    row
}
