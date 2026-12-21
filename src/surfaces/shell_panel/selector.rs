//! Selector de celdas y lista de monitores: `selector_row` (port de
//! `SelectorRow`), `screen_list_row` (port de `ScreenListRow`) y sus
//! helpers puros (`selected_index`, `scale_from_slider`, `toggle_screen`,
//! `screen_names`).

use super::*;

// ── Pure helpers (unit-tested) ──

/// else index 0 (so an unmatched value still highlights the first cell).
pub(super) fn selected_index(values: &[&str], current: &str) -> usize {
    values.iter().position(|v| *v == current).unwrap_or(0)
}

pub(super) fn scale_from_slider(value: f64) -> f64 {
    (value * 0.2 * 100.0).round() / 100.0
}

pub(super) fn toggle_screen(list: &mut Vec<String>, name: &str) {
    match list.iter().position(|s| s == name) {
        Some(idx) => {
            list.remove(idx);
        }
        None => list.push(name.to_string()),
    }
}

/// enumerates; `gdk::Display::monitors()` in display order).
fn screen_names() -> Vec<String> {
    let Some(display) = gdk::Display::default() else {
        return Vec::new();
    };
    let list = display.monitors();
    let mut names = Vec::new();
    for i in 0..list.n_items() {
        if let Some(monitor) = list.item(i).and_then(|o| o.downcast::<gdk::Monitor>().ok())
            && let Some(connector) = monitor.connector()
        {
            names.push(connector.to_string());
        }
    }
    names
}

pub(super) struct SelectorOption {
    /// i18n key of the cell label.
    pub(super) label_key: &'static str,
    /// Stored config value.
    pub(super) value: &'static str,
    pub(super) icon: Option<&'static str>,
}

