//! Widgets de fila — `build_row_widgets` + `attach_row_handlers`: delegate
//! 48/168px, modos inline delete/alias y filas de opciones (excepción de
//! cohesión documentada, precedente `bar_popup` 981L).

use super::*;

pub(super) fn build_row_widgets(st: &Inner, idx: usize) -> RowWidgets {
    let item = &st.items[idx];
    let is_expanded = st.expanded == idx as i32;
    let in_delete = st.delete_mode && st.delete_id == item.id;
    let in_alias = st.alias_mode && st.alias_id == item.id;
    let selected = st.selected == idx as i32;

    let row_rect = crate::components::StyledRect::new(row_bg_variant(
        in_delete,
        in_alias,
        is_expanded,
        selected,
    ));
    row_rect.set_radius(if styling_radius(4) > 0.0 {
        f64::from(row_height(false)) * 0.5
    } else {
        0.0
    });
    row_rect.set_background_opacity(if selected { -1.0 } else { 0.0 });
    row_rect.overlay.set_hexpand(true);
    row_rect.overlay.set_vexpand(false);

    let row = Box::new(Orientation::Vertical, 0);
    row.set_size_request(-1, row_height(is_expanded));
    row_rect.set_child(&row);

    // -- Content row (:2012-2035): margins 8, height 32, spacing 8 ------------
    let content = Box::new(Orientation::Horizontal, 8);
    content.set_margin_start(8);
    content.set_margin_end(8);
    content.set_margin_top(8);
    content.set_margin_bottom(8);

    let variant = icon_variant(in_delete, in_alias, is_expanded, selected);
    let icon_rect = crate::components::StyledRect::new(variant);
    icon_rect.set_radius(if styling_radius(0) > 0.0 { 16.0 } else { 0.0 });
    icon_rect.overlay.set_hexpand(false);
    icon_rect.overlay.set_vexpand(false);
    icon_rect.overlay.set_size_request(32, 32);
    let row_glyph = if in_delete {
        icons::TRASH
    } else if in_alias {
        icons::EDIT
    } else {
        item.glyph()
    };
    let glyph = glyph_label(row_glyph, "clip-glyph-16", variant_glyph_class(variant));
    icon_rect.set_child(&glyph);

    // Pin badge (:2162-2182): 14×14 radius 7 top-right, bg srItem("overprimary"),
    // margins — flush corner, documented deviation.)
    if item.pinned && !in_delete && !in_alias {
        let badge = Box::new(Orientation::Vertical, 0);
        badge.set_size_request(14, 14);
        badge.set_halign(gtk4::Align::End);
        badge.set_valign(gtk4::Align::Start);
        badge.add_css_class("clip-pin-badge");
        let bg = glyph_label(icons::PIN, "clip-glyph-8", "clip-pin-glyph");
        badge.append(&bg);
        icon_rect.set_child(&badge);
    }

    let icon_wrap = Box::new(Orientation::Vertical, 0);
    icon_wrap.set_size_request(32, 32);
    icon_wrap.set_hexpand(false);
    icon_wrap.set_halign(gtk4::Align::Start);
    icon_wrap.set_valign(gtk4::Align::Center);
    icon_wrap.append(&icon_rect.overlay);
    content.append(&icon_wrap);

    // -- Text column (:2184-2260): title (or alias entry) + relative time ----
    let text_col = Box::new(Orientation::Vertical, 0);
    text_col.set_hexpand(true);

    let mut title = None;
    let mut alias_entry = None;
    if in_alias {
        let entry = Entry::new();
        entry.set_text(&st.new_alias);
        entry.add_css_class("clip-alias-entry");
        entry.set_hexpand(true);
        text_col.append(&entry);
        alias_entry = Some(entry);
    } else {
        let t = Label::new(Some(&item.display_text(in_delete)));
        t.set_halign(gtk4::Align::Start);
        t.set_ellipsize(gtk4::pango::EllipsizeMode::End);
        t.set_single_line_mode(true);
        t.add_css_class("clip-row-title");
        t.add_css_class(title_color_class(in_delete, is_expanded, selected));
        text_col.append(&t);
        title = Some(t);
    }

    let time = Label::new(Some(&relative_time(item.created_at, now_ms())));
    time.set_halign(gtk4::Align::Start);
    time.add_css_class("clip-row-time");
    time.set_opacity(0.8);
    time.add_css_class(time_color_class(in_delete, is_expanded, selected));
    text_col.append(&time);
    content.append(&text_col);

    // -- Mode action containers ------------------------------------------------
    let mut cancel_btn = None;
    let mut confirm_btn = None;
    if in_delete || in_alias {
        let actions = Box::new(Orientation::Horizontal, 2);
        actions.set_valign(gtk4::Align::Center);

        let btn_idx = if in_delete {
            st.delete_btn
        } else {
            st.alias_btn
        };
        let hl_class = if in_delete {
            "clip-mode-btn-active"
        } else {
            "clip-mode-btn-active secondary"
        };

        let cancel = Box::new(Orientation::Vertical, 0);
        cancel.set_size_request(32, 32);
        cancel.add_css_class("clip-mode-btn");
        if btn_idx == 0 {
            cancel.add_css_class(hl_class);
        }
        let cancel_color_class = if in_delete {
            if btn_idx == 0 {
                "clip-btn-error-hl"
            } else {
                "clip-btn-error"
            }
        } else if btn_idx == 0 {
            "clip-btn-secondary-hl"
        } else {
            "clip-btn-secondary"
        };
        cancel.append(&glyph_label(
            icons::CANCEL,
            "clip-glyph-14",
            cancel_color_class,
        ));
        actions.append(&cancel);
        cancel_btn = Some(cancel.clone());

        let confirm = Box::new(Orientation::Vertical, 0);
        confirm.set_size_request(32, 32);
        confirm.add_css_class("clip-mode-btn");
        if btn_idx == 1 {
            confirm.add_css_class(hl_class);
        }
        let confirm_color_class = if in_delete {
            if btn_idx == 1 {
                "clip-btn-error-hl"
            } else {
                "clip-btn-error"
            }
        } else if btn_idx == 1 {
            "clip-btn-secondary-hl"
        } else {
            "clip-btn-secondary"
        };
        confirm.append(&glyph_label(
            icons::ACCEPT,
            "clip-glyph-14",
            confirm_color_class,
        ));
        actions.append(&confirm);
        confirm_btn = Some(confirm.clone());

        content.append(&actions);
    }

    row.append(&content);

    // -- Options list (:1706-1850): expanded only, 108px clipped scroll -----
    let mut options = Vec::new();
    if is_expanded && !in_delete && !in_alias {
        let opts_scroll = ScrolledWindow::new();
        opts_scroll.set_size_request(-1, OPT_H * 3);
        opts_scroll.set_hscrollbar_policy(gtk4::PolicyType::Never);
        opts_scroll.set_margin_start(8);
        opts_scroll.set_margin_end(8);
        opts_scroll.set_margin_top(4);
        opts_scroll.set_margin_bottom(8);
        let opts_box = Box::new(Orientation::Vertical, 0);
        let opts = option_labels(item);
        for (oi, (key, oglyph, kind)) in opts.iter().enumerate() {
            let current = st.option_sel == oi;
            let orow = Box::new(Orientation::Horizontal, 8);
            orow.set_size_request(-1, OPT_H);
            orow.set_margin_start(8);
            orow.set_margin_end(8);
            orow.add_css_class("clip-opt-row");
            if current {
                orow.add_css_class(&format!("hl-{kind}"));
            }
            let color_class = opt_color_class(kind, current);
            let icon = Label::new(Some(oglyph));
            icon.set_valign(gtk4::Align::Center);
            icon.add_css_class("clip-opt-icon");
            icon.add_css_class(color_class);
            orow.append(&icon);
            let label = Label::new(Some(&i18n::t(key)));
            label.set_hexpand(true);
            label.set_halign(gtk4::Align::Start);
            label.set_valign(gtk4::Align::Center);
            label.add_css_class("clip-opt-label");
            label.add_css_class(color_class);
            if current {
                label.add_css_class("clip-opt-label-current");
            }
            orow.append(&label);
            opts_box.append(&orow);
            options.push(OptWidgets {
                row: orow,
                icon,
                label,
            });
        }
        opts_scroll.set_child(Some(&opts_box));
        row.append(&opts_scroll);
    }

    RowWidgets {
        row,
        row_rect,
        icon_rect,
        glyph,
        title,
        time,
        alias_entry,
        cancel_btn,
        confirm_btn,
        options,
    }
}

