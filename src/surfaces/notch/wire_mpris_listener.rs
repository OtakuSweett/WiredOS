//! Listener reactivo MPRIS con WeakRefs (transporte, artwork e indicador de pill).
use super::*;

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub(super) fn wire_mpris_listener(
    active_window_title: &Rc<RefCell<String>>,
    default_view_has_player: &Rc<Cell<bool>>,
    show_mpris_view: &Rc<Cell<bool>>,
    monitor_focused: &Rc<Cell<bool>>,
    mpris_art_cache: &Rc<RefCell<Option<(String, Pixbuf, Pixbuf)>>>,
    wp_area: &DrawingArea,
    title_label: &Label,
    ctl_state: &Rc<RefCell<DefaultViewPlayerCtl>>,
    ctl_artwork: &DrawingArea,
    ctl_prev: &DrawingArea,
    ctl_slider: &PositionSlider,
    ctl_next: &DrawingArea,
    ctl_mode_glyph: &Rc<RefCell<Option<&'static str>>>,
    ctl_mode: &DrawingArea,
    ctl_player_glyph: &Rc<RefCell<Option<&'static str>>>,
    ctl_player_icon: &DrawingArea,
    media_revealer: &Revealer,
    prev_btn: &Button,
    play_btn: &Button,
    next_btn: &Button,
    media_meta: &Label,
    pill_sync: &PillSync,
    sync_media_hover_timer: &Rc<dyn Fn()>,
    sync_slider_refresh: &Rc<dyn Fn()>,
) {
    // Reactive MPRIS listener using WeakRefs
    let mut track_changes = MprisService::subscribe();
    let rev_w = media_revealer.downgrade();
    let title_w = title_label.downgrade();
    let meta_w = media_meta.downgrade();
    let play_poll_w = play_btn.downgrade();
    let prev_w = prev_btn.downgrade();
    let next_w = next_btn.downgrade();
    let active_title_w = Rc::downgrade(active_window_title);
    let has_player_w = Rc::downgrade(default_view_has_player);
    let sync_timer_mpris = Rc::downgrade(sync_media_hover_timer);
    let sync_slider_w = Rc::downgrade(sync_slider_refresh);
    let ctl_state_w = Rc::downgrade(ctl_state);
    let ctl_artwork_w = ctl_artwork.downgrade();
    let ctl_prev_w = ctl_prev.downgrade();
    let ctl_next_w = ctl_next.downgrade();
    let ctl_mode_w = ctl_mode.downgrade();
    let ctl_player_w = ctl_player_icon.downgrade();
    let ctl_slider_loop = ctl_slider.clone();
    let ctl_mode_glyph_w = Rc::clone(ctl_mode_glyph);
    let ctl_player_glyph_w = Rc::clone(ctl_player_glyph);
    let pill_cell_w = Rc::downgrade(pill_sync);
    let art_cache_mpris = Rc::downgrade(mpris_art_cache);
    let wp_mpris = wp_area.downgrade();
    let show_mpris_mpris = Rc::downgrade(show_mpris_view);
    let mon_f_mpris = Rc::downgrade(monitor_focused);
    let mut last_mpris_bus = String::new();
    let mut show_changes = MprisService::subscribe_show_mpris();
    let mut wallpaper_changes = crate::surfaces::wallpaper::subscribe_wallpaper_changed();
    let mut last_wp_gen = *wallpaper_changes.borrow();
    glib::MainContext::default().spawn_local(async move {
        loop {
            let cur_wp_gen = *wallpaper_changes.borrow_and_update();
            let wp_changed = cur_wp_gen != last_wp_gen;
            if wp_changed {
                last_wp_gen = cur_wp_gen;
                if let Some(wp) = wp_mpris.upgrade() {
                    wp.queue_draw();
                }
            }
            let track = track_changes.borrow_and_update().clone();
            let shared_show = *show_changes.borrow_and_update();
            if let Some(sm) = show_mpris_mpris.upgrade() {
                sm.set(shared_show);
            }
            if track.dbus_name != last_mpris_bus {
                let was_empty = last_mpris_bus.is_empty();
                last_mpris_bus = track.dbus_name.clone();
                if was_empty && !track.dbus_name.is_empty() && !shared_show {
                    MprisService::set_show_mpris(true);
                    if let Some(sm) = show_mpris_mpris.upgrade() {
                        sm.set(true);
                    }
                }
            }
            let (
                Some(rev_poll),
                Some(title_poll),
                Some(meta_poll),
                Some(play_poll),
                Some(previous_poll),
                Some(next_poll),
                Some(active_title_poll),
            ) = (
                rev_w.upgrade(),
                title_w.upgrade(),
                meta_w.upgrade(),
                play_poll_w.upgrade(),
                prev_w.upgrade(),
                next_w.upgrade(),
                active_title_w.upgrade(),
            )
            else {
                break;
            };
            if let Some(hp_rc) = has_player_w.upgrade() {
                let now_has_player = !track.dbus_name.is_empty();
                if hp_rc.replace(now_has_player) != now_has_player
                    && let Some(sync_fn) = sync_timer_mpris.upgrade()
                {
                    sync_fn();
                }
            }
            // Keep the in-pill transport row in sync with player state
            if let Some(st_rc) = ctl_state_w.upgrade() {
                if let Ok(mut st) = st_rc.try_borrow_mut() {
                    st.is_playing = track.is_playing;
                    st.can_pause = track.can_pause;
                    st.can_prev = track.can_go_previous;
                    st.can_next = track.can_go_next;
                    st.can_seek = track.can_seek;
                    st.shuffle = track.shuffle;
                    st.shuffle_supported = track.shuffle_supported;
                    st.loop_supported = track.loop_supported;
                    st.loop_status = track.loop_status.clone();
                    st.position_us = track.position_us;
                    st.duration_us = track.duration_us;
                    st.dbus_name = track.dbus_name.clone();
                    st.identity = track.identity.clone();
                }
                if let Ok(mut mg) = ctl_mode_glyph_w.try_borrow_mut() {
                    *mg = Some(crate::surfaces::lockscreen::lock_player_mode_icon(
                        track.shuffle,
                        &track.loop_status,
                    ));
                }
                if let Ok(mut pg) = ctl_player_glyph_w.try_borrow_mut() {
                    *pg = Some(crate::surfaces::lockscreen::lock_player_icon(
                        &track.dbus_name,
                        &track.desktop_entry,
                        &track.identity,
                        false,
                    ));
                }
                let mode_dim = !(track.shuffle_supported || track.loop_supported)
                    || (!track.shuffle
                        && track.loop_status != "Track"
                        && track.loop_status != "Playlist");
                if let (Some(a), Some(p), Some(n), Some(m), Some(pi), Some(sl)) = (
                    ctl_artwork_w.upgrade(),
                    ctl_prev_w.upgrade(),
                    ctl_next_w.upgrade(),
                    ctl_mode_w.upgrade(),
                    ctl_player_w.upgrade(),
                    Some(ctl_slider_loop.clone()),
                ) {
                    p.set_visible(track.can_go_previous);
                    m.set_opacity(if mode_dim { 0.3 } else { 1.0 });
                    a.queue_draw();
                    p.queue_draw();
                    n.queue_draw();
                    m.queue_draw();
                    pi.queue_draw();
                    sl.update_player(
                        !track.dbus_name.is_empty(),
                        track.is_playing,
                        track.can_seek,
                        track.position_us as f64 / 1e6,
                        track.duration_us as f64 / 1e6,
                    );
                }
            }
            if let Some(cell) = pill_cell_w.upgrade()
                && let Some(f) = cell.borrow().as_ref()
            {
                f();
            }
            if let Some(cache_rc) = art_cache_mpris.upgrade() {
                let art_url = track.artwork_url.trim().to_string();
                let cache_key = crate::surfaces::dashboard::artwork_cache_key(&art_url);
                let changed = cache_rc
                    .borrow()
                    .as_ref()
                    .map(|(k, _, _)| k.as_str() != cache_key.as_str())
                    .unwrap_or(!cache_key.is_empty());
                if changed {
                    if cache_key.is_empty() {
                        if let Ok(mut cg) = cache_rc.try_borrow_mut() {
                            *cg = None;
                        }
                        if let Some(wp) = wp_mpris.upgrade() {
                            wp.queue_draw();
                        }
                        if let Some(ca) = ctl_artwork_w.upgrade() {
                            ca.queue_draw();
                        }
                    } else {
                        // Record the expected key immediately so in-flight
                        // fetches for a previous player cannot overwrite it.
                        if let Ok(mut cg) = cache_rc.try_borrow_mut() {
                            let prev_pbs = cg.as_ref().map(|(_, s, b)| (s.clone(), b.clone()));
                            if let Some((s, b)) = prev_pbs {
                                *cg = Some((cache_key.clone(), s, b));
                            }
                        }
                        let cache_w = Rc::downgrade(&cache_rc);
                        let wp_w = wp_mpris.clone();
                        let ca_w = ctl_artwork_w.clone();
                        let expected_url = art_url.clone();
                        let expected_key = cache_key.clone();
                        let expected_bus = track.dbus_name.clone();
                        glib::MainContext::default().spawn_local(async move {
                            let pb_opt =
                                crate::surfaces::dashboard::load_mpris_artwork(&expected_url, 128)
                                    .await
                                    .and_then(|sharp| {
                                        crate::surfaces::dashboard::blur_mpris_background(&sharp)
                                            .map(|blurred| (sharp, blurred))
                                    });
                            if let (Some((sharp, blurred)), Some(c_rc)) =
                                (pb_opt, cache_w.upgrade())
                            {
                                let current_key = c_rc
                                    .try_borrow()
                                    .ok()
                                    .and_then(|g| g.as_ref().map(|(k, _, _)| k.clone()));
                                // Accept only if no newer player/track cleared or replaced the key.
                                let still_valid = current_key.is_none()
                                    || current_key.as_deref() == Some(expected_key.as_str());
                                if !still_valid {
                                    return;
                                }
                                // Re-verify against the live active player AND artwork URL in case
                                // a fast switch replaced or cleared either before this resumed.
                                let live_track = MprisService::get_current_track();
                                let live_key = crate::surfaces::dashboard::artwork_cache_key(
                                    live_track.artwork_url.trim(),
                                );
                                if live_track.dbus_name != expected_bus || live_key != expected_key
                                {
                                    return;
                                }
                                if let Ok(mut cg) = c_rc.try_borrow_mut() {
                                    *cg = Some((expected_key, sharp, blurred));
                                }
                                if let Some(wp) = wp_w.upgrade() {
                                    wp.queue_draw();
                                }
                                if let Some(ca) = ca_w.upgrade() {
                                    ca.queue_draw();
                                }
                            }
                        });
                    }
                }
            }
            previous_poll.set_sensitive(track.can_go_previous);
            play_poll.set_sensitive(track.can_toggle_playing);
            next_poll.set_sensitive(track.can_go_next);
            let show_mpris = show_mpris_mpris.upgrade().is_none_or(|c| c.get())
                && (!crate::shell::config::WiredConfig::notch_mpris_per_monitor()
                    || mon_f_mpris.upgrade().is_none_or(|c| c.get()));
            let title = if track.title.is_empty() || !show_mpris {
                if rev_poll.reveals_child() && show_mpris && track.title.is_empty() {
                    "No media playing".to_string()
                } else {
                    let focused = active_title_poll.borrow().clone();
                    if focused.is_empty() {
                        "wiredos".to_string()
                    } else {
                        focused
                    }
                }
            } else if track.artist.is_empty() {
                track.title.clone()
            } else {
                format!("{} - {}", track.artist, track.title)
            };
            if !title.is_empty() && title_poll.text().as_str() != title {
                title_poll.set_text(&title);
            }
            if meta_poll.text().as_str() != track.artist {
                meta_poll.set_text(&track.artist);
            }
            let play = if track.is_playing {
                icons::PAUSE
            } else {
                icons::PLAY
            };
            if play_poll.label().as_deref() != Some(play) {
                play_poll.set_label(play);
            }
            if let Some(cb) = sync_slider_w.upgrade() {
                cb();
            }
            tokio::select! {
                r = track_changes.changed() => {
                    if r.is_err() { break; }
                }
                r = show_changes.changed() => {
                    if r.is_err() { break; }
                }
                r = wallpaper_changes.changed() => {
                    if r.is_err() { break; }
                }
            }
        }
    });
}
