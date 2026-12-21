//! Columna del reproductor (FullPlayer, 216px) del tab 0.
//! `dashboard/mod.rs`.
use super::*;

pub(super) fn build_player_column(
    widgets_tab: &Box,
    palette: &ThemePalette,
    primary_rgb: (f64, f64, f64),
) {
    let roundness = crate::shell::config::WiredConfig::qml_theme_integer("roundness", 16);
    let player_radius = if roundness > 0 {
        f64::from(roundness + 4)
    } else {
        0.0
    };
    // `Config.performance.wavyLine` / `rotateCoverArt` (performance.json).
    let wavy_line_enabled =
        crate::shell::config::WiredConfig::qml_module_bool("performance", "wavyLine", true);
    let rotate_cover_art =
        crate::shell::config::WiredConfig::qml_module_bool("performance", "rotateCoverArt", true);
    let fp_surface_rgb = Rc::new(Cell::new(parse_hex_rgb(&palette.surface)));
    let fp_primary_rgb = Rc::new(Cell::new(primary_rgb));
    let fp_theme_epoch = Rc::new(Cell::new(crate::theme::current_theme_epoch()));

    // Shared FullPlayer state.
    let dragging_seek = Rc::new(Cell::new(false));
    let fp_has_active = Rc::new(Cell::new(false));
    let fp_is_playing = Rc::new(Cell::new(false));
    let fp_rotation = Rc::new(RefCell::new(PlayerRotation {
        angle: 0.0,
        last_ms: glib::monotonic_time() / 1000,
        snap_target: None,
    }));

    // panel background), radius playerRadius. Full-bleed cover art clipped
    // cleanly to `playerRadius` with `overflow: hidden` and no outer border.
    let fp_root = gtk4::Overlay::new();
    fp_root.set_size_request(216, -1);
    fp_root.set_overflow(gtk4::Overflow::Hidden);
    fp_root.set_valign(gtk4::Align::Fill);

    // (`ContentFit::Cover` / `PreserveAspectCrop`) clipped to `player_radius`
    // edge-to-edge without any 4px inset frame or pane border, plus a smooth
    // dark scrim so metadata and controls stay legible on any cover.
    let fp_art = Rc::new(RefCell::new(PlayerArt::default()));
    let fp_bg_area = DrawingArea::new();
    fp_bg_area.set_hexpand(true);
    fp_bg_area.set_vexpand(true);
    {
        let fp_art = Rc::clone(&fp_art);
        let fp_surf = Rc::clone(&fp_surface_rgb);
        fp_bg_area.set_draw_func(move |_, cr, w, h| {
            let wf = f64::from(w);
            let hf = f64::from(h);
            let surf = fp_surf.get();
            let _ = cr.save();
            rounded_rect_path(cr, 0.0, 0.0, wf, hf, player_radius);
            cr.clip();

            let art = fp_art.borrow();
            if art.has_source {
                // Full-bleed proportional cover (`ContentFit::Cover` / `PreserveAspectCrop`)
                // with soft blur + uniform subtle grey translucent scrim for legibility.
                cr.set_source_rgb(surf.0, surf.1, surf.2);
                let _ = cr.paint();
                if let Some(pb) = art.blur.as_ref().or(art.full.as_ref()) {
                    draw_aspect_fill(cr, pb, 0.0, 0.0, wf, hf, 1.0);
                }
                cr.set_source_rgba(0.08, 0.08, 0.11, 0.45);
                let _ = cr.paint();
            } else {
                cr.set_source_rgb(surf.0, surf.1, surf.2);
                let _ = cr.paint();
            }
            let _ = cr.restore();
        });
    }
    fp_root.set_child(Some(&fp_bg_area));

    // (184px), spacing 8.
    let fp_column = Box::new(Orientation::Vertical, 8);
    fp_column.set_size_request(184, -1);
    fp_column.set_halign(gtk4::Align::Center);
    fp_column.set_valign(gtk4::Align::Center);
    fp_root.add_overlay(&fp_column);
    // See `fp_overlay_layer` note: FullPlayer content is centered inside
    // the 216px card and must not propagate its minimum height to the
    // morph window past 430px).
    fp_root.set_measure_overlay(&fp_column, false);

    // −8 / bottomMargin −24 (negative margins — flagged for visual check).
    let disc_area = gtk4::Overlay::new();
    disc_area.set_size_request(180, 180);
    disc_area.set_halign(gtk4::Align::Center);
    disc_area.set_margin_top(-8);
    disc_area.set_margin_bottom(-24);

    // primary, track outline, lineWidth 6, wavy per config (amplitude 3
    // while playing, frequency 24), handleSpacing 20, upper semicircle
    // (180°→360°); enabled only when an active player can seek.
    let seek_cfg = crate::components::CircularSeekBarConfig {
        accent_color: palette.primary.clone(),
        track_color: palette.outline.clone(),
        line_width: 6.0,
        wavy: wavy_line_enabled,
        wave_amplitude: 0.0,
        wave_frequency: 24.0,
        handle_spacing: 20.0,
        start_angle_deg: 180.0,
        span_angle_deg: 180.0,
        enabled: false,
        ..Default::default()
    };
    let seek_bar = Rc::new(crate::components::CircularSeekBar::new(seek_cfg));
    {
        let dragging = Rc::clone(&dragging_seek);
        seek_bar.on_dragging_changed(move |is_dragging| {
            dragging.set(is_dragging);
        });
    }
    {
        let seek = Rc::clone(&seek_bar);
        seek_bar.on_value_edited(move |value| {
            let track = MprisService::get_current_track();
            if track.can_seek && track.duration_us > 0 {
                // optimistic `seek()` state update + the watch loop keep
                // the bar in sync (the 1000ms `isSeeking` unlock window
                // is folded into the drag guard — documented deviation).
                seek.set_value(value);
                MprisService::seek((value * track.duration_us as f64) as i64);
            }
        });
    }
    disc_area.set_child(Some(&seek_bar.area));

    // (discArea−52), circular clip r64, surface base, art aspect-fill
    // (sourceSize 256); placeholder = surface + WavyLine (76.8×20,
    // amp 4, freq 2, phase Date.now()/400, primary) only when there is
    // no artwork source and `Config.performance.wavyLine`. Rotation
    let cover_disc = DrawingArea::new();
    cover_disc.set_size_request(128, 128);
    cover_disc.set_halign(gtk4::Align::Center);
    cover_disc.set_valign(gtk4::Align::Center);
    {
        let fp_art = Rc::clone(&fp_art);
        let fp_rotation = Rc::clone(&fp_rotation);
        let fp_surf = Rc::clone(&fp_surface_rgb);
        let fp_prim = Rc::clone(&fp_primary_rgb);
        cover_disc.set_draw_func(move |_, cr, w, h| {
            let wf = f64::from(w);
            let hf = f64::from(h);
            let cx = wf / 2.0;
            let cy = hf / 2.0;
            let surf = fp_surf.get();
            let angle = fp_rotation.borrow().angle;
            if angle != 0.0 {
                cr.translate(cx, cy);
                cr.rotate(angle.to_radians());
                cr.translate(-cx, -cy);
            }
            let _ = cr.save();
            cr.arc(cx, cy, cx.min(cy), 0.0, TAU);
            cr.clip();
            cr.set_source_rgb(surf.0, surf.1, surf.2);
            let _ = cr.paint();
            let art = fp_art.borrow();
            if art.has_source {
                if let Some(pb) = art.cover.as_ref() {
                    draw_aspect_fill(cr, pb, 0.0, 0.0, wf, hf, 1.0);
                }
            } else if wavy_line_enabled {
                let now_ms = glib::monotonic_time() / 1000;
                draw_player_placeholder_wave(cr, cx, cy, now_ms as f64 / 400.0, fp_prim.get());
            }
            let _ = cr.restore();
        });
    }
    disc_area.add_overlay(&cover_disc);
    disc_area.set_measure_overlay(&cover_disc, true);
    fp_column.append(&disc_area);

    // Cover-disc ticker (16ms): runs ONLY while `cover_disc` is mapped
    // (0 Hz when dashboard is closed/hidden). Advances continuous rotation
    // (360°/8000ms while playing) or the snap glide, and repaints while
    // the placeholder wave animates (phase is wall-clock driven, so the
    // draw func recomputes it each frame).
    {
        let timer_id: Rc<RefCell<Option<glib::SourceId>>> = Rc::new(RefCell::new(None));
        let timer_map = Rc::clone(&timer_id);
        let area_map = cover_disc.downgrade();
        let fp_rot_map = Rc::clone(&fp_rotation);
        let fp_play_map = Rc::clone(&fp_is_playing);
        let fp_art_map = Rc::clone(&fp_art);
        cover_disc.connect_map(move |_| {
            if timer_map.borrow().is_some() {
                return;
            }
            fp_rot_map.borrow_mut().last_ms = glib::monotonic_time() / 1000;
            let area_w = area_map.clone();
            let fp_rotation = Rc::clone(&fp_rot_map);
            let fp_is_playing = Rc::clone(&fp_play_map);
            let fp_art = Rc::clone(&fp_art_map);
            let timer_clear = Rc::clone(&timer_map);
            let id = glib::timeout_add_local(Duration::from_millis(16), move || {
                let Some(area) = area_w.upgrade() else {
                    *timer_clear.borrow_mut() = None;
                    return glib::ControlFlow::Break;
                };
                if !area.is_mapped() {
                    *timer_clear.borrow_mut() = None;
                    return glib::ControlFlow::Break;
                }
                let now_ms = glib::monotonic_time() / 1000;
                let dt_ms = {
                    let mut rot = fp_rotation.borrow_mut();
                    let dt = (now_ms - rot.last_ms).max(0) as f64;
                    rot.last_ms = now_ms;
                    dt
                };
                let mut rotation_redraw = false;
                {
                    let mut rot = fp_rotation.borrow_mut();
                    if let Some(target) = rot.snap_target {
                        let diff = target - rot.angle;
                        if diff.abs() < 0.25 {
                            rot.angle = target;
                            rot.snap_target = None;
                        } else {
                            // epsilon 0.25) approximated with an exponential
                            // glide (documented deviation).
                            rot.angle += diff * 0.18;
                        }
                        rotation_redraw = true;
                    } else if fp_is_playing.get() && rotate_cover_art {
                        rot.angle = (rot.angle + 360.0 * dt_ms / 8000.0) % 360.0;
                        rotation_redraw = true;
                    }
                }
                let wave_showing = !fp_art.borrow().has_source && wavy_line_enabled;
                if rotation_redraw || wave_showing {
                    area.queue_draw();
                }
                glib::ControlFlow::Continue
            });
            *timer_map.borrow_mut() = Some(id);
        });
        let timer_unmap = Rc::clone(&timer_id);
        cover_disc.connect_unmap(move |_| {
            if let Some(id) = timer_unmap.borrow_mut().take() {
                crate::shell::animation::safe_remove_source(id);
            }
        });
        let timer_destroy = Rc::clone(&timer_id);
        cover_disc.connect_destroy(move |_| {
            if let Some(id) = timer_destroy.borrow_mut().take() {
                crate::shell::animation::safe_remove_source(id);
            }
        });
    }

    // Title: fontSize+2 Bold; album/artist: fontSize, opacity 0.7. Each
    // label hides when its text is empty (`visible: text !== ""`).
    let fp_meta = Box::new(Orientation::Vertical, 2);
    fp_meta.set_halign(gtk4::Align::Fill);
    let title_lbl = Label::new(Some(&crate::shell::i18n::t("player.nothing_playing")));
    title_lbl.add_css_class("fp-title");
    title_lbl.set_justify(gtk4::Justification::Center);
    title_lbl.set_ellipsize(pango::EllipsizeMode::End);
    title_lbl.set_halign(gtk4::Align::Fill);
    let album_lbl = Label::new(Some(&crate::shell::i18n::t("player.enjoy_silence")));
    album_lbl.add_css_class("fp-sub");
    album_lbl.set_justify(gtk4::Justification::Center);
    album_lbl.set_ellipsize(pango::EllipsizeMode::End);
    album_lbl.set_halign(gtk4::Align::Fill);
    album_lbl.set_opacity(0.7);
    let artist_lbl = Label::new(Some("¯\\_(ツ)_/¯"));
    artist_lbl.add_css_class("fp-sub");
    artist_lbl.set_justify(gtk4::Justification::Center);
    artist_lbl.set_ellipsize(pango::EllipsizeMode::End);
    artist_lbl.set_halign(gtk4::Align::Fill);
    artist_lbl.set_opacity(0.7);
    fp_meta.append(&title_lbl);
    fp_meta.append(&album_lbl);
    fp_meta.append(&artist_lbl);
    fp_column.append(&fp_meta);

    // MediaIconButton = bare 20px glyph; hover → primary via
    // (documented deviation).
    let controls_row = Box::new(Orientation::Horizontal, 8);
    controls_row.set_halign(gtk4::Align::Center);

    // User request: the 4 side icons (player/disc, prev, next, shuffle)
    // shrink ~20% (20px → 16px) to give the control row horizontal breathing
    // room. The play/pause button keeps its own larger glyph.
    let media_button = |glyph: &str| -> (Button, Label) {
        let btn = Button::new();
        btn.add_css_class("dash-media-btn");
        btn.set_cursor_from_name(Some("pointer"));
        let label = Label::new(None);
        label.set_markup(&media_glyph_markup(glyph, 16));
        btn.set_child(Some(&label));
        (btn, label)
    };

    // Player selector: direct cycle through [MPRIS 1 -> MPRIS 2 -> ... -> Desktop/Window -> MPRIS 1],
    // synced 1:1 with the Notch on the same tick (no popup menu).
    let player_btn = Button::new();
    player_btn.add_css_class("fp-media-btn");
    player_btn.set_valign(gtk4::Align::Center);
    let player_btn_stack = Stack::new();
    player_btn_stack.set_valign(gtk4::Align::Center);
    player_btn_stack.set_halign(gtk4::Align::Center);
    let player_btn_img = gtk4::Image::new();
    player_btn_img.set_pixel_size(20);
    let player_btn_label = Label::new(None);
    player_btn_label.set_markup(&media_glyph_markup(icons::PLAYER, 20));
    player_btn_stack.add_named(&player_btn_img, Some("icon"));
    player_btn_stack.add_named(&player_btn_label, Some("glyph"));
    player_btn_stack.set_visible_child_name("glyph");
    player_btn.set_child(Some(&player_btn_stack));
    player_btn.set_opacity(0.5);
    player_btn.set_cursor_from_name(Some("pointer"));
    player_btn.connect_clicked(|_| {
        MprisService::cycle_shared_source_or_window();
    });
    controls_row.append(&player_btn);

    // `canGoPrevious` state; MprisService gates the command internally.
    let (prev_btn, _) = media_button(icons::PREVIOUS);
    prev_btn.set_opacity(0.5);
    prev_btn.connect_clicked(|_| MprisService::previous());
    controls_row.append(&prev_btn);

    // "primary"; radius styling_radius(16) paused / styling_radius(0)
    // `animateRadius: false` → driven by our own AnimTrack ticker);
    // icon 22px in the item colour; clicks gated by hasActivePlayer.
    let play_btn = Rc::new(crate::components::StyledRect::new("primary"));
    play_btn.set_animate_radius(false);
    play_btn.set_radius(crate::theme::styling_radius(16));
    play_btn.overlay.set_size_request(44, 44);
    play_btn.overlay.set_cursor_from_name(Some("pointer"));
    let play_icon = Label::new(None);
    play_icon.add_css_class("fp-play-icon");
    play_icon.set_markup(&media_glyph_markup(icons::PLAY, 22));
    play_icon.set_halign(gtk4::Align::Center);
    play_icon.set_valign(gtk4::Align::Center);
    play_btn.set_child(&play_icon);
    {
        let play_click = gtk4::GestureClick::new();
        play_click.set_button(1);
        let has_active = Rc::clone(&fp_has_active);
        play_click.connect_released(move |_, _, _, _| {
            if has_active.get() {
                MprisService::play_pause();
            }
        });
        play_btn.overlay.add_controller(play_click);
    }
    // so it consumes 0 Hz when idle.
    let play_radius_track = Rc::new(RefCell::new(AnimTrack::new(
        crate::theme::styling_radius(16),
        EasingCurve::OutBack(1.70158),
    )));
    let play_radius_ticking = Rc::new(Cell::new(false));
    let ensure_play_radius_tick: Rc<dyn Fn()> = {
        let btn = Rc::clone(&play_btn);
        let track = Rc::clone(&play_radius_track);
        let ticking = Rc::clone(&play_radius_ticking);
        Rc::new(move || {
            if ticking.replace(true) {
                return;
            }
            let btn_t = Rc::clone(&btn);
            let track_t = Rc::clone(&track);
            let ticking_t = Rc::clone(&ticking);
            glib::timeout_add_local(Duration::from_millis(16), move || {
                let now = glib::monotonic_time();
                let active = track_t.borrow_mut().advance(now);
                btn_t.set_radius(track_t.borrow().current);
                if active {
                    glib::ControlFlow::Continue
                } else {
                    ticking_t.set(false);
                    glib::ControlFlow::Break
                }
            });
        })
    };
    controls_row.append(&play_btn.overlay);

    let (next_btn, _) = media_button(icons::NEXT);
    next_btn.set_opacity(0.5);
    next_btn.connect_clicked(|_| MprisService::next());
    controls_row.append(&next_btn);

    // the click cascade matches `MprisService::cycle_mode`.
    let (mode_btn, mode_btn_label) = media_button(icons::SHUFFLE);
    mode_btn.set_opacity(0.5);
    mode_btn.connect_clicked(|_| MprisService::cycle_mode());
    controls_row.append(&mode_btn);
    fp_column.append(&controls_row);

    let duration_lbl = Label::new(Some("--:-- / --:--"));
    duration_lbl.add_css_class("fp-duration");
    duration_lbl.set_opacity(0.5);
    duration_lbl.set_halign(gtk4::Align::Center);
    fp_column.append(&duration_lbl);

    // Track watch loop: metadata, opacities, icons, seek, rotation state
    // transitions and artwork loading.
    let mut track_updates = MprisService::subscribe();
    let current_art_key = Rc::new(RefCell::new((String::new(), String::new(), String::new())));
    {
        let title_label = title_lbl.clone();
        let album_label = album_lbl.clone();
        let artist_label = artist_lbl.clone();
        let player_button = player_btn.clone();
        let player_button_stack = player_btn_stack.clone();
        let player_button_img = player_btn_img.clone();
        let player_button_label = player_btn_label.clone();
        let previous_button = prev_btn.clone();
        let next_button = next_btn.clone();
        let mode_button = mode_btn.clone();
        let mode_button_label = mode_btn_label.clone();
        let play_button_overlay = play_btn.overlay.clone();
        let play_icon_label = play_icon.clone();
        let play_radius = Rc::clone(&play_radius_track);
        let duration_label = duration_lbl.clone();
        let seek = Rc::clone(&seek_bar);
        let dragging = Rc::clone(&dragging_seek);
        let has_active = Rc::clone(&fp_has_active);
        let is_playing_state = Rc::clone(&fp_is_playing);
        let rotation = Rc::clone(&fp_rotation);
        let art = Rc::clone(&fp_art);
        let art_key = Rc::clone(&current_art_key);
        let bg_area = fp_bg_area.clone();
        let mut show_updates = MprisService::subscribe_show_mpris();
        let mut wallpaper_updates = crate::surfaces::wallpaper::subscribe_wallpaper_changed();
        let cover_area = cover_disc.clone();
        let fp_surf_loop = Rc::clone(&fp_surface_rgb);
        let fp_prim_loop = Rc::clone(&fp_primary_rgb);
        let fp_epoch_loop = Rc::clone(&fp_theme_epoch);
        glib::MainContext::default().spawn_local(async move {
            loop {
                let cur_epoch = crate::theme::current_theme_epoch();
                if cur_epoch != fp_epoch_loop.get() {
                    fp_epoch_loop.set(cur_epoch);
                    let pal = ThemePalette::load();
                    fp_surf_loop.set(parse_hex_rgb(&pal.surface));
                    fp_prim_loop.set(parse_hex_rgb(&pal.primary));
                    seek.set_colors(&pal.primary, &pal.outline);
                    bg_area.queue_draw();
                    cover_area.queue_draw();
                }
                let track = track_updates.borrow_and_update().clone();
                let show_mpris = *show_updates.borrow_and_update();
                // is bound and active in the shared controller.
                let has_active_now = !track.dbus_name.is_empty() && show_mpris;
                has_active.set(has_active_now);

                let title = if has_active_now {
                    track.title.clone()
                } else {
                    crate::shell::i18n::t("player.nothing_playing")
                };
                title_label.set_text(&title);
                title_label.set_visible(!title.is_empty());
                let album = if has_active_now {
                    track.album.clone()
                } else {
                    crate::shell::i18n::t("player.enjoy_silence")
                };
                album_label.set_text(&album);
                album_label.set_visible(!album.is_empty());
                let artist = if has_active_now {
                    track.artist.clone()
                } else {
                    "¯\\_(ツ)_/¯".to_string()
                };
                artist_label.set_text(&artist);
                artist_label.set_visible(!artist.is_empty());

                // Player selector icon + state opacities. Buttons stay
                // MPRIS service gates commands internally).
                // Player selector icon: always render a monochromatic/symbolic
                // glyph colored by the active theme token (no full-color icons).
                let _ = &player_button_img;
                let glyph = if !show_mpris {
                    icons::TERMINAL_WINDOW
                } else if has_active_now {
                    crate::surfaces::lockscreen::lock_player_icon(
                        &track.dbus_name,
                        &track.desktop_entry,
                        &track.identity,
                        false,
                    )
                } else {
                    icons::PLAYER
                };
                player_button_label.set_markup(&media_glyph_markup(glyph, 20));
                player_button_stack.set_visible_child_name("glyph");
                let has_any_player =
                    !track.dbus_name.is_empty() || !MprisService::get_players().is_empty();
                player_button.set_opacity(if has_active_now || has_any_player {
                    1.0
                } else {
                    0.5
                });
                previous_button.set_opacity(if has_active_now {
                    if track.can_go_previous { 1.0 } else { 0.3 }
                } else {
                    0.5
                });
                next_button.set_opacity(if has_active_now {
                    if track.can_go_next { 1.0 } else { 0.3 }
                } else {
                    0.5
                });
                mode_button.set_opacity(if has_active_now {
                    if track.shuffle_supported || track.loop_supported {
                        1.0
                    } else {
                        0.3
                    }
                } else {
                    0.5
                });
                mode_button_label.set_markup(&media_glyph_markup(
                    if track.shuffle {
                        icons::SHUFFLE
                    } else if track.loop_status == "Track" {
                        icons::REPEAT_ONCE
                    } else if track.loop_status == "Playlist" {
                        icons::REPEAT
                    } else {
                        icons::SHUFFLE
                    },
                    20,
                ));
                play_icon_label.set_markup(&media_glyph_markup(
                    if !has_active_now {
                        icons::STOP
                    } else if track.is_playing {
                        icons::PAUSE
                    } else {
                        icons::PLAY
                    },
                    22,
                ));
                play_button_overlay.set_opacity(if has_active_now { 1.0 } else { 0.5 });
                let target_radius = if track.is_playing && has_active_now {
                    crate::theme::styling_radius(0)
                } else {
                    crate::theme::styling_radius(16)
                };
                {
                    let mut rt = play_radius.borrow_mut();
                    if rt.active || (rt.target - target_radius).abs() > f64::EPSILON {
                        rt.set_target(target_radius, 300, glib::monotonic_time());
                        drop(rt);
                        ensure_play_radius_tick();
                    }
                }
                let duration = if has_active_now {
                    format!(
                        "{} / {}",
                        format_player_time(track.position_us as f64 / 1_000_000.0),
                        format_player_time(track.duration_us as f64 / 1_000_000.0)
                    )
                } else {
                    "--:-- / --:--".to_string()
                };
                duration_label.set_text(&duration);
                seek.set_enabled(has_active_now && track.can_seek);
                seek.set_wave_amplitude(if track.is_playing { 3.0 } else { 0.0 });
                if !dragging.get() {
                    let value = if has_active_now && track.duration_us > 0 {
                        (track.position_us as f64 / track.duration_us as f64).clamp(0.0, 1.0)
                    } else {
                        0.0
                    };
                    seek.set_value(value);
                }
                // `onIsPlayingChanged`): normalise to 0..360, resume the
                // continuous rotation when playing, else snap to the
                // nearest rest position (0/360).
                if is_playing_state.get() != track.is_playing {
                    is_playing_state.set(track.is_playing);
                    let mut rot = rotation.borrow_mut();
                    let mut a = rot.angle % 360.0;
                    if a < 0.0 {
                        a += 360.0;
                    }
                    rot.angle = a;
                    rot.snap_target = if track.is_playing && rotate_cover_art {
                        None
                    } else {
                        Some(if a > 180.0 { 360.0 } else { 0.0 })
                    };
                }
                // Artwork background + cover (key = track art url or
                // bindings).
                let focused_mon = crate::surfaces::wallpaper::focused_monitor_name();
                let wallpaper_key = crate::surfaces::wallpaper::resolve_wallpaper_path_for_monitor(
                    focused_mon.as_deref(),
                )
                .map(|p| p.to_string_lossy().into_owned())
                .unwrap_or_default();
                let art_key_now = (
                    if has_active_now {
                        track.dbus_name.clone()
                    } else {
                        String::new()
                    },
                    if has_active_now {
                        track.artwork_url.clone()
                    } else {
                        String::new()
                    },
                    wallpaper_key,
                );
                if *art_key.borrow() != art_key_now {
                    if let Ok(mut k) = art_key.try_borrow_mut() {
                        *k = art_key_now.clone();
                    }
                    let source = if !art_key_now.1.is_empty() {
                        art_key_now.1.clone()
                    } else {
                        art_key_now.2.clone()
                    };
                    let has_source = !source.is_empty();
                    if let Ok(mut art_state) = art.try_borrow_mut() {
                        art_state.has_source = has_source;
                        if !has_source {
                            art_state.cover = None;
                            art_state.blur = None;
                            art_state.full = None;
                        }
                    }
                    bg_area.queue_draw();
                    cover_area.queue_draw();
                    if has_source {
                        let art_state = Rc::clone(&art);
                        let bg = bg_area.clone();
                        let cover = cover_area.clone();
                        let key = Rc::clone(&art_key);
                        let expected = art_key_now.clone();
                        glib::MainContext::default().spawn_local(async move {
                            // Load once at max display size (432) and scale down
                            // for cover (256) and blur (128) instead of 3 loads.
                            let full_pb = load_mpris_artwork(&source, 432).await;
                            let scale_min = |pb: &Pixbuf, target: i32| -> Option<Pixbuf> {
                                let (w, h) = (pb.width(), pb.height());
                                let min_side = w.min(h);
                                if w <= 0 || h <= 0 || min_side <= target {
                                    return Some(pb.clone());
                                }
                                let s = f64::from(target) / f64::from(min_side);
                                pb.scale_simple(
                                    (f64::from(w) * s).round().max(1.0) as i32,
                                    (f64::from(h) * s).round().max(1.0) as i32,
                                    gtk4::gdk_pixbuf::InterpType::Bilinear,
                                )
                            };
                            let cover_pb = full_pb.as_ref().and_then(|pb| scale_min(pb, 256));
                            let blur_pb = full_pb
                                .as_ref()
                                .and_then(|pb| scale_min(pb, 128))
                                .and_then(|pb| blur_mpris_background(&pb));
                            if key.try_borrow().ok().is_none_or(|k| *k != expected) {
                                return;
                            }
                            if let Ok(mut art_state) = art_state.try_borrow_mut() {
                                art_state.cover = cover_pb;
                                art_state.blur = blur_pb;
                                art_state.full = full_pb;
                            }
                            bg.queue_draw();
                            cover.queue_draw();
                        });
                    }
                }
                tokio::select! {
                    r = track_updates.changed() => {
                        if r.is_err() { break; }
                    }
                    r = show_updates.changed() => {
                        if r.is_err() { break; }
                    }
                    r = wallpaper_updates.changed() => {
                        if r.is_err() { break; }
                    }
                }
            }
        });
    }

    // dashboard is hidden/closed) and playing (interpolated position between
    // MPRIS updates). Updates both the seek arc and `duration_lbl` while
    // guarding against hidden/window-view state and player switches.
    {
        let timer_id: Rc<RefCell<Option<glib::SourceId>>> = Rc::new(RefCell::new(None));
        let timer_map = Rc::clone(&timer_id);
        let root_map = fp_root.downgrade();
        let seek_map = Rc::clone(&seek_bar);
        let dragging_map = Rc::clone(&dragging_seek);
        let dur_lbl_map = duration_lbl.downgrade();
        fp_root.connect_map(move |_| {
            if timer_map.try_borrow().is_ok_and(|s| s.is_some()) {
                return;
            }
            let root_w = root_map.clone();
            let seek = Rc::clone(&seek_map);
            let dragging = Rc::clone(&dragging_map);
            let dur_lbl_w = dur_lbl_map.clone();
            let timer_clear = Rc::clone(&timer_map);
            let id = glib::timeout_add_local(Duration::from_secs(1), move || {
                let Some(root) = root_w.upgrade() else {
                    if let Ok(mut s) = timer_clear.try_borrow_mut() {
                        *s = None;
                    }
                    return glib::ControlFlow::Break;
                };
                if !root.is_mapped() {
                    if let Ok(mut s) = timer_clear.try_borrow_mut() {
                        *s = None;
                    }
                    return glib::ControlFlow::Break;
                }
                if !MprisService::get_show_mpris() {
                    return glib::ControlFlow::Continue;
                }
                let track = MprisService::get_current_track();
                if track.dbus_name.is_empty() || !track.is_playing || dragging.get() {
                    return glib::ControlFlow::Continue;
                }
                let value = if track.duration_us > 0 {
                    (track.position_us as f64 / track.duration_us as f64).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                seek.set_value(value);
                if let Some(lbl) = dur_lbl_w.upgrade() {
                    let duration = format!(
                        "{} / {}",
                        format_player_time(track.position_us as f64 / 1_000_000.0),
                        format_player_time(track.duration_us as f64 / 1_000_000.0)
                    );
                    if lbl.text().as_str() != duration {
                        lbl.set_text(&duration);
                    }
                }
                glib::ControlFlow::Continue
            });
            if let Ok(mut s) = timer_map.try_borrow_mut() {
                *s = Some(id);
            } else {
                crate::shell::animation::safe_remove_source(id);
            }
        });
        let timer_unmap = Rc::clone(&timer_id);
        fp_root.connect_unmap(move |_| {
            if let Ok(mut s) = timer_unmap.try_borrow_mut()
                && let Some(id) = s.take()
            {
                crate::shell::animation::safe_remove_source(id);
            }
        });
        let timer_destroy = Rc::clone(&timer_id);
        fp_root.connect_destroy(move |_| {
            if let Ok(mut s) = timer_destroy.try_borrow_mut()
                && let Some(id) = s.take()
            {
                crate::shell::animation::safe_remove_source(id);
            }
        });
    }

    widgets_tab.append(&fp_root);
}
