//! Navegación del panel: sección activa, pestaña axctl/coming-soon y rebuild.

use super::*;

// ── Rebuild / navigation ──

pub(super) fn set_section(ui: &Rc<Ui>, section: &str) {
    *ui.current_section.borrow_mut() = section.to_string();
    rebuild(ui);
}

pub(super) fn set_tab(ui: &Rc<Ui>, tab: u8) {
    ui.active_tab.set(tab);
    rebuild(ui);
}

pub(super) fn rebuild(ui: &Rc<Ui>) {
    let section = ui.current_section.borrow().clone();

    let title_key = if section.is_empty() {
        "settings.compositor".to_string()
    } else {
        format!("compositor.{section}")
    };
    ui.title_label.set_markup(&markup(
        &crate::shell::i18n::t(&title_key),
        &ui_font(),
        font_size(0),
        Some(500),
        &theme_common::resolve_color("overBackground"),
    ));
    let dirty = compositor_dirty();
    if dirty {
        ui.status_label.set_markup(&markup(
            "Unsaved changes",
            &ui_font(),
            font_size(-2),
            None,
            &theme_common::resolve_color("error"),
        ));
        ui.status_label.set_visible(true);
    } else {
        ui.status_label.set_visible(false);
    }
    ui.back.rect.overlay.set_visible(!section.is_empty());
    ui.discard.enabled.set(dirty);
    ui.discard.sync();
    ui.apply.enabled.set(dirty);
    ui.apply.sync();

    {
        let tabs = ui.tabs_box.borrow().clone();
        while let Some(child) = tabs.first_child() {
            tabs.remove(&child);
        }
        if section.is_empty() {
            tabs.set_visible(true);
            tabs.append(
                &tab_button(
                    ui,
                    &crate::shell::i18n::t("settings.compositor.wiredos"),
                    Some("assets/compositors/hyprland.svg"),
                    None,
                    ui.active_tab.get() == 0,
                    0,
                )
                .overlay,
            );
            tabs.append(
                &tab_button(
                    ui,
                    &crate::shell::i18n::t("common.coming_soon"),
                    None,
                    Some(icons::CLOCK),
                    ui.active_tab.get() == 1,
                    1,
                )
                .overlay,
            );
        } else {
            tabs.set_visible(false);
        }
    }

    {
        let content = ui.content.borrow().clone();
        while let Some(child) = content.first_child() {
            content.remove(&child);
        }
        if section.is_empty() && ui.active_tab.get() == 1 {
            content.append(&placeholder_page());
        } else {
            match section.as_str() {
                "" => build_menu(ui, &content),
                "general" => build_general(&content),
                "colors" => build_colors(ui, &content),
                "shadows" => build_shadows(&content),
                _ => build_blur(&content),
            }
            let pad = Box::new(Orientation::Vertical, 0);
            pad.set_size_request(-1, 16);
            pad.set_hexpand(true);
            content.append(&pad);
        }
    }
}
