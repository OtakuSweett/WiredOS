//! check_effective_id, rebuild_all, timer de reinicio.

use super::*;

// Panel assembly — build_mods_panel

/// `root.onEffectiveIdChanged` (:224-228): when the selected mod resolves to
/// a different id, its settings load and the arm/expand state resets.
pub(super) fn check_effective_id(ui: &Rc<ModsUi>) {
    let effective = {
        let mods = ui.mods.borrow();
        let selected = selected_mod(&mods, &ui.selected_id.borrow());
        selected
            .and_then(|m| m.get("id").and_then(Value::as_str).map(|s| s.to_string()))
            .unwrap_or_default()
    };
    if effective == *ui.last_effective_id.borrow() {
        return;
    }
    *ui.last_effective_id.borrow_mut() = effective.clone();
    ui.remove_armed_id.replace(String::new());
    ui.files_expanded.set(false);
    load_settings(ui, &effective);
}

pub(super) fn rebuild_all(ui: &Rc<ModsUi>) {
    check_effective_id(ui);
    rebuild_banner(ui);
    rebuild_toggle_button(ui);
    rebuild_bypass_button(ui);
    rebuild_sort_row(ui);
    rebuild_list(ui);
    rebuild_details(ui);
    rebuild_footer(ui);
    rebuild_confirm(ui);
    if let Some(status) = ui.titlebar_status.borrow().as_ref() {
        let text = if ui.busy.get() {
            tr("mods.working")
        } else {
            String::new()
        };
        status.set_visible(!text.is_empty());
        status.set_markup(&span_markup(
            &text,
            font_size(-2),
            None,
            &item_color("overprimary"),
        ));
    }
}

/// Timer (:235-240): re-read status every 5s while the restart banner is on
/// screen and no request is in flight (the daemon clears the flag once a new
/// generation survives its health window).
pub(super) fn start_restart_timer(ui: &Rc<ModsUi>) {
    let ui2 = Rc::clone(ui);
    let id = glib::timeout_add_local(Duration::from_millis(5000), move || {
        let visible = ui2
            .panel_root
            .borrow()
            .as_ref()
            .map(|w| w.is_visible())
            .unwrap_or(false);
        if visible && ui2.restart_required.get() && !ui2.busy.get() {
            op_refresh(&ui2);
        }
        glib::ControlFlow::Continue
    });
    ui.restart_timer.replace(Some(id));
}

/// Builds the Mods settings panel (`build_mods_panel(1240)` from
/// `settings.rs` section 9). Structure: root → overlay (confirm layer host)
/// → scroller (max content width = 1240 + 2×20 margins ≡ `contentWidth`) →
/// main column (spacing 10, bottom margin 8 ≡ `contentHeight + 8`).
pub fn build_mods_panel(max_content_width: i32) -> Box {
    let root = Box::new(Orientation::Vertical, 0);
    root.set_hexpand(true);
    root.set_vexpand(true);

    let ui = ModsUi::new();

    let overlay = Overlay::new();
    overlay.set_hexpand(true);
    overlay.set_vexpand(true);

    let scroller = ScrolledWindow::new();
    scroller.set_policy(gtk4::PolicyType::Never, gtk4::PolicyType::Automatic);
    scroller.set_max_content_width(max_content_width + 40);
    scroller.set_hexpand(true);
    scroller.set_vexpand(true);

    let col = Box::new(Orientation::Vertical, 10);
    col.set_margin_start(20);
    col.set_margin_end(20);
    col.set_margin_bottom(8);
    scroller.set_child(Some(&col));
    overlay.set_child(Some(&scroller));
    root.append(&overlay);

    ui.root_overlay.replace(Some(overlay.clone()));
    use gtk4::prelude::Cast as _;
    ui.panel_root
        .replace(Some(root.clone().upcast::<gtk4::Widget>()));

    // Titlebar (:356-372).
    build_titlebar(&ui, &col);

    // Status banner holder (:374-427).
    let banner_holder = Box::new(Orientation::Vertical, 0);
    ui.status_banner_holder.replace(Some(banner_holder.clone()));
    col.append(&banner_holder);

    // Toggle / install / bypass cards (:429-589).
    build_toggle_card(&ui, &col);
    build_install_card(&ui, &col);
    build_bypass_card(&ui, &col);

    // Sort row (:591-623).
    build_sort_row(&ui, &col);

    // List card (:625-847).
    build_list_card(&ui, &col);

    // Details card (:849-1313).
    let details_card = StyledRect::new("pane");
    details_card.set_radius(styling_radius(0));
    details_card.overlay.set_hexpand(true);
    details_card.overlay.set_visible(false);
    let details_box = card_column();
    details_card.set_child(&details_box);
    ui.details_card.replace(Some(details_card.clone()));
    ui.details_box.replace(Some(details_box));
    col.append(&details_card.overlay);

    // Footer row (:1315-1336).
    let footer = Box::new(Orientation::Horizontal, 8);
    footer.set_margin_bottom(4);
    ui.footer_box.replace(Some(footer.clone()));
    col.append(&footer);

    // `onVisibleChanged` (:244-247): re-read on show.
    {
        let ui2 = Rc::clone(&ui);
        overlay.connect_map(move |_| {
            op_refresh(&ui2);
        });
    }

    rebuild_all(&ui);
    // `Component.onCompleted` (:230).
    op_refresh(&ui);
    start_restart_timer(&ui);

    root
}
