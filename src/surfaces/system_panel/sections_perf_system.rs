//! Secciones performance y system/resources.

use super::*;

pub(super) fn build_performance(_ui: &Rc<Ui>, content: &Box) {
    let column = Box::new(Orientation::Vertical, 8);
    column.set_hexpand(true);
    column.append(&section_header(&crate::shell::i18n::t(
        "settings.system.performance",
    )));
    column.append(&description_label(
        &crate::shell::i18n::t("system.performance.description"),
        false,
    ));

    // Direct toggles (lines 498-529): immediate writes, no guard.
    for (label_key, desc_key, config_key) in [
        (
            "performance.blur_transition",
            "system.performance.blur_transition_desc",
            "blurTransition",
        ),
        (
            "performance.window_preview",
            "system.performance.window_preview_desc",
            "windowPreview",
        ),
        (
            "performance.wavy_line",
            "system.performance.wavy_line_desc",
            "wavyLine",
        ),
    ] {
        let key = config_key.to_string();
        column.append(&checkbox_toggle_row(
            &crate::shell::i18n::t(label_key),
            &crate::shell::i18n::t(desc_key),
            perf_bool(config_key),
            Rc::new(move |checked| {
                write_perf(&key, checked);
            }),
        ));
    }

    // Rotate Cover Art (lines 531-541): the checkbox shows the INVERTED
    // value (`checked: !Config.performance.rotateCoverArt`) and writes
    // `!checked`.
    column.append(&checkbox_toggle_row(
        &crate::shell::i18n::t("system.performance.disable_cover_rotation"),
        &crate::shell::i18n::t("system.performance.disable_cover_rotation_desc"),
        !perf_bool("rotateCoverArt"),
        Rc::new(|checked| {
            write_perf("rotateCoverArt", !checked);
        }),
    ));

    content.append(&column);
}