pub(super) fn attach_row_handlers(
    st: &Inner,
    idx: usize,
    rw: &RowWidgets,
    inner: &Rc<RefCell<Inner>>,
) {
    let item_id = st.items[idx].id.clone();
    let in_delete = st.delete_mode && st.delete_id == item_id;

    let weak_h = Rc::downgrade(inner);
    let motion = EventControllerMotion::new();
    motion.connect_enter(move |_, _, _| {
        let Some(inner) = weak_h.upgrade() else {
            return;
        };
        {
            let st = inner.borrow();
            if st.delete_mode || st.alias_mode || st.expanded >= 0 {
                return;
            }
        }
        let mut st = inner.borrow_mut();
        if st.selected != idx as i32 {
            st.selected = idx as i32;
            drop(st);
            selection_changed(&inner);
        }
    });
    rw.row.add_controller(motion);

    // Left click → copy + dismiss (when not expanded / not in a mode).
    let weak_c = Rc::downgrade(inner);
    let click = GestureClick::new();
    click.set_button(1);
    click.connect_released(move |_, _, _, _| {
        let Some(inner) = weak_c.upgrade() else {
            return;
        };
        {
            let st = inner.borrow();
            if st.delete_mode || st.alias_mode || st.expanded == idx as i32 {
                return;
            }
        }
        let mut st = inner.borrow_mut();
        st.selected = idx as i32;
        drop(st);
        copy_selected(&inner);
    });
    rw.row.add_controller(click);

    // Right click → toggle expanded options.
    let weak_r = Rc::downgrade(inner);
    let rclick = GestureClick::new();
    rclick.set_button(3);
    rclick.connect_released(move |_, _, _, _| {
        let Some(inner) = weak_r.upgrade() else {
            return;
        };
        {
            let st = inner.borrow();
            if st.delete_mode || st.alias_mode {
                return;
            }
        }
        {
            let mut st = inner.borrow_mut();
            if st.expanded == idx as i32 {
                st.expanded = -1;
                st.option_sel = 0;
            } else {
                st.expanded = idx as i32;
                st.option_sel = 0;
                st.selected = idx as i32;
            }
        }
        render(&inner);
        scroll_row_into_view(&inner, idx);
    });
    rw.row.add_controller(rclick);

    // Drag: horizontal swipe (< -50px, |dy| < 30) enters delete mode; vertical
    // drag (> 24px) reorders within the same pinned group.
    let weak_d = Rc::downgrade(inner);
    let swipe_done = Rc::new(std::cell::Cell::new(false));
    let reorder_done = Rc::new(std::cell::Cell::new(false));
    let drag = GestureDrag::new();
    let sd = Rc::clone(&swipe_done);
    let rd = Rc::clone(&reorder_done);
    drag.connect_drag_update(move |_, dx, dy| {
        let Some(inner) = weak_d.upgrade() else {
            return;
        };
        {
            let st = inner.borrow();
            if st.delete_mode || st.alias_mode {
                return;
            }
        }
        if !sd.get() && dx < -50.0 && dy.abs() < 30.0 {
            sd.set(true);
            enter_delete_mode(&inner, idx);
            return;
        }
        if !rd.get() && !(-24.0..=24.0).contains(&dy) {
            let ok = {
                let st = inner.borrow();
                let target = if dy < 0.0 {
                    idx.checked_sub(1)
                } else {
                    Some(idx + 1)
                };
                match target {
                    Some(t) if t < st.items.len() => st.items[idx].pinned == st.items[t].pinned,
                    _ => false,
                }
            };
            if ok {
                rd.set(true);
                move_item(&inner, idx, dy > 0.0);
            }
        }
    });
    rw.row.add_controller(drag);

    // Mode buttons.
    if let Some(cancel) = &rw.cancel_btn {
        let weak_b = Rc::downgrade(inner);
        let g = GestureClick::new();
        g.set_button(1);
        let is_delete = in_delete;
        g.connect_released(move |_, _, _, _| {
            let Some(inner) = weak_b.upgrade() else {
                return;
            };
            if is_delete {
                cancel_delete_mode(&inner);
            } else {
                cancel_alias_mode(&inner);
            }
        });
        cancel.add_controller(g);
    }
    if let Some(confirm) = &rw.confirm_btn {
        let weak_b = Rc::downgrade(inner);
        let g = GestureClick::new();
        g.set_button(1);
        let is_delete = in_delete;
        g.connect_released(move |_, _, _, _| {
            let Some(inner) = weak_b.upgrade() else {
                return;
            };
            if is_delete {
                confirm_delete(&inner);
            } else {
                confirm_alias(&inner);
            }
        });
        confirm.add_controller(g);
    }

    // Alias entry: Return confirms, Escape cancels. (Clone the Entry so the
    // capture-phase key controller's closure owns it — `rw` borrows don't
    // outlive the function.)
    if let Some(entry) = &rw.alias_entry {
        let entry = entry.clone();
        let weak_e = Rc::downgrade(inner);
        let ctrl = EventControllerKey::new();
        ctrl.set_propagation_phase(gtk4::PropagationPhase::Capture);
        let entry_for_keys = entry.clone();
        ctrl.connect_key_pressed(move |_, key, _, _| {
            let Some(inner) = weak_e.upgrade() else {
                return glib::Propagation::Proceed;
            };
            match key {
                gdk::Key::Return => {
                    let text = entry_for_keys.text().to_string();
                    inner.borrow_mut().new_alias = text;
                    confirm_alias(&inner);
                    glib::Propagation::Stop
                }
                gdk::Key::Escape => {
                    cancel_alias_mode(&inner);
                    glib::Propagation::Stop
                }
                _ => glib::Propagation::Proceed,
            }
        });
        entry.add_controller(ctrl);
        let weak_t = Rc::downgrade(inner);
        entry.connect_changed(move |e| {
            let text = e.text().to_string();
            let Some(inner) = weak_t.upgrade() else {
                return;
            };
            match inner.try_borrow_mut() {
                Ok(mut s) => {
                    s.new_alias = text;
                }
                Err(_) => {
                    // Re-entrant borrow: defer one idle tick (never panic).
                    let weak_retry = Rc::downgrade(&inner);
                    glib::idle_add_local_once(move || {
                        if let Some(inner) = weak_retry.upgrade()
                            && let Ok(mut s) = inner.try_borrow_mut()
                        {
                            s.new_alias = text;
                        }
                    });
                }
            };
        });
    }

    // Option rows: click executes, hover selects.
    for (oi, opt) in rw.options.iter().enumerate() {
        let weak_o = Rc::downgrade(inner);
        let g = GestureClick::new();
        g.set_button(1);
        g.connect_released(move |_, _, _, _| {
            let Some(inner) = weak_o.upgrade() else {
                return;
            };
            execute_option(&inner, idx as i32, Some(oi));
        });
        opt.row.add_controller(g);

        let weak_o2 = Rc::downgrade(inner);
        let motion = EventControllerMotion::new();
        motion.connect_enter(move |_, _, _| {
            let Some(inner) = weak_o2.upgrade() else {
                return;
            };
            let mut st = inner.borrow_mut();
            if st.option_sel != oi {
                st.option_sel = oi;
                drop(st);
                update_option_styles(&inner);
            }
        });
        opt.row.add_controller(motion);
    }
}
