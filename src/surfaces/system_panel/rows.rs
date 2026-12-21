//! Constructores de filas: NumberInputRow, TextInputRow, idle/prefix rows, ToggleRow.

use super::*;

/// Label (fillWidth) + 60×32 `common` rect with a centered integer entry +
/// optional suffix. `IntValidator` clamps to `[min, max]` on commit.
pub(super) fn number_row(
    label_key: &str,
    value: i32,
    min: i32,
    max: i32,
    suffix: &str,
    writer: Rc<dyn Fn(i32)>,
) -> Box {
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

    let rect = StyledRect::new("common");
    rect.set_radius(styling_radius(-2));
    rect.overlay.set_size_request(60, 32);
    let entry = Entry::new();
    entry.add_css_class("tp-input");
    entry.set_has_frame(false);
    entry.set_text(&value.to_string());
    entry.set_margin_start(8);
    entry.set_margin_end(8);
    entry.set_margin_top(8);
    entry.set_margin_bottom(8);
    gtk4::prelude::EditableExt::set_alignment(&entry, 0.5);
    {
        entry.connect_activate(move |entry| {
            let parsed = entry.text().trim().parse::<i32>().ok();
            if let Some(parsed) = parsed {
                writer(parsed.clamp(min, max));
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

/// Label (100px) + fillWidth rect (h32, `variant` — `common` default, `bg`
/// in the terminal section) with the text entry and placeholder; commits on
/// Enter (`onEditingFinished`) WITHOUT trimming — callers decide.
pub(super) fn text_row(
    label_text: &str,
    value: &str,
    placeholder: &str,
    variant: &str,
    writer: Rc<dyn Fn(String)>,
) -> Box {
    let row = Box::new(Orientation::Horizontal, 8);
    row.set_hexpand(true);
    let label = text_label(
        label_text,
        &ui_font(),
        font_size(0),
        None,
        &theme_common::resolve_color("overBackground"),
    );
    label.set_halign(gtk4::Align::Start);
    label.set_size_request(100, -1);
    row.append(&label);

    let rect = StyledRect::new(variant);
    rect.set_radius(styling_radius(-2));
    rect.overlay.set_size_request(-1, 32);
    rect.overlay.set_hexpand(true);
    let entry = Entry::new();
    entry.add_css_class("tp-input");
    entry.set_has_frame(false);
    entry.set_text(value);
    if !placeholder.is_empty() {
        entry.set_placeholder_text(Some(placeholder));
    }
    entry.set_margin_start(8);
    entry.set_margin_end(8);
    entry.set_margin_top(8);
    entry.set_margin_bottom(8);
    {
        entry.connect_activate(move |entry| {
            writer(entry.text().to_string());
        });
    }
    rect.set_child(&entry);
    row.append(&rect.overlay);
    row
}

/// Idle-section text row: translates the label key and writes on change.
pub(super) fn idle_text_row(label_key: &str, placeholder_key: &str, config_key: &str) -> Box {
    let current = idle_general_string(config_key);
    let key = config_key.to_string();
    text_row(
        &crate::shell::i18n::t(label_key),
        &current,
        &crate::shell::i18n::t(placeholder_key),
        "common",
        Rc::new(move |new_value| {
            // `markShellChanged()` + write (no trim).
            if new_value != idle_general_string(&key) {
                write_idle_general(&key, &new_value);
            }
        }),
    )
}

/// Label (100px) + 80×36 `common` rect with a centered MONO entry
/// (`maximumLength: 4`); commits the trimmed text only when it differs from
pub(super) fn prefix_row(label_key: &str, config_key: &str) -> Box {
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
    label.set_size_request(100, -1);
    row.append(&label);

    let rect = StyledRect::new("common");
    rect.set_radius(styling_radius(-2));
    rect.overlay.set_size_request(80, 36);
    let entry = Entry::new();
    entry.add_css_class("tp-input");
    entry.add_css_class("sp-mono-input");
    entry.set_has_frame(false);
    entry.set_text(&prefix_string(config_key));
    entry.set_max_length(4);
    entry.set_margin_start(8);
    entry.set_margin_end(8);
    entry.set_margin_top(8);
    entry.set_margin_bottom(8);
    gtk4::prelude::EditableExt::set_alignment(&entry, 0.5);
    {
        let key = config_key.to_string();
        entry.connect_activate(move |entry| {
            let raw = entry.text().to_string();
            if let Some(trimmed) = commit_trimmed(&raw, &prefix_string(&key)) {
                write_prefix(&key, &trimmed);
            }
        });
    }
    rect.set_child(&entry);
    row.append(&rect.overlay);

    let spacer = Box::new(Orientation::Horizontal, 0);
    spacer.set_hexpand(true);
    row.append(&spacer);
    row
}

/// Text column (label `fontSize(0)` overBackground + description
/// `fontSize(-2)` overSurfaceVariant at 0.7 opacity, visible when
/// non-empty) + 32×32 checkbox: unchecked = `Colors.background` fill,
/// checked = primary fill + `Icons.accept` 16px `srItem("primary")`
/// centered. The opacity/scale Behaviors (1320-1345) are instant here
/// (BindsPanel convention).
pub(super) fn checkbox_toggle_row(
    label_text: &str,
    description: &str,
    checked: bool,
    writer: Rc<dyn Fn(bool)>,
) -> Box {
    let row = Box::new(Orientation::Horizontal, 8);
    row.set_hexpand(true);

    let texts = Box::new(Orientation::Vertical, 2);
    texts.set_hexpand(true);
    texts.set_valign(gtk4::Align::Center);
    let label = text_label(
        label_text,
        &ui_font(),
        font_size(0),
        None,
        &theme_common::resolve_color("overBackground"),
    );
    label.set_halign(gtk4::Align::Start);
    texts.append(&label);
    if !description.is_empty() {
        let desc = text_label(
            description,
            &ui_font(),
            font_size(-2),
            None,
            &theme_common::resolve_color("overSurfaceVariant"),
        );
        desc.set_halign(gtk4::Align::Start);
        desc.set_opacity(0.7);
        texts.append(&desc);
    }
    row.append(&texts);

    let area = DrawingArea::new();
    area.set_content_width(32);
    area.set_content_height(32);
    area.set_valign(gtk4::Align::Center);
    area.set_cursor_from_name(Some("pointer"));
    let checked_cell = Rc::new(Cell::new(checked));
    {
        let draw_cell = Rc::clone(&checked_cell);
        area.set_draw_func(move |_, cr, w, h| {
            let pal = ThemePalette::load();
            let radius = styling_radius(-4);
            if draw_cell.get() {
                let (r, g, b) = parse_hex_rgb(&pal.primary);
                rounded_rect_fill(cr, f64::from(w), f64::from(h), radius, (r, g, b), 1.0);
                let (ir, ig, ib) = parse_hex_rgb(&pal.sr_item("primary"));
                crate::components::draw_phosphor_icon(
                    cr,
                    f64::from(w) / 2.0,
                    f64::from(h) / 2.0,
                    icons::ACCEPT,
                    16.0,
                    0.0,
                    1.0,
                    (ir, ig, ib),
                );
            } else {
                let (r, g, b) = parse_hex_rgb(&pal.background);
                rounded_rect_fill(cr, f64::from(w), f64::from(h), radius, (r, g, b), 1.0);
            }
        });
    }
    {
        let gesture = gtk4::GestureClick::new();
        let cell = Rc::clone(&checked_cell);
        gesture.connect_released(move |g, _, _, _| {
            if g.current_button() == gdk::BUTTON_PRIMARY {
                let next = !cell.get();
                cell.set(next);
                writer(next);
            }
        });
        area.add_controller(gesture);
    }
    row.append(&area);
    row
}
