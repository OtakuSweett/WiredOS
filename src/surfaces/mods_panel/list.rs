//! indicadores de drop y reconstrucción.

use super::*;

/// Row pitch for drag reorder: row height 54 + list spacing 4 (:819).
pub(super) const ROW_PITCH: f64 = 58.0;

/// List card chrome: `pane` radius(0) with the empty-state column and the
/// row list as persistent children.
pub(super) fn build_list_card(ui: &Rc<ModsUi>, col: &Box) {
    let card = StyledRect::new("pane");
    card.set_radius(styling_radius(0));
    card.overlay.set_hexpand(true);

    let empty = Box::new(Orientation::Vertical, 10);
    empty.set_halign(gtk4::Align::Center);
    empty.set_valign(gtk4::Align::Center);
    empty.set_size_request(420, -1);
    empty.set_margin_top(24);
    empty.set_margin_bottom(24);
    empty.set_visible(false);
    card.set_child(&empty);
    ui.empty_state.replace(Some(empty));

    let list = Box::new(Orientation::Vertical, 4);
    list.set_margin_start(8);
    list.set_margin_end(8);
    list.set_margin_top(8);
    list.set_margin_bottom(8);
    card.set_child(&list);
    ui.list_box.replace(Some(list));
    ui.list_card.replace(Some(card.clone()));

    col.append(&card.overlay);
}

/// `root.stateLabel` for a row plus its `srItem` surface colour (the row
/// variant decides the text colour: `modRow.item`).
pub(super) fn row_item_color(variant: &str) -> String {
    item_color(variant)
}

pub(super) fn rebuild_list(ui: &Rc<ModsUi>) {
    let guard = ui.list_box.borrow();
    let Some(list_box) = guard.as_ref() else {
        return;
    };
    while let Some(child) = list_box.first_child() {
        list_box.remove(&child);
    }
    ui.rows.borrow_mut().clear();

    let filtered = filtered_mods(
        &ui.mods.borrow(),
        &ui.search_query.borrow(),
        &ui.sort_mode.borrow(),
    );

    // Empty state (:633-659): visible once loaded with no matches.
    if let Some(empty) = ui.empty_state.borrow().as_ref() {
        while let Some(child) = empty.first_child() {
            empty.remove(&child);
        }
        let show = ui.loaded.get() && filtered.is_empty();
        empty.set_visible(show);
        if show {
            let icon_cell: Rc<RefCell<String>> =
                Rc::new(RefCell::new(ThemePalette::load().outline));
            let icon = phosphor_icon(icons::PUZZLE_PIECE, 28.0, 28, 28, icon_cell);
            icon.set_halign(gtk4::Align::Center);
            empty.append(&icon);
            let text = if ui.mods.borrow().is_empty() {
                tr("mods.empty")
            } else {
                tr("mods.no_matches")
            };
            let label = markup_label(&text, font_size(-1), None, &ThemePalette::load().outline);
            label.set_halign(gtk4::Align::Center);
            label.set_wrap(true);
            label.set_wrap_mode(pango::WrapMode::Word);
            label.set_xalign(0.5);
            empty.append(&label);
        }
    }

    let selected_id = ui.selected_id.borrow().clone();
    let selected = selected_mod(&ui.mods.borrow(), &selected_id);
    let effective_id = selected
        .as_ref()
        .and_then(|m| m.get("id").and_then(Value::as_str))
        .unwrap_or("")
        .to_string();

    for (index, m) in filtered.iter().enumerate() {
        list_box.append(&mod_row(ui, m, index, &effective_id).overlay);
    }
}

