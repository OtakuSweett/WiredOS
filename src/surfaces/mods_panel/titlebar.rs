use super::*;

/// Titlebar: h36 spacing 8 — title (fontSize(0) Medium overBackground),
/// busy status (fontSize(-2) srItem(overprimary)), spacer, refresh icon
/// ActionButton (custom content slot).
pub(super) fn build_titlebar(ui: &Rc<ModsUi>, col: &Box) {
    let titlebar = Box::new(Orientation::Horizontal, 8);
    titlebar.set_size_request(-1, 36);
    titlebar.set_hexpand(true);

    let title = markup_label(
        &tr("mods.title"),
        font_size(0),
        Some(500),
        &ThemePalette::load().over_background,
    );
    title.set_xalign(0.0);
    titlebar.append(&title);

    let status = markup_label("", font_size(-2), None, &item_color("overprimary"));
    status.set_visible(false);
    titlebar.append(&status);
    ui.titlebar_status.replace(Some(status));

    let spacer = Box::new(Orientation::Horizontal, 0);
    spacer.set_hexpand(true);
    titlebar.append(&spacer);

    // 14px icon, enabled ? overBackground : outline, tooltip.
    let refresh = StyledRect::new("common");
    refresh.set_radius(styling_radius(-4));
    refresh.overlay.set_size_request(28, 28);
    let icon_color: Rc<RefCell<String>> =
        Rc::new(RefCell::new(ThemePalette::load().over_background));
    let icon = phosphor_icon(
        icons::ARROW_COUNTER_CLOCKWISE,
        14.0,
        28,
        28,
        Rc::clone(&icon_color),
    );
    refresh.set_child(&icon);
    refresh.overlay.set_tooltip_text(Some(&tr("mods.refresh")));
    ui.titlebar_refresh.replace(Some(refresh.clone()));
    ui.refresh_icon_color.replace(Some(icon_color));
    {
        let hovered = Rc::new(Cell::new(false));
        let rect_c = refresh.clone();
        let hovered_c = Rc::clone(&hovered);
        let sync: Rc<dyn Fn()> = Rc::new(move || {
            let variant = if hovered_c.get() { "focus" } else { "common" };
            rect_c.set_variant(variant);
            rect_c.set_radius(styling_radius(-4));
            rect_c.overlay.queue_draw();
        });
        add_motion_hover(&refresh, &hovered, &sync);
    }
    {
        let ui2 = Rc::clone(ui);
        let gesture = GestureClick::new();
        gesture.connect_released(move |g, _, _, _| {
            if g.current_button() == gdk::BUTTON_PRIMARY && !ui2.busy.get() {
                op_refresh(&ui2);
            }
        });
        refresh.overlay.add_controller(gesture);
    }
    titlebar.append(&refresh.overlay);

    let ui2 = Rc::clone(ui);
    let rebuild_btn = action_button(
        ui,
        &tr("mods.rebuild"),
        false,
        false,
        false,
        None,
        Rc::new(move || op_rebuild(&ui2)),
    );
    titlebar.append(&rebuild_btn.overlay);

    col.append(&titlebar);
}