/// Optional `fontSize(-1)` Medium overSurfaceVariant label + a row of
/// fillWidth h36 cells (spacing 4). Cells: selected → `primary` with
/// `radius(0)/2`, hovered → `focus`, else `common`, all with `enableShadow`
/// and `radius(0)`; 14px icon at left margin 12 (hidden when empty); bold
/// `fontSize(0)` label centred — both in the variant's item colour. Click
/// the same re-evaluation).
pub(super) fn selector_row(
    ui: &Rc<Ui>,
    label_key: &str,
    module: &'static str,
    key: &'static str,
    default: &str,
    options: &[SelectorOption],
    affects_visibility: bool,
) -> Box {
    let column = Box::new(Orientation::Vertical, 4);
    column.set_hexpand(true);
    if !label_key.is_empty() {
        let label = text_label(
            &crate::shell::i18n::t(label_key),
            &ui_font(),
            font_size(-1),
            Some(500),
            &theme_common::resolve_color("overSurfaceVariant"),
        );
        label.set_halign(gtk4::Align::Start);
        column.append(&label);
    }
    let row = Box::new(Orientation::Horizontal, 4);
    row.set_hexpand(true);
    column.append(&row);

    let current: Rc<RefCell<String>> = Rc::new(RefCell::new(shell_string(module, key, default)));

    struct SelectorCell {
        rect: StyledRect,
        icon: Option<Label>,
        /// Icon glyph (kept for re-markup on variant changes).
        icon_glyph: &'static str,
        label: Label,
        /// Plain label text (kept for re-markup on variant changes).
        label_text: String,
        hovered: Rc<Cell<bool>>,
    }
    let cells: Rc<RefCell<Vec<SelectorCell>>> = Rc::new(RefCell::new(Vec::new()));

    let sync_cells: Rc<RefCell<Vec<SelectorCell>>> = Rc::clone(&cells);
    let sync_current: Rc<RefCell<String>> = Rc::clone(&current);
    // Owned `'static` value list so the sync closure needs no borrow of the
    // (shorter-lived) `options` slice.
    let option_values: Vec<&'static str> = options.iter().map(|o| o.value).collect();
    let sync: Rc<dyn Fn()> = Rc::new(move || {
        let cur = sync_current.borrow().clone();
        let selected_idx = selected_index(&option_values, &cur);
        for (i, cell) in sync_cells.borrow().iter().enumerate() {
            let is_selected = i == selected_idx;
            let variant = if is_selected {
                "primary"
            } else if cell.hovered.get() {
                "focus"
            } else {
                "common"
            };
            cell.rect.set_variant(variant);
            // (`radius: isSelected ? radius(0)/2 : radius(0)`) wins.
            cell.rect.set_radius(if is_selected {
                crate::theme::styling_radius(0) / 2.0
            } else {
                crate::theme::styling_radius(0)
            });
            let item = cell.rect.item_color();
            if let Some(icon) = &cell.icon {
                icon.set_markup(&markup(cell.icon_glyph, PHOSPHOR_FAMILY, 14, None, &item));
            }
            cell.label.set_markup(&markup(
                &cell.label_text,
                &ui_font(),
                font_size(0),
                Some(700),
                &item,
            ));
        }
    });

    for option in options.iter() {
        let rect = StyledRect::new("common");
        rect.set_enable_shadow(true);
        rect.set_radius(crate::theme::styling_radius(0));
        rect.overlay.set_size_request(-1, 36);
        rect.overlay.set_hexpand(true);
        rect.overlay.set_cursor_from_name(Some("pointer"));

        // Icon overlay: left margin 12, vertical centre, hidden when empty.
        let icon_label = if let Some(glyph) = option.icon {
            let icon = text_label(glyph, PHOSPHOR_FAMILY, 14, None, &rect.item_color());
            icon.set_halign(gtk4::Align::Start);
            icon.set_valign(gtk4::Align::Center);
            icon.set_margin_start(12);
            rect.set_child(&icon);
            Some(icon)
        } else {
            None
        };

        // Label overlay: centred, bold, item colour.
        let label = text_label(
            &crate::shell::i18n::t(option.label_key),
            &ui_font(),
            font_size(0),
            Some(700),
            &rect.item_color(),
        );
        label.set_halign(gtk4::Align::Center);
        label.set_valign(gtk4::Align::Center);
        rect.set_child(&label);

        let hovered = Rc::new(Cell::new(false));
        let sync_hover = Rc::clone(&sync);
        crate::surfaces::network::wifi::add_motion_hover(&rect, &hovered, &sync_hover);

        {
            let gesture = gtk4::GestureClick::new();
            let ui = Rc::clone(ui);
            let current = Rc::clone(&current);
            let sync = Rc::clone(&sync);
            let module = module.to_string();
            let key = key.to_string();
            let value = option.value.to_string();
            gesture.connect_released(move |g, _, _, _| {
                if g.current_button() != gdk::BUTTON_PRIMARY {
                    return;
                }
                if value != *current.borrow() {
                    write_shell(
                        &ui,
                        &module,
                        &key,
                        Value::String(value.clone()),
                        affects_visibility,
                    );
                }
                *current.borrow_mut() = value.clone();
                sync();
            });
            rect.overlay.add_controller(gesture);
        }

        cells.borrow_mut().push(SelectorCell {
            rect,
            icon: icon_label,
            icon_glyph: option.icon.unwrap_or(""),
            label,
            label_text: crate::shell::i18n::t(option.label_key),
            hovered,
        });
    }

    sync();
    column
}

