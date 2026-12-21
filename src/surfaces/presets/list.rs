use super::*;

impl PresetsSurface {
    pub(super) fn rebuild_list(inner: &Rc<RefCell<PresetsInner>>) {
        let entries = {
            let mut s = inner.borrow_mut();
            s.active_preset = s.service.active();
            let presets = s.service.list();
            let query = s.search.text().to_string();
            let in_mode = s.mode != ActiveMode::Normal;
            let entries = build_filtered_entries(&presets, &query, in_mode);
            if !s.pending_rename_select.is_empty() {
                if let Some(idx) = entries.iter().position(
                    |e| matches!(e, ListEntry::PresetItem(p) if p.name == s.pending_rename_select),
                ) {
                    s.selected_index = idx as i32;
                }
                s.pending_rename_select.clear();
            }
            while let Some(child) = s.list.first_child() {
                s.list.remove(&child);
            }
            s.rows.clear();
            entries
        };

        let mut built = Vec::with_capacity(entries.len());
        let list = inner.borrow().list.clone();
        for (idx, entry) in entries.into_iter().enumerate() {
            let rw = Self::build_row_widget(inner, entry, idx);
            let row = ListBoxRow::new();
            row.set_activatable(false);
            row.set_focusable(false);
            row.set_child(Some(&rw.outer_box));
            list.append(&row);
            built.push(rw);
        }
        inner.borrow_mut().rows = built;
        // Reset scroll to the top on every rebuild.
        inner.borrow().scrolled.vadjustment().set_value(0.0);
        // Re-evaluate scrollbar visibility after rebuilding rows.
        {
            let s = inner.borrow();
            let a = s.scrolled.vadjustment();
            let needs = (a.upper() - a.lower()) > a.page_size() + 0.5;
            s.scrollbar_container.set_visible(needs);
        }
        Self::refresh_styles(inner);
    }

