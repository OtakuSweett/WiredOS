//! Filas de apps del launcher: reconstrucción del modelo, iconos de tema
//! y render por lotes.

use super::*;

impl LauncherSurface {
    pub(super) fn rebuild_app_model(inner: &Rc<RefCell<LauncherInner>>) {
        let (initial_apps, r#gen) = {
            let mut state = inner.borrow_mut();
            if let Some(timer) = state.batch_timer.take() {
                crate::shell::animation::safe_remove_source(timer);
            }
            state.batch_gen = state.batch_gen.wrapping_add(1);
            while let Some(child) = state.app_list.first_child() {
                state.app_list.remove(&child);
            }
            state.rendered_rows.clear();
            state.loaded_count = 0;

            let initial_end = BATCH_SIZE.min(state.filtered_apps.len());
            let batch = state.filtered_apps[..initial_end].to_vec();
            state.loaded_count = initial_end;
            (batch, state.batch_gen)
        };

        Self::append_app_batch(inner, &initial_apps);
        Self::refresh_row_styles(inner);

        let needs_more = {
            let state = inner.borrow();
            state.loaded_count < state.filtered_apps.len()
        };
        if needs_more {
            let weak = Rc::downgrade(inner);
            let timer_id = glib::timeout_add_local(Duration::from_millis(100), move || {
                let Some(inner) = weak.upgrade() else {
                    return glib::ControlFlow::Break;
                };
                let next_batch = {
                    let mut state = inner.borrow_mut();
                    if state.batch_gen != r#gen || state.loaded_count >= state.filtered_apps.len() {
                        state.batch_timer = None;
                        return glib::ControlFlow::Break;
                    }
                    let start = state.loaded_count;
                    let end = (start + BATCH_SIZE).min(state.filtered_apps.len());
                    state.loaded_count = end;
                    state.filtered_apps[start..end].to_vec()
                };
                Self::append_app_batch(&inner, &next_batch);
                Self::refresh_row_styles(&inner);

                let done = {
                    let mut state = inner.borrow_mut();
                    if state.loaded_count >= state.filtered_apps.len() {
                        state.batch_timer = None;
                        true
                    } else {
                        false
                    }
                };
                if done {
                    glib::ControlFlow::Break
                } else {
                    glib::ControlFlow::Continue
                }
            });
            inner.borrow_mut().batch_timer = Some(timer_id);
        }
    }

    fn resolve_theme_icon(icon_name: &str) -> String {
        let display = gdk::Display::default();
        let theme = display.as_ref().map(gtk4::IconTheme::for_display);
        validate_icon_with(icon_name, |candidate| {
            theme
                .as_ref()
                .map(|t| t.has_icon(candidate))
                .unwrap_or(false)
        })
    }

    fn append_app_batch(inner: &Rc<RefCell<LauncherInner>>, apps: &[DesktopApp]) {
        let start_idx = inner.borrow().rendered_rows.len();
        let pinned_file = dock_pinned_path();
        let mut new_widgets = Vec::with_capacity(apps.len());

        for (offset, app) in apps.iter().enumerate() {
            let row_idx = start_idx + offset;
            let row = ListBoxRow::new();
            row.set_activatable(false);
            row.set_focusable(false);

            let outer_box = Box::new(Orientation::Vertical, 0);
            outer_box.add_css_class("launcher-row");
            outer_box.set_overflow(gtk4::Overflow::Hidden);

            // delegate height is 48px TOTAL, so no vertical margins here:
            // margins would stack on top of the size_request and make each
            // row 64px, clipping the 5-row compact list (240px viewport).
            let header_box = Box::new(Orientation::Horizontal, 12);
            header_box.set_size_request(-1, ROW_BASE_HEIGHT);
            header_box.set_margin_start(8);
            header_box.set_margin_end(8);

            let resolved_icon = Self::resolve_theme_icon(&app.icon);
            let icon = if resolved_icon.starts_with('/') {
                gtk4::Image::from_file(&resolved_icon)
            } else {
                gtk4::Image::from_icon_name(&resolved_icon)
            };
            icon.set_pixel_size(32);
            icon.set_valign(gtk4::Align::Center);
            header_box.append(&icon);

            let text_col = Box::new(Orientation::Vertical, 0);
            text_col.set_hexpand(true);
            text_col.set_valign(gtk4::Align::Center);

            let title = Label::new(Some(&app.name));
            title.set_halign(gtk4::Align::Start);
            title.set_ellipsize(gtk4::pango::EllipsizeMode::End);
            title.add_css_class("launcher-row-title");
            text_col.append(&title);

            let comment = Label::new(Some(&app.comment));
            comment.set_halign(gtk4::Align::Start);
            comment.set_ellipsize(gtk4::pango::EllipsizeMode::End);
            comment.set_visible(!app.comment.is_empty());
            comment.add_css_class("launcher-row-comment");
            text_col.append(&comment);
            header_box.append(&text_col);

            // Header mouse hover & left/right click
            let motion = EventControllerMotion::new();
            let weak_hover = Rc::downgrade(inner);
            motion.connect_enter(move |_, _, _| {
                let Some(inner) = weak_hover.upgrade() else {
                    return;
                };
                let changed = {
                    let mut state = inner.borrow_mut();
                    if state.nav.expanded_item_index == -1
                        && state.nav.selected_index != row_idx as i32
                    {
                        state.nav.selected_index = row_idx as i32;
                        true
                    } else {
                        false
                    }
                };
                if changed {
                    Self::refresh_row_styles(&inner);
                }
            });
            header_box.add_controller(motion);

            let left_click = GestureClick::new();
            left_click.set_button(gdk::BUTTON_PRIMARY);
            let weak_lclick = Rc::downgrade(inner);
            left_click.connect_released(move |_, _, _, _| {
                let Some(inner) = weak_lclick.upgrade() else {
                    return;
                };
                let is_expanded = inner.borrow().nav.expanded_item_index == row_idx as i32;
                if !is_expanded {
                    Self::launch_row(&inner, row_idx);
                }
            });
            header_box.add_controller(left_click);

            let right_click = GestureClick::new();
            right_click.set_button(gdk::BUTTON_SECONDARY);
            let weak_rclick = Rc::downgrade(inner);
            right_click.connect_released(move |_, _, _, _| {
                let Some(inner) = weak_rclick.upgrade() else {
                    return;
                };
                {
                    let mut state = inner.borrow_mut();
                    if state.nav.expanded_item_index == row_idx as i32 {
                        state.nav.expanded_item_index = -1;
                    } else {
                        state.nav.expanded_item_index = row_idx as i32;
                    }
                    state.nav.selected_index = row_idx as i32;
                    state.nav.selected_option_index = 0;
                }
                Self::refresh_row_styles(&inner);
                Self::scroll_to_selected(&inner);
            });
            header_box.add_controller(right_click);

            outer_box.append(&header_box);

            let revealer = Revealer::new();
            revealer.set_transition_type(RevealerTransitionType::SlideDown);
            revealer.set_transition_duration(crate::shell::animation::Motion::load().duration(1.0));
            revealer.set_reveal_child(false);

            let options_wrap = Box::new(Orientation::Vertical, 0);
            options_wrap.set_margin_start(8);
            options_wrap.set_margin_end(8);
            options_wrap.set_margin_bottom(8);
            options_wrap.set_margin_top(4);
            options_wrap.add_css_class("launcher-options-box");
            options_wrap.set_overflow(gtk4::Overflow::Hidden);

            let is_pinned = is_pinned_app_at(&pinned_file, app);
            let opt_defs = [
                (icons::LAUNCH, i18n::t("launcher.launch"), "opt-primary"),
                (
                    if is_pinned { icons::UNPIN } else { icons::PIN },
                    if is_pinned {
                        i18n::t("launcher.unpin_from_dock")
                    } else {
                        i18n::t("launcher.pin_to_dock")
                    },
                    if is_pinned {
                        "opt-error"
                    } else {
                        "opt-tertiary"
                    },
                ),
                (
                    icons::SHORTCUT,
                    i18n::t("launcher.create_shortcut"),
                    "opt-secondary",
                ),
            ];

            let mut option_widgets_vec = Vec::with_capacity(3);
            for (opt_idx, (glyph, label_text, variant_css)) in opt_defs.iter().enumerate() {
                let opt_row = Box::new(Orientation::Horizontal, 8);
                opt_row.set_size_request(-1, OPTION_HEIGHT);
                opt_row.add_css_class("launcher-opt-row");
                opt_row.set_cursor_from_name(Some("pointer"));

                let opt_inner = Box::new(Orientation::Horizontal, 8);
                opt_inner.set_margin_start(8);
                opt_inner.set_margin_end(8);
                opt_inner.set_margin_top(8);
                opt_inner.set_margin_bottom(8);

                let icon_lbl = Label::new(Some(glyph));
                icon_lbl.add_css_class("launcher-opt-icon");
                let text_lbl = Label::new(Some(label_text));
                text_lbl.set_hexpand(true);
                text_lbl.set_halign(gtk4::Align::Start);
                text_lbl.set_ellipsize(gtk4::pango::EllipsizeMode::End);
                text_lbl.set_single_line_mode(true);
                text_lbl.add_css_class("launcher-opt-text");
                opt_inner.append(&icon_lbl);
                opt_inner.append(&text_lbl);
                opt_row.append(&opt_inner);

                let opt_motion = EventControllerMotion::new();
                let weak_om = Rc::downgrade(inner);
                opt_motion.connect_enter(move |_, _, _| {
                    let Some(inner) = weak_om.upgrade() else {
                        return;
                    };
                    let changed = {
                        let mut state = inner.borrow_mut();
                        if state.nav.selected_option_index != opt_idx as i32 {
                            state.nav.selected_option_index = opt_idx as i32;
                            true
                        } else {
                            false
                        }
                    };
                    if changed {
                        Self::refresh_row_styles(&inner);
                    }
                });
                opt_row.add_controller(opt_motion);

                let opt_click = GestureClick::new();
                opt_click.set_button(gdk::BUTTON_PRIMARY);
                let weak_oc = Rc::downgrade(inner);
                opt_click.connect_released(move |_, _, _, _| {
                    let Some(inner) = weak_oc.upgrade() else {
                        return;
                    };
                    Self::execute_option(&inner, row_idx, opt_idx);
                });
                opt_row.add_controller(opt_click);

                options_wrap.append(&opt_row);
                option_widgets_vec.push(OptionWidgets {
                    row_box: opt_row,
                    icon_lbl,
                    text_lbl,
                    variant_class: RefCell::new((*variant_css).to_string()),
                });
            }

            revealer.set_child(Some(&options_wrap));
            outer_box.append(&revealer);
            row.set_child(Some(&outer_box));

            let options_arr: [OptionWidgets; 3] = option_widgets_vec
                .try_into()
                .unwrap_or_else(|_| unreachable!());

            new_widgets.push(AppRowWidgets {
                app: app.clone(),
                row,
                outer_box,
                revealer,
                options: options_arr,
            });
        }

        let state_list = inner.borrow().app_list.clone();
        for w in &new_widgets {
            state_list.append(&w.row);
        }
        inner.borrow_mut().rendered_rows.extend(new_widgets);
    }
}
