//! Reproductor del lockscreen: cableado MPRIS (botones, slider de
//! posición, menú de jugadores) y aplicación de tracks.

use super::*;

impl LockScreenSurface {
    pub(super) fn wire_lock_player(state: &Rc<LockState>) {
        {
            let st_weak = Rc::downgrade(state);
            state.player.bg_area.set_draw_func(move |_, cr, w, h| {
                let Some(st) = st_weak.upgrade() else {
                    return;
                };
                draw_lock_player_bg(cr, f64::from(w), f64::from(h), &st);
            });
        }

        {
            let st_weak = Rc::downgrade(state);
            state.player.cover_area.set_draw_func(move |_, cr, w, h| {
                let Some(st) = st_weak.upgrade() else {
                    return;
                };
                draw_lock_player_cover(cr, f64::from(w), f64::from(h), &st);
            });

            let hover = EventControllerMotion::new();
            let st_e = Rc::downgrade(state);
            hover.connect_enter(move |_, _, _| {
                if let Some(st) = st_e.upgrade() {
                    st.player.cover_hovered.set(true);
                    st.player.cover_area.queue_draw();
                }
            });
            let st_l = Rc::downgrade(state);
            hover.connect_leave(move |_| {
                if let Some(st) = st_l.upgrade() {
                    st.player.cover_hovered.set(false);
                    st.player.cover_area.queue_draw();
                }
            });
            state.player.cover_area.add_controller(hover);

            let click = GestureClick::new();
            click.set_button(gdk::BUTTON_PRIMARY);
            click.connect_released(move |_, _, _, _| {
                MprisService::play_pause();
            });
            state.player.cover_area.add_controller(click);
        }

        {
            let st_weak = Rc::downgrade(state);
            state.player.slider_area.set_draw_func(move |_, cr, w, h| {
                let Some(st) = st_weak.upgrade() else {
                    return;
                };
                let pal = st.palette.borrow();
                let wf = f64::from(w);
                let hf = f64::from(h);
                let ty = (hf - 4.0) / 2.0;
                let (br, bg, bb) = parse_hex_rgb(&pal.surface_bright);
                cr.set_source_rgba(br, bg, bb, 1.0);
                rounded_rect(cr, 0.0, ty, wf, 4.0, 2.0);
                let _ = cr.fill();

                let tr = st.player.track.borrow();
                let ratio = lock_player_slider_ratio(
                    st.player.is_dragging.get(),
                    st.player.drag_ratio.get(),
                    tr.position_us,
                    tr.duration_us,
                );
                let fill_w = (wf * ratio).max(0.0);
                if fill_w > 0.5 {
                    let (pr, pg, pb) = parse_hex_rgb(&pal.primary);
                    cr.set_source_rgba(pr, pg, pb, 1.0);
                    rounded_rect(cr, 0.0, ty, fill_w, 4.0, 2.0);
                    let _ = cr.fill();
                }
            });

            let drag_start_x = Rc::new(Cell::new(0.0_f64));
            let drag = GestureDrag::new();
            {
                let st_weak = Rc::downgrade(state);
                let start_x = Rc::downgrade(&drag_start_x);
                drag.connect_drag_begin(move |gesture, x, _| {
                    let (Some(st), Some(sx)) = (st_weak.upgrade(), start_x.upgrade()) else {
                        return;
                    };
                    if !st.player.track.borrow().can_seek {
                        return;
                    }
                    sx.set(x);
                    let w = f64::from(gesture.widget().map_or(1, |w| w.width()).max(1));
                    st.player.is_dragging.set(true);
                    st.player.drag_ratio.set((x / w).clamp(0.0, 1.0));
                    st.player.slider_area.queue_draw();
                });
            }
            {
                let st_weak = Rc::downgrade(state);
                let start_x = Rc::downgrade(&drag_start_x);
                drag.connect_drag_update(move |gesture, dx, _| {
                    let (Some(st), Some(sx)) = (st_weak.upgrade(), start_x.upgrade()) else {
                        return;
                    };
                    if !st.player.is_dragging.get() {
                        return;
                    }
                    let w = f64::from(gesture.widget().map_or(1, |w| w.width()).max(1));
                    st.player
                        .drag_ratio
                        .set(((sx.get() + dx) / w).clamp(0.0, 1.0));
                    st.player.slider_area.queue_draw();
                });
            }
            {
                let st_weak = Rc::downgrade(state);
                drag.connect_drag_end(move |_, _, _| {
                    let Some(st) = st_weak.upgrade() else {
                        return;
                    };
                    if !st.player.is_dragging.get() {
                        return;
                    }
                    let dur = st.player.track.borrow().duration_us;
                    let ratio = st.player.drag_ratio.get();
                    st.player.is_dragging.set(false);
                    if dur > 0 {
                        let target = (ratio * dur as f64).round() as i64;
                        MprisService::seek(target);
                    }
                    st.player.slider_area.queue_draw();
                });
            }
            state.player.slider_area.add_controller(drag);
        }

        // Control buttons
        state
            .player
            .prev_btn
            .connect_clicked(|_| MprisService::previous());
        state
            .player
            .next_btn
            .connect_clicked(|_| MprisService::next());
        state
            .player
            .mode_btn
            .connect_clicked(|_| MprisService::cycle_mode());

        // Player switcher: Left click cyclePlayer(1); Right click / 1000ms hold opens menu
        {
            let st_weak = Rc::downgrade(state);
            state.player.player_btn.connect_clicked(move |_| {
                if let Some(st) = st_weak.upgrade() {
                    if st.player.suppress_next_click.replace(false) {
                        return;
                    }
                    MprisService::cycle_player(1);
                }
            });

            let press = GestureClick::new();
            press.set_button(0);
            {
                let st_weak = Rc::downgrade(state);
                press.connect_pressed(move |g, _, _, _| {
                    let Some(st) = st_weak.upgrade() else {
                        return;
                    };
                    if g.current_button() == gdk::BUTTON_PRIMARY {
                        if let Some(id) = st.player.hold_timer.borrow_mut().take() {
                            crate::shell::animation::safe_remove_source(id);
                        }
                        let st_t = Rc::downgrade(&st);
                        let id =
                            glib::timeout_add_local_once(Duration::from_millis(1000), move || {
                                if let Some(st) = st_t.upgrade() {
                                    *st.player.hold_timer.borrow_mut() = None;
                                    st.player.suppress_next_click.set(true);
                                    Self::open_players_menu(&st);
                                }
                            });
                        *st.player.hold_timer.borrow_mut() = Some(id);
                    }
                });
            }
            {
                let st_weak = Rc::downgrade(state);
                press.connect_released(move |g, _, _, _| {
                    let Some(st) = st_weak.upgrade() else {
                        return;
                    };
                    if let Some(id) = st.player.hold_timer.borrow_mut().take() {
                        crate::shell::animation::safe_remove_source(id);
                    }
                    if g.current_button() == gdk::BUTTON_SECONDARY {
                        Self::open_players_menu(&st);
                    }
                });
            }
            state.player.player_btn.add_controller(press);
        }

        // Reactive MPRIS subscription + 1000ms playback progress tick ONLY while lockscreen is visible (0 Hz when unlocked)
        let track_rx = Rc::new(RefCell::new(MprisService::subscribe()));
        let players_rx = Rc::new(RefCell::new(MprisService::subscribe_players()));
        {
            let st_weak = Rc::downgrade(state);
            let watch_timer: Rc<RefCell<Option<glib::SourceId>>> = Rc::new(RefCell::new(None));
            let tick_timer: Rc<RefCell<Option<glib::SourceId>>> = Rc::new(RefCell::new(None));
            state.window.connect_visible_notify(move |win| {
                if !win.is_visible() {
                    if let Ok(mut s) = watch_timer.try_borrow_mut()
                        && let Some(id) = s.take()
                    {
                        crate::shell::animation::safe_remove_source(id);
                    }
                    if let Ok(mut s) = tick_timer.try_borrow_mut()
                        && let Some(id) = s.take()
                    {
                        crate::shell::animation::safe_remove_source(id);
                    }
                    return;
                }
                if watch_timer.try_borrow().is_ok_and(|s| s.is_some()) {
                    return;
                }
                if let Some(st) = st_weak.upgrade() {
                    let track = track_rx.borrow_mut().borrow_and_update().clone();
                    Self::apply_mpris_track(&st, track);
                    *st.player.players.borrow_mut() =
                        players_rx.borrow_mut().borrow_and_update().clone();
                }
                let st_w1 = st_weak.clone();
                let t_rx = Rc::clone(&track_rx);
                let p_rx = Rc::clone(&players_rx);
                let watch_clear = Rc::clone(&watch_timer);
                let id1 = glib::timeout_add_local(Duration::from_millis(120), move || {
                    let Some(st) = st_w1.upgrade() else {
                        if let Ok(mut s) = watch_clear.try_borrow_mut() {
                            *s = None;
                        }
                        return glib::ControlFlow::Break;
                    };
                    if !st.window.is_visible() {
                        if let Ok(mut s) = watch_clear.try_borrow_mut() {
                            *s = None;
                        }
                        return glib::ControlFlow::Break;
                    }
                    if t_rx.borrow().has_changed().unwrap_or(false) {
                        let track = t_rx.borrow_mut().borrow_and_update().clone();
                        Self::apply_mpris_track(&st, track);
                    }
                    if p_rx.borrow().has_changed().unwrap_or(false) {
                        *st.player.players.borrow_mut() =
                            p_rx.borrow_mut().borrow_and_update().clone();
                    }
                    glib::ControlFlow::Continue
                });
                if let Ok(mut s) = watch_timer.try_borrow_mut() {
                    *s = Some(id1);
                }
                let st_w2 = st_weak.clone();
                let tick_clear = Rc::clone(&tick_timer);
                let id2 = glib::timeout_add_local(Duration::from_secs(1), move || {
                    let Some(st) = st_w2.upgrade() else {
                        if let Ok(mut s) = tick_clear.try_borrow_mut() {
                            *s = None;
                        }
                        return glib::ControlFlow::Break;
                    };
                    if !st.window.is_visible() {
                        if let Ok(mut s) = tick_clear.try_borrow_mut() {
                            *s = None;
                        }
                        return glib::ControlFlow::Break;
                    }
                    let live = MprisService::get_current_track();
                    let active_bus = st.player.track.borrow().dbus_name.clone();
                    if !active_bus.is_empty() && live.dbus_name == active_bus && live.is_playing {
                        *st.player.track.borrow_mut() = live;
                        st.player.slider_area.queue_draw();
                    }
                    glib::ControlFlow::Continue
                });
                if let Ok(mut s) = tick_timer.try_borrow_mut() {
                    *s = Some(id2);
                }
            });
        }
    }