    pub(super) fn build_row_widget(
        inner: &Rc<RefCell<PresetsInner>>,
        entry: ListEntry,
        idx: usize,
    ) -> RowWidgets {
        let outer_box = Box::new(Orientation::Vertical, 0);
        outer_box.add_css_class("presets-row");
        outer_box.set_overflow(gtk4::Overflow::Hidden);
        let bg_variant = Rc::new(std::cell::Cell::new("transparent"));
        let bg_draw = DrawingArea::new();
        bg_draw.set_can_target(false);
        let bg_var_d = Rc::downgrade(&bg_variant);
        bg_draw.set_draw_func(move |_, cr, w, h| {
            let Some(var) = bg_var_d.upgrade() else {
                return;
            };
            let v = var.get();
            if v == "transparent" {
                return;
            }
            let pal = crate::theme::ThemePalette::load();
            let cfg = pal.styled_rect_config(v);
            let radius = crate::theme::styling_radius(4);
            crate::components::draw_styled_rect(
                cr,
                f64::from(w),
                f64::from(h),
                radius,
                &cfg,
                -1.0,
                true,
                false,
            );
        });
        let row_overlay = Overlay::new();
        row_overlay.set_child(Some(&bg_draw));
        let row_content = Box::new(Orientation::Vertical, 0);
        row_overlay.add_overlay(&row_content);
        row_overlay.set_measure_overlay(&row_content, true);
        outer_box.append(&row_overlay);
        if matches!(
            entry,
            ListEntry::CreateNew { .. } | ListEntry::CreateSpecific { .. }
        ) {
            outer_box.add_css_class("is-create");
            if matches!(entry, ListEntry::CreateNew { .. }) {
                outer_box.add_css_class("create-generic");
            }
        }

        let main_row = Box::new(Orientation::Horizontal, 8);
        // Keep content height at 32px so 8px vertical margins total a 48px row.
        main_row.set_size_request(-1, ROW_HEIGHT - 16);
        main_row.set_margin_start(8);
        main_row.set_margin_end(8);
        main_row.set_margin_top(8);
        main_row.set_margin_bottom(8);

        let icon_pill = Box::new(Orientation::Vertical, 0);
        icon_pill.set_size_request(32, 32);
        icon_pill.set_valign(gtk4::Align::Center);
        icon_pill.add_css_class("presets-icon-pill");
        let icon_lbl = Label::new(None);
        icon_lbl.set_hexpand(true);
        icon_lbl.set_vexpand(true);
        icon_lbl.set_halign(gtk4::Align::Center);
        icon_lbl.set_valign(gtk4::Align::Center);
        icon_lbl.add_css_class("presets-icon-glyph");
        icon_pill.append(&icon_lbl);
        main_row.append(&icon_pill);

        let text_col = Box::new(Orientation::Vertical, 2);
        text_col.set_hexpand(true);
        text_col.set_valign(gtk4::Align::Center);

        let title_lbl = Label::new(None);
        title_lbl.set_halign(gtk4::Align::Start);
        title_lbl.set_ellipsize(gtk4::pango::EllipsizeMode::End);
        title_lbl.add_css_class("presets-row-title");
        text_col.append(&title_lbl);

        let mut rename_entry = None;
        if matches!(entry, ListEntry::PresetItem(_)) {
            let re = Entry::new();
            re.set_has_frame(false);
            re.set_visible(false);
            re.add_css_class("presets-rename-entry");
            let weak_chg = Rc::downgrade(inner);
            re.connect_changed(move |e| {
                let text = e.text().to_string();
                let Some(inner) = weak_chg.upgrade() else {
                    return;
                };
                match inner.try_borrow_mut() {
                    Ok(mut s) => {
                        s.rename_buffer = text;
                    }
                    Err(_) => {
                        // Defer re-entrant updates to the next idle tick.
                        let weak_retry = Rc::downgrade(&inner);
                        glib::idle_add_local_once(move || {
                            if let Some(inner) = weak_retry.upgrade()
                                && let Ok(mut s) = inner.try_borrow_mut()
                            {
                                s.rename_buffer = text;
                            }
                        });
                    }
                };
            });
            let r_keys = EventControllerKey::new();
            r_keys.set_propagation_phase(gtk4::PropagationPhase::Capture);
            let weak_rk = Rc::downgrade(inner);
            r_keys.connect_key_pressed(move |_, key, _, _| {
                let Some(inner) = weak_rk.upgrade() else {
                    return glib::Propagation::Proceed;
                };
                match key {
                    gdk::Key::Return | gdk::Key::KP_Enter => {
                        Self::confirm_rename(&inner);
                        glib::Propagation::Stop
                    }
                    gdk::Key::Escape => {
                        Self::exit_mode_restore(&inner);
                        glib::Propagation::Stop
                    }
                    gdk::Key::Left => {
                        inner.borrow_mut().mode_button_index = 0;
                        Self::refresh_styles(&inner);
                        glib::Propagation::Stop
                    }
                    gdk::Key::Right => {
                        inner.borrow_mut().mode_button_index = 1;
                        Self::refresh_styles(&inner);
                        glib::Propagation::Stop
                    }
                    _ => glib::Propagation::Proceed,
                }
            });
            re.add_controller(r_keys);
            text_col.append(&re);
            rename_entry = Some(re);
        }

        let sub_lbl = Label::new(None);
        sub_lbl.set_halign(gtk4::Align::Start);
        sub_lbl.set_ellipsize(gtk4::pango::EllipsizeMode::End);
        sub_lbl.add_css_class("presets-row-sub");
        text_col.append(&sub_lbl);
        main_row.append(&text_col);

        let mut official_badge = None;
        let mut active_badge = None;
        let mut inline_actions = None;
        let mut cancel_btn = None;
        let mut confirm_btn = None;

        if let ListEntry::PresetItem(ref p) = entry {
            if p.official {
                let b = Box::new(Orientation::Vertical, 0);
                b.set_valign(gtk4::Align::Center);
                b.add_css_class("presets-badge-official");
                let l = Label::new(Some(&i18n::t("presets.official")));
                l.set_hexpand(true);
                l.set_vexpand(true);
                l.set_halign(gtk4::Align::Center);
                l.set_valign(gtk4::Align::Center);
                b.append(&l);
                main_row.append(&b);
                official_badge = Some(b);
            }

            let ab = Box::new(Orientation::Vertical, 0);
            ab.set_valign(gtk4::Align::Center);
            ab.add_css_class("presets-badge-active");
            let al = Label::new(Some(&i18n::t("presets.active")));
            al.set_hexpand(true);
            al.set_vexpand(true);
            al.set_halign(gtk4::Align::Center);
            al.set_valign(gtk4::Align::Center);
            ab.append(&al);
            main_row.append(&ab);
            active_badge = Some(ab);

            // Inline 68x32 action pair for Rename / Delete confirmation
            let act_row = Box::new(Orientation::Horizontal, 4);
            act_row.set_valign(gtk4::Align::Center);
            act_row.set_visible(false);

            let c_btn = Box::new(Orientation::Vertical, 0);
            c_btn.set_size_request(32, 32);
            c_btn.add_css_class("presets-act-btn");
            // Centered 28x28 highlight inside the 32x32 action button.
            let c_hl = Box::new(Orientation::Vertical, 0);
            c_hl.add_css_class("presets-act-hl");
            c_hl.set_size_request(28, 28);
            c_hl.set_halign(gtk4::Align::Center);
            c_hl.set_valign(gtk4::Align::Center);
            let cl = Label::new(Some(icons::CANCEL));
            cl.set_hexpand(true);
            cl.set_vexpand(true);
            cl.set_halign(gtk4::Align::Center);
            cl.set_valign(gtk4::Align::Center);
            cl.add_css_class("presets-act-glyph");
            c_hl.append(&cl);
            c_btn.append(&c_hl);

            let c_motion = EventControllerMotion::new();
            let weak_cm = Rc::downgrade(inner);
            c_motion.connect_enter(move |_, _, _| {
                if let Some(inner) = weak_cm.upgrade() {
                    inner.borrow_mut().mode_button_index = 0;
                    Self::refresh_styles(&inner);
                }
            });
            c_btn.add_controller(c_motion);
            let c_click = GestureClick::new();
            c_click.set_button(gdk::BUTTON_PRIMARY);
            let weak_cc = Rc::downgrade(inner);
            c_click.connect_released(move |_, _, _, _| {
                if let Some(inner) = weak_cc.upgrade() {
                    Self::exit_mode_restore(&inner);
                }
            });
            c_btn.add_controller(c_click);

            let ok_btn = Box::new(Orientation::Vertical, 0);
            ok_btn.set_size_request(32, 32);
            ok_btn.add_css_class("presets-act-btn");
            let o_hl = Box::new(Orientation::Vertical, 0);
            o_hl.add_css_class("presets-act-hl");
            o_hl.set_size_request(28, 28);
            o_hl.set_halign(gtk4::Align::Center);
            o_hl.set_valign(gtk4::Align::Center);
            let ol = Label::new(Some(icons::ACCEPT));
            ol.set_hexpand(true);
            ol.set_vexpand(true);
            ol.set_halign(gtk4::Align::Center);
            ol.set_valign(gtk4::Align::Center);
            ol.add_css_class("presets-act-glyph");
            o_hl.append(&ol);
            ok_btn.append(&o_hl);

            let ok_motion = EventControllerMotion::new();
            let weak_om = Rc::downgrade(inner);
            ok_motion.connect_enter(move |_, _, _| {
                if let Some(inner) = weak_om.upgrade() {
                    inner.borrow_mut().mode_button_index = 1;
                    Self::refresh_styles(&inner);
                }
            });
            ok_btn.add_controller(ok_motion);
            let ok_click = GestureClick::new();
            ok_click.set_button(gdk::BUTTON_PRIMARY);
            let weak_oc = Rc::downgrade(inner);
            ok_click.connect_released(move |_, _, _, _| {
                if let Some(inner) = weak_oc.upgrade() {
                    let mode = inner.borrow().mode;
                    if mode == ActiveMode::Rename {
                        Self::confirm_rename(&inner);
                    } else if mode == ActiveMode::Delete {
                        Self::confirm_delete(&inner);
                    }
                }
            });
            ok_btn.add_controller(ok_click);

            act_row.append(&c_btn);
            act_row.append(&ok_btn);
            main_row.append(&act_row);
            inline_actions = Some(act_row);
            cancel_btn = Some(c_btn);
            confirm_btn = Some(ok_btn);
        }

        // Row pointer hover & left/right click
        let motion = EventControllerMotion::new();
        let weak_hover = Rc::downgrade(inner);
        motion.connect_enter(move |_, _, _| {
            if let Some(inner) = weak_hover.upgrade() {
                let changed = {
                    let mut s = inner.borrow_mut();
                    if s.mode == ActiveMode::Normal
                        && s.expanded_item_index == -1
                        && s.selected_index != idx as i32
                    {
                        s.selected_index = idx as i32;
                        true
                    } else {
                        false
                    }
                };
                if changed {
                    Self::refresh_styles(&inner);
                    Self::scroll_to_selected(&inner);
                }
            }
        });
        main_row.add_controller(motion);

        let left_click = GestureClick::new();
        left_click.set_button(gdk::BUTTON_PRIMARY);
        let weak_lc = Rc::downgrade(inner);
        left_click.connect_released(move |_, _, _, _| {
            let Some(inner) = weak_lc.upgrade() else {
                return;
            };
            let (mode, exp) = {
                let s = inner.borrow();
                (s.mode, s.expanded_item_index)
            };
            if mode != ActiveMode::Normal {
                // Cancel the active mode when clicking outside the target row.
                let sel = inner.borrow().selected_index;
                if idx as i32 != sel {
                    Self::exit_mode_restore(&inner);
                }
                return;
            }
            if exp >= 0 {
                // Collapse the expanded menu without activating another row.
                if idx as i32 != exp {
                    {
                        let mut s = inner.borrow_mut();
                        s.expanded_item_index = -1;
                        s.selected_option_index = 0;
                    }
                    Self::refresh_styles(&inner);
                }
                return;
            }
            Self::activate_index(&inner, idx);
        });
        main_row.add_controller(left_click);

        let right_click = GestureClick::new();
        right_click.set_button(gdk::BUTTON_SECONDARY);
        let weak_rc = Rc::downgrade(inner);
        right_click.connect_released(move |_, _, _, _| {
            let Some(inner) = weak_rc.upgrade() else {
                return;
            };
            let (mode, exp) = {
                let s = inner.borrow();
                (s.mode, s.expanded_item_index)
            };
            if mode != ActiveMode::Normal {
                // Cancel the active mode when right-clicking outside the target row.
                let sel = inner.borrow().selected_index;
                if idx as i32 != sel {
                    Self::exit_mode_restore(&inner);
                }
                return;
            }
            if exp >= 0 && exp != idx as i32 {
                // Collapse the expanded menu instead of switching rows.
                {
                    let mut s = inner.borrow_mut();
                    s.expanded_item_index = -1;
                    s.selected_option_index = 0;
                }
                Self::refresh_styles(&inner);
                return;
            }
            let can_expand = {
                let s = inner.borrow();
                matches!(
                    s.rows.get(idx).map(|r| &r.entry),
                    Some(ListEntry::PresetItem(_))
                )
            };
            if !can_expand {
                return;
            }
            {
                let mut s = inner.borrow_mut();
                s.expanded_item_index = if s.expanded_item_index == idx as i32 {
                    -1
                } else {
                    idx as i32
                };
                s.selected_index = idx as i32;
                s.selected_option_index = 0;
            }
            Self::refresh_styles(&inner);
            Self::scroll_to_selected(&inner);
        });
        main_row.add_controller(right_click);

        row_content.append(&main_row);

        let revealer = Revealer::new();
        revealer.set_transition_type(RevealerTransitionType::SlideDown);
        revealer.set_transition_duration(crate::shell::animation::Motion::load().duration(1.0));
        revealer.set_reveal_child(false);

        let mut option_defs = Vec::new();
        let mut option_boxes = Vec::new();
        if let ListEntry::PresetItem(ref p) = entry {
            option_defs = preset_options(p);
            let opts_wrap = Box::new(Orientation::Vertical, 0);
            opts_wrap.set_margin_start(8);
            opts_wrap.set_margin_end(8);
            opts_wrap.set_margin_bottom(8);
            opts_wrap.set_margin_top(4);
            opts_wrap.add_css_class("launcher-options-box");
            opts_wrap.set_overflow(gtk4::Overflow::Hidden);

            for (opt_idx, def) in option_defs.iter().enumerate() {
                let opt_row = Box::new(Orientation::Horizontal, 8);
                opt_row.set_size_request(-1, OPTION_HEIGHT);
                opt_row.add_css_class("launcher-opt-row");
                opt_row.set_cursor_from_name(Some("pointer"));

                let pad = Box::new(Orientation::Horizontal, 8);
                pad.set_margin_start(8);
                pad.set_margin_end(8);
                pad.set_margin_top(8);
                pad.set_margin_bottom(8);

                let g_lbl = Label::new(Some(def.icon));
                g_lbl.add_css_class("launcher-opt-icon");
                let t_lbl = Label::new(Some(&def.label));
                t_lbl.set_hexpand(true);
                t_lbl.set_halign(gtk4::Align::Start);
                t_lbl.add_css_class("launcher-opt-text");
                pad.append(&g_lbl);
                pad.append(&t_lbl);
                opt_row.append(&pad);

                let o_motion = EventControllerMotion::new();
                let weak_om = Rc::downgrade(inner);
                o_motion.connect_enter(move |_, _, _| {
                    if let Some(inner) = weak_om.upgrade() {
                        inner.borrow_mut().selected_option_index = opt_idx as i32;
                        Self::refresh_styles(&inner);
                    }
                });
                opt_row.add_controller(o_motion);

                let o_click = GestureClick::new();
                o_click.set_button(gdk::BUTTON_PRIMARY);
                let weak_oc = Rc::downgrade(inner);
                o_click.connect_released(move |_, _, _, _| {
                    if let Some(inner) = weak_oc.upgrade() {
                        Self::run_context_action(&inner, idx, opt_idx);
                    }
                });
                opt_row.add_controller(o_click);

                opts_wrap.append(&opt_row);
                option_boxes.push(opt_row);
            }
            revealer.set_child(Some(&opts_wrap));
            row_content.append(&revealer);
        }

        RowWidgets {
            entry,
            outer_box,
            bg_variant,
            bg_draw,
            icon_lbl,
            title_lbl,
            sub_lbl,
            official_badge,
            active_badge,
            revealer,
            option_defs,
            option_boxes,
            rename_entry,
            inline_actions,
            cancel_btn,
            confirm_btn,
        }
    }
}
