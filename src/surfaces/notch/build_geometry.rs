//! Closures de geometría del default view (ancho, altura y retarget de hover).
use super::*;

pub(super) struct GeometryFns {
    pub retarget_default_width: Rc<dyn Fn()>,
    pub sync_media_hover_timer: Rc<dyn Fn()>,
}

#[allow(clippy::too_many_arguments)]
pub(super) fn build_geometry(
    window: &gtk4::ApplicationWindow,
    config: &Rc<RefCell<NotchSurfaceConfig>>,
    outer: &Box,
    morph_active: &Rc<Cell<bool>>,
    bg: &DrawingArea,
    content_box: &Box,
    default_view_has_notifs: &Rc<Cell<bool>>,
    default_view_has_player: &Rc<Cell<bool>>,
    reset_hover_on_window_cb: &PillSync,
    default_view_media_expanded: &Rc<Cell<bool>>,
    default_view_net_connected: &Rc<Cell<bool>>,
    default_view_bat_state: &Rc<RefCell<Option<(i32, bool)>>>,
    top_row: &Box,
    hover_state: &Rc<Cell<bool>>,
    parent_hovered: &Rc<Cell<bool>>,
    pill_sync: &PillSync,
    media_hover_timer: &Rc<RefCell<Option<glib::SourceId>>>,
    default_w_anim: &Rc<RefCell<AnimTrack>>,
    default_w_tick_active: &Rc<Cell<bool>>,
    attached_popup_rev: &Rc<RefCell<Option<glib::WeakRef<Revealer>>>>,
    runtime: &Rc<RefCell<RevealRuntime>>,
    default_notification_view: &Rc<RefCell<Option<NotchNotificationView>>>,
    monitor_w: i32,
) -> GeometryFns {
    let budget = compute_bar_notch_width_budget(monitor_w, 122, 242, 10);
    let is_compact_mon = budget.compact;
    let max_notch_w = if is_compact_mon {
        320
    } else {
        budget.max_notch_w
    };
    let default_h_anim: Rc<RefCell<AnimTrack>> =
        Rc::new(RefCell::new(AnimTrack::new(0.0, EasingCurve::OutCubic)));
    let apply_default_view_geometry: Rc<dyn Fn(i32, Option<i32>)> = {
        let cfg_w = Rc::downgrade(config);
        let cbox_w = content_box.downgrade();
        let row_w = top_row.downgrade();
        let bg_w = bg.downgrade();
        let win_w = window.downgrade();
        let outer_w = outer.downgrade();
        let bat_w = Rc::clone(default_view_bat_state);
        let net_w = Rc::clone(default_view_net_connected);
        let med_exp_w = Rc::clone(default_view_media_expanded);
        let hov_w = Rc::clone(hover_state);
        let phov_w = Rc::clone(parent_hovered);
        let defn_w = Rc::downgrade(default_notification_view);
        let popup_rev_w = Rc::downgrade(attached_popup_rev);
        let rt_w = Rc::downgrade(runtime);
        let morph_w = Rc::downgrade(morph_active);
        Rc::new(move |cur_w, anim_list_h| {
            if morph_w.upgrade().is_some_and(|m| m.get()) {
                return;
            }
            let (Some(cfg_rc), Some(cbox), Some(row), Some(bg_draw), Some(win), Some(outer_b)) = (
                cfg_w.upgrade(),
                cbox_w.upgrade(),
                row_w.upgrade(),
                bg_w.upgrade(),
                win_w.upgrade(),
                outer_w.upgrade(),
            ) else {
                return;
            };
            let Ok(cfg_b) = cfg_rc.try_borrow() else {
                return;
            };
            let theme = NotchTheme::from_str_cfg(&cfg_b.theme);
            let main_h = default_view_main_row_height(cfg_b.show_background, theme);
            let ear = match theme {
                NotchTheme::Default => notch_corner_size(cfg_b.roundness),
                NotchTheme::Island => 0,
            };
            let has_n = rt_w
                .upgrade()
                .and_then(|r| {
                    r.try_borrow()
                        .ok()
                        .map(|b| b.context.has_active_notifications)
                })
                .unwrap_or(false);
            let total_w = cur_w.clamp(1, max_notch_w);
            let mut geometry_changed = false;
            if cbox.margin_start() != ear {
                cbox.set_margin_start(ear);
                geometry_changed = true;
            }
            if cbox.margin_end() != ear {
                cbox.set_margin_end(ear);
                geometry_changed = true;
            }
            // `top_row` (avatar + píldora título/wallpaper + campanita) mantiene
            // siempre su ancho base centrado cuando solo se expande el notch negro
            // por una notificación; nunca se estira la imagen ni se separan los iconos.
            let expanded_state = hov_w.get() || phov_w.get();
            let row_target_w = default_view_target_width(
                bat_w.try_borrow().is_ok_and(|b| b.is_some()),
                net_w.get(),
                has_n,
                med_exp_w.get(),
                expanded_state,
                16,
            );
            let fixed_row_w = (row_target_w.min(total_w - ear * 2) - 16).max(1);
            if row.width_request() != fixed_row_w || row.height_request() != main_h {
                row.set_size_request(fixed_row_w, main_h);
                geometry_changed = true;
            }

            let list_h = if has_n {
                if let Some(h) = anim_list_h {
                    h.max(0)
                } else {
                    let mut vh = 0;
                    if let Some(f) = defn_w.upgrade()
                        && let Ok(fb) = f.try_borrow()
                        && let Some(v) = fb.as_ref()
                    {
                        vh = if let Some((_, th)) = v.hovered_target_size() {
                            th + 18
                        } else {
                            let (_, mh, _, _) = v
                                .widget
                                .measure(gtk4::Orientation::Vertical, (total_w - 24).max(1));
                            mh + 18
                        };
                    }
                    vh
                }
            } else {
                0
            };
            let total_h = (main_h + list_h).clamp(1, 420);

            if win.width() != total_w
                || win.height() != total_h
                || outer_b.width_request() != total_w
                || outer_b.height_request() != total_h
            {
                geometry_changed = true;
            }
            if geometry_changed {
                bg_draw.queue_draw();
            }

            let popup_rev = popup_rev_w.upgrade().and_then(|cell| {
                cell.try_borrow()
                    .ok()
                    .and_then(|b| b.as_ref().and_then(|w| w.upgrade()))
            });
            if let Some(ref rev) = popup_rev {
                if rev.reveals_child() {
                    queue_notch_notification_host_resize(&win, &outer_b, rev, total_w, total_h);
                } else {
                    set_notch_window_size(&win, &outer_b, total_w, total_h);
                }
            } else {
                set_notch_window_size(&win, &outer_b, total_w, total_h);
            }

            if let Some(rt_rc) = rt_w.upgrade()
                && let Ok(rt) = rt_rc.try_borrow()
            {
                let reveal = notch_should_reveal(&rt.context);
                let (_, hit_h) =
                    notch_hover_region_dims(total_w, main_h, reveal, cfg_b.hover_region_height);
                let min_hit_w = if is_compact_mon { 260 } else { 270 };
                let hit_w = total_w.min(max_notch_w).max(min_hit_w);
                if rt.hover_hitbox.width_request() != hit_w
                    || rt.hover_hitbox.height_request() != hit_h
                {
                    rt.hover_hitbox.set_size_request(hit_w, hit_h);
                }
            }
        })
    };

    let retarget_default_width: Rc<dyn Fn()> = {
        let cfg_w = Rc::downgrade(config);
        let bat_w = Rc::clone(default_view_bat_state);
        let net_w = Rc::clone(default_view_net_connected);
        let notifs_w = Rc::clone(default_view_has_notifs);
        let med_exp_w = Rc::clone(default_view_media_expanded);
        let hov_w = Rc::clone(hover_state);
        let phov_w = Rc::clone(parent_hovered);
        let anim_w = Rc::clone(default_w_anim);
        let anim_h = Rc::clone(&default_h_anim);
        let tick_w = Rc::clone(default_w_tick_active);
        let defn_w = Rc::downgrade(default_notification_view);
        let rt_w = Rc::downgrade(runtime);
        let row_w = top_row.downgrade();
        let apply_geo = Rc::clone(&apply_default_view_geometry);
        Rc::new(move || {
            let (Some(cfg_rc), Some(row)) = (cfg_w.upgrade(), row_w.upgrade()) else {
                return;
            };
            let Ok(cfg_b) = cfg_rc.try_borrow() else {
                return;
            };
            let expanded_state = hov_w.get() || phov_w.get();
            let ear = match NotchTheme::from_str_cfg(&cfg_b.theme) {
                NotchTheme::Default => notch_corner_size(cfg_b.roundness),
                NotchTheme::Island => 0,
            };
            let base_target_w = default_view_target_width(
                bat_w.try_borrow().is_ok_and(|b| b.is_some()),
                net_w.get(),
                notifs_w.get(),
                med_exp_w.get(),
                expanded_state,
                16,
            ) + ear * 2;
            let has_n = rt_w
                .upgrade()
                .and_then(|r| {
                    r.try_borrow()
                        .ok()
                        .map(|b| b.context.has_active_notifications)
                })
                .unwrap_or(false);

            let (notif_target_w, notif_target_h) = if has_n {
                if let Some(f) = defn_w.upgrade()
                    && let Ok(fb) = f.try_borrow()
                    && let Some(v) = fb.as_ref()
                {
                    if let Some((nw, nh)) = v.hovered_target_size() {
                        (nw + 24 + ear * 2, nh + 18)
                    } else {
                        // Estado base (sin hover): el notch conserva exactamente su ancho base,
                        // ninguna expansión hasta que el usuario haga hover.
                        let (_, mh, _, _) = v
                            .widget
                            .measure(gtk4::Orientation::Vertical, (base_target_w - 24).max(1));
                        (base_target_w, (mh + 18).max(NOTIF_COMPACT_H + 18))
                    }
                } else {
                    (base_target_w, 0)
                }
            } else {
                (base_target_w, 0)
            };

            let target_w = base_target_w.max(notif_target_w).clamp(1, max_notch_w);
            let target_h = notif_target_h.clamp(0, 320);

            let opening = target_w
                > anim_w
                    .try_borrow()
                    .map_or(target_w, |a| a.current.round() as i32)
                || target_h
                    > anim_h
                        .try_borrow()
                        .map_or(target_h, |a| a.current.round() as i32);
            let base_dur = if opening {
                NOTIF_EXPAND_OPEN_MS
            } else {
                NOTIF_EXPAND_CLOSE_MS
            };
            let dur = if Motion::load().duration_ms == 0 {
                0
            } else {
                base_dur
            };
            let now_us = row
                .frame_clock()
                .map_or_else(glib::monotonic_time, |fc| fc.frame_time());
            let needs_w = anim_w
                .try_borrow_mut()
                .is_ok_and(|mut a| a.set_target(f64::from(target_w), dur, now_us));
            let needs_h = anim_h
                .try_borrow_mut()
                .is_ok_and(|mut a| a.set_target(f64::from(target_h), dur, now_us));
            if !needs_w && !needs_h {
                let cur_w = anim_w
                    .try_borrow()
                    .map_or(target_w, |a| a.current.round() as i32);
                let cur_h = anim_h
                    .try_borrow()
                    .map_or(target_h, |a| a.current.round() as i32);
                apply_geo(cur_w, Some(cur_h));
            } else if !tick_w.replace(true) {
                let anim_tw = Rc::downgrade(&anim_w);
                let anim_th = Rc::downgrade(&anim_h);
                let tick_t = Rc::downgrade(&tick_w);
                let apply_t = Rc::clone(&apply_geo);
                row.add_tick_callback(move |_, clock| {
                    let (Some(aw_rc), Some(ah_rc), Some(t_rc)) =
                        (anim_tw.upgrade(), anim_th.upgrade(), tick_t.upgrade())
                    else {
                        return glib::ControlFlow::Break;
                    };
                    let now = clock.frame_time();
                    let w_running = aw_rc.try_borrow_mut().is_ok_and(|mut a| a.advance(now));
                    let h_running = ah_rc.try_borrow_mut().is_ok_and(|mut a| a.advance(now));
                    let cur_w = aw_rc.try_borrow().map_or(1, |a| a.current.round() as i32);
                    let cur_h = ah_rc.try_borrow().map_or(0, |a| a.current.round() as i32);
                    apply_t(cur_w, Some(cur_h));
                    if w_running || h_running {
                        glib::ControlFlow::Continue
                    } else {
                        t_rc.set(false);
                        glib::ControlFlow::Break
                    }
                });
            }
        })
    };

    let sync_media_hover_timer: Rc<dyn Fn()> = {
        let cfg_w = Rc::downgrade(config);
        let hov_w = Rc::downgrade(hover_state);
        let phov_w = Rc::downgrade(parent_hovered);
        let player_w = Rc::downgrade(default_view_has_player);
        let notifs_w = Rc::downgrade(default_view_has_notifs);
        let med_exp_w = Rc::downgrade(default_view_media_expanded);
        let timer_w = Rc::downgrade(media_hover_timer);
        let retarget_w = Rc::downgrade(&retarget_default_width);
        let pill_w = Rc::downgrade(pill_sync);
        Rc::new(move || {
            let (
                Some(cfg_rc),
                Some(hov_rc),
                Some(phov_rc),
                Some(player_rc),
                Some(notifs_rc),
                Some(med_exp_rc),
                Some(timer_rc),
            ) = (
                cfg_w.upgrade(),
                hov_w.upgrade(),
                phov_w.upgrade(),
                player_w.upgrade(),
                notifs_w.upgrade(),
                med_exp_w.upgrade(),
                timer_w.upgrade(),
            )
            else {
                return;
            };
            // Hover state changed: swap pill title <-> transport controls.
            if let Some(cell) = pill_w.upgrade()
                && let Some(f) = cell.borrow().as_ref()
            {
                f();
            }
            let expanded = hov_rc.get() || phov_rc.get();
            let has_player = player_rc.get();
            if !expanded || !has_player {
                med_exp_rc.set(false);
                if let Some(id) = timer_rc.borrow_mut().take() {
                    crate::shell::animation::safe_remove_source(id);
                }
                if let Some(retarget) = retarget_w.upgrade() {
                    retarget();
                }
                return;
            }
            let should_run = default_view_should_start_media_hover_timer(
                expanded,
                has_player,
                notifs_rc.get(),
                med_exp_rc.get(),
                cfg_rc.borrow().disable_hover_expansion,
            );
            if should_run {
                if timer_rc.borrow().is_none() {
                    let med_cb = Rc::downgrade(&med_exp_rc);
                    let t_cb = Rc::downgrade(&timer_rc);
                    let ret_cb = retarget_w.clone();
                    let id = glib::timeout_add_local_once(Duration::from_millis(1000), move || {
                        if let Some(t) = t_cb.upgrade() {
                            *t.borrow_mut() = None;
                        }
                        if let Some(m) = med_cb.upgrade() {
                            m.set(true);
                        }
                        if let Some(retarget) = ret_cb.upgrade() {
                            retarget();
                        }
                    });
                    *timer_rc.borrow_mut() = Some(id);
                }
            } else if let Some(id) = timer_rc.borrow_mut().take() {
                crate::shell::animation::safe_remove_source(id);
            }
        })
    };

    {
        let hov_r = Rc::downgrade(hover_state);
        let phov_r = Rc::downgrade(parent_hovered);
        let med_r = Rc::downgrade(default_view_media_expanded);
        let timer_r = Rc::downgrade(media_hover_timer);
        let sync_r = Rc::downgrade(&sync_media_hover_timer);
        let ret_r = Rc::downgrade(&retarget_default_width);
        *reset_hover_on_window_cb.borrow_mut() = Some(Rc::new(move || {
            if let Some(h) = hov_r.upgrade() {
                h.set(false);
            }
            if let Some(ph) = phov_r.upgrade() {
                ph.set(false);
            }
            if let Some(m) = med_r.upgrade() {
                m.set(false);
            }
            if let Some(t) = timer_r.upgrade()
                && let Some(id) = t.borrow_mut().take()
            {
                crate::shell::animation::safe_remove_source(id);
            }
            if let Some(s) = sync_r.upgrade() {
                s();
            }
            if let Some(r) = ret_r.upgrade() {
                r();
            }
        }));
    }

    GeometryFns {
        retarget_default_width,
        sync_media_hover_timer,
    }
}
