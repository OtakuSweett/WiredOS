//! BarSurface — construcción de los nodos del menú systray

use super::*;

impl BarSurface {
    pub(super) fn populate_systray_menu_nodes(
        col: &Box,
        nodes: &[crate::shell::tray::TrayMenuNode],
        bus_name: &str,
        menu_path: &str,
        menu_pop: &BarPopup,
        depth: i32,
        state: &Rc<BarShellState>,
    ) {
        for node in nodes {
            if !node.visible {
                continue;
            }
            if node.is_separator {
                let sep_wrap = Box::new(Orientation::Vertical, 0);
                sep_wrap.add_css_class("systray-menu-sep-wrap");
                sep_wrap.set_size_request(200, 10);
                sep_wrap.set_valign(gtk4::Align::Center);
                let sep = Box::new(Orientation::Horizontal, 0);
                sep.add_css_class("systray-menu-sep");
                sep.set_size_request(-1, 1);
                sep.set_valign(gtk4::Align::Center);
                sep.set_vexpand(true);
                sep_wrap.append(&sep);
                col.append(&sep_wrap);
                continue;
            }

            let clean_label = crate::shell::tray::clean_systray_menu_text(&node.label);
            let item_wrap = Box::new(Orientation::Vertical, 2);
            let row_btn = Button::new();
            row_btn.add_css_class("systray-menu-item");
            row_btn.set_size_request(200, 36);
            row_btn.set_sensitive(node.enabled);
            if node.enabled {
                row_btn.set_cursor_from_name(Some("pointer"));
            }

            let row_box = Box::new(Orientation::Horizontal, 8);
            row_box.set_margin_start(8 + depth * 12);
            row_box.set_margin_end(8);
            row_box.set_valign(gtk4::Align::Center);

            if node.button_type > 0 {
                let btype = node.button_type;
                let cstate = node.check_state;
                let ind = DrawingArea::new();
                ind.set_size_request(16, 16);
                ind.set_valign(gtk4::Align::Center);
                ind.set_draw_func(move |_, cr, w, h| {
                    draw_systray_menu_indicator(cr, f64::from(w), f64::from(h), btype, cstate);
                });
                row_box.append(&ind);
            } else if !node.icon_data_png.is_empty() {
                if let Ok(tex) = gdk::Texture::from_bytes(&glib::Bytes::from(&node.icon_data_png)) {
                    let ic = Image::from_paintable(Some(&tex));
                    ic.set_pixel_size(16);
                    row_box.append(&ic);
                }
            } else if !node.icon_name.is_empty() {
                let ic = if crate::shell::tray::systray_menu_is_image_icon(&node.icon_name) {
                    Image::from_file(&node.icon_name)
                } else {
                    Image::from_icon_name(&node.icon_name)
                };
                ic.set_pixel_size(16);
                row_box.append(&ic);
            }

            let lbl = Label::new(Some(&clean_label));
            lbl.set_hexpand(true);
            lbl.set_halign(gtk4::Align::Start);
            lbl.set_ellipsize(gtk4::pango::EllipsizeMode::End);
            row_box.append(&lbl);

            let arrow_lbl = if node.has_submenu {
                let arrow = Label::new(Some(crate::shell::tray::systray_menu_chevron(false)));
                row_box.append(&arrow);
                Some(arrow)
            } else {
                None
            };
            row_btn.set_child(Some(&row_box));
            item_wrap.append(&row_btn);

            if node.has_submenu {
                let sub_box = Box::new(Orientation::Vertical, 2);
                sub_box.set_visible(false);
                if !node.children.is_empty() {
                    Self::populate_systray_menu_nodes(
                        &sub_box,
                        &node.children,
                        bus_name,
                        menu_path,
                        menu_pop,
                        depth + 1,
                        state,
                    );
                }
                item_wrap.append(&sub_box);

                let sub_weak = sub_box.downgrade();
                let pop_lazy = menu_pop.clone();
                let arrow_weak = arrow_lbl.as_ref().map(Label::downgrade);
                let bus = bus_name.to_owned();
                let path = menu_path.to_owned();
                let nid = node.id;
                let loaded = Cell::new(!node.children.is_empty());
                let state_lazy = Rc::clone(state);
                row_btn.connect_clicked(move |_| {
                    let Some(sb) = sub_weak.upgrade() else {
                        return;
                    };
                    let next_open = !sb.is_visible();
                    sb.set_visible(next_open);
                    if let Some(ar) = arrow_weak.as_ref().and_then(|w| w.upgrade()) {
                        ar.set_text(crate::shell::tray::systray_menu_chevron(next_open));
                    }
                    if next_open && !loaded.replace(true) {
                        let rx = crate::shell::tray::fetch_dbusmenu(&bus, &path, nid);
                        let sb_lazy = sb.downgrade();
                        let bus_c = bus.clone();
                        let path_c = path.clone();
                        let pop_c = pop_lazy.clone();
                        let state_c = Rc::clone(&state_lazy);
                        glib::MainContext::default().spawn_local(async move {
                            if let Ok(children) = rx.await
                                && let Some(sb_u) = sb_lazy.upgrade()
                            {
                                while let Some(c) = sb_u.first_child() {
                                    sb_u.remove(&c);
                                }
                                Self::populate_systray_menu_nodes(
                                    &sb_u,
                                    &children,
                                    &bus_c,
                                    &path_c,
                                    &pop_c,
                                    depth + 1,
                                    &state_c,
                                );
                            }
                        });
                    }
                });
            } else {
                let bus = bus_name.to_owned();
                let path = menu_path.to_owned();
                let nid = node.id;
                let pop = menu_pop.clone();
                let st_leaf = Rc::downgrade(state);
                row_btn.connect_clicked(move |_| {
                    crate::shell::tray::trigger_dbusmenu_item(&bus, &path, nid);
                    pop.close();
                    if let Some(st) = st_leaf.upgrade() {
                        *st.systray.active_child_menu.borrow_mut() = None;
                        st.systray.overflow_pop.set_suspend_external_close(false);
                        if st.systray.popup_open.get() {
                            st.systray.popup_open.set(false);
                            st.systray.popup_drag_hot.set(false);
                            st.systray.overflow_pop.close();
                            Self::sync_systray_anim(&st);
                        }
                    }
                });
            }

            col.append(&item_wrap);
        }
    }
}
