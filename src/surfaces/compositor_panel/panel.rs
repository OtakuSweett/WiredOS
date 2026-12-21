//! Punto de entrada del panel: `build_compositor_panel` (titlebar + tabs + contenido).

use super::*;

pub fn build_compositor_panel(max_content_width: i32) -> Box {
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
            "compositor.back",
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
            "compositor.discard",
            Rc::new(move || {
                if let Some(ui) = d.borrow().as_ref() {
                    discard_changes();
                    rebuild(ui);
                }
            }),
        )
    };
    let apply = {
        let d = Rc::clone(&dispatcher);
        ActionButton::new(
            icons::DISK,
            "compositor.apply",
            Rc::new(move || {
                if let Some(ui) = d.borrow().as_ref() {
                    apply_changes();
                    rebuild(ui);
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

    let tabs_box = Box::new(Orientation::Horizontal, 8);
    tabs_box.set_size_request(-1, 40);
    tabs_box.set_halign(gtk4::Align::Center);
    tabs_box.set_visible(false);
    outer.append(&tabs_box);

    // Content column (`StackLayout` at `contentWidth`, centered).
    let content = Box::new(Orientation::Vertical, 0);
    content.set_hexpand(true);
    content.set_size_request(-1, -1);
    outer.append(&content);

    let scroller = ScrolledWindow::new();
    scroller.set_policy(gtk4::PolicyType::Never, gtk4::PolicyType::Automatic);
    scroller.set_hexpand(true);
    scroller.set_vexpand(true);
    // (titlebar/StackLayout use `contentWidth` centered); sibling panels cap
    // the scroller identically. No-op at the real 480 settings width.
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
        active_tab: Cell::new(0),
        title_label,
        status_label,
        back,
        discard,
        apply,
        tabs_box: RefCell::new(tabs_box),
        content: RefCell::new(content),
        main_box: RefCell::new(main_box),
        picker_box: RefCell::new(Some(picker_box)),
        picker_view: RefCell::new(None),
        picker_callback: RefCell::new(None),
        tooltips: RefCell::new(Vec::new()),
    });
    *dispatcher.borrow_mut() = Some(Rc::clone(&ui));

    rebuild(&ui);
    root
}
