//! compartido (`card_column` / `card_title` / `card_description`).

use super::*;

/// Shared card chrome: `pane` radius(0), content margins 14, spacing 8.
pub(super) fn card_column() -> Box {
    let column = Box::new(Orientation::Vertical, 8);
    column.set_margin_start(14);
    column.set_margin_end(14);
    column.set_margin_top(14);
    column.set_margin_bottom(14);
    column
}

pub(super) fn card_title(text: &str) -> Label {
    let label = markup_label(
        text,
        font_size(-1),
        Some(600),
        &ThemePalette::load().over_background,
    );
    label.set_xalign(0.0);
    label
}

pub(super) fn card_description(text: &str) -> Label {
    let label = markup_label(text, font_size(-2), None, &ThemePalette::load().outline);
    label.set_wrap(true);
    label.set_wrap_mode(pango::WrapMode::Word);
    label.set_xalign(0.0);
    label
}

/// Mods toggle card (:429-472): title/description column + On/Off button
/// (primary while mods are enabled). The button lives in a holder rebuilt by
/// `rebuild_toggle_button`.
pub(super) fn build_toggle_card(ui: &Rc<ModsUi>, col: &Box) {
    let card = StyledRect::new("pane");
    card.set_radius(styling_radius(0));
    card.overlay.set_hexpand(true);
    let row = Box::new(Orientation::Horizontal, 8);
    row.set_margin_start(14);
    row.set_margin_end(14);
    row.set_margin_top(14);
    row.set_margin_bottom(14);
    let texts = Box::new(Orientation::Vertical, 2);
    texts.set_hexpand(true);
    texts.set_valign(gtk4::Align::Center);
    texts.append(&card_title(&tr("mods.toggle_title")));
    texts.append(&card_description(&tr("mods.toggle_description")));
    row.append(&texts);
    let holder = Box::new(Orientation::Horizontal, 0);
    holder.set_valign(gtk4::Align::Center);
    row.append(&holder);
    ui.toggle_card_holder.replace(Some(holder));
    card.set_child(&row);
    col.append(&card.overlay);
}

pub(super) fn rebuild_toggle_button(ui: &Rc<ModsUi>) {
    let guard = ui.toggle_card_holder.borrow();
    let Some(holder) = guard.as_ref() else {
        return;
    };
    while let Some(child) = holder.first_child() {
        holder.remove(&child);
    }
    let enabled = ui.mods_enabled.get();
    let text = if enabled {
        tr("common.on")
    } else {
        tr("common.off")
    };
    let ui2 = Rc::clone(ui);
    let btn = action_button(
        ui,
        &text,
        enabled,
        false,
        true,
        None,
        Rc::new(move || {
            let next = !ui2.mods_enabled.get();
            op_set_mods_enabled(&ui2, next);
        }),
    );
    holder.append(&btn.overlay);
}