/// One `modRow` delegate (:672-844): h54 radius(-2) row with drag handle
/// (load-order mode only), status rail, name/state column and the
/// enable/disable button. A `focus` overlay rect marks the drop target while
/// dragging.
pub(super) fn mod_row(ui: &Rc<ModsUi>, m: &Value, index: usize, effective_id: &str) -> StyledRect {
    let id = mod_str(m, "id");
    let name = mod_str(m, "name");
    let enabled = mod_bool(m, "enabled");
    let current = id == effective_id;

    let rect = StyledRect::new(if current { "primary" } else { "common" });
    rect.set_radius(styling_radius(-2));
    rect.overlay.set_size_request(-1, 54);
    rect.overlay.set_hexpand(true);

    // Drop target indicator (:696-702): `focus` surface over the row while
    // another dragged row would land here.
    let indicator = StyledRect::new("focus");
    indicator.set_radius(styling_radius(-2));
    indicator.overlay.set_visible(false);
    rect.set_child(&indicator.overlay);

    let item = row_item_color(if current { "primary" } else { "common" });
    let item_cell: Rc<RefCell<String>> = Rc::new(RefCell::new(item.clone()));

    let row = Box::new(Orientation::Horizontal, 10);
    row.set_margin_start(10);
    row.set_margin_end(8);

    // Drag handle (:721-752): visible in load-order mode without a search
    // query; opacity 0.6 resting, 1 while dragging.
    let show_handle =
        ui.sort_mode.borrow().as_str() == "loadOrder" && ui.search_query.borrow().is_empty();
    let handle_cell: Rc<RefCell<String>> = Rc::new(RefCell::new(item.clone()));
    let handle = phosphor_icon(icons::DOTS_NINE, 17.0, 20, 54, Rc::clone(&handle_cell));
    handle.set_valign(gtk4::Align::Center);
    handle.set_visible(show_handle);
    if show_handle {
        handle.set_opacity(0.6);
        wire_row_drag(ui, &handle, &id, index, m);
    }
    row.append(&handle);

    // Status rail (:754-763).
    let rail_color: Rc<RefCell<String>> = Rc::new(RefCell::new(state_color(Some(m))));
    let rail = status_rail(rail_color);
    row.append(&rail);

    let texts = Box::new(Orientation::Vertical, 1);
    texts.set_hexpand(true);
    texts.set_valign(gtk4::Align::Center);
    let name_label = markup_label(&name, font_size(-1), Some(600), &item);
    name_label.set_ellipsize(pango::EllipsizeMode::End);
    name_label.set_xalign(0.0);
    texts.append(&name_label);
    let version = mod_str(m, "version");
    let version = if version.is_empty() {
        tr("mods.unknown_version")
    } else {
        version
    };
    let sub_label = markup_label(
        &format!("{version} · {}", state_label(Some(m))),
        font_size(-2),
        None,
        &item,
    );
    sub_label.set_opacity(0.7);
    sub_label.set_ellipsize(pango::EllipsizeMode::End);
    sub_label.set_xalign(0.0);
    texts.append(&sub_label);
    row.append(&texts);

    // Enable/disable button (:791-805).
    let ui2 = Rc::clone(ui);
    let id2 = id.to_string();
    let btn_text = if enabled {
        tr("mods.disable")
    } else {
        tr("mods.enable")
    };
    let btn = action_button(
        ui,
        &btn_text,
        !enabled,
        false,
        true,
        Some(Rc::new(move || {
            let mods = ui2.mods.borrow();
            let Some(cur) = mods
                .iter()
                .find(|x| x.get("id").and_then(Value::as_str) == Some(id2.as_str()))
            else {
                return false;
            };
            if ui2.busy.get() {
                return false;
            }
            mod_bool(cur, "enabled")
                || (mod_bool(cur, "valid")
                    && (mod_bool(cur, "compatible") || ui2.bypass_version_check.get())
                    && dependencies_ready(cur))
        })),
        {
            let ui3 = Rc::clone(ui);
            let id3 = id.to_string();
            let enabled_copy = enabled;
            let source = mod_str(m, "source");
            Rc::new(move || {
                *ui3.selected_id.borrow_mut() = id3.clone();
                if enabled_copy {
                    op_set_enabled(&ui3, &id3, false);
                } else {
                    ask_confirm(&ui3, "enable", None, &source);
                }
            })
        },
    );
    btn.overlay.set_valign(gtk4::Align::Center);
    row.append(&btn.overlay);

    rect.set_child(&row);

    // Row click (:704-713): select the mod.
    {
        let ui4 = Rc::clone(ui);
        let id4 = id.to_string();
        let gesture = GestureClick::new();
        gesture.connect_released(move |g, _, _, _| {
            if g.current_button() == gdk::BUTTON_PRIMARY {
                *ui4.selected_id.borrow_mut() = id4.clone();
                rebuild_all(&ui4);
            }
        });
        rect.overlay.add_controller(gesture);
    }
    {
        // Hover sync (:683-684): common/focus unless current.
        let hovered = Rc::new(Cell::new(false));
        let rect_c = rect.clone();
        let current_copy = current;
        let hovered_c = Rc::clone(&hovered);
        let sync: Rc<dyn Fn()> = Rc::new(move || {
            if current_copy {
                return;
            }
            let variant = if hovered_c.get() { "focus" } else { "common" };
            rect_c.set_variant(variant);
            rect_c.set_radius(styling_radius(-2));
            *item_cell.borrow_mut() = row_item_color(variant);
            *handle_cell.borrow_mut() = row_item_color(variant);
            rect_c.overlay.queue_draw();
        });
        add_motion_hover(&rect, &hovered, &sync);
    }

    ui.rows.borrow_mut().push(ModRowHandle {
        id: id.clone(),
        index,
        drop_indicator: indicator,
    });
    rect
}

