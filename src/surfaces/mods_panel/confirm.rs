//! `ask_confirm` / `close_confirm` / `run_confirmed` / `rebuild_confirm`.

use super::*;

/// `root.askConfirm` (:170-174).
pub(super) fn ask_confirm(ui: &Rc<ModsUi>, kind: &str, m: Option<Value>, source: &str) {
    *ui.confirm_kind.borrow_mut() = kind.to_string();
    *ui.confirm_mod.borrow_mut() = m;
    *ui.confirm_source.borrow_mut() = source.to_string();
    rebuild_all(ui);
}

/// `root.closeConfirm` (:176-180).
pub(super) fn close_confirm(ui: &Rc<ModsUi>) {
    ui.confirm_kind.replace(String::new());
    *ui.confirm_mod.borrow_mut() = None;
    ui.confirm_source.replace(String::new());
    rebuild_all(ui);
}

/// `root.runConfirmed` (:182-191): close first, then run the pending action.
pub(super) fn run_confirmed(ui: &Rc<ModsUi>) {
    let kind = ui.confirm_kind.borrow().clone();
    let m = ui.confirm_mod.borrow().clone();
    let source = ui.confirm_source.borrow().clone();
    close_confirm(ui);
    if kind == "install" {
        op_install(ui, &source);
    } else if kind == "enable"
        && let Some(m) = m
    {
        let id = mod_str(&m, "id");
        op_set_enabled(ui, &id, true);
    }
}

