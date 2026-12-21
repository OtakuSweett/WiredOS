use super::*;

pub(super) fn rebuild_footer(ui: &Rc<ModsUi>) {
    let guard = ui.footer_box.borrow();
    let Some(box_) = guard.as_ref() else {
        return;
    };
    while let Some(child) = box_.first_child() {
        box_.remove(&child);
    }
    let pal = ThemePalette::load();
    let base_version = ui.base_version.borrow();
    let base_revision = ui.base_revision.borrow();
    let active = ui.active_generation.borrow();
    let revision_short: String = base_revision.chars().take(12).collect();
    let text = format!(
        "{} {}{} · {} {}",
        tr("mods.base"),
        if base_version.is_empty() {
            tr("mods.unknown")
        } else {
            base_version.clone()
        },
        if base_revision.is_empty() {
            String::new()
        } else {
            format!(" · {revision_short}")
        },
        tr("mods.active"),
        if active.is_empty() {
            "base".to_string()
        } else {
            active.clone()
        },
    );
    drop((base_version, base_revision, active));
    let label = mono_label(&text, font_size(-2), None, &pal.outline);
    label.set_hexpand(true);
    label.set_ellipsize(pango::EllipsizeMode::Middle);
    label.set_xalign(0.0);
    box_.append(&label);

    if !ui.previous_generation.borrow().is_empty() {
        let ui2 = Rc::clone(ui);
        let btn = action_button(
            ui,
            &tr("mods.rollback"),
            false,
            false,
            true,
            None,
            Rc::new(move || op_rollback(&ui2)),
        );
        btn.overlay.set_valign(gtk4::Align::Center);
        box_.append(&btn.overlay);
    }
}