/// Label + always-visible `shell.screens_empty` hint (`fontSize(-2)` outline,
/// 4 bottom margin) + a wrapping FlowBox (spacing 4) of chips. Chips:
/// selected (non-empty list containing the name) → `primary`, hovered →
/// `focus`, else `common`; width = label + 24 (12px margins), h32,
/// `radius(-2)`; `fontSize(-1)` label, bold when selected, item colour.
/// `onScreensChanged` handler has no change guard).
pub(super) fn screen_list_row(
    ui: &Rc<Ui>,
    label_key: &str,
    module: &'static str,
    key: &'static str,
) -> Box {
    let column = Box::new(Orientation::Vertical, 4);
    column.set_hexpand(true);

    let label = text_label(
        &crate::shell::i18n::t(label_key),
        &ui_font(),
        font_size(-1),
        Some(500),
        &theme_common::resolve_color("overSurfaceVariant"),
    );
    label.set_halign(gtk4::Align::Start);
    column.append(&label);

    let empty = text_label(
        &crate::shell::i18n::t("shell.screens_empty"),
        &ui_font(),
        font_size(-2),
        None,
        &theme_common::resolve_color("outline"),
    );
    empty.set_halign(gtk4::Align::Start);
    empty.set_margin_bottom(4);
    column.append(&empty);

    let flow = FlowBox::new();
    flow.set_selection_mode(gtk4::SelectionMode::None);
    flow.set_max_children_per_line(100);
    flow.set_row_spacing(4);
    flow.set_column_spacing(4);
    flow.set_hexpand(true);
    column.append(&flow);

    let selected: Rc<RefCell<Vec<String>>> = Rc::new(RefCell::new(shell_strings(module, key, &[])));

    struct Chip {
        rect: StyledRect,
        label: Label,
        name: String,
        hovered: Rc<Cell<bool>>,
    }
    let chips: Rc<RefCell<Vec<Chip>>> = Rc::new(RefCell::new(Vec::new()));

    let sync_chips: Rc<RefCell<Vec<Chip>>> = Rc::clone(&chips);
    let sync_selected: Rc<RefCell<Vec<String>>> = Rc::clone(&selected);
    let sync: Rc<dyn Fn()> = Rc::new(move || {
        let list = sync_selected.borrow();
        for chip in sync_chips.borrow().iter() {
            let is_selected = !list.is_empty() && list.iter().any(|s| s == &chip.name);
            let variant = if is_selected {
                "primary"
            } else if chip.hovered.get() {
                "focus"
            } else {
                "common"
            };
            chip.rect.set_variant(variant);
            chip.rect.set_radius(crate::theme::styling_radius(-2));
            let item = chip.rect.item_color();
            chip.label.set_markup(&markup(
                &chip.name,
                &ui_font(),
                font_size(-1),
                if is_selected { Some(700) } else { None },
                &item,
            ));
        }
    });

    for name in screen_names() {
        let rect = StyledRect::new("common");
        rect.set_radius(crate::theme::styling_radius(-2));
        rect.overlay.set_size_request(-1, 32);
        rect.overlay.set_cursor_from_name(Some("pointer"));
        // `width: screenLabel.implicitWidth + 24` ≡ label + 12px margins.
        let chip_label = text_label(&name, &ui_font(), font_size(-1), None, &rect.item_color());
        chip_label.set_halign(gtk4::Align::Center);
        chip_label.set_valign(gtk4::Align::Center);
        chip_label.set_margin_start(12);
        chip_label.set_margin_end(12);
        rect.set_child(&chip_label);

        let hovered = Rc::new(Cell::new(false));
        let sync_hover = Rc::clone(&sync);
        crate::surfaces::network::wifi::add_motion_hover(&rect, &hovered, &sync_hover);

        {
            let gesture = gtk4::GestureClick::new();
            let ui = Rc::clone(ui);
            let selected = Rc::clone(&selected);
            let sync = Rc::clone(&sync);
            let module = module.to_string();
            let key = key.to_string();
            let name = name.clone();
            gesture.connect_released(move |g, _, _, _| {
                if g.current_button() != gdk::BUTTON_PRIMARY {
                    return;
                }
                let mut list = selected.borrow().clone();
                toggle_screen(&mut list, &name);
                *selected.borrow_mut() = list.clone();
                write_shell(
                    &ui,
                    &module,
                    &key,
                    Value::Array(
                        list.iter()
                            .map(|s| Value::String(s.clone()))
                            .collect::<Vec<Value>>(),
                    ),
                    false,
                );
                sync();
            });
            rect.overlay.add_controller(gesture);
        }

        flow.insert(&rect.overlay, -1);
        chips.borrow_mut().push(Chip {
            rect,
            label: chip_label,
            name,
            hovered,
        });
    }

    sync();
    column
}
