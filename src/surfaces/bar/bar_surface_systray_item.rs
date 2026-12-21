//! BarSurface — widget individual de item systray

use super::*;

impl BarSurface {
    pub(super) fn build_systray_item_widget(
        state: &Rc<BarShellState>,
        item: &crate::shell::tray::TrayEntry,
        in_overflow: bool,
    ) -> Box {
        let wrap = Box::new(Orientation::Horizontal, 0);
        wrap.add_css_class("systray-item-btn");
        wrap.set_size_request(20, 20);
        wrap.set_valign(gtk4::Align::Center);
        wrap.set_halign(gtk4::Align::Center);
        wrap.set_cursor_from_name(Some("pointer"));

        // always mounted; it activates via `Config.tintIcons`
        // dock icon (`dock_icon_widget`).
        let tint_icons = WiredConfig::qml_theme_bool("tintIcons", false);
        let img = if tint_icons {
            Self::systray_tinted_icon(item)
                .unwrap_or_else(|| Self::resolve_systray_item_image(item))
        } else {
            Self::resolve_systray_item_image(item)
        };
        img.add_css_class("systray-item-img");
        img.set_hexpand(true);
        img.set_vexpand(true);
        img.set_halign(gtk4::Align::Center);
        img.set_valign(gtk4::Align::Center);
        wrap.append(&img);

        let tip_text = crate::shell::tray::format_tray_tooltip(
            &item.tooltip,
            &item.title,
            &item.tooltip_description,
        );
        if !tip_text.is_empty() {
            wrap.set_tooltip_text(Some(&tip_text));
        }

        // 220, natural height (the ScrolledWindow clamps the items column at
        // `visualMargin: 16`, and the group must not clear the overflow
        // popup's grab when nested (`"systrayMenu"`), else the shared `"bar"`
        let menu_anchor: &gtk4::Widget = if in_overflow {
            state.systray.chevron_wrap.upcast_ref()
        } else {
            wrap.upcast_ref()
        };
        let menu_pop = BarPopup::new(
            menu_anchor,
            BarPopupConfig {
                popup_padding: 8,
                visual_margin: 16,
                content_width: 220,
                content_height: 0,
                group_id: if in_overflow {
                    "systrayMenu".to_owned()
                } else {
                    "bar".to_owned()
                },
                ..Default::default()
            },
        );
        {
            let cfg = state.bg_config.borrow();
            let pos = BarPopupPosition::parse(&cfg.position);
            menu_pop.set_bar_context(pos, cfg.frame_enabled, cfg.contain_bar, cfg.frame_thickness);
            let mon = state.monitor.borrow().clone();
            menu_pop.set_placement(
                mon.as_ref(),
                cfg.frame_offset() + cfg.outer_margin(),
                &cfg.position,
            );
        }

        let menu_scroll = ScrolledWindow::new();
        menu_scroll.set_policy(PolicyType::Never, PolicyType::Automatic);
        menu_scroll.set_min_content_width(204);
        menu_scroll.set_max_content_height(384);
        menu_scroll.set_propagate_natural_height(true);

        let items_col = Box::new(Orientation::Vertical, 2);
        items_col.set_size_request(204, -1);
        menu_scroll.set_child(Some(&items_col));
        menu_pop.content_box().append(&menu_scroll);

        if in_overflow {
            let mp_destroy = menu_pop.clone();
            wrap.connect_destroy(move |_| {
                mp_destroy.close();
            });
        }

        // child menu is tracked as the overflow popup's `activeChildMenu`;
        // the reference unconditionally on state change — no identity check.
        if in_overflow {
            let st_acm = Rc::downgrade(state);
            menu_pop.on_closed_externally(move || {
                if let Some(st) = st_acm.upgrade() {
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

        // DragSource with MIME `text/x-wiredos-tray-item`, hotSpot (10, 10), opacity 0.3 while dragging
        let drag_id = item.id.clone();
        let st_drag = Rc::downgrade(state);
        let st_drag_end = Rc::downgrade(state);
        let drag = gtk4::DragSource::new();
        drag.set_actions(gdk::DragAction::MOVE);
        let wrap_paint = wrap.downgrade();
        let img_db = img.downgrade();
        let wrap_db = wrap.downgrade();
        drag.connect_prepare(move |ds, _, _| {
            if let Some(w) = wrap_paint.upgrade() {
                let paintable = gtk4::WidgetPaintable::new(Some(&w));
                ds.set_icon(Some(&paintable), 10, 10);
            }
            Some(gdk::ContentProvider::for_bytes(
                TRAY_ITEM_MIME,
                &glib::Bytes::from(drag_id.as_bytes()),
            ))
        });
        drag.connect_drag_begin(move |_, _| {
            // Keep the overflow popup open for the whole drag (user request):
            // the grabs suppress outside-click close while this is set, and
            // step aside so drops reach the pill/chevron/cell targets.
            crate::components::set_tray_dnd_active(true);
            if let Some(st) = st_drag.upgrade() {
                st.systray.overflow_pop.suspend_grabs_for_drag();
            }
            if let Some(i) = img_db.upgrade() {
                i.add_css_class("dragging");
            }
            if let Some(w) = wrap_db.upgrade() {
                w.set_has_tooltip(false);
            }
        });
        let img_de = img.downgrade();
        let wrap_de = wrap.downgrade();
        let had_tip = !tip_text.is_empty();
        drag.connect_drag_end(move |_, _, _| {
            crate::components::set_tray_dnd_active(false);
            if let Some(st) = st_drag_end.upgrade() {
                st.systray.overflow_pop.resume_grabs_after_drag();
            }
            if let Some(i) = img_de.upgrade() {
                i.remove_css_class("dragging");
            }
            if let Some(w) = wrap_de.upgrade() {
                w.set_has_tooltip(had_tip);
            }
        });
        wrap.add_controller(drag);

        // Tanda 2 (user request): the overflow popup is a hide zone — dropping
        // hidden cell reorders the persisted `systrayOrder` and re-renders the
        // grid. The pill/chevron drop targets keep their hide/show semantics
        // (same MIME, different widget).
        if in_overflow {
            let st_re = Rc::downgrade(state);
            let target_id = item.id.clone();
            attach_tray_drop_target(
                &wrap,
                |_| {},
                move |dragged_id| {
                    let Some(st) = st_re.upgrade() else {
                        return;
                    };
                    // A visible item dropped on the popup card is hidden.
                    // Reordering only applies within the overflow grid.
                    if !st.systray.hidden_ids.borrow().contains(&dragged_id) {
                        Self::defer_systray_visibility(&st, dragged_id, true);
                        return;
                    }
                    if dragged_id == target_id {
                        return;
                    }
                    // Reorder hidden cells. Base the move on the current grid
                    // order (persisted order applied) so both ids are present —
                    // the persisted order starts empty and the very first drag
                    // must still reorder.
                    let new_order = {
                        let grid: Vec<String> = {
                            let items = st.systray.items.borrow();
                            let hidden = st.systray.hidden_ids.borrow();
                            let (_visible, overflow) =
                                crate::shell::tray::split_systray_items(&items, &hidden);
                            let ordered = crate::shell::tray::order_systray_overflow(
                                overflow,
                                &st.systray.order.borrow(),
                                |entry| &entry.id,
                            );
                            ordered.iter().map(|entry| entry.id.clone()).collect()
                        };
                        let mut order = grid;
                        if !crate::shell::tray::reorder_systray_ids(
                            &mut order,
                            &dragged_id,
                            &target_id,
                        ) {
                            return;
                        }
                        order
                    };
                    crate::shell::backend::set_systray_order(&new_order);
                    *st.systray.order.borrow_mut() = new_order;
                    Self::render_systray_items(&st);
                },
            );
        }

        // Left/Right click handling
        let click = GestureClick::new();
        click.set_button(0);
        let app_id = item.id.clone();
        let bus_name = item.bus_name.clone();
        let menu_path = item.menu_path.clone();
        let has_menu = item.has_menu;
        let ipc_ref = Rc::downgrade(&state.hypr);
        let st_clk = Rc::downgrade(state);
        let pop_clk = menu_pop.clone();
        let col_clk = items_col.downgrade();
        click.connect_pressed(move |g, _px, _py, _| {
            let button = g.current_button();
            if button == gtk4::gdk::BUTTON_SECONDARY && has_menu {
                g.set_state(gtk4::EventSequenceState::Claimed);
                let Some(col) = col_clk.upgrade() else {
                    return;
                };
                if pop_clk.is_open() {
                    pop_clk.close();
                    // Closing a nested context menu via second right-click keeps
                    // the overflow drawer open and restores its grabs.
                    if in_overflow && let Some(st) = st_clk.upgrade() {
                        *st.systray.active_child_menu.borrow_mut() = None;
                        st.systray.overflow_pop.resume_grabs_after_child();
                    }
                } else {
                    let rx = crate::shell::tray::fetch_dbusmenu(&bus_name, &menu_path, 0);
                    let col_w = col.downgrade();
                    let st_m = st_clk.clone();
                    let bus_c = bus_name.clone();
                    let path_c = menu_path.clone();
                    let pop_async = pop_clk.clone();
                    glib::MainContext::default().spawn_local(async move {
                        if let Ok(nodes) = rx.await {
                            let Some(c) = col_w.upgrade() else {
                                return;
                            };
                            let Some(st) = st_m.upgrade() else {
                                return;
                            };
                            while let Some(ch) = c.first_child() {
                                c.remove(&ch);
                            }
                            if !nodes.is_empty() {
                                Self::populate_systray_menu_nodes(
                                    &c, &nodes, &bus_c, &path_c, &pop_async, 0, &st,
                                );
                                if in_overflow {
                                    // Close any previously open child menu first.
                                    if let Some(prev) =
                                        st.systray.active_child_menu.borrow_mut().take()
                                    {
                                        prev.close();
                                    }
                                    // Keep the hidden systray drawer OPEN while the
                                    // app context menu is active; suspend its grabs
                                    // so clicks inside the child menu aren't blocked.
                                    st.systray.overflow_pop.suspend_grabs_for_child();
                                    let (ov_x, ov_y) = st.systray.overflow_pop.last_pos();
                                    let (ov_w, ov_h) = st.systray.overflow_pop.card_size();
                                    let ov_sm = st.systray.overflow_pop.shadow_margin();
                                    let child_sm = pop_async.shadow_margin();
                                    let pos = st.bg_config.borrow().position.clone();
                                    let (cx, cy) = match pos.as_str() {
                                        "bottom" => (ov_x + ov_sm - child_sm, ov_y - 4),
                                        "left" => (
                                            ov_x + ov_sm + ov_w + 4 - child_sm,
                                            ov_y + ov_sm - child_sm,
                                        ),
                                        "right" => {
                                            (ov_x - 220 - 4 - child_sm, ov_y + ov_sm - child_sm)
                                        }
                                        _ => (
                                            ov_x + ov_sm - child_sm,
                                            ov_y + ov_sm + ov_h + 4 - child_sm,
                                        ),
                                    };
                                    pop_async.set_extra_grab_cutout(Some((
                                        ov_x + ov_sm,
                                        ov_y + ov_sm,
                                        ov_w,
                                        ov_h,
                                    )));
                                    pop_async.set_explicit_origin(Some((cx, cy)));
                                    *st.systray.active_child_menu.borrow_mut() =
                                        Some(pop_async.clone());
                                    pop_async.open();
                                } else {
                                    pop_async.set_explicit_origin(None);
                                    pop_async.open();
                                }
                            }
                        }
                    });
                }
            }
        });
        let bus_l = item.bus_name.clone();
        let obj_l = item.object_path.clone();
        click.connect_released(move |g, _, _, _| {
            if g.current_button() == gtk4::gdk::BUTTON_PRIMARY {
                if !bus_l.is_empty() && !obj_l.is_empty() {
                    crate::shell::tray::activate_item(&bus_l, &obj_l);
                } else if app_id.is_empty() {
                    let _ = crate::shell::ipc_server::send_ipc_command("toggle dashboard");
                } else if let Some(ipc_cell) = ipc_ref.upgrade()
                    && let Some(hypr_conn) = ipc_cell.borrow().as_ref()
                {
                    let _ = hypr_conn.dispatch(&format!("focuswindow class:{}", app_id));
                }
            }
        });
        wrap.add_controller(click);
        wrap
    }
}
