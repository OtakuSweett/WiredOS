use super::*;

pub struct NotificationGroupWidget {
    pub root: GtkBox,
    pub destroy_fn: Rc<dyn Fn(bool)>,
}

pub fn build_notification_group_widget(
    group: &NotificationGroupData,
    surface: &Rc<NotificationsSurface>,
    initial_expanded: Option<bool>,
    popup: bool,
    drag_ctx: Option<(&Rc<NotificationGroupDragContext>, i32)>,
    index: i32,
) -> NotificationGroupWidget {
    const DRAG_CONFIRM_THRESHOLD: f64 = 70.0;
    let drag_ctx_rc = drag_ctx.map(|(ctx, _)| Rc::clone(ctx));
    let item_index = drag_ctx.map(|(_, idx)| idx).unwrap_or(index);
    let dragging_self = Rc::new(Cell::new(false));
    let x_track = Rc::new(RefCell::new(crate::shell::animation::AnimTrack::new(
        0.0,
        crate::shell::animation::EasingCurve::OutCubic,
    )));
    let x_ticking = Rc::new(Cell::new(false));

    let valid = notification_group_valid_items(&group.notifications);
    let count = valid.len();
    let multiple = count > 1;
    let expanded_state = Rc::new(Cell::new(initial_expanded.unwrap_or(count == 1)));

    let root = GtkBox::new(Orientation::Vertical, 0);
    root.set_hexpand(true);

    let collapse_revealer = gtk4::Revealer::new();
    collapse_revealer.set_transition_type(gtk4::RevealerTransitionType::SlideUp);
    collapse_revealer
        .set_transition_duration(crate::shell::animation::Motion::load().duration(1.0));
    collapse_revealer.set_reveal_child(true);

    let bg = GtkBox::new(Orientation::Horizontal, 4);
    bg.add_css_class("notif-group-bg");
    if !expanded_state.get() {
        bg.add_css_class("compact");
    }
    bg.set_hexpand(true);
    bg.set_overflow(gtk4::Overflow::Hidden);

    let hover = gtk4::EventControllerMotion::new();
    let app_in = group.app_name.clone();
    let s_in_w = Rc::downgrade(surface);
    hover.connect_enter(move |_, _, _| {
        if let Some(s) = s_in_w.upgrade() {
            s.pause_group_timers(&app_in);
        }
    });
    let app_out = group.app_name.clone();
    let s_out_w = Rc::downgrade(surface);
    hover.connect_leave(move |_| {
        if let Some(s) = s_out_w.upgrade() {
            s.resume_group_timers(&app_out);
        }
    });
    root.add_controller(hover);

    let ids: Vec<u32> = valid.iter().map(|n| n.id).collect();
    let destroying = Rc::new(Cell::new(false));
    let trigger_destroy: Rc<dyn Fn(bool)> = {
        let bg_w = bg.downgrade();
        let rev_w = collapse_revealer.downgrade();
        let root_w = root.downgrade();
        let surface_w = Rc::downgrade(surface);
        let destroying_c = Rc::downgrade(&destroying);
        let drag_ctx_w = drag_ctx_rc.as_ref().map(Rc::downgrade);
        let ids_c = ids.clone();
        Rc::new(move |is_discard_all: bool| {
            let Some(flag) = destroying_c.upgrade() else {
                return;
            };
            if flag.replace(true) {
                return;
            }
            if let Some(ctx) = drag_ctx_w.as_ref().and_then(|w| w.upgrade()) {
                ctx.reset_drag();
            }
            let Some(bg_widget) = bg_w.upgrade() else {
                return;
            };
            bg_widget.add_css_class("dismissing");
            let s_done_w = surface_w.clone();
            let ids_done = ids_c.clone();
            let root_done_w = root_w.clone();
            if let Some(rev) = rev_w.upgrade() {
                if !rev.is_mapped() || rev.transition_duration() == 0 {
                    if let Some(r) = root_done_w.upgrade()
                        && let Some(parent) = r.parent().and_then(|p| p.downcast::<GtkBox>().ok())
                    {
                        parent.remove(&r);
                    }
                    if !is_discard_all && let Some(s) = s_done_w.upgrade() {
                        s.discard_notifications(&ids_done);
                    }
                    return;
                }
                rev.connect_child_revealed_notify(move |r| {
                    if !r.is_child_revealed() {
                        if let Some(root_box) = root_done_w.upgrade()
                            && let Some(parent) =
                                root_box.parent().and_then(|p| p.downcast::<GtkBox>().ok())
                        {
                            parent.remove(&root_box);
                        }
                        if !is_discard_all && let Some(s) = s_done_w.upgrade() {
                            s.discard_notifications(&ids_done);
                        }
                    }
                });
                rev.set_reveal_child(false);
            }
        })
    };

    let apply_x_target: Rc<dyn Fn(f64, bool)> = {
        let bg_w = bg.downgrade();
        let track_w = Rc::downgrade(&x_track);
        let tick_w = Rc::downgrade(&x_ticking);
        let dest_w = Rc::downgrade(&destroying);
        Rc::new(move |target: f64, immediate: bool| {
            if dest_w.upgrade().is_some_and(|d| d.get()) {
                return;
            }
            let (Some(bg_box), Some(track_rc), Some(tick_rc)) =
                (bg_w.upgrade(), track_w.upgrade(), tick_w.upgrade())
            else {
                return;
            };
            let dur = crate::shell::animation::Motion::load().duration_ms;
            if immediate || dur == 0 {
                track_rc
                    .borrow_mut()
                    .set_target(target, 0, glib::monotonic_time());
                bg_box.set_margin_start(target.round() as i32);
                return;
            }
            let now = glib::monotonic_time();
            track_rc.borrow_mut().set_target(target, 300, now);
            if tick_rc.replace(true) {
                return;
            }
            let bg_t = bg_w.clone();
            let tr_t = track_w.clone();
            let tk_t = tick_w.clone();
            let dst_t = dest_w.clone();
            bg_box.add_tick_callback(move |_, clock| {
                if dst_t.upgrade().is_some_and(|d| d.get()) {
                    if let Some(tk) = tk_t.upgrade() {
                        tk.set(false);
                    }
                    return glib::ControlFlow::Break;
                }
                let (Some(bg_box), Some(tr), Some(tk)) =
                    (bg_t.upgrade(), tr_t.upgrade(), tk_t.upgrade())
                else {
                    return glib::ControlFlow::Break;
                };
                let active = tr.borrow_mut().advance(clock.frame_time());
                bg_box.set_margin_start(tr.borrow().current.round() as i32);
                if active {
                    glib::ControlFlow::Continue
                } else {
                    tk.set(false);
                    glib::ControlFlow::Break
                }
            });
        })
    };

    let drag_sub_guard: Option<Rc<dyn Fn()>> = drag_ctx_rc.as_ref().map(|ctx| {
        let ctx_w = Rc::downgrade(ctx);
        let drag_self_w = Rc::downgrade(&dragging_self);
        let apply_w = Rc::downgrade(&apply_x_target);
        let cb: Rc<dyn Fn()> = Rc::new(move || {
            let (Some(c), Some(ds), Some(ap)) =
                (ctx_w.upgrade(), drag_self_w.upgrade(), apply_w.upgrade())
            else {
                return;
            };
            let target = notification_group_drag_x_offset(
                c.drag_index(),
                item_index,
                c.drag_distance(),
                DRAG_CONFIRM_THRESHOLD,
            );
            ap(target, ds.get());
        });
        ctx.subscribe(&cb);
        cb
    });

    let drag = gtk4::GestureDrag::new();
    drag.set_button(1);
    {
        let root_pick_w = root.downgrade();
        let ds_w = Rc::downgrade(&dragging_self);
        let ctx_w = drag_ctx_rc.as_ref().map(Rc::downgrade);
        drag.connect_drag_begin(move |gesture, x, y| {
            // Do not steal button-1 clicks on interactive buttons (`×`, expand, actions).
            if let Some(r) = root_pick_w.upgrade()
                && let Some(mut cur) = r.pick(x, y, gtk4::PickFlags::DEFAULT)
            {
                loop {
                    if cur.is::<Button>() {
                        gesture.set_state(gtk4::EventSequenceState::Denied);
                        return;
                    }
                    match cur.parent() {
                        Some(p) if p != *r.upcast_ref::<gtk4::Widget>() => cur = p,
                        _ => break,
                    }
                }
            }
            if let Some(ds) = ds_w.upgrade() {
                ds.set(true);
            }
            if let Some(ctx) = ctx_w.as_ref().and_then(|w| w.upgrade()) {
                ctx.set_drag(item_index, 0.0);
            }
        });
    }
    {
        let ctx_w = drag_ctx_rc.as_ref().map(Rc::downgrade);
        let apply_w = Rc::downgrade(&apply_x_target);
        drag.connect_drag_update(move |_, dx, _| {
            let clamped = dx.max(0.0);
            if let Some(ctx) = ctx_w.as_ref().and_then(|w| w.upgrade()) {
                ctx.set_drag(item_index, clamped);
            } else if let Some(ap) = apply_w.upgrade() {
                ap(clamped, true);
            }
        });
    }
    {
        let ds_w = Rc::downgrade(&dragging_self);
        let ctx_w = drag_ctx_rc.as_ref().map(Rc::downgrade);
        let apply_w = Rc::downgrade(&apply_x_target);
        let destroy_w = Rc::downgrade(&trigger_destroy);
        drag.connect_drag_end(move |_, dx, _| {
            if let Some(ds) = ds_w.upgrade() {
                ds.set(false);
            }
            if dx > DRAG_CONFIRM_THRESHOLD {
                if let Some(cb) = destroy_w.upgrade() {
                    cb(false);
                }
            } else if let Some(ctx) = ctx_w.as_ref().and_then(|w| w.upgrade()) {
                ctx.reset_drag();
            } else if let Some(ap) = apply_w.upgrade() {
                ap(0.0, false);
            }
        });
    }
    root.add_controller(drag);

    let timeout_sub_guard: Option<Rc<dyn Fn(u32)>> = if popup {
        let ids_t = ids.clone();
        let destroy_t = Rc::downgrade(&trigger_destroy);
        let cb: Rc<dyn Fn(u32)> = Rc::new(move |timeout_id| {
            if ids_t.contains(&timeout_id)
                && let Some(cb) = destroy_t.upgrade()
            {
                cb(false);
            }
        });
        surface.subscribe_timeout_with_animation(&cb);
        Some(cb)
    } else {
        None
    };

    let col = GtkBox::new(
        Orientation::Vertical,
        notification_group_inner_spacing(count, expanded_state.get()),
    );
    col.set_hexpand(true);

    let top_row = GtkBox::new(Orientation::Horizontal, 5);
    top_row.set_hexpand(true);
    top_row.set_visible(multiple);

    let has_any_image = valid.iter().any(|n| !n.image.is_empty());
    let small_icon = if !group.app_icon.is_empty() && has_any_image {
        notification_app_icon_normalize_source(&group.app_icon)
            .and_then(|src| load_notification_icon_image(&src, 16))
            .map(|img| {
                let w = notification_icon_widget(img, 16, true);
                w.set_valign(Align::Center);
                w
            })
    } else {
        // Real app icon resolved by name before the generic INFO glyph.
        resolve_app_name_icon(&group.app_name, 16).map(|img| {
            let w = notification_icon_widget(img, 16, true);
            w.set_valign(Align::Center);
            w
        })
    };
    if let Some(w) = small_icon {
        top_row.append(&w);
    } else {
        let info_lbl = Label::new(Some(crate::shell::icons::INFO));
        info_lbl.add_css_class("notif-group-header-icon");
        if multiple {
            info_lbl.add_css_class("multi");
        }
        info_lbl.set_valign(Align::Center);
        top_row.append(&info_lbl);
    }

    // Header shows the app name for both single and grouped cards (single falls
    // back to the summary only when the sender supplied no app name).
    let app_title = if multiple || !group.app_name.is_empty() {
        group.app_name.clone()
    } else {
        valid.first().map(|n| n.summary.clone()).unwrap_or_default()
    };
    let app_lbl = Label::new(Some(&app_title));
    app_lbl.add_css_class("notif-group-app-name");
    if multiple {
        app_lbl.add_css_class("multi");
    }
    app_lbl.set_ellipsize(pango::EllipsizeMode::End);
    app_lbl.set_lines(1);
    app_lbl.set_width_chars(1);
    app_lbl.set_max_width_chars(16);
    app_lbl.set_hexpand(true);
    app_lbl.set_halign(Align::Start);
    app_lbl.set_xalign(0.0);
    top_row.append(&app_lbl);

    // Time is rendered by the delegate's summary row (only_notification form),
    // not the header — matching grouped cards, whose header carries no time.

    let expand_btn = build_notification_group_expand_button(count, expanded_state.get());
    // single card is a fixed two-row layout with no expand/collapse affordance.
    expand_btn.button.set_visible(multiple);
    top_row.append(&expand_btn.button);

    col.append(&top_row);

    let list_col = GtkBox::new(
        Orientation::Vertical,
        notification_group_list_spacing(expanded_state.get()),
    );
    list_col.set_hexpand(true);
    let compact_slot = GtkBox::new(Orientation::Vertical, 0);
    compact_slot.set_hexpand(true);
    let expanded_list_col =
        GtkBox::new(Orientation::Vertical, notification_group_list_spacing(true));
    expanded_list_col.set_hexpand(true);
    let expanded_revealer = gtk4::Revealer::new();
    expanded_revealer.set_transition_type(gtk4::RevealerTransitionType::SlideDown);
    expanded_revealer
        .set_transition_duration(crate::shell::animation::Motion::load().duration(1.0));
    expanded_revealer.set_reveal_child(expanded_state.get() || !multiple);
    expanded_revealer.set_child(Some(&expanded_list_col));
    list_col.append(&compact_slot);
    list_col.append(&expanded_revealer);
    col.append(&list_col);

    let summary_groups = notification_group_by_summary(&valid);
    let render_list: Rc<dyn Fn()> = {
        let list_w = list_col.downgrade();
        let compact_w = compact_slot.downgrade();
        let exp_list_w = expanded_list_col.downgrade();
        let exp_rev_w = expanded_revealer.downgrade();
        let col_w = col.downgrade();
        let bg_w = bg.downgrade();
        let exp_btn_w = expand_btn.button.downgrade();
        let exp_caret_w = expand_btn.caret.downgrade();
        let exp_state_c = Rc::downgrade(&expanded_state);
        let s_w = Rc::downgrade(surface);
        let destroy_w = Rc::downgrade(&trigger_destroy);
        let valid_c = valid.clone();
        let sg_c = summary_groups.clone();
        Rc::new(move || {
            let (
                Some(list),
                Some(compact_box),
                Some(exp_list),
                Some(exp_rev),
                Some(exp_rc),
                Some(s),
            ) = (
                list_w.upgrade(),
                compact_w.upgrade(),
                exp_list_w.upgrade(),
                exp_rev_w.upgrade(),
                exp_state_c.upgrade(),
                s_w.upgrade(),
            )
            else {
                return;
            };
            // Single cards always render the expanded two-row delegate form
            // (user request), regardless of the collapsed initial state.
            let is_exp = exp_rc.get() || !multiple;
            list.set_spacing(notification_group_list_spacing(is_exp));
            if let Some(c) = col_w.upgrade() {
                c.set_spacing(notification_group_inner_spacing(count, is_exp));
            }
            if let Some(bg_box) = bg_w.upgrade() {
                if is_exp {
                    bg_box.remove_css_class("compact");
                } else {
                    bg_box.add_css_class("compact");
                }
            }
            if let Some(btn) = exp_btn_w.upgrade() {
                if is_exp {
                    btn.add_css_class("expanded");
                } else {
                    btn.remove_css_class("expanded");
                }
            }
            if let Some(caret) = exp_caret_w.upgrade() {
                caret.set_text(notification_group_expand_button_caret(is_exp));
            }
            let make_cb = || {
                let d_w = destroy_w.clone();
                move || {
                    if let Some(cb) = d_w.upgrade() {
                        cb(false);
                    }
                }
            };
            if is_exp {
                while let Some(child) = compact_box.first_child() {
                    compact_box.remove(&child);
                }
                compact_box.set_visible(false);
                if exp_list.first_child().is_none() {
                    let multi_sg = sg_c.len() > 1;
                    for sg in &sg_c {
                        let only = sg.notifications.len() == 1;
                        let sg_ids: Vec<u32> = sg.notifications.iter().map(|n| n.id).collect();
                        let s_cb = Rc::clone(&s);
                        let d_w = destroy_w.clone();
                        let sub_rev = gtk4::Revealer::new();
                        sub_rev.set_transition_type(gtk4::RevealerTransitionType::SlideUp);
                        sub_rev.set_transition_duration(
                            crate::shell::animation::Motion::load().duration(1.0),
                        );
                        sub_rev.set_reveal_child(true);
                        let sub_rev_w = sub_rev.downgrade();
                        let exp_list_sub_w = exp_list_w.clone();
                        let sub_dismissing = Rc::new(Cell::new(false));
                        let w = build_notification_delegate(
                            &NotificationDelegateSpec {
                                notification_object: sg.notifications.last(),
                                notifications: &sg.notifications,
                                summary_override: &sg.summary,
                                expanded: true,
                                only_notification: only,
                                app_name_already_shown: multiple,
                            },
                            &s,
                            move || {
                                if multi_sg {
                                    if sub_dismissing.replace(true) {
                                        return;
                                    }
                                    let Some(sr) = sub_rev_w.upgrade() else {
                                        s_cb.discard_notifications(&sg_ids);
                                        return;
                                    };
                                    if !sr.is_mapped() || sr.transition_duration() == 0 {
                                        if let Some(el) = exp_list_sub_w.upgrade()
                                            && sr.parent().is_some()
                                        {
                                            el.remove(&sr);
                                        }
                                        s_cb.discard_notifications(&sg_ids);
                                        return;
                                    }
                                    let s_done = Rc::clone(&s_cb);
                                    let ids_done = sg_ids.clone();
                                    let el_done = exp_list_sub_w.clone();
                                    sr.connect_child_revealed_notify(move |r| {
                                        if !r.is_child_revealed() {
                                            if let Some(el) = el_done.upgrade()
                                                && r.parent().is_some()
                                            {
                                                el.remove(r);
                                            }
                                            s_done.discard_notifications(&ids_done);
                                        }
                                    });
                                    sr.set_reveal_child(false);
                                } else if let Some(cb) = d_w.upgrade() {
                                    cb(false);
                                }
                            },
                        );
                        sub_rev.set_child(Some(&w));
                        exp_list.append(&sub_rev);
                    }
                }
                exp_rev.set_visible(true);
                exp_rev.set_reveal_child(true);
            } else {
                exp_rev.set_reveal_child(false);
                if compact_box.first_child().is_none() {
                    let w = build_notification_delegate(
                        &NotificationDelegateSpec {
                            notification_object: valid_c.last(),
                            notifications: &valid_c,
                            summary_override: "",
                            expanded: false,
                            only_notification: false,
                            app_name_already_shown: multiple,
                        },
                        &s,
                        make_cb(),
                    );
                    compact_box.append(&w);
                }
                compact_box.set_visible(true);
            }
        })
    };

    render_list();

    // Keep strong `Rc` to `render_list` inside `toggle_action`, and strong `Rc` to
    // `toggle_action` inside `expand_btn.button.connect_clicked` (no cycle: `render_list`
    // only holds Weak refs to widgets). Previously `toggle_action` was dropped on return!
    let toggle_action: Rc<dyn Fn()> = {
        let exp_rc = Rc::clone(&expanded_state);
        let render_rc = Rc::clone(&render_list);
        Rc::new(move || {
            let next = notification_group_toggle_expanded(multiple, exp_rc.get());
            if next != exp_rc.get() {
                exp_rc.set(next);
                render_rc();
            }
        })
    };

    {
        let tog_rc = Rc::clone(&toggle_action);
        expand_btn.button.connect_clicked(move |_| {
            tog_rc();
        });
    }

    let click = gtk4::GestureClick::new();
    click.set_button(0);
    let tog_click_w = Rc::downgrade(&toggle_action);
    let destroy_click_w = Rc::downgrade(&trigger_destroy);
    click.connect_released(move |gesture, _, _, _| match gesture.current_button() {
        3 => {
            if let Some(cb) = tog_click_w.upgrade() {
                cb();
            }
        }
        2 => {
            if let Some(cb) = destroy_click_w.upgrade() {
                cb(false);
            }
        }
        _ => {}
    });
    root.add_controller(click);

    bg.append(&col);
    collapse_revealer.set_child(Some(&bg));
    root.append(&collapse_revealer);
    root.connect_destroy(move |_| {
        let _ = (&drag_sub_guard, &timeout_sub_guard);
    });
    NotificationGroupWidget {
        root,
        destroy_fn: trigger_destroy,
    }
}