pub(super) fn build_system(_ui: &Rc<Ui>, content: &Box) {
    let column = Box::new(Orientation::Vertical, 8);
    column.set_hexpand(true);
    column.append(&section_header(&crate::shell::i18n::t(
        "settings.system.resources",
    )));
    column.append(&description_label(
        &crate::shell::i18n::t("system.resources.description"),
        false,
    ));

    let disks_list = Box::new(Orientation::Vertical, 4);
    disks_list.set_hexpand(true);
    column.append(&disks_list);

    let disks = system_disks();
    for (index, disk) in disks.iter().enumerate() {
        let row = Box::new(Orientation::Horizontal, 8);
        row.set_hexpand(true);

        // Disk path entry (lines 586-620): MONO font, commit replaces the
        // slot when the trimmed text differs.
        let rect = StyledRect::new("common");
        rect.set_radius(styling_radius(-2));
        rect.overlay.set_size_request(-1, 36);
        rect.overlay.set_hexpand(true);
        let entry = Entry::new();
        entry.add_css_class("tp-input");
        entry.add_css_class("sp-mono-input");
        entry.set_has_frame(false);
        entry.set_text(disk);
        entry.set_margin_start(8);
        entry.set_margin_end(8);
        entry.set_margin_top(8);
        entry.set_margin_bottom(8);
        let placeholder = crate::shell::i18n::t("system.disk_path_placeholder");
        entry.set_placeholder_text(Some(&placeholder));
        {
            let index_copy = index;
            entry.connect_activate(move |entry| {
                let trimmed = entry.text().to_string();
                let trimmed = trimmed.trim().to_string();
                if trimmed != system_disks()[index_copy] {
                    let mut new_disks = system_disks();
                    if let Some(slot) = new_disks.get_mut(index_copy) {
                        *slot = trimmed;
                    }
                    write_disks(&new_disks);
                }
            });
        }
        rect.set_child(&entry);
        row.append(&rect.overlay);

        // Remove button (lines 622-655): 36×36, visible only with >1 disk.
        if disks.len() > 1 {
            let remove = StyledRect::new("common");
            remove.set_radius(styling_radius(-2));
            remove.overlay.set_size_request(36, 36);
            remove.overlay.set_cursor_from_name(Some("pointer"));
            let trash = text_label(
                icons::TRASH,
                PHOSPHOR_FAMILY,
                14,
                None,
                &theme_common::resolve_color("error"),
            );
            trash.set_halign(gtk4::Align::Center);
            trash.set_valign(gtk4::Align::Center);
            remove.set_child(&trash);
            {
                let remove2 = remove.clone();
                let motion = gtk4::EventControllerMotion::new();
                motion.connect_enter(move |_, _, _| remove2.set_variant("focus"));
                let remove3 = remove.clone();
                motion.connect_leave(move |_| remove3.set_variant("common"));
                remove.overlay.add_controller(motion);
            }
            {
                let index_copy = index;
                let gesture = gtk4::GestureClick::new();
                gesture.connect_released(move |g, _, _, _| {
                    if g.current_button() == gdk::BUTTON_PRIMARY {
                        let mut new_disks = system_disks();
                        if index_copy < new_disks.len() {
                            new_disks.remove(index_copy);
                        }
                        write_disks(&new_disks);
                    }
                });
                remove.overlay.add_controller(gesture);
            }
            remove
                .overlay
                .set_tooltip_text(Some(&crate::shell::i18n::t("system.remove_disk")));
            row.append(&remove.overlay);
        }

        disks_list.append(&row);
    }

    // Add disk button (lines 659-700): primary/primaryfocus hover.
    let add = StyledRect::new("primary");
    add.set_radius(styling_radius(-2));
    add.overlay.set_size_request(-1, 36);
    add.overlay.set_cursor_from_name(Some("pointer"));
    add.overlay.set_halign(gtk4::Align::Start);
    let add_row = Box::new(Orientation::Horizontal, 6);
    add_row.set_halign(gtk4::Align::Center);
    add_row.set_valign(gtk4::Align::Center);
    add_row.set_margin_start(12);
    add_row.set_margin_end(12);
    let plus = text_label(icons::PLUS, PHOSPHOR_FAMILY, 14, None, &add.item_color());
    plus.set_valign(gtk4::Align::Center);
    add_row.append(&plus);
    let add_label = text_label(
        &crate::shell::i18n::t("system.add_disk"),
        &ui_font(),
        font_size(0),
        None,
        &add.item_color(),
    );
    add_label.set_valign(gtk4::Align::Center);
    add_row.append(&add_label);
    add.set_child(&add_row);
    {
        let add2 = add.clone();
        let plus2 = plus.clone();
        let label2 = add_label.clone();
        let motion = gtk4::EventControllerMotion::new();
        motion.connect_enter(move |_, _, _| {
            add2.set_variant("primaryfocus");
            add2.set_radius(styling_radius(-2));
            let item = add2.item_color();
            plus2.set_markup(&markup(icons::PLUS, PHOSPHOR_FAMILY, 14, None, &item));
            label2.set_markup(&markup(
                &crate::shell::i18n::t("system.add_disk"),
                &ui_font(),
                font_size(0),
                None,
                &item,
            ));
        });
        let add3 = add.clone();
        let plus3 = plus.clone();
        let label3 = add_label.clone();
        motion.connect_leave(move |_| {
            add3.set_variant("primary");
            add3.set_radius(styling_radius(-2));
            let item = add3.item_color();
            plus3.set_markup(&markup(icons::PLUS, PHOSPHOR_FAMILY, 14, None, &item));
            label3.set_markup(&markup(
                &crate::shell::i18n::t("system.add_disk"),
                &ui_font(),
                font_size(0),
                None,
                &item,
            ));
        });
        add.overlay.add_controller(motion);
    }
    {
        let gesture = gtk4::GestureClick::new();
        gesture.connect_released(move |g, _, _, _| {
            if g.current_button() == gdk::BUTTON_PRIMARY {
                let mut new_disks = system_disks();
                new_disks.push("/".to_string());
                write_disks(&new_disks);
            }
        });
        add.overlay.add_controller(gesture);
    }
    disks_list.append(&add.overlay);

    content.append(&column);
}