/// Install card (:474-544): persistent source Entry + Install button whose
/// extra enabled condition is a non-empty trimmed source.
pub(super) fn build_install_card(ui: &Rc<ModsUi>, col: &Box) {
    let card = StyledRect::new("pane");
    card.set_radius(styling_radius(0));
    card.overlay.set_hexpand(true);
    let column = card_column();
    column.append(&card_title(&tr("mods.package_source")));

    let row = Box::new(Orientation::Horizontal, 8);
    row.set_hexpand(true);

    let wrapper = StyledRect::new("common");
    wrapper.set_radius(styling_radius(-2));
    wrapper.overlay.set_hexpand(true);
    let entry = Entry::new();
    entry.add_css_class("mods-input");
    entry.set_has_frame(false);
    entry.set_size_request(-1, 38);
    entry.set_placeholder_text(Some(&tr("mods.source_placeholder")));
    entry.set_margin_start(12);
    entry.set_margin_end(12);
    entry.set_margin_top(8);
    entry.set_margin_bottom(8);
    wrapper.set_child(&entry);
    ui.source_input.replace(Some(entry.clone()));
    {
        // `activeFocus ? "focus" : "common"` (:515).
        let focus = EventControllerFocus::new();
        let wrapper_in = wrapper.clone();
        focus.connect_enter(move |_| {
            wrapper_in.set_variant("focus");
            wrapper_in.set_radius(styling_radius(-2));
            wrapper_in.overlay.queue_draw();
        });
        let wrapper_out = wrapper.clone();
        focus.connect_leave(move |_| {
            wrapper_out.set_variant("common");
            wrapper_out.set_radius(styling_radius(-2));
            wrapper_out.overlay.queue_draw();
        });
        entry.add_controller(focus);
    }
    {
        // `onAccepted` (:520-525): non-empty trimmed source → install confirm.
        let ui2 = Rc::clone(ui);
        entry.connect_activate(move |entry| {
            let source = entry.text();
            let source = source.trim();
            if !source.is_empty() {
                ask_confirm(&ui2, "install", None, source);
            }
        });
    }
    row.append(&wrapper.overlay);

    let ui_btn_extra = Rc::clone(ui);
    let ui_btn_click = Rc::clone(ui);
    let install_btn = action_button(
        ui,
        &tr("mods.install"),
        true,
        false,
        false,
        Some(Rc::new(move || {
            ui_btn_extra
                .source_input
                .borrow()
                .as_ref()
                .map(|e| !e.text().trim().is_empty())
                .unwrap_or(false)
        })),
        Rc::new(move || {
            let source = ui_btn_click
                .source_input
                .borrow()
                .as_ref()
                .map(|e| e.text().trim().to_string())
                .unwrap_or_default();
            if !source.is_empty() {
                ask_confirm(&ui_btn_click, "install", None, &source);
            }
        }),
    );
    install_btn.overlay.set_valign(gtk4::Align::Center);
    row.append(&install_btn.overlay);

    column.append(&row);
    column.append(&card_description(&tr("mods.trust_warning")));
    card.set_child(&column);
    col.append(&card.overlay);
}

/// Bypass card (:546-589): same chrome as the toggle card.
pub(super) fn build_bypass_card(ui: &Rc<ModsUi>, col: &Box) {
    let card = StyledRect::new("pane");
    card.set_radius(styling_radius(0));
    card.overlay.set_hexpand(true);
    let row = Box::new(Orientation::Horizontal, 8);
    row.set_margin_start(14);
    row.set_margin_end(14);
    row.set_margin_top(14);
    row.set_margin_bottom(14);
    let texts = Box::new(Orientation::Vertical, 2);
    texts.set_hexpand(true);
    texts.set_valign(gtk4::Align::Center);
    texts.append(&card_title(&tr("mods.bypass_title")));
    texts.append(&card_description(&tr("mods.bypass_description")));
    row.append(&texts);
    let holder = Box::new(Orientation::Horizontal, 0);
    holder.set_valign(gtk4::Align::Center);
    row.append(&holder);
    ui.bypass_card_holder.replace(Some(holder));
    card.set_child(&row);
    col.append(&card.overlay);
}

pub(super) fn rebuild_bypass_button(ui: &Rc<ModsUi>) {
    let guard = ui.bypass_card_holder.borrow();
    let Some(holder) = guard.as_ref() else {
        return;
    };
    while let Some(child) = holder.first_child() {
        holder.remove(&child);
    }
    let enabled = ui.bypass_version_check.get();
    let text = if enabled {
        tr("common.on")
    } else {
        tr("common.off")
    };
    let ui2 = Rc::clone(ui);
    let btn = action_button(
        ui,
        &text,
        enabled,
        false,
        true,
        None,
        Rc::new(move || {
            let next = !ui2.bypass_version_check.get();
            op_set_bypass(&ui2, next);
        }),
    );
    holder.append(&btn.overlay);
}