    pub(super) fn apply_mpris_track(state: &Rc<LockState>, track: MprisTrack) {
        let active = !track.dbus_name.is_empty();
        state.player.overlay.set_visible(active);

        let title = lock_player_title(&track.title);
        state.player.title_lbl.set_text(&title);
        state.player.artist_lbl.set_text(&track.artist);
        state
            .player
            .artist_lbl
            .set_visible(!track.artist.is_empty());

        if track.can_go_previous {
            state.player.prev_btn.remove_css_class("dim");
        } else {
            state.player.prev_btn.add_css_class("dim");
        }
        if track.can_go_next {
            state.player.next_btn.remove_css_class("dim");
        } else {
            state.player.next_btn.add_css_class("dim");
        }

        state
            .player
            .mode_btn
            .set_label(lock_player_mode_icon(track.shuffle, &track.loop_status));
        if lock_player_mode_dim(
            track.shuffle,
            track.shuffle_supported,
            track.loop_supported,
            &track.loop_status,
        ) {
            state.player.mode_btn.add_css_class("dim");
        } else {
            state.player.mode_btn.remove_css_class("dim");
        }

        state.player.player_btn.set_label(lock_player_icon(
            &track.dbus_name,
            "",
            &track.identity,
            false,
        ));
        if active {
            state.player.player_btn.remove_css_class("dim");
        } else {
            state.player.player_btn.add_css_class("dim");
        }

        let new_art = track.artwork_url.clone();
        let new_key = crate::surfaces::dashboard::artwork_cache_key(&new_art);
        *state.player.track.borrow_mut() = track;

        if *state.player.art_url.borrow() != new_key {
            *state.player.art_url.borrow_mut() = new_key.clone();
            if new_key.is_empty() {
                *state.player.art_sharp.borrow_mut() = None;
                *state.player.art_blurred.borrow_mut() = None;
                state.player.bg_area.queue_draw();
                state.player.cover_area.queue_draw();
            } else {
                let st_weak = Rc::downgrade(state);
                let expected = new_art.clone();
                let expected_key = new_key;
                glib::MainContext::default().spawn_local(async move {
                    let loaded = load_mpris_artwork_preserve_aspect(&expected).await;
                    let blurred = loaded
                        .as_ref()
                        .and_then(|pb| box_blur_pixbuf(pb, 128, 8, 2));
                    let Some(st) = st_weak.upgrade() else {
                        return;
                    };
                    if *st.player.art_url.borrow() == expected_key {
                        *st.player.art_sharp.borrow_mut() = loaded;
                        *st.player.art_blurred.borrow_mut() = blurred;
                        st.player.bg_area.queue_draw();
                        st.player.cover_area.queue_draw();
                    }
                });
            }
        } else {
            state.player.cover_area.queue_draw();
        }
        state.player.slider_area.queue_draw();
    }