/// Rebuilds the confirmation layer: scrim at 0.55 (click closes) + centered
/// `popup` dialog (radius(1), width min(root−48, 460)) with the trust texts,
/// the confirmed mod's MetaRows and Cancel/confirm buttons.
pub(super) fn rebuild_confirm(ui: &Rc<ModsUi>) {
    // Remove any existing layer.
    if let Some(layer) = ui.confirm_layer.borrow_mut().take()
        && let Some(overlay) = ui.root_overlay.borrow().as_ref()
    {
        overlay.remove_overlay(&layer);
    }
    let kind = ui.confirm_kind.borrow().clone();
    if kind.is_empty() {
        return;
    }
    let overlay_guard = ui.root_overlay.borrow();
    let Some(overlay) = overlay_guard.as_ref() else {
        return;
    };
    let pal = ThemePalette::load();

    let layer = Box::new(Orientation::Vertical, 0);
    layer.set_hexpand(true);
    layer.set_vexpand(true);

    // Scrim (:1347-1356).
    let scrim = DrawingArea::new();
    scrim.set_hexpand(true);
    scrim.set_vexpand(true);
    scrim.set_draw_func(|_, cr, w, h| {
        let (r, g, b) = parse_hex_rgb(&ThemePalette::load().scrim);
        cr.set_source_rgba(r, g, b, 0.55);
        cr.rectangle(0.0, 0.0, f64::from(w), f64::from(h));
        let _ = cr.fill();
    });
    {
        let ui2 = Rc::clone(ui);
        let gesture = GestureClick::new();
        gesture.connect_released(move |g, _, _, _| {
            if g.current_button() == gdk::BUTTON_PRIMARY {
                close_confirm(&ui2);
            }
        });
        scrim.add_controller(gesture);
    }
    layer.append(&scrim);

    // Dialog (:1358-1476).
    let dialog = StyledRect::new("popup");
    dialog.set_radius(styling_radius(1));
    dialog.overlay.set_halign(gtk4::Align::Center);
    dialog.overlay.set_valign(gtk4::Align::Center);
    // Blocking MouseArea equivalent: the dialog swallows clicks (no gesture
    // on the scrim reaches it because the dialog sits above).
    let column = Box::new(Orientation::Vertical, 10);
    column.set_margin_start(18);
    column.set_margin_end(18);
    column.set_margin_top(18);
    column.set_margin_bottom(18);

    let is_enable = kind == "enable";
    let title = markup_label(
        &tr(if is_enable {
            "mods.confirm_enable_title"
        } else {
            "mods.confirm_install_title"
        }),
        font_size(1),
        Some(600),
        &pal.over_background,
    );
    title.set_wrap(true);
    title.set_wrap_mode(pango::WrapMode::Word);
    title.set_xalign(0.0);
    column.append(&title);
    let body = markup_label(
        &tr(if is_enable {
            "mods.confirm_enable_body"
        } else {
            "mods.confirm_install_body"
        }),
        font_size(-1),
        None,
        &pal.over_background,
    );
    body.set_wrap(true);
    body.set_wrap_mode(pango::WrapMode::Word);
    body.set_xalign(0.0);
    column.append(&body);

    column.append(&separator());

    let m = ui.confirm_mod.borrow().clone();
    let source = ui.confirm_source.borrow().clone();
    if let Some(m) = &m {
        let author = mod_str(m, "author");
        if !author.is_empty() {
            let author_url = mod_str(m, "authorUrl");
            let mut trailing = Vec::new();
            if !author_url.is_empty() {
                trailing.push(
                    open_link_button(ui, &author_url)
                        .overlay
                        .upcast::<gtk4::Widget>(),
                );
            }
            column.append(&meta_row(&tr("mods.author"), &author, false, trailing));
        }
        let license = mod_str(m, "license");
        if !license.is_empty() {
            column.append(&meta_row(&tr("mods.license"), &license, false, Vec::new()));
        }
        let homepage = mod_str(m, "homepage");
        if !homepage.is_empty() {
            column.append(&meta_row(
                &tr("mods.homepage"),
                &homepage,
                true,
                vec![
                    open_link_button(ui, &homepage)
                        .overlay
                        .upcast::<gtk4::Widget>(),
                ],
            ));
        }
        let permissions = mod_arr(m, "permissions");
        if !permissions.is_empty() {
            let joined: Vec<String> = permissions
                .iter()
                .map(|p| p.as_str().unwrap_or("").to_string())
                .collect();
            column.append(&meta_row(
                &tr("mods.permissions"),
                &joined.join(", "),
                false,
                Vec::new(),
            ));
        }
        let affected = mod_arr(m, "affectedFiles");
        if !affected.is_empty() {
            column.append(&meta_row(
                &tr("mods.affected_files"),
                &affected.len().to_string(),
                false,
                Vec::new(),
            ));
        }
    }
    if !source.is_empty() {
        let mut trailing = Vec::new();
        if source.starts_with("http") {
            trailing.push(
                open_link_button(ui, &source)
                    .overlay
                    .upcast::<gtk4::Widget>(),
            );
        }
        column.append(&meta_row(&tr("mods.source"), &source, true, trailing));
    }

    let buttons = Box::new(Orientation::Horizontal, 8);
    buttons.set_margin_top(4);
    buttons.set_hexpand(true);
    let spacer = Box::new(Orientation::Horizontal, 0);
    spacer.set_hexpand(true);
    buttons.append(&spacer);
    let ui2 = Rc::clone(ui);
    let cancel_btn = action_button(
        ui,
        &tr("common.cancel"),
        false,
        false,
        true,
        None,
        Rc::new(move || close_confirm(&ui2)),
    );
    buttons.append(&cancel_btn.overlay);
    let ui3 = Rc::clone(ui);
    let confirm_btn = action_button(
        ui,
        &tr(if is_enable {
            "mods.enable"
        } else {
            "mods.install"
        }),
        true,
        false,
        true,
        None,
        Rc::new(move || run_confirmed(&ui3)),
    );
    buttons.append(&confirm_btn.overlay);
    column.append(&buttons);

    dialog.set_child(&column);
    layer.append(&dialog.overlay);

    // Width: min(layer width − 48, 460) once the layer is allocated (:1360).
    {
        let dialog_c = dialog.overlay.clone();
        layer.connect_map(move |layer| {
            let w = layer.allocated_width();
            let width = (w - 48).clamp(0, 460);
            if width > 0 {
                dialog_c.set_size_request(width, -1);
            }
        });
    }

    overlay.add_overlay(&layer);
    *ui.confirm_layer.borrow_mut() = Some(layer);
}
