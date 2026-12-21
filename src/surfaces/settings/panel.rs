//! búsqueda + filas de 48px y stack de páginas por sección.

use super::items::static_items;
use super::search::filtered_sections;
use super::sections::section_model;
use super::*;

/// One rendered sidebar row.
#[derive(Clone)]
struct Row {
    label: String,
    icon: String,
    is_icon: bool,
    section: u8,
    sub_section: String,
    sub_label: String,
}

/// wide, `common` variant) + content stack (one page per section).
///
/// Documented deviations (GTK4/cairo cannot reproduce 1:1):
/// - sliding highlight (`tabHighlight` Behavior) -> static `.active` class,
///   same convention as the dashboard main tabs;
/// - WiredOS SVG colorization (MultiEffect) -> untinted icon;
/// - `dispatchSubSection` (sections 4/6/7/8) is stored when panels land;
/// - sidebar WheelHandler is only enabled when content fits (never with the
///   default 10-row model) -> omitted;
/// - `maxContentWidth` (480/760) applies to panels, not the container.
pub fn build_settings_tab(mixer_builder: fn() -> Box) -> Box {
    let root = Box::new(Orientation::Horizontal, 8);
    // Fill the dashboard content area; without this the root took its natural
    // width (sidebar + widest page) and overflowed the viewport, clipping
    // right-edge controls.
    root.set_hexpand(true);
    let model = section_model();
    let items = static_items();

    let selected = Rc::new(Cell::new(0usize));
    let rows: Rc<RefCell<Vec<Row>>> = Rc::new(RefCell::new(Vec::new()));

    let stack = Stack::new();
    stack.set_hexpand(true);
    stack.set_vexpand(true);
    stack.set_transition_type(gtk4::StackTransitionType::Crossfade);
    stack.set_transition_duration(
        crate::shell::config::WiredConfig::qml_theme_integer("animDuration", 300).max(0) as u32,
    );
    for meta in &model {
        let page: Box = if meta.section == 2 {
            mixer_builder()
        } else if meta.section == 0 {
            crate::surfaces::network::wifi::build_wifi_panel(480)
        } else if meta.section == 1 {
            crate::surfaces::bluetooth::panel::build_bluetooth_panel(480)
        } else if meta.section == 3 {
            crate::surfaces::effects::effects_panel::build_effects_panel(480)
        } else if meta.section == 4 {
            crate::surfaces::theme_edit::theme_panel::build_theme_panel(480)
        } else if meta.section == 5 {
            crate::surfaces::binds_panel::build_binds_panel(480)
        } else if meta.section == 6 {
            crate::surfaces::system_panel::build_system_panel(480)
        } else if meta.section == 7 {
            crate::surfaces::compositor_panel::build_compositor_panel(480)
        } else if meta.section == 8 {
            crate::surfaces::shell_panel::build_shell_panel(480)
        } else if meta.section == 9 {
            crate::surfaces::mods_panel::build_mods_panel(1240)
        } else if meta.section == 10 {
            crate::surfaces::firewall_panel::build_firewall_panel(480)
        } else {
            let placeholder = Box::new(Orientation::Vertical, 0);
            placeholder.set_hexpand(true);
            placeholder.set_vexpand(true);
            placeholder.set_halign(gtk4::Align::Center);
            placeholder.set_valign(gtk4::Align::Center);
            let label = Label::new(Some(&meta.label));
            label.add_css_class("dash-set-sub");
            placeholder.append(&label);
            placeholder
        };
        stack.add_named(&page, Some(&meta.section.to_string()));
    }

    // ── Sidebar ──
    let sidebar = Box::new(Orientation::Vertical, 4);
    sidebar.set_size_request(200, -1);

    // `render` is defined before `select`, so the callback is installed through
    // this cell once `select` exists.
    type SelectCell = Rc<RefCell<Option<Rc<dyn Fn(usize)>>>>;
    let select_cell: SelectCell = Rc::new(RefCell::new(None));

    let search_entry = Entry::new();
    search_entry.add_css_class("dash-set-search");
    search_entry.set_placeholder_text(Some(&i18n::t("common.search")));
    // bar); a wide-entry natural width would inflate the column past it.
    search_entry.set_width_chars(8);
    sidebar.append(&search_entry);

    let scroller = ScrolledWindow::new();
    scroller.add_css_class("dash-set-side");
    scroller.set_policy(gtk4::PolicyType::Never, gtk4::PolicyType::Automatic);
    scroller.set_hexpand(true);
    scroller.set_vexpand(true);
    let list_box = Box::new(Orientation::Vertical, 0);
    list_box.set_margin_start(4);
    list_box.set_margin_end(4);
    list_box.set_margin_bottom(4);
    scroller.set_child(Some(&list_box));
    sidebar.append(&scroller);

    root.append(&sidebar);
    root.append(&stack);

    // Rebuild the sidebar list (`Repeater` over filteredSections/sectionModel).
    let render = {
        let list_box = list_box.clone();
        let selected = Rc::clone(&selected);
        let select_cell = Rc::clone(&select_cell);
        Rc::new(move |rows: &[Row]| {
            while let Some(child) = list_box.first_child() {
                list_box.remove(&child);
            }
            let sel = selected.get();
            for (i, row) in rows.iter().enumerate() {
                let button = Button::new();
                button.add_css_class("dash-set-item");
                button.set_has_frame(false);
                // Sidebar column is 200px with 4px side margins on the list
                // box → rows pin to 192; labels/subs ellipsize instead of
                button.set_size_request(192, 48);
                if i == sel {
                    button.add_css_class("active");
                }
                let content = Box::new(Orientation::Horizontal, 8);
                if row.is_icon {
                    let icon = Label::new(Some(&row.icon));
                    icon.add_css_class("phosphor-icon");
                    icon.add_css_class("dash-set-icon");
                    icon.set_valign(gtk4::Align::Center);
                    content.append(&icon);
                } else if !row.icon.is_empty() {
                    let img = Image::from_file(&row.icon);
                    img.set_pixel_size(20);
                    img.set_valign(gtk4::Align::Center);
                    content.append(&img);
                }
                let texts = Box::new(Orientation::Vertical, 0);
                texts.set_valign(gtk4::Align::Center);
                let label = Label::new(Some(&row.label));
                label.add_css_class("dash-set-label");
                label.set_halign(gtk4::Align::Start);
                label.set_ellipsize(EllipsizeMode::End);
                texts.append(&label);
                if !row.sub_label.is_empty() {
                    let sub = Label::new(Some(&row.sub_label));
                    sub.add_css_class("dash-set-sub");
                    sub.set_halign(gtk4::Align::Start);
                    sub.set_ellipsize(EllipsizeMode::End);
                    texts.append(&sub);
                }
                content.append(&texts);
                button.set_child(Some(&content));
                let idx = i;
                let sc = Rc::clone(&select_cell);
                button.connect_clicked(move |_| {
                    if let Some(sel) = sc.borrow().as_ref() {
                        sel(idx);
                    }
                });
                list_box.append(&button);
            }
        })
    };

    // Select a row: highlight, switch page, sync `GlobalStates.settingsCurrentTab`
    //
    // sections 4/6/7/8; those panels are not migrated yet, so the target is
    // recorded here and consumed when each panel lands.
    let pending_subsections: Rc<RefCell<HashMap<u8, String>>> =
        Rc::new(RefCell::new(HashMap::new()));
    let select: Rc<dyn Fn(usize)> = {
        let selected = Rc::clone(&selected);
        let rows = Rc::clone(&rows);
        let list_box = list_box.clone();
        let stack = stack.downgrade();
        let pending = Rc::clone(&pending_subsections);
        Rc::new(move |index: usize| {
            let current = rows.borrow();
            if index >= current.len() {
                return;
            }
            selected.set(index);
            let mut i = 0usize;
            let mut child = list_box.first_child();
            while let Some(widget) = child {
                if let Some(btn) = widget.downcast_ref::<Button>() {
                    if i == index {
                        btn.add_css_class("active");
                    } else {
                        btn.remove_css_class("active");
                    }
                }
                i += 1;
                child = widget.next_sibling();
            }
            let row = &current[index];
            let section = row.section;
            if !row.sub_section.is_empty() && matches!(section, 4 | 6 | 7 | 8) {
                pending
                    .borrow_mut()
                    .insert(section, row.sub_section.clone());
            }
            if let Some(stack) = stack.upgrade() {
                stack.set_visible_child_name(&section.to_string());
            }
            crate::shell::global_states::GlobalStatesCoordinator::shared()
                .state()
                .borrow_mut()
                .settings_current_tab = index as i32;
        })
    };
    *select_cell.borrow_mut() = Some(Rc::clone(&select));

    // Query change -> rebuild rows (empty query = raw sectionModel).
    let on_query = {
        let rows = Rc::clone(&rows);
        let model = model.clone();
        let items = items.clone();
        let render = Rc::clone(&render);
        let select = Rc::clone(&select);
        Rc::new(move |query: &str| -> bool {
            let new_rows: Vec<Row> = if query.is_empty() {
                model
                    .iter()
                    .map(|m| Row {
                        label: m.label.clone(),
                        icon: m.icon.clone(),
                        is_icon: m.is_icon,
                        section: m.section,
                        sub_section: String::new(),
                        sub_label: String::new(),
                    })
                    .collect()
            } else {
                filtered_sections(query, &items, &model)
                    .into_iter()
                    .map(|f| Row {
                        label: f.label,
                        icon: f.icon,
                        is_icon: f.is_icon,
                        section: f.section,
                        sub_section: f.sub_section,
                        sub_label: f.sub_label,
                    })
                    .collect()
            };
            let Ok(mut rows_cur) = rows.try_borrow_mut() else {
                // Re-entrant borrow: caller defers (never panic).
                return false;
            };
            *rows_cur = new_rows.clone();
            drop(rows_cur);
            render(&new_rows);
            // `onFilteredSectionsChanged` resets the selection to 0.
            select(0);
            true
        })
    };

    {
        let on_query = Rc::clone(&on_query);
        let on_query_r = Rc::clone(&on_query);
        search_entry.connect_changed(move |entry| {
            let text = entry.text().to_string();
            if !on_query(&text) {
                // Re-entrant borrow: defer one idle tick (never panic).
                let oq = on_query_r.clone();
                glib::idle_add_local_once(move || {
                    oq(&text);
                });
            }
        });
    }
    {
        let select = Rc::clone(&select);
        let selected = Rc::clone(&selected);
        search_entry.connect_activate(move |_| {
            select(selected.get());
        });
    }
    {
        // focus in the entry (documented deviation).
        let key = EventControllerKey::new();
        let select = Rc::clone(&select);
        let selected = Rc::clone(&selected);
        let rows = Rc::clone(&rows);
        let search_w = search_entry.downgrade();
        key.connect_key_pressed(move |_, keyval, _, _| {
            let len = rows.borrow().len();
            match keyval {
                k if k == gdk::Key::Up => {
                    let cur = selected.get();
                    let next = if cur > 0 {
                        cur - 1
                    } else {
                        len.saturating_sub(1)
                    };
                    select(next);
                    glib::Propagation::Stop
                }
                k if k == gdk::Key::Down => {
                    let cur = selected.get();
                    let next = if len > 0 && cur + 1 < len { cur + 1 } else { 0 };
                    select(next);
                    glib::Propagation::Stop
                }
                k if k == gdk::Key::Escape => {
                    if let Some(entry) = search_w.upgrade() {
                        entry.set_text("");
                    }
                    glib::Propagation::Stop
                }
                _ => glib::Propagation::Proceed,
            }
        });
        search_entry.add_controller(key);
    }

    on_query("");
    root
}
