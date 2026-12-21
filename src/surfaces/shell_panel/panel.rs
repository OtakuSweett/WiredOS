//! Orquestación del panel: `build_shell_panel` (titlebar + navegación entre
//! secciones + rebuild completo), `set_section` y `section_button`.

use super::*;

pub fn build_shell_panel(max_content_width: i32) -> Box {
    let root = Box::new(Orientation::Vertical, 0);
    root.set_hexpand(true);
    root.set_vexpand(true);

    let title_label = Label::new(None);
    let status_label = Label::new(None);
    status_label.set_visible(false);

    // The ActionButtons are created before `Ui` exists; their callbacks go
    // through this dispatcher cell, filled right after construction.
    let dispatcher: Rc<RefCell<Option<Rc<Ui>>>> = Rc::new(RefCell::new(None));

    let back = {
        let d = Rc::clone(&dispatcher);
        ActionButton::new(
            icons::ARROW_LEFT,
            "common.back",
            Rc::new(move || {
                if let Some(ui) = d.borrow().as_ref() {
                    set_section(ui, "");
                }
            }),
        )
    };
    let discard = {
        let d = Rc::clone(&dispatcher);
        ActionButton::new(
            icons::ARROW_COUNTER_CLOCKWISE,
            "common.discard_changes",
            Rc::new(move || {
                if let Some(ui) = d.borrow().as_ref() {
                    discard_changes(ui);
                }
            }),
        )
    };
    let apply = {
        let d = Rc::clone(&dispatcher);
        ActionButton::new(
            icons::DISK,
            "common.apply_changes",
            Rc::new(move || {
                if let Some(ui) = d.borrow().as_ref() {
                    apply_changes(ui);
                }
            }),
        )
    };

    let titlebar = Box::new(Orientation::Horizontal, 8);
    titlebar.set_size_request(-1, 36);
    titlebar.set_hexpand(true);
    titlebar.append(&title_label);
    titlebar.append(&status_label);
    let spacer = Box::new(Orientation::Horizontal, 0);
    spacer.set_hexpand(true);
    titlebar.append(&spacer);
    titlebar.append(&back.rect.overlay);
    titlebar.append(&discard.rect.overlay);
    titlebar.append(&apply.rect.overlay);

    let outer = Box::new(Orientation::Vertical, 8);
    outer.set_hexpand(true);
    outer.append(&titlebar);

    // Content column (`contentColumn` at `contentWidth`, spacing 16,
    // centered — the scroller cap reproduces the `contentWidth` clamp).
    let content = Box::new(Orientation::Vertical, 16);
    content.set_hexpand(true);
    outer.append(&content);

    let scroller = ScrolledWindow::new();
    scroller.set_policy(gtk4::PolicyType::Never, gtk4::PolicyType::Automatic);
    scroller.set_hexpand(true);
    scroller.set_vexpand(true);
    scroller.set_max_content_width(max_content_width);
    scroller.set_child(Some(&outer));

    let main_box = Box::new(Orientation::Vertical, 0);
    main_box.set_hexpand(true);
    main_box.set_vexpand(true);
    main_box.append(&scroller);
    root.append(&main_box);

    let picker_box = Box::new(Orientation::Vertical, 0);
    picker_box.set_hexpand(true);
    picker_box.set_vexpand(true);
    picker_box.set_visible(false);
    root.append(&picker_box);

    let ui = Rc::new(Ui {
        max_width: max_content_width,
        current_section: RefCell::new(String::new()),
        title_label,
        status_label,
        back,
        discard,
        apply,
        content: RefCell::new(content),
        main_box: RefCell::new(main_box),
        picker_box: RefCell::new(Some(picker_box)),
        picker_view: RefCell::new(None),
        picker_callback: RefCell::new(None),
    });
    *dispatcher.borrow_mut() = Some(Rc::clone(&ui));

    rebuild(&ui);
    root
}

// ── Rebuild / navigation ──

