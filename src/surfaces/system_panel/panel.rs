//! API externa `build_system_panel` + navegación (`set_section`/`rebuild`) + `section_button`.

use super::*;

pub fn build_system_panel(max_content_width: i32) -> Box {
    let root = Box::new(Orientation::Vertical, 0);
    root.set_hexpand(true);
    root.set_vexpand(true);

    // `statusText: ""` and the only action is the back arrow; there is no
    // dirty state, so no discard/apply buttons exist.
    let title_label = Label::new(None);

    // The back button is created before `Ui` exists; its callback goes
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

    let titlebar = Box::new(Orientation::Horizontal, 8);
    titlebar.set_size_request(-1, 36);
    titlebar.set_hexpand(true);
    titlebar.append(&title_label);
    let spacer = Box::new(Orientation::Horizontal, 0);
    spacer.set_hexpand(true);
    titlebar.append(&spacer);
    titlebar.append(&back.rect.overlay);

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

    root.append(&scroller);

    let ui = Rc::new(Ui {
        current_section: RefCell::new(String::new()),
        title_label,
        back,
        content: RefCell::new(content),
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
        "settings.system".to_string()
    } else if section == "system" {
        "settings.system.resources".to_string()
    } else {
        format!("settings.system.{section}")
    };
    ui.title_label.set_markup(&markup(
        &crate::shell::i18n::t(&title_key),
        &ui_font(),
        font_size(0),
        Some(500),
        &theme_common::resolve_color("overBackground"),
    ));
    // Back action only appears inside a section (lines 91-104).
    ui.back.rect.overlay.set_visible(!section.is_empty());

    {
        let content = ui.content.borrow().clone();
        while let Some(child) = content.first_child() {
            content.remove(&child);
        }
        match section.as_str() {
            "" => build_menu(ui, &content),
            "prefixes" => build_prefixes(ui, &content),
            "weather" => build_weather(ui, &content),
            "language" => build_language(ui, &content),
            "performance" => build_performance(ui, &content),
            "system" => build_system(ui, &content),
            "idle" => build_idle(ui, &content),
            "terminal" => build_terminal(ui, &content),
            _ => build_clipboard(ui, &content),
        }
        // present in every section).
        let spacer = Box::new(Orientation::Horizontal, 0);
        spacer.set_size_request(-1, 16);
        spacer.set_hexpand(true);
        content.append(&spacer);
    }
}

pub(super) fn section_button(ui: &Rc<Ui>, text: &str, section: &str) -> StyledRect {
    let rect = StyledRect::new("pane");
    rect.set_radius(styling_radius(0));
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
