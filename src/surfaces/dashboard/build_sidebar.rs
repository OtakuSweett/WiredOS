//! Sidebar izquierdo (48px) del dashboard: Stack de 3 tabs, botones,
use super::*;

pub(super) fn build_sidebar(root: &Box) -> (Stack, Vec<Button>, Rc<Cell<i32>>, TabSwitchCb) {
    // ─── Left Sidebar (48px) ───────────────────────────────────────────
    let sidebar = Box::new(Orientation::Vertical, 8);
    sidebar.set_size_request(48, -1);

    let stack = Stack::new();
    stack.set_transition_type(StackTransitionType::Crossfade);
    stack.set_transition_duration(Motion::load().duration(0.6));
    stack.set_hexpand(true);
    stack.set_vexpand(true);

    let tab_defs = [
        ("widgets", "󰣇"),
        ("wallpapers", icons::IMAGE),
        ("metrics", icons::CPU),
    ];
    let mut tab_btns = Vec::new();
    for (idx, (_, glyph)) in tab_defs.iter().enumerate() {
        let b = Button::new();
        b.add_css_class("dash-sidebar-btn");
        if idx == 0 {
            let arch_area = DrawingArea::new();
            arch_area.set_size_request(48, 48);
            arch_area.set_halign(gtk4::Align::Center);
            arch_area.set_valign(gtk4::Align::Center);
            let bw = b.downgrade();
            arch_area.set_draw_func(move |_area, cr, w, h| {
                let pal = ThemePalette::load();
                let active = bw.upgrade().is_some_and(|btn| btn.has_css_class("active"));
                let hex = sidebar_arch_color_hex(&pal, active);
                let rgb = parse_hex_rgb(&hex);
                draw_arch_logo_svg(cr, f64::from(w), f64::from(h), rgb);
            });
            b.set_child(Some(&arch_area));
        } else {
            let lbl = Label::new(Some(glyph));
            lbl.set_halign(gtk4::Align::Center);
            lbl.set_valign(gtk4::Align::Center);
            b.add_css_class("phosphor-icon");
            b.set_child(Some(&lbl));
        }
        b.set_size_request(48, 48);
        sidebar.append(&b);
        tab_btns.push(b);
    }

    let spacer = Box::new(Orientation::Vertical, 0);
    spacer.set_vexpand(true);
    sidebar.append(&spacer);

    let gear_btn = Button::with_label(icons::GEAR);
    gear_btn.add_css_class("dash-sidebar-btn");
    gear_btn.add_css_class("phosphor-icon");
    gear_btn.add_css_class("dash-gear-btn");
    gear_btn.set_size_request(48, 48);
    gear_btn.set_tooltip_text(Some("Settings"));
    // container background fades out and the icon turns srItem("primary").
    let gear_w = gear_btn.downgrade();
    crate::surfaces::settings_window::set_visibility_observer(Rc::new(move |visible: bool| {
        let Some(gear) = gear_w.upgrade() else {
            return;
        };
        if visible {
            gear.add_css_class("settings-active");
        } else {
            gear.remove_css_class("settings-active");
        }
    }));
    if crate::shell::global_states::GlobalStatesCoordinator::shared()
        .state()
        .borrow()
        .settings_window_visible
    {
        gear_btn.add_css_class("settings-active");
    }
    // stack page); toggle() also clears the active morph module
    // (≡ `Qt.callLater(() => Visibilities.setActiveModule(""))`).
    gear_btn.connect_clicked(|_| {
        crate::surfaces::settings_window::toggle();
    });
    sidebar.append(&gear_btn);
    root.append(&sidebar);
    root.append(&dashboard_main_separator());

    let last_tab = Rc::new(Cell::new(0i32));
    let tab_count = tab_defs.len() as i32;
    for i in 0..tab_defs.len() {
        let st = stack.clone();
        let btns = tab_btns.clone();
        let last = Rc::clone(&last_tab);
        tab_btns[i].connect_clicked(move |_| {
            activate_dashboard_tab(&st, &btns, i, &last);
        });
    }

    // `GlobalShortcuts.toggleDashboardTab` IPC entry point: reuse the
    // exact sidebar-button path (stack + active class + size + gs state).
    let tab_switch: TabSwitchCb = Rc::new(RefCell::new(None));
    {
        let st = stack.clone();
        let btns = tab_btns.clone();
        let last = Rc::clone(&last_tab);
        *tab_switch.borrow_mut() = Some(Rc::new(move |idx: usize| {
            activate_dashboard_tab(&st, &btns, idx, &last);
        }));
    }

    {
        let tab_k = gtk4::EventControllerKey::new();
        let stack_k = stack.downgrade();
        let btns_k = tab_btns.clone();
        let last_k = Rc::clone(&last_tab);
        tab_k.connect_key_pressed(move |_, keyval, _, mods| {
            if !mods.contains(gdk::ModifierType::CONTROL_MASK) || keyval != gdk::Key::Tab {
                return glib::Propagation::Proceed;
            }
            let Some(stack) = stack_k.upgrade() else {
                return glib::Propagation::Proceed;
            };
            let current = last_k.get();
            let next = if mods.contains(gdk::ModifierType::SHIFT_MASK) {
                dashboard_tab_prev(current, tab_count)
            } else {
                dashboard_tab_next(current, tab_count)
            };
            if next != current {
                activate_dashboard_tab(&stack, &btns_k, next as usize, &last_k);
            }
            glib::Propagation::Stop
        });
        root.add_controller(tab_k);
    }

    {
        let scroll = gtk4::EventControllerScroll::new(gtk4::EventControllerScrollFlags::VERTICAL);
        let stack_w = stack.downgrade();
        let btns_w = tab_btns.clone();
        let last_w = Rc::clone(&last_tab);
        scroll.connect_scroll(move |_, _dx, delta_y| {
            let Some(stack) = stack_w.upgrade() else {
                return glib::Propagation::Proceed;
            };
            let next = dashboard_tab_wheel(last_w.get(), delta_y, tab_count);
            if next != last_w.get() {
                activate_dashboard_tab(&stack, &btns_w, next as usize, &last_w);
            }
            glib::Propagation::Stop
        });
        sidebar.add_controller(scroll);
    }
    (stack, tab_btns, last_tab, tab_switch)
}