/// Drag reorder wiring (:731-751, :808-843). The preview is a `primary`
/// card on the list-card overlay that tracks the pointer vertically; the
/// drop index derives from its position (pitch 58). On release the mod moves
/// to the landing slot when it differs from the origin.
pub(super) fn wire_row_drag(
    ui: &Rc<ModsUi>,
    handle: &DrawingArea,
    id: &str,
    index: usize,
    m: &Value,
) {
    let name = mod_str(m, "name");
    let ui_begin = Rc::clone(ui);
    let id_begin = id.to_string();
    let handle_c = handle.clone();
    let drag = GestureDrag::new();
    drag.connect_drag_begin(move |_, _, _| {
        if ui_begin.busy.get() {
            return;
        }
        *ui_begin.dragging_id.borrow_mut() = id_begin.clone();
        ui_begin.drop_index.set(index as i32);
        // Preview: primary surface the size of the row, positioned at the
        // row's slot inside the list-card overlay (row x/y inside the card:
        // list margins 8, pitch 58).
        let preview = StyledRect::new("primary");
        preview.set_radius(styling_radius(-2));
        preview.overlay.set_size_request(-1, 54);
        preview.overlay.set_halign(gtk4::Align::Fill);
        preview.overlay.set_margin_start(8);
        preview.overlay.set_margin_end(8);
        preview
            .overlay
            .set_margin_top(8 + index as i32 * ROW_PITCH as i32);
        let label = markup_label(&name, font_size(-1), Some(600), &item_color("primary"));
        label.set_margin_start(10);
        label.set_margin_end(10);
        label.set_valign(gtk4::Align::Center);
        label.set_ellipsize(pango::EllipsizeMode::End);
        label.set_xalign(0.0);
        preview.set_child(&label);
        if let Some(card) = ui_begin.list_card.borrow().as_ref() {
            card.overlay.add_overlay(&preview.overlay);
            *ui_begin.drag_preview.borrow_mut() = Some(preview);
        }
        handle_c.set_opacity(1.0);
        sync_drop_indicators(&ui_begin);
    });
    {
        let ui2 = Rc::clone(ui);
        let current_top = Rc::new(Cell::new(f64::NAN));
        drag.connect_drag_update(move |_, dx, dy| {
            let _ = dx;
            if ui2.dragging_id.borrow().is_empty() {
                return;
            }
            let top = if current_top.get().is_nan() {
                ui2.drag_preview
                    .borrow()
                    .as_ref()
                    .map(|p| f64::from(p.overlay.margin_top()))
                    .unwrap_or(8.0)
                    + dy
            } else {
                current_top.get() + dy
            };
            current_top.set(top);
            // `onYChanged` (:816-822): slot = round((y - modList.y) / pitch),
            // clamped to the list bounds.
            let slot = ((top - 8.0) / ROW_PITCH).round() as i32;
            let len = ui2.mods.borrow().len() as i32;
            let clamped = slot.clamp(0, len.saturating_sub(1).max(0));
            ui2.drop_index.set(clamped);
            if let Some(preview) = ui2.drag_preview.borrow().as_ref() {
                preview.overlay.set_margin_top(top as i32);
            }
            sync_drop_indicators(&ui2);
        });
    }
    {
        let ui3 = Rc::clone(ui);
        let id3 = id.to_string();
        drag.connect_drag_end(move |_, _, _| {
            let landing = ui3.drop_index.get();
            *ui3.dragging_id.borrow_mut() = String::new();
            ui3.drop_index.set(-1);
            if let Some(preview) = ui3.drag_preview.borrow_mut().take()
                && let Some(card) = ui3.list_card.borrow().as_ref()
            {
                card.overlay.remove_overlay(&preview.overlay);
            }
            rebuild_list(&ui3);
            if landing >= 0 && landing != index as i32 {
                op_move_to(&ui3, &id3, landing);
            }
        });
    }
    handle.add_controller(drag);
}

/// Drop-target indicators (:677-680, :696-702): the `focus` overlay shows on
/// the row that would receive the dragged mod.
pub(super) fn sync_drop_indicators(ui: &Rc<ModsUi>) {
    let dragging = ui.dragging_id.borrow();
    let drop_index = ui.drop_index.get();
    for handle in ui.rows.borrow().iter() {
        let show = !dragging.is_empty()
            && dragging.as_str() != handle.id.as_str()
            && drop_index == handle.index as i32;
        handle.drop_indicator.overlay.set_visible(show);
    }
}