#[cfg_attr(not(test), allow(dead_code))]
pub fn notification_group_expand_button_variant(expanded: bool, hovered: bool) -> &'static str {
    if expanded {
        if hovered { "primaryfocus" } else { "primary" }
    } else if hovered {
        "focus"
    } else {
        "common"
    }
}

pub fn notification_group_expand_button_caret(expanded: bool) -> &'static str {
    if expanded {
        crate::shell::icons::CARET_UP
    } else {
        crate::shell::icons::CARET_DOWN
    }
}

pub struct NotificationGroupExpandButtonWidget {
    pub button: Button,
    pub caret: Label,
}

/// `implicitWidth: contentRow.implicitWidth + 12`, `radius: Styling.radius(0)`,
/// `Row(spacing: 2)` with bold `count` (`padding left/right 4`) + `caretUp`/`caretDown` glyph.
pub fn build_notification_group_expand_button(
    count: usize,
    expanded: bool,
) -> NotificationGroupExpandButtonWidget {
    let button = Button::new();
    button.add_css_class("notif-group-expand-btn");
    if expanded {
        button.add_css_class("expanded");
    }
    button.set_size_request(-1, 24);
    button.set_valign(Align::Center);
    button.set_visible(count > 1);

    let row = GtkBox::new(Orientation::Horizontal, 2);
    row.set_halign(Align::Center);
    row.set_valign(Align::Center);

    let count_lbl = Label::new(Some(&count.to_string()));
    count_lbl.add_css_class("notif-group-expand-count");
    count_lbl.set_margin_start(4);
    count_lbl.set_margin_end(4);
    count_lbl.set_valign(Align::Center);

    let caret = Label::new(Some(notification_group_expand_button_caret(expanded)));
    caret.add_css_class("notif-group-expand-caret");
    caret.set_valign(Align::Center);

    row.append(&count_lbl);
    row.append(&caret);
    button.set_child(Some(&row));

    NotificationGroupExpandButtonWidget { button, caret }
}
