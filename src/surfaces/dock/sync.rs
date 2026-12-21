//! `sync_dock`: reconstrucción incremental del contenido del dock
//! (pinned + running clients) con animaciones de pin.

use super::*;

impl DockSurface {
    pub(super) fn sync_dock(state: &Rc<DockState>) {
        let cfg = DockVisualConfig::load();
        let layout_key = cfg.layout_key();
        let layout_changed = *state.last_layout_key.borrow() != Some(layout_key.clone());

        let (all_clients, active_addr, has_windows, active_fullscreen) =
            Self::query_hypr_state(&state.ipc, state.connector.as_deref());
        state.has_windows.set(has_windows);
        state.active_window_fullscreen.set(active_fullscreen);

        let visible_clients = Self::filter_ignored_clients(all_clients, &cfg.ignored_app_regexes);
        let pinned_snapshot = state.pinned_apps.borrow().clone();
        let desktop_snapshot = state.desktop_apps.borrow().clone();
        let next_items = Self::merge_items(
            &pinned_snapshot,
            &desktop_snapshot,
            &visible_clients,
            active_addr.as_deref(),
        );

        let items_changed = *state.current_items.borrow() != next_items;

        if layout_changed {
            *state.config.borrow_mut() = cfg.clone();
            Self::apply_geometry_and_anchors(state, &cfg);
            *state.last_layout_key.borrow_mut() = Some(layout_key);
        } else {
            *state.config.borrow_mut() = cfg.clone();
            state.bg_area.queue_draw();
            state.outline_area.queue_draw();
        }

        // Always re-evaluate reveal & monitor visibility even when items didn't change
        Self::update_reveal(state);

        if !items_changed && !layout_changed {
            return;
        }
        *state.current_items.borrow_mut() = next_items.clone();

        let content_box = &state.content_box;
        while let Some(child) = content_box.first_child() {
            content_box.remove(&child);
        }
        *state.pin_button.borrow_mut() = None;

        let is_vertical = cfg.is_vertical();
        let icon_size = cfg.icon_size;

        if cfg.show_pin_button {
            let pin_btn = Self::build_pin_button(state);
            *state.pin_button.borrow_mut() = Some(pin_btn.clone());
            content_box.append(&pin_btn);
            content_box.append(&Self::build_separator(is_vertical, icon_size));
        }

        for app_item in next_items {
            if app_item.id == "SEPARATOR" {
                content_box.append(&Self::build_separator(is_vertical, icon_size));
                continue;
            }

            let btn = Button::new();
            btn.add_css_class("dock-app-btn");
            btn.set_size_request(icon_size + 8, icon_size + 8);
            btn.set_valign(gtk4::Align::Center);
            btn.set_halign(gtk4::Align::Center);
            btn.set_tooltip_text(Some(&app_item.name));

            let overlay = Overlay::new();
            // activates on `Config.tintIcons` and colorizes with
            let tint_icons = WiredConfig::qml_theme_bool("tintIcons", false);
            let img = if tint_icons {
                Self::build_tinted_dock_icon(&app_item.icon_name, icon_size)
            } else {
                let plain = if app_item.icon_name.starts_with('/') {
                    gtk4::Image::from_file(&app_item.icon_name)
                } else {
                    gtk4::Image::from_icon_name(&app_item.icon_name)
                };
                plain.set_pixel_size(icon_size);
                plain
            };
            img.set_halign(gtk4::Align::Center);
            img.set_valign(gtk4::Align::Center);
            overlay.set_child(Some(&img));

            let instance_count = app_item.window_addresses.len();
            if cfg.show_running_indicators && app_item.is_running && instance_count > 0 {
                let dots = Box::new(
                    if is_vertical {
                        Orientation::Vertical
                    } else {
                        Orientation::Horizontal
                    },
                    3,
                );
                if is_vertical {
                    dots.set_valign(gtk4::Align::Center);
                    dots.set_halign(if cfg.is_left() {
                        gtk4::Align::Start
                    } else {
                        gtk4::Align::End
                    });
                } else {
                    dots.set_halign(gtk4::Align::Center);
                    dots.set_valign(gtk4::Align::End);
                }

                let shown = instance_count.min(3);
                for _ in 0..shown {
                    let dot = Box::new(Orientation::Horizontal, 0);
                    dot.add_css_class("dock-dot");
                    if app_item.is_focused {
                        dot.add_css_class("active");
                    }
                    let (dw, dh) = if is_vertical {
                        (4, if instance_count <= 3 { 10 } else { 4 })
                    } else {
                        (if instance_count <= 3 { 10 } else { 4 }, 4)
                    };
                    dot.set_size_request(dw, dh);
                    dots.append(&dot);
                }
                overlay.add_overlay(&dots);
            }

            btn.set_child(Some(&overlay));

            let st_lclick = Rc::downgrade(state);
            let left_item = app_item.clone();
            btn.connect_clicked(move |_| {
                let Some(st) = st_lclick.upgrade() else {
                    return;
                };
                if left_item.window_addresses.is_empty() {
                    Self::launch_item(&left_item.id, &left_item.exec_cmd, &left_item.name);
                    return;
                }
                let idx = {
                    let mut map = st.focus_cycle.borrow_mut();
                    let next = map
                        .get(&left_item.class_match)
                        .map(|prev| (prev + 1) % left_item.window_addresses.len())
                        .unwrap_or(0);
                    map.insert(left_item.class_match.clone(), next);
                    next
                };
                if let Some(addr) = left_item.window_addresses.get(idx)
                    && let Some(ref ipc_conn) = st.ipc
                {
                    let _ = ipc_conn.dispatch(&format!("focuswindow address:{addr}"));
                }
            });

            let middle_click = GestureClick::new();
            middle_click.set_button(gdk::BUTTON_MIDDLE);
            let mid_item = app_item.clone();
            middle_click.connect_released(move |_, _, _, _| {
                Self::launch_item(&mid_item.id, &mid_item.exec_cmd, &mid_item.name);
            });
            btn.add_controller(middle_click);

            let right_click = GestureClick::new();
            right_click.set_button(gdk::BUTTON_SECONDARY);
            let st_rclick = Rc::downgrade(state);
            let right_item = app_item.clone();
            right_click.connect_released(move |_, _, _, _| {
                let Some(st) = st_rclick.upgrade() else {
                    return;
                };
                let current_pinned = st.pinned_apps.borrow().clone();
                Self::toggle_pin_for_item(&right_item, &current_pinned);
                *st.pinned_apps.borrow_mut() =
                    Self::load_pinned_apps_with(&st.desktop_apps.borrow());
                Self::sync_dock(&st);
            });
            btn.add_controller(right_click);

            content_box.append(&btn);
        }

        if cfg.show_overview_button {
            content_box.append(&Self::build_separator(is_vertical, icon_size));
            content_box.append(&Self::build_overview_button(state));
        }

        Self::sync_pin_visual(state);
    }
}
