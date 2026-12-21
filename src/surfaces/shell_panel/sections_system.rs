//! Secciones de sistema del panel: lockscreen, escritorio y system
//! (incluye los toggles OCR anidados en `system.ocr`).

use super::*;

pub(super) fn build_lockscreen(ui: &Rc<Ui>, content: &Box) {
    let column = Box::new(Orientation::Vertical, 8);
    column.set_hexpand(true);
    column.append(&section_header(&crate::shell::i18n::t(
        "settings.shell.lockscreen",
    )));
    column.append(&selector_row(
        ui,
        "",
        "lockscreen",
        "position",
        "bottom",
        &[
            SelectorOption {
                label_key: "common.top",
                value: "top",
                icon: Some(icons::ARROW_UP),
            },
            SelectorOption {
                label_key: "common.bottom",
                value: "bottom",
                icon: Some(icons::ARROW_DOWN),
            },
        ],
        false,
    ));
    content.append(&column);
}

pub(super) fn build_desktop(ui: &Rc<Ui>, content: &Box) {
    let column = Box::new(Orientation::Vertical, 8);
    column.set_hexpand(true);
    column.append(&section_header(&crate::shell::i18n::t(
        "settings.shell.desktop",
    )));
    column.append(&shell_toggle(
        ui,
        "shell.desktop.enabled",
        "desktop",
        "enabled",
        false,
        false,
    ));
    column.append(&shell_number(
        ui,
        "shell.desktop.icon_size",
        "desktop",
        "iconSize",
        40,
        24,
        96,
        "px",
    ));
    column.append(&shell_number(
        ui,
        "shell.desktop.vertical_spacing",
        "desktop",
        "spacingVertical",
        16,
        0,
        48,
        "px",
    ));

    // ColorButton h48 (non-compact, no caption) opening the shared picker.
    let row = Box::new(Orientation::Horizontal, 8);
    row.set_hexpand(true);
    let label = text_label(
        &crate::shell::i18n::t("shell.desktop.text_color"),
        &ui_font(),
        font_size(0),
        None,
        &theme_common::resolve_color("overBackground"),
    );
    label.set_halign(gtk4::Align::Start);
    label.set_size_request(100, -1);
    row.append(&label);

    let current = shell_string("desktop", "textColor", "overBackground");
    let title = crate::shell::i18n::t("shell.desktop.text_color");
    let color_btn = color_button::build_color_button(&color_button::ColorButtonArgs {
        current_color: &current,
        label: "",
        circle_preview: false,
        compact: false,
        dialog_title: &title,
        on_open: {
            let ui_outer = Rc::clone(ui);
            let current_outer = current.clone();
            let title_outer = title.clone();
            Rc::new(move |_names, _dialog_title| {
                let ui_cb = Rc::clone(&ui_outer);
                let current_cb = current_outer.clone();
                open_picker(
                    &ui_outer,
                    &current_outer,
                    &title_outer,
                    Rc::new(move |color| {
                        if color != current_cb {
                            write_shell(
                                &ui_cb,
                                "desktop",
                                "textColor",
                                Value::String(color),
                                false,
                            );
                        }
                    }),
                );
            })
        },
    });
    color_btn.overlay.set_size_request(-1, 48);
    color_btn.overlay.set_hexpand(true);
    row.append(&color_btn.overlay);
    column.append(&row);
    content.append(&column);
}

pub(super) fn build_system(ui: &Rc<Ui>, content: &Box) {
    let column = Box::new(Orientation::Vertical, 8);
    column.set_hexpand(true);
    column.append(&section_header(&crate::shell::i18n::t(
        "settings.shell.system",
    )));
    column.append(&shell_toggle(
        ui,
        "shell.system.update_service",
        "system",
        "updateServiceEnabled",
        true,
        false,
    ));

    // opened via native URI launcher / portal).
    let about_text = crate::shell::i18n::t("shell.system.about_wiredos")
        .replace("%1", env!("CARGO_PKG_VERSION"));
    column.append(
        &panel_action_button(
            &about_text,
            Some(icons::INFO),
            Rc::new(|| {
                let _ = crate::shared::app_launch::open_uri("https://axeni.de/wiredos");
            }),
        )
        .overlay,
    );
    let donate_text = crate::shell::i18n::t("shell.system.donate");
    column.append(
        &panel_action_button(
            &donate_text,
            Some(icons::HEART),
            Rc::new(|| {
                let _ = crate::shared::app_launch::open_uri("https://axeni.de/donate");
            }),
        )
        .overlay,
    );

    // OCR languages header: `fontSize(-2)` bold overprimary, top margin 8
    let ocr_header = text_label(
        &crate::shell::i18n::t("shell.system.ocr_languages"),
        &ui_font(),
        font_size(-2),
        Some(700),
        &theme_common::sr_item("overprimary"),
    );
    ocr_header.set_halign(gtk4::Align::Start);
    ocr_header.set_margin_top(8);
    column.append(&ocr_header);

    let ocr = crate::shell::config::WiredConfig::qml_module_value("system", "ocr");
    for (ocr_key, label_key, default) in [
        ("eng", "shell.system.ocr_english", true),
        ("spa", "shell.system.ocr_spanish", true),
        ("lat", "shell.system.ocr_latin", false),
        ("jpn", "shell.system.ocr_japanese", false),
        ("chi_sim", "shell.system.ocr_chinese_simplified", false),
        ("chi_tra", "shell.system.ocr_chinese_traditional", false),
        ("kor", "shell.system.ocr_korean", false),
        ("rus", "shell.system.ocr_russian", false),
    ] {
        let checked = ocr
            .as_ref()
            .and_then(|v| v.get(ocr_key))
            .and_then(Value::as_bool)
            .unwrap_or(default);
        let ocr_key = ocr_key.to_string();
        column.append(&toggle_row(
            label_key,
            checked,
            true,
            Rc::new(move |value| {
                write_ocr(&ocr_key, Value::Bool(value));
            }),
        ));
    }
    content.append(&column);
}