    fn open_players_menu(state: &Rc<LockState>) {
        let menu_box = &state.player.players_menu_box;
        while let Some(child) = menu_box.first_child() {
            menu_box.remove(&child);
        }
        let players = state.player.players.borrow().clone();
        if players.is_empty() {
            return;
        }
        for pl in players {
            let row = Button::new();
            row.add_css_class("lock-player-menu-row");
            let hb = Box::new(Orientation::Horizontal, 8);
            let icon = Label::new(Some(lock_player_icon(
                &pl.dbus_name,
                "",
                &pl.identity,
                true,
            )));
            icon.add_css_class("lock-media-btn");
            let label_text = if !pl.title.is_empty() {
                pl.title.as_str()
            } else if !pl.identity.is_empty() {
                pl.identity.as_str()
            } else {
                "Unknown Player"
            };
            let lbl = Label::new(Some(label_text));
            lbl.set_ellipsize(gtk4::pango::EllipsizeMode::End);
            lbl.set_single_line_mode(true);
            lbl.set_max_width_chars(24);
            hb.append(&icon);
            hb.append(&lbl);
            row.set_child(Some(&hb));

            let bus = pl.dbus_name.clone();
            let pop_weak = state.player.players_popover.downgrade();
            row.connect_clicked(move |_| {
                MprisService::select_player(bus.clone());
                if let Some(p) = pop_weak.upgrade() {
                    p.popdown();
                }
            });
            menu_box.append(&row);
        }
        state.player.players_popover.popup();
    }
}
