//! (error → rebuild → restart → statusMessageKey → statusMessage).

use super::*;

/// Banner text priority (:399-411): errorMessage → rebuild_required →
/// restart_required/restart_base_required → statusMessageKey → statusMessage.
pub(super) fn banner_text(ui: &Rc<ModsUi>) -> String {
    if !ui.error_message.borrow().is_empty() {
        return ui.error_message.borrow().clone();
    }
    if !ui.generation_current.get() {
        return tr_arg("mods.rebuild_required", &ui.generation_error.borrow());
    }
    if ui.restart_required.get() {
        return if ui.mods_enabled.get() {
            tr("mods.restart_required")
        } else {
            tr("mods.restart_base_required")
        };
    }
    let key = ui.status_message_key.borrow();
    if !key.is_empty() {
        return tr(&key);
    }
    ui.status_message.borrow().clone()
}

/// Rebuilds the banner holder: visible when generation is stale, a restart
/// is pending, or any message field is set (:374-377). Error/stale state
/// renders on the `focus` variant with the error colour; the rest on
/// `common`. Trailing Rebuild/Restart-now buttons are conditional.
pub(super) fn rebuild_banner(ui: &Rc<ModsUi>) {
    let guard = ui.status_banner_holder.borrow();
    let Some(holder) = guard.as_ref() else {
        return;
    };
    while let Some(child) = holder.first_child() {
        holder.remove(&child);
    }
    let error = !ui.error_message.borrow().is_empty();
    let err_state = error || !ui.generation_current.get();
    let visible = err_state
        || ui.restart_required.get()
        || !ui.status_message.borrow().is_empty()
        || !ui.status_message_key.borrow().is_empty();
    holder.set_visible(visible);
    if !visible {
        return;
    }

    let rect = StyledRect::new(if err_state { "focus" } else { "common" });
    rect.set_radius(styling_radius(-2));
    rect.overlay.set_hexpand(true);

    let row = Box::new(Orientation::Horizontal, 10);
    row.set_margin_start(9);
    row.set_margin_end(9);
    row.set_margin_top(9);
    row.set_margin_bottom(9);

    let pal_now = ThemePalette::load();
    let (glyph, color): (&str, String) = if err_state {
        (icons::ALERT, pal_now.error.clone())
    } else if ui.restart_required.get() {
        (
            icons::ARROW_COUNTER_CLOCKWISE,
            pal_now.over_background.clone(),
        )
    } else {
        (icons::ACCEPT, pal_now.over_background.clone())
    };
    let icon_cell: Rc<RefCell<String>> = Rc::new(RefCell::new(color));
    let icon = phosphor_icon(glyph, 16.0, 16, 16, icon_cell);
    icon.set_valign(gtk4::Align::Center);
    row.append(&icon);

    let text_color = if err_state {
        ThemePalette::load().error
    } else {
        ThemePalette::load().over_background
    };
    let label = markup_label(&banner_text(ui), font_size(-1), None, &text_color);
    label.set_hexpand(true);
    label.set_valign(gtk4::Align::Center);
    label.set_wrap(true);
    label.set_wrap_mode(pango::WrapMode::Word);
    label.set_xalign(0.0);
    row.append(&label);

    if !ui.generation_current.get() {
        let ui2 = Rc::clone(ui);
        let btn = action_button(
            ui,
            &tr("mods.rebuild"),
            true,
            false,
            true,
            None,
            Rc::new(move || op_rebuild(&ui2)),
        );
        btn.overlay.set_valign(gtk4::Align::Center);
        row.append(&btn.overlay);
    }
    if ui.restart_required.get() {
        let ui2 = Rc::clone(ui);
        let btn = action_button(
            ui,
            &tr("mods.restart_now"),
            true,
            false,
            true,
            None,
            Rc::new(move || restart(&ui2)),
        );
        btn.overlay.set_valign(gtk4::Align::Center);
        row.append(&btn.overlay);
    }

    rect.set_child(&row);
    holder.append(&rect.overlay);
}