fn set_section(ui: &Rc<Ui>, section: &str) {
    *ui.current_section.borrow_mut() = section.to_string();
    rebuild(ui);
}

pub(super) fn rebuild(ui: &Rc<Ui>) {
    let section = ui.current_section.borrow().clone();

    let title_key = if section.is_empty() {
        "shell.shell".to_string()
    } else {
        format!("settings.shell.{section}")
    };
    ui.title_label.set_markup(&markup(
        &crate::shell::i18n::t(&title_key),
        &ui_font(),
        font_size(0),
        Some(500),
        &theme_common::resolve_color("overBackground"),
    ));
    let dirty = shell_dirty();
    if dirty {
        // `statusText: GlobalStates.shellHasChanges ? tr("common.unsaved_changes") : ""`
        // with `statusColor: Colors.error` (line 578).
        ui.status_label.set_markup(&markup(
            &crate::shell::i18n::t("common.unsaved_changes"),
            &ui_font(),
            font_size(-2),
            None,
            &theme_common::resolve_color("error"),
        ));
        ui.status_label.set_visible(true);
    } else {
        ui.status_label.set_visible(false);
    }
    // Back action only appears inside a section (:600-610).
    ui.back.rect.overlay.set_visible(!section.is_empty());
    ui.discard.enabled.set(dirty);
    ui.discard.sync();
    ui.apply.enabled.set(dirty);
    ui.apply.sync();

    // is ever shown, so a rebuild per navigation is equivalent).
    {
        let content = ui.content.borrow().clone();
        while let Some(child) = content.first_child() {
            content.remove(&child);
        }
        match section.as_str() {
            "" => build_menu(ui, &content),
            "bar" => build_bar(ui, &content),
            "frame" => build_frame(ui, &content),
            "notch" => build_notch(ui, &content),
            "workspaces" => build_workspaces(ui, &content),
            "overview" => build_overview(ui, &content),
            "dock" => build_dock(ui, &content),
            "lockscreen" => build_lockscreen(ui, &content),
            "desktop" => build_desktop(ui, &content),
            _ => build_system(ui, &content),
        }
    }
}

pub(super) fn section_button(ui: &Rc<Ui>, text: &str, section: &str) -> StyledRect {
    let rect = StyledRect::new("pane");
    rect.set_radius(crate::theme::styling_radius(0));
    rect.overlay.set_size_request(-1, 56);
    rect.overlay.set_hexpand(true);
    rect.overlay.set_cursor_from_name(Some("pointer"));

    let row = Box::new(Orientation::Horizontal, 16);
    row.set_margin_start(16);
    row.set_margin_end(16);
    row.set_margin_top(16);
    row.set_margin_bottom(16);

    let label = text_label(
        text,
        &ui_font(),
        font_size(0),
        Some(700),
        &theme_common::resolve_color("overBackground"),
    );
    label.set_halign(gtk4::Align::Start);
    label.set_hexpand(true);
    row.append(&label);

    let caret = text_label(
        icons::CARET_RIGHT,
        PHOSPHOR_FAMILY,
        20,
        None,
        &theme_common::resolve_color("overSurfaceVariant"),
    );
    caret.set_valign(gtk4::Align::Center);
    row.append(&caret);
    rect.set_child(&row);

    {
        let motion = gtk4::EventControllerMotion::new();
        let rect2 = rect.clone();
        motion.connect_enter(move |_, _, _| rect2.set_variant("focus"));
        let rect3 = rect.clone();
        motion.connect_leave(move |_| rect3.set_variant("pane"));
        rect.overlay.add_controller(motion);
    }
    {
        let section = section.to_string();
        let ui = Rc::clone(ui);
        let gesture = gtk4::GestureClick::new();
        gesture.connect_released(move |g, _, _, _| {
            if g.current_button() == gdk::BUTTON_PRIMARY {
                set_section(&ui, &section);
            }
        });
        rect.overlay.add_controller(gesture);
    }
    rect
}
