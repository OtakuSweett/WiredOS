//! orden persistente.

use super::*;

/// Sort row: count label (DemiBold -1), spacer, SearchInput w220 (visible
/// with installed mods), sort cycle button. The count label and search box
/// are persistent; only the sort button is rebuilt (its text tracks
/// `sortMode`).
pub(super) fn build_sort_row(ui: &Rc<ModsUi>, col: &Box) {
    let row = Box::new(Orientation::Horizontal, 8);
    row.set_margin_top(2);
    row.set_hexpand(true);

    let count = markup_label(
        "",
        font_size(-1),
        Some(600),
        &ThemePalette::load().over_background,
    );
    count.set_xalign(0.0);
    count.set_valign(gtk4::Align::Center);
    row.append(&count);
    ui.count_label.replace(Some(count));

    let spacer = Box::new(Orientation::Horizontal, 0);
    spacer.set_hexpand(true);
    row.append(&spacer);

    // entry fontSize(0) overBackground, placeholder outline, Escape clears.
    let search = StyledRect::new("pane");
    search.set_radius(styling_radius(4));
    search.overlay.set_size_request(220, 48);
    search.overlay.set_visible(false);
    let search_entry = Entry::new();
    search_entry.add_css_class("mods-search-input");
    search_entry.set_has_frame(false);
    search_entry.set_placeholder_text(Some(&tr("mods.search")));
    search_entry.set_margin_start(8);
    search_entry.set_margin_end(8);
    search_entry.set_margin_top(8);
    search_entry.set_margin_bottom(8);
    search.set_child(&search_entry);
    ui.search_wrapper.replace(Some(search.clone()));
    {
        let ui2 = Rc::clone(ui);
        search_entry.connect_changed(move |entry| {
            let text = entry.text().to_string();
            if let Ok(mut cur) = ui2.search_query.try_borrow_mut() {
                *cur = text;
            } else {
                // Re-entrant borrow: defer one idle tick (never panic).
                let ui3 = Rc::clone(&ui2);
                let t = text.clone();
                glib::idle_add_local_once(move || {
                    if let Ok(mut cur) = ui3.search_query.try_borrow_mut() {
                        *cur = t;
                    }
                    rebuild_list(&ui3);
                });
                return;
            }
            rebuild_list(&ui2);
        });
    }
    {
        let key = EventControllerKey::new();
        let entry_c = search_entry.downgrade();
        key.connect_key_pressed(move |_, key_val, _, _| {
            if key_val == gtk4::gdk::Key::Escape {
                if let Some(entry) = entry_c.upgrade() {
                    entry.set_text("");
                }
                return glib::Propagation::Stop;
            }
            glib::Propagation::Proceed
        });
        search_entry.add_controller(key);
    }
    row.append(&search.overlay);

    let holder = Box::new(Orientation::Horizontal, 0);
    holder.set_valign(gtk4::Align::Center);
    row.append(&holder);
    ui.sort_button_holder.replace(Some(holder));
    ui.sort_row_holder.replace(Some(row.clone()));

    col.append(&row);
}

pub(super) fn rebuild_sort_row(ui: &Rc<ModsUi>) {
    if let Some(count) = ui.count_label.borrow().as_ref() {
        let text = tr_arg("mods.installed_count", &ui.mods.borrow().len().to_string());
        count.set_markup(&span_markup(
            &text,
            font_size(-1),
            Some(600),
            &ThemePalette::load().over_background,
        ));
    }
    if let Some(search) = ui.search_wrapper.borrow().as_ref() {
        search.overlay.set_visible(!ui.mods.borrow().is_empty());
    }
    let guard = ui.sort_button_holder.borrow();
    let Some(holder) = guard.as_ref() else {
        return;
    };
    while let Some(child) = holder.first_child() {
        holder.remove(&child);
    }
    let has_mods = !ui.mods.borrow().is_empty();
    holder.set_visible(has_mods);
    if !has_mods {
        return;
    }
    let mode = ui.sort_mode.borrow();
    let text = match mode.as_str() {
        "name" => tr("mods.sort_name"),
        "state" => tr("mods.sort_state"),
        _ => tr("mods.sort_load_order"),
    };
    drop(mode);
    let ui2 = Rc::clone(ui);
    let btn = action_button(
        ui,
        &text,
        false,
        false,
        true,
        None,
        Rc::new(move || {
            let next = match ui2.sort_mode.borrow().as_str() {
                "name" => "state",
                "state" => "loadOrder",
                _ => "name",
            };
            *ui2.sort_mode.borrow_mut() = next.to_string();
            rebuild_all(&ui2);
        }),
    );
    holder.append(&btn.overlay);
}
