//! Secciones weather y language.

use super::*;

pub(super) fn build_weather(_ui: &Rc<Ui>, content: &Box) {
    let column = Box::new(Orientation::Vertical, 8);
    column.set_hexpand(true);
    column.append(&section_header(&crate::shell::i18n::t(
        "settings.system.weather",
    )));

    // Location row (lines 257-311).
    let row = Box::new(Orientation::Horizontal, 8);
    row.set_hexpand(true);
    let label = text_label(
        &crate::shell::i18n::t("weather.location"),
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
    rect.overlay.set_size_request(-1, 36);
    rect.overlay.set_hexpand(true);
    let entry = Entry::new();
    entry.add_css_class("tp-input");
    entry.set_has_frame(false);
    entry.set_text(&weather_string("location", ""));
    entry.set_margin_start(8);
    entry.set_margin_end(8);
    entry.set_margin_top(8);
    entry.set_margin_bottom(8);
    let placeholder = crate::shell::i18n::t("weather.location_placeholder");
    entry.set_placeholder_text(Some(&placeholder));
    // input holds focus even when empty.
    {
        let entry_in = entry.clone();
        let focus = EventControllerFocus::new();
        focus.connect_enter(move |_| {
            entry_in.set_placeholder_text(None);
        });
        let entry_out = entry.clone();
        let ph_out = placeholder.clone();
        focus.connect_leave(move |_| {
            if entry_out.text().is_empty() {
                entry_out.set_placeholder_text(Some(&ph_out));
            }
        });
        entry.add_controller(focus);
    }
    {
        entry.connect_activate(move |entry| {
            let text = entry.text().to_string();
            if text != weather_string("location", "") {
                write_weather("location", Value::String(text.trim().to_string()));
            }
        });
    }
    rect.set_child(&entry);
    row.append(&rect.overlay);
    column.append(&row);

    // Unit row (lines 313-375).
    let unit_row = Box::new(Orientation::Horizontal, 8);
    unit_row.set_hexpand(true);
    let unit_label = text_label(
        &crate::shell::i18n::t("weather.unit"),
        &ui_font(),
        font_size(0),
        None,
        &theme_common::resolve_color("overBackground"),
    );
    unit_label.set_halign(gtk4::Align::Start);
    unit_label.set_size_request(100, -1);
    unit_row.append(&unit_label);

    let chips_box = Box::new(Orientation::Horizontal, 8);
    unit_row.append(&chips_box);

    let chips: Rc<RefCell<Vec<ChipState>>> = Rc::new(RefCell::new(Vec::new()));
    let is_selected: Rc<dyn Fn(&str) -> bool> =
        Rc::new(|value: &str| weather_string("unit", "") == value);
    let sync = chip_sync(&chips, is_selected);

    for (id, label_key) in [("C", "weather.celsius"), ("F", "weather.fahrenheit")] {
        let chip = chip_widget(id, &crate::shell::i18n::t(label_key));
        let id_str = id.to_string();
        let sync_click = Rc::clone(&sync);
        attach_chip(
            &chip,
            &sync,
            Rc::new(move || {
                write_weather("unit", Value::String(id_str.clone()));
                sync_click();
            }),
        );
        chips_box.append(&chip.rect.overlay);
        chips.borrow_mut().push(chip);
    }

    sync();
    column.append(&unit_row);
    content.append(&column);
}

pub(super) fn build_language(_ui: &Rc<Ui>, content: &Box) {
    let column = Box::new(Orientation::Vertical, 8);
    column.set_hexpand(true);
    column.append(&section_header_plain(&crate::shell::i18n::t(
        "settings.system.language",
    )));

    let flow = FlowBox::new();
    flow.set_selection_mode(gtk4::SelectionMode::None);
    flow.set_max_children_per_line(100);
    flow.set_row_spacing(8);
    flow.set_column_spacing(8);
    flow.set_hexpand(true);
    column.append(&flow);

    let chips: Rc<RefCell<Vec<ChipState>>> = Rc::new(RefCell::new(Vec::new()));
    let is_selected: Rc<dyn Fn(&str) -> bool> = Rc::new(|value: &str| system_language() == value);
    let sync = chip_sync(&chips, is_selected);

    // Auto chip (lines 399-432): `Auto (%1)` with the detected language name.
    let detected = crate::shell::i18n::detect_system_language();
    let detected_name = detected_language_name(&detected);
    let auto_text = crate::shell::i18n::t("language.auto_detected").replace("%1", &detected_name);
    {
        let chip = chip_widget("auto", &auto_text);
        let sync_click = Rc::clone(&sync);
        attach_chip(
            &chip,
            &sync,
            Rc::new(move || {
                write_system_language("auto");
                sync_click();
            }),
        );
        flow.insert(&chip.rect.overlay, -1);
        chips.borrow_mut().push(chip);
    }

    // One chip per available language, in languages.json file order
    // (lines 434-468).
    for (code, name) in crate::shell::i18n::available_languages() {
        let chip = chip_widget(code, name);
        let code_str = code.clone();
        let sync_click = Rc::clone(&sync);
        attach_chip(
            &chip,
            &sync,
            Rc::new(move || {
                write_system_language(&code_str);
                sync_click();
            }),
        );
        flow.insert(&chip.rect.overlay, -1);
        chips.borrow_mut().push(chip);
    }

    sync();
    content.append(&column);
}
