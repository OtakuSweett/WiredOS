use super::*;

pub(super) fn toggle_row(label_key: &str, comp_key: &str, default: bool) -> Box {
    let row = Box::new(Orientation::Horizontal, 8);
    row.set_hexpand(true);
    let label = text_label(
        &crate::shell::i18n::t(label_key),
        &ui_font(),
        font_size(0),
        None,
        &theme_common::resolve_color("overBackground"),
    );
    label.set_halign(gtk4::Align::Start);
    label.set_hexpand(true);
    row.append(&label);

    let toggle = ToggleSwitch::new();
    toggle.set_checked(comp_bool(comp_key, default), false);
    let comp_key = comp_key.to_string();
    let cb: Rc<dyn Fn(bool)> = Rc::new(move |new_checked| {
        write_comp(&comp_key, Value::Bool(new_checked));
    });
    *toggle.on_change.borrow_mut() = Some(cb);
    toggle.area.set_valign(gtk4::Align::Center);
    row.append(&toggle.area);
    row
}

pub(super) fn number_row(
    label_key: &str,
    comp_key: &str,
    value: i32,
    min: i32,
    max: i32,
    suffix: &str,
    enabled: bool,
) -> Box {
    let key = comp_key.to_string();
    number_row_with(
        label_key,
        value,
        min,
        max,
        suffix,
        enabled,
        Rc::new(move |v: i32| write_comp(&key, Value::Number(v.into()))),
    )
}

/// bare number to `comp_key`; rows bound to a combined config (`shadowOffset`
/// live value so the other component is preserved.
#[allow(clippy::too_many_arguments)]
pub(super) fn number_row_with(
    label_key: &str,
    value: i32,
    min: i32,
    max: i32,
    suffix: &str,
    enabled: bool,
    commit: Rc<dyn Fn(i32)>,
) -> Box {
    let row = Box::new(Orientation::Horizontal, 8);
    row.set_hexpand(true);
    if !enabled {
        row.set_opacity(0.5);
    }
    let label = text_label(
        &crate::shell::i18n::t(label_key),
        &ui_font(),
        font_size(0),
        None,
        &theme_common::resolve_color("overBackground"),
    );
    label.set_halign(gtk4::Align::Start);
    label.set_hexpand(true);
    row.append(&label);

    let rect = StyledRect::new("common");
    rect.set_radius(crate::theme::styling_radius(-2));
    rect.overlay.set_size_request(60, 32);
    let entry = Entry::new();
    entry.add_css_class("tp-input");
    entry.set_has_frame(false);
    entry.set_text(&value.to_string());
    entry.set_margin_start(8);
    entry.set_margin_end(8);
    entry.set_margin_top(8);
    entry.set_margin_bottom(8);
    // (incl. the input) non-interactive when a sync toggle owns the value.
    entry.set_sensitive(enabled);
    gtk4::prelude::EditableExt::set_alignment(&entry, 0.5);
    {
        entry.connect_activate(move |entry| {
            let parsed = entry.text().trim().parse::<i32>().ok();
            if let Some(parsed) = parsed {
                commit(parsed.clamp(min, max));
            }
        });
    }
    rect.set_child(&entry);
    row.append(&rect.overlay);

    if !suffix.is_empty() {
        let suffix_label = text_label(
            suffix,
            &ui_font(),
            font_size(0),
            None,
            &theme_common::resolve_color("overSurfaceVariant"),
        );
        suffix_label.set_valign(gtk4::Align::Center);
        row.append(&suffix_label);
    }
    row
}

#[allow(clippy::too_many_arguments)]
pub(super) fn decimal_row(
    label_key: &str,
    comp_key: &str,
    value: f64,
    min: f64,
    max: f64,
    enabled: bool,
) -> Box {
    let row = Box::new(Orientation::Horizontal, 8);
    row.set_hexpand(true);
    if !enabled {
        row.set_opacity(0.5);
    }
    let label = text_label(
        &crate::shell::i18n::t(label_key),
        &ui_font(),
        font_size(0),
        None,
        &theme_common::resolve_color("overBackground"),
    );
    label.set_halign(gtk4::Align::Start);
    label.set_hexpand(true);
    row.append(&label);

    let rect = StyledRect::new("common");
    rect.set_radius(crate::theme::styling_radius(-2));
    rect.overlay.set_size_request(60, 32);
    let entry = Entry::new();
    entry.add_css_class("tp-input");
    entry.set_has_frame(false);
    entry.set_text(&format!("{value:.1}"));
    entry.set_margin_start(8);
    entry.set_margin_end(8);
    entry.set_margin_top(8);
    entry.set_margin_bottom(8);
    entry.set_sensitive(enabled);
    gtk4::prelude::EditableExt::set_alignment(&entry, 0.5);
    {
        let comp_key = comp_key.to_string();
        entry.connect_activate(move |entry| {
            let parsed = entry.text().trim().parse::<f64>().ok();
            if let Some(parsed) = parsed {
                let clamped = parsed.clamp(min, max);
                write_comp(&comp_key, json!(clamped));
            }
        });
    }
    rect.set_child(&entry);
    row.append(&rect.overlay);
    row
}
