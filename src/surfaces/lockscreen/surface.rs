//! `LockScreenSurface`: construcción 1:1 de la ventana del lockscreen
//! por monitor (widgets, estado, callbacks de entrada/autenticación).
//! de cohesión documentada, como `NotchSurface::new()`).

use super::*;

impl LockScreenSurface {
    pub fn new_for_monitor(
        app: &gtk4::Application,
        monitor: Option<&gdk::Monitor>,
        on_unlock: Option<Rc<dyn Fn()>>,
    ) -> Self {
        Self::new_for_monitor_with_backend(app, monitor, on_unlock, LockBackend::Lockscreen)
    }

    pub fn new_for_monitor_with_backend(
        app: &gtk4::Application,
        monitor: Option<&gdk::Monitor>,
        on_unlock: Option<Rc<dyn Fn()>>,
        backend: LockBackend,
    ) -> Self {
        let is_greeter = backend.is_greeter();
        let init_palette = if is_greeter {
            load_greeter_palette()
        } else {
            ThemePalette::load()
        };
        refresh_lock_css_for_palette(&init_palette, is_greeter);

        let connector = monitor
            .and_then(|m| m.connector())
            .map(|c| c.to_string())
            .filter(|c| !c.is_empty());

        let window = gtk4::ApplicationWindow::new(app);
        window.init_layer_shell();
        window.set_monitor(monitor);
        window.set_layer(Layer::Overlay);
        window.set_namespace(Some(if is_greeter {
            "wiredos-greeter"
        } else {
            "wiredos-lockscreen"
        }));
        window.set_keyboard_mode(KeyboardMode::Exclusive);
        window.set_exclusive_zone(-1);
        for edge in [Edge::Top, Edge::Bottom, Edge::Left, Edge::Right] {
            window.set_anchor(edge, true);
        }

        let root_overlay = Overlay::new();
        let scene_area = DrawingArea::new();
        scene_area.set_hexpand(true);
        scene_area.set_vexpand(true);
        root_overlay.set_child(Some(&scene_area));

        let user_name = match &backend {
            LockBackend::Greeter { default_user, .. } if !default_user.is_empty() => {
                default_user.clone()
            }
            _ => std::env::var("USER")
                .ok()
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| "user".to_string()),
        };

        // Password capsule (`width: 350`, `height: 96`) backed by StyledRect("bg")
        let init_roundness = WiredConfig::qml_theme_integer("roundness", 16);
        let password_rect = crate::components::StyledRect::new("bg");
        password_rect.set_animate_radius(false);
        password_rect.set_enable_shadow(true);
        password_rect.set_radius(lockscreen_capsule_radius(96.0, init_roundness));
        password_rect.overlay.set_size_request(350, 96);

        let password_box = Box::new(Orientation::Horizontal, 12);
        password_box.add_css_class("lock-capsule");
        password_box.set_size_request(350, 96);
        password_box.set_margin_start(0);

        let inner_row = Box::new(Orientation::Horizontal, 12);
        inner_row.set_hexpand(true);
        inner_row.set_vexpand(true);
        inner_row.set_margin_start(16);
        inner_row.set_margin_end(24);
        inner_row.set_valign(gtk4::Align::Center);

        let avatar_area = DrawingArea::new();
        avatar_area.set_size_request(64, 64);
        avatar_area.set_valign(gtk4::Align::Center);
        inner_row.append(&avatar_area);

        let field_rect = crate::components::StyledRect::new("pane");
        field_rect.set_animate_radius(false);
        field_rect.set_radius(lockscreen_capsule_radius(48.0, init_roundness));
        field_rect.overlay.set_hexpand(true);
        field_rect.overlay.set_size_request(-1, 48);
        field_rect.overlay.set_valign(gtk4::Align::Center);

        let field_wrap = Box::new(Orientation::Horizontal, 8);
        field_wrap.add_css_class("lock-field-wrap");
        field_wrap.set_hexpand(true);
        field_wrap.set_size_request(-1, 48);
        field_wrap.set_valign(gtk4::Align::Center);

        let field_inner = Box::new(Orientation::Horizontal, 8);
        field_inner.set_hexpand(true);
        field_inner.set_margin_start(16);
        field_inner.set_margin_end(32);
        field_inner.set_valign(gtk4::Align::Center);

        let icon_area = DrawingArea::new();
        icon_area.set_size_request(24, 24);
        icon_area.set_valign(gtk4::Align::Center);
        icon_area.set_can_target(false);
        field_inner.append(&icon_area);

        let entry = PasswordEntry::new();
        entry.add_css_class("lock-pass-entry");
        entry.set_show_peek_icon(false);
        entry.set_hexpand(true);
        entry.set_valign(gtk4::Align::Center);
        entry.set_placeholder_text(Some(&user_name));
        field_inner.append(&entry);

        field_wrap.append(&field_inner);
        field_rect.set_child(&field_wrap);
        inner_row.append(&field_rect.overlay);
        password_box.append(&inner_row);
        password_rect.set_child(&password_box);

        root_overlay.add_overlay(&password_rect.overlay);
        root_overlay.set_measure_overlay(&password_rect.overlay, false);

        let player_overlay = Overlay::new();
        player_overlay.set_size_request(350, 96);

        let player_bg_area = DrawingArea::new();
        player_bg_area.set_hexpand(true);
        player_bg_area.set_vexpand(true);
        player_overlay.set_child(Some(&player_bg_area));

        let player_content = Box::new(Orientation::Horizontal, 16);
        player_content.set_hexpand(true);
        player_content.set_vexpand(true);
        player_content.set_margin_start(16);
        player_content.set_margin_top(16);
        player_content.set_margin_bottom(16);
        player_content.set_margin_end(28);
        player_content.set_valign(gtk4::Align::Center);

        let cover_area = DrawingArea::new();
        cover_area.set_size_request(64, 64);
        cover_area.set_valign(gtk4::Align::Center);
        player_content.append(&cover_area);

        let info_col = Box::new(Orientation::Vertical, 4);
        info_col.set_hexpand(true);
        info_col.set_valign(gtk4::Align::Center);

        let titles_box = Box::new(Orientation::Vertical, 0);
        titles_box.set_hexpand(true);

        let title_lbl = Label::new(Some("No hay reproducción activa"));
        title_lbl.add_css_class("lock-player-title");
        title_lbl.set_halign(gtk4::Align::Start);
        title_lbl.set_xalign(0.0);
        title_lbl.set_ellipsize(gtk4::pango::EllipsizeMode::End);
        title_lbl.set_single_line_mode(true);
        titles_box.append(&title_lbl);

        let artist_lbl = Label::new(None);
        artist_lbl.add_css_class("lock-player-artist");
        artist_lbl.set_halign(gtk4::Align::Start);
        artist_lbl.set_xalign(0.0);
        artist_lbl.set_ellipsize(gtk4::pango::EllipsizeMode::End);
        artist_lbl.set_single_line_mode(true);
        artist_lbl.set_visible(false);
        titles_box.append(&artist_lbl);
        info_col.append(&titles_box);

        let controls_row = Box::new(Orientation::Horizontal, 8);
        controls_row.set_hexpand(true);
        controls_row.set_valign(gtk4::Align::Center);

        let make_media_btn = |glyph: &str| {
            let b = Button::with_label(glyph);
            b.add_css_class("lock-media-btn");
            b.set_valign(gtk4::Align::Center);
            b
        };

        let prev_btn = make_media_btn(icons::PREVIOUS);
        let slider_area = DrawingArea::new();
        slider_area.set_hexpand(true);
        slider_area.set_size_request(40, 14);
        slider_area.set_valign(gtk4::Align::Center);
        let next_btn = make_media_btn(icons::NEXT);
        let mode_btn = make_media_btn(icons::SHUFFLE);
        let player_btn = make_media_btn(icons::PLAYER);

        controls_row.append(&prev_btn);
        controls_row.append(&slider_area);
        controls_row.append(&next_btn);
        controls_row.append(&mode_btn);
        controls_row.append(&player_btn);
        info_col.append(&controls_row);

        player_content.append(&info_col);
        player_overlay.add_overlay(&player_content);
        player_overlay.set_measure_overlay(&player_content, false);

        let players_popover = Popover::new();
        players_popover.set_parent(&player_btn);
        players_popover.set_has_arrow(false);
        players_popover.add_css_class("popup-card");
        let players_menu_box = Box::new(Orientation::Vertical, 4);
        players_popover.set_child(Some(&players_menu_box));

        root_overlay.add_overlay(&player_overlay);
        root_overlay.set_measure_overlay(&player_overlay, false);
        if is_greeter {
            player_overlay.set_visible(false);
        }

        let greeter_tx = match &backend {
            LockBackend::Greeter { transport, .. } => Some(Rc::clone(transport)),
            LockBackend::Lockscreen => None,
        };

        let power_pill = if is_greeter {
            let pill = Box::new(Orientation::Horizontal, 4);
            pill.add_css_class("greeter-power-pill");
            let icon_color = init_palette.styled_rect_config("bg").item_color.clone();
            let make_pwr = |tooltip: &str, danger: bool, tag: u8| {
                let b = Button::new();
                let da = DrawingArea::new();
                da.set_content_width(22);
                da.set_content_height(22);
                let col = icon_color.clone();
                da.set_draw_func(move |_, cr, w, h| {
                    draw_greeter_power_icon(cr, f64::from(w), f64::from(h), tag, &col);
                });
                b.set_child(Some(&da));
                b.add_css_class("greeter-power-btn");
                if danger {
                    b.add_css_class("danger");
                }
                b.set_tooltip_text(Some(tooltip));
                let tx_opt = greeter_tx.clone();
                let is_prev = backend.is_preview();
                b.connect_clicked(move |_| {
                    if is_prev {
                        return;
                    }
                    if let Some(ref tx) = tx_opt {
                        let _ = tx.send_power(tag);
                    }
                });
                b
            };
            pill.append(&make_pwr("Suspender", false, TAG_SUSPEND));
            pill.append(&make_pwr("Reiniciar", false, TAG_REBOOT));
            pill.append(&make_pwr("Apagar", true, TAG_POWEROFF));
            root_overlay.add_overlay(&pill);
            root_overlay.set_measure_overlay(&pill, false);
            Some(pill)
        } else {
            None
        };

        let (session_pill, session_name_lbl, session_badge_lbl, session_popover) = if is_greeter {
            // Session selector pill (bottom-left): shows the selected session
            // name + protocol badge; click opens the popover listing every
            // session discovered by `wiredos-dm`. Hidden until the session
            // list arrives (real DM) or is scanned locally (`--preview`).
            let pill = Box::new(Orientation::Horizontal, 8);
            pill.add_css_class("greeter-session-pill");
            pill.set_size_request(280, 44);
            let name_lbl = Label::new(Some("Sesión"));
            name_lbl.add_css_class("greeter-session-name");
            name_lbl.set_ellipsize(gtk4::pango::EllipsizeMode::End);
            name_lbl.set_single_line_mode(true);
            name_lbl.set_hexpand(true);
            name_lbl.set_xalign(0.0);
            let badge_lbl = Label::new(Some("Wayland"));
            badge_lbl.add_css_class("greeter-session-badge");
            pill.append(&name_lbl);
            pill.append(&badge_lbl);
            pill.set_visible(false);

            let popover = Popover::new();
            popover.set_has_arrow(false);
            popover.add_css_class("popup-card");

            (Some(pill), Some(name_lbl), Some(badge_lbl), Some(popover))
        } else {
            (None, None, None, None)
        };
        if let (Some(pill), Some(popover)) = (&session_pill, &session_popover) {
            popover.set_parent(pill);
            root_overlay.add_overlay(pill);
            root_overlay.set_measure_overlay(pill, false);
        }

        window.set_child(Some(&root_overlay));
        window.set_visible(false);

        let player_state = LockPlayerState {
            overlay: player_overlay.clone(),
            bg_area: player_bg_area.clone(),
            cover_area: cover_area.clone(),
            slider_area: slider_area.clone(),
            title_lbl,
            artist_lbl,
            prev_btn: prev_btn.clone(),
            next_btn: next_btn.clone(),
            mode_btn: mode_btn.clone(),
            player_btn: player_btn.clone(),
            players_popover: players_popover.clone(),
            players_menu_box,
            track: RefCell::new(MprisTrack::default()),
            players: RefCell::new(Vec::new()),
            art_url: RefCell::new(String::new()),
            art_sharp: RefCell::new(None),
            art_blurred: RefCell::new(None),
            cover_hovered: Cell::new(false),
            is_dragging: Cell::new(false),
            drag_ratio: Cell::new(0.0),
            hold_timer: RefCell::new(None),
            suppress_next_click: Cell::new(false),
        };

        let state = Rc::new(LockState {
            window: window.clone(),
            root_overlay: root_overlay.clone(),
            scene_area: scene_area.clone(),
            password_box: password_box.clone(),
            password_rect: password_rect.clone(),
            field_wrap: field_wrap.clone(),
            field_rect: field_rect.clone(),
            icon_area: icon_area.clone(),
            avatar_area: avatar_area.clone(),
            entry: entry.clone(),
            player: player_state,
            power_pill: power_pill.clone(),
            sessions: RefCell::new(Vec::new()),
            selected_session: Cell::new(0),
            session_pill: session_pill.clone(),
            session_name_lbl: session_name_lbl.clone(),
            session_badge_lbl: session_badge_lbl.clone(),
            backend: backend.clone(),
            greeter_tx: greeter_tx.clone(),
            connector,
            user_name,
            start_anim: Cell::new(false),
            authenticating: Cell::new(false),
            show_error: Cell::new(false),
            spinner_deg: Cell::new(0.0),
            spinner_timer: RefCell::new(None),
            unlock_timer: RefCell::new(None),
            auth_rx: RefCell::new(None),
            anim: RefCell::new(LockAnimState {
                progress: 0.0,
                from: 0.0,
                target: 0.0,
                start_us: 0,
                active: false,
                generation: 0,
            }),
            shake: RefCell::new(ShakeState {
                offset: 0.0,
                start_us: 0,
                active: false,
                generation: 0,
            }),
            backdrop: RefCell::new(LockBackdrop {
                sharp: None,
                blurred: None,
            }),
            avatar_pixbuf: RefCell::new(None),
            top_position: Cell::new(false),
            use_12h: Cell::new(false),
            roundness: Cell::new(init_roundness),
            palette: RefCell::new(init_palette),
            on_unlock: RefCell::new(on_unlock),
        });

        {
            let st_weak = Rc::downgrade(&state);
            let pw_ref = password_rect.overlay.clone();
            let pl_ref = player_overlay.clone();
            let pp_ref = power_pill.clone();
            let sp_ref = session_pill.clone();
            root_overlay.connect_get_child_position(move |ov, child| {
                let st = st_weak.upgrade()?;
                let w = ov.width();
                let h = ov.height();
                let t = st.anim.borrow().progress;
                let slide_p = out_expo(t);
                if child == &pw_ref {
                    let margin_y = (-80.0 + 112.0 * slide_p).round() as i32;
                    let shake_x = st.shake.borrow().offset.round() as i32;
                    let x = (w - 350) / 2 + shake_x;
                    let y = if st.top_position.get() {
                        margin_y
                    } else {
                        h - 96 - margin_y
                    };
                    return Some(gdk::Rectangle::new(x, y, 350, 96));
                }
                if child == &pl_ref {
                    // `leftMargin: startAnim ? 32 : -(width + 64)` -> `-414` to `32`
                    let x = (-414.0 + 446.0 * slide_p).round() as i32;
                    let y = if st.top_position.get() {
                        32
                    } else {
                        h - 96 - 32
                    };
                    return Some(gdk::Rectangle::new(x, y, 350, 96));
                }
                if let Some(ref pp) = pp_ref
                    && child == pp
                {
                    let pw = 130;
                    let ph = 44;
                    return Some(gdk::Rectangle::new(w - pw - 28, h - ph - 32, pw, ph));
                }
                if let Some(ref sp) = sp_ref
                    && child == sp
                {
                    // Session selector pill: bottom-left corner (mirrors the
                    // power pill on the right).
                    let pw = 280;
                    let ph = 44;
                    return Some(gdk::Rectangle::new(28, h - ph - 32, pw, ph));
                }
                None
            });
        }

        Self::wire_lock_player(&state);

        // Session selector wiring (greeter mode only):
        // - real DM: drain the socket until `SessionList` arrives (sent right
        //   after connection), then stop the poller (zero idle cost);
        // - `--preview`: scan the system session directories locally;
        // - pill click toggles the popover; each row selects + closes it.
        if is_greeter {
            if let (Some(pill), Some(popover)) = (session_pill.clone(), session_popover.clone()) {
                let st_weak_pop = Rc::downgrade(&state);
                // Clone for the row handlers: the `connect_show` closure owns
                // its own copy so the gesture closure below can borrow the
                // original independently.
                let pop_for_rows = popover.clone();
                popover.connect_show(move |pop| {
                    let Some(st) = st_weak_pop.upgrade() else {
                        return;
                    };
                    let sessions = st.sessions.borrow();
                    let selected = st.selected_session.get();
                    let menu = Box::new(Orientation::Vertical, 2);
                    menu.set_margin_top(8);
                    menu.set_margin_bottom(8);
                    menu.set_margin_start(8);
                    menu.set_margin_end(8);
                    for (i, item) in sessions.iter().enumerate() {
                        let row = Button::new();
                        row.add_css_class("greeter-session-row");
                        if i == selected {
                            row.add_css_class("selected");
                        }
                        let lbl = Label::new(Some(&format!("{} · {}", item.name, item.badge())));
                        lbl.set_xalign(0.0);
                        lbl.set_hexpand(true);
                        row.set_child(Some(&lbl));
                        let st_w = st_weak_pop.clone();
                        let pop_w = pop_for_rows.clone();
                        row.connect_clicked(move |_| {
                            let Some(st) = st_w.upgrade() else {
                                return;
                            };
                            st.selected_session.set(i);
                            update_session_pill(&st);
                            pop_w.popdown();
                        });
                        menu.append(&row);
                    }
                    pop.set_child(Some(&menu));
                });
                let pop_for_gesture = popover.clone();
                let gesture = GestureClick::new();
                gesture.connect_released(move |_, _, _, _| {
                    if pop_for_gesture.is_visible() {
                        pop_for_gesture.popdown();
                    } else {
                        pop_for_gesture.popup();
                    }
                });
                pill.add_controller(gesture);
            }

            if backend.is_preview() {
                let items = preview_sessions();
                populate_sessions(&state, items, 0);
            } else if state.greeter_tx.is_some() {
                let st_weak_drain = Rc::downgrade(&state);
                glib::timeout_add_local(Duration::from_millis(150), move || {
                    let Some(st) = st_weak_drain.upgrade() else {
                        return glib::ControlFlow::Break;
                    };
                    let Some(tx) = st.greeter_tx.as_ref() else {
                        return glib::ControlFlow::Break;
                    };
                    match tx.try_recv() {
                        Ok(DmReply::SessionList(items, preselect)) => {
                            populate_sessions(&st, items, usize::from(preselect));
                            glib::ControlFlow::Break
                        }
                        // Auth/power replies cannot precede the session list
                        // (the DM sends it first); keep polling regardless.
                        Ok(_) => glib::ControlFlow::Continue,
                        Err(_) => glib::ControlFlow::Break,
                    }
                });
            }
        }

        // Background wallpaper blur/zoom + dim + staggered clock + 4 RoundCorners (`scene_area`)
        {
            let st_weak = Rc::downgrade(&state);
            scene_area.set_draw_func(move |_, cr, w, h| {
                let Some(st) = st_weak.upgrade() else {
                    return;
                };
                draw_lock_scene(cr, f64::from(w), f64::from(h), &st);
            });
        }

        // User avatar `$HOME/.face.icon` (`64×64`, PreserveAspectCrop + pill mask) or `"👤"`
        {
            let st_weak = Rc::downgrade(&state);
            avatar_area.set_draw_func(move |_, cr, w, h| {
                let Some(st) = st_weak.upgrade() else {
                    return;
                };
                draw_lock_avatar_with_ring(
                    cr,
                    f64::from(w),
                    f64::from(h),
                    st.avatar_pixbuf.borrow().as_ref(),
                    lockscreen_ring_state(st.authenticating.get(), st.show_error.get()),
                );
            });
        }

        // User icon / authenticating `Icons.circleNotch` spinner
        {
            let st_weak = Rc::downgrade(&state);
            icon_area.set_draw_func(move |_, cr, w, h| {
                let Some(st) = st_weak.upgrade() else {
                    return;
                };
                let auth = st.authenticating.get();
                let glyph = if auth {
                    icons::CIRCLE_NOTCH
                } else {
                    icons::USER
                };
                let deg = if auth { st.spinner_deg.get() } else { 0.0 };
                let pal = st.palette.borrow();
                let pane_item = st.field_rect.item_color();
                let hex = if st.show_error.get() {
                    pal.over_error.as_str()
                } else {
                    pane_item.as_str()
                };
                let (r, g, b) = parse_hex_rgb(hex);

                let _ = cr.save();
                cr.translate(f64::from(w) / 2.0, f64::from(h) / 2.0);
                cr.rotate(deg.to_radians());
                cr.set_source_rgba(r, g, b, 1.0);
                cr.select_font_face(
                    "Phosphor-Bold",
                    gtk4::cairo::FontSlant::Normal,
                    gtk4::cairo::FontWeight::Bold,
                );
                cr.set_font_size(24.0);
                if let Ok(ext) = cr.text_extents(glyph) {
                    cr.move_to(
                        -(ext.x_bearing() + ext.width() / 2.0),
                        -(ext.y_bearing() + ext.height() / 2.0),
                    );
                    let _ = cr.show_text(glyph);
                }
                let _ = cr.restore();
            });
        }

        // Clock redraw every second ONLY while visible (0 Hz when unlocked)
        {
            let st_weak = Rc::downgrade(&state);
            let timer_active = Rc::new(Cell::new(false));
            window.connect_visible_notify(move |win| {
                if !win.is_visible() || timer_active.get() {
                    return;
                }
                timer_active.set(true);
                let st_w = st_weak.clone();
                let active_w = Rc::clone(&timer_active);
                glib::timeout_add_local(Duration::from_millis(33), move || {
                    let Some(st) = st_w.upgrade() else {
                        return glib::ControlFlow::Break;
                    };
                    if !st.window.is_visible() {
                        active_w.set(false);
                        return glib::ControlFlow::Break;
                    }
                    st.scene_area.queue_draw();
                    glib::ControlFlow::Continue
                });
            });
        }

        // PAM background result receiver (paired with explicit password clearing & zeroize).
        // Zero idle polling: the 32ms watcher starts only when a password is submitted
        // and stops immediately once PAM responds.
        let (tx_auth, rx_auth) = mpsc::channel::<bool>();
        *state.auth_rx.borrow_mut() = Some(rx_auth);
        let auth_poll_active = Rc::new(Cell::new(false));

        // Dispatches either to direct `libpam` (Lockscreen) or to `wiredos-dm`
        // over the inherited `socketpair(AF_UNIX)` FD (Greeter).
        {
            let st_weak = Rc::downgrade(&state);
            entry.connect_activate(move |ent| {
                let Some(st) = st_weak.upgrade() else {
                    return;
                };
                if st.authenticating.get() {
                    return;
                }
                let raw = ent.text().to_string();
                if raw.trim().is_empty() {
                    return;
                }
                ent.set_text("");
                st.authenticating.set(true);
                ent.set_sensitive(false);
                Self::start_spinner(&st);

                if st.backend.is_greeter() {
                    let mut password_bytes = raw.into_bytes();
                    if st.backend.is_preview() {
                        zeroize(&mut password_bytes);
                        Self::stop_spinner(&st);
                        Self::start_wrong_password_anim(&st);
                        return;
                    }
                    let sessions = st.sessions.borrow();
                    let chosen = sessions
                        .get(st.selected_session.get())
                        .map(|s| s.id.clone());
                    let sent = st.greeter_tx.as_ref().is_some_and(|tx| match chosen {
                        Some(id) => tx.send_auth_session(&st.user_name, &password_bytes, &id),
                        None => tx.send_auth(&st.user_name, &password_bytes),
                    });
                    drop(sessions);
                    zeroize(&mut password_bytes);
                    if !sent {
                        Self::stop_spinner(&st);
                        Self::start_wrong_password_anim(&st);
                        return;
                    }
                    if !auth_poll_active.get() {
                        auth_poll_active.set(true);
                        let st_w = st_weak.clone();
                        let active_w = Rc::clone(&auth_poll_active);
                        glib::timeout_add_local(Duration::from_millis(32), move || {
                            let Some(st) = st_w.upgrade() else {
                                return glib::ControlFlow::Break;
                            };
                            let Some(ref tx) = st.greeter_tx else {
                                active_w.set(false);
                                return glib::ControlFlow::Break;
                            };
                            match tx.try_recv() {
                                Ok(DmReply::AuthOk) => {
                                    active_w.set(false);
                                    Self::stop_spinner(&st);
                                    st.entry.set_text("");
                                    st.authenticating.set(false);
                                    st.entry.set_sensitive(true);
                                    st.icon_area.queue_draw();
                                    let cb = st.on_unlock.borrow().clone();
                                    if let Some(unlock_all) = cb {
                                        unlock_all();
                                    } else {
                                        Self::begin_unlock_internal(&st);
                                    }
                                    glib::ControlFlow::Break
                                }
                                Ok(DmReply::AuthErr(_)) => {
                                    active_w.set(false);
                                    Self::stop_spinner(&st);
                                    Self::start_wrong_password_anim(&st);
                                    glib::ControlFlow::Break
                                }
                                Ok(DmReply::PowerErr(_)) => glib::ControlFlow::Continue,
                                // The session list always precedes auth; ignore
                                // a late duplicate.
                                Ok(DmReply::SessionList(_, _)) => glib::ControlFlow::Continue,
                                Err(std::sync::mpsc::TryRecvError::Empty) => {
                                    glib::ControlFlow::Continue
                                }
                                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                                    active_w.set(false);
                                    Self::stop_spinner(&st);
                                    Self::start_wrong_password_anim(&st);
                                    glib::ControlFlow::Break
                                }
                            }
                        });
                    }
                    return;
                }

                let user = st.user_name.clone();
                let tx = tx_auth.clone();
                thread::spawn(move || {
                    let ok = verify_pam(&user, &raw);
                    let mut password_bytes = raw.into_bytes();
                    zeroize(&mut password_bytes);
                    let _ = tx.send(ok);
                });

                if !auth_poll_active.get() {
                    auth_poll_active.set(true);
                    let st_w = st_weak.clone();
                    let active_w = Rc::clone(&auth_poll_active);
                    glib::timeout_add_local(Duration::from_millis(32), move || {
                        let Some(st) = st_w.upgrade() else {
                            return glib::ControlFlow::Break;
                        };
                        let mut rx_ref = st.auth_rx.borrow_mut();
                        let Some(rx) = rx_ref.as_mut() else {
                            active_w.set(false);
                            return glib::ControlFlow::Break;
                        };
                        match rx.try_recv() {
                            Ok(ok) => {
                                drop(rx_ref);
                                active_w.set(false);
                                Self::stop_spinner(&st);
                                if ok {
                                    st.entry.set_text("");
                                    st.authenticating.set(false);
                                    st.entry.set_sensitive(true);
                                    st.icon_area.queue_draw();
                                    let cb = st.on_unlock.borrow().clone();
                                    if let Some(unlock_all) = cb {
                                        unlock_all();
                                    } else {
                                        Self::begin_unlock_internal(&st);
                                    }
                                } else {
                                    Self::start_wrong_password_anim(&st);
                                }
                                glib::ControlFlow::Break
                            }
                            Err(std::sync::mpsc::TryRecvError::Empty) => {
                                glib::ControlFlow::Continue
                            }
                            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                                active_w.set(false);
                                glib::ControlFlow::Break
                            }
                        }
                    });
                }
            });
        }

        // Block Escape from bypassing lockscreen; allow Escape to exit in greeter --preview mode.
        let key_ctrl = EventControllerKey::new();
        let is_preview = backend.is_preview();
        let app_esc = app.clone();
        key_ctrl.connect_key_pressed(move |_, key, _, _| {
            if key == gdk::Key::Escape {
                if is_preview {
                    app_esc.quit();
                }
                glib::Propagation::Stop
            } else {
                glib::Propagation::Proceed
            }
        });
        window.add_controller(key_ctrl);

        Self { window, state }
    }

    pub fn set_unlock_callback(&self, cb: Rc<dyn Fn()>) {
        *self.state.on_unlock.borrow_mut() = Some(cb);
    }
}

/// Stores a discovered session list, selects `preselect` (clamped), refreshes
/// the pill and reveals it. Greeter-mode only; never called from Lockscreen.
fn populate_sessions(st: &Rc<LockState>, items: Vec<SessionItem>, preselect: usize) {
    if items.is_empty() {
        return;
    }
    let sel = preselect.min(items.len() - 1);
    *st.sessions.borrow_mut() = items;
    st.selected_session.set(sel);
    update_session_pill(st);
    if let Some(pill) = &st.session_pill {
        pill.set_visible(true);
    }
}

/// Refreshes the session pill labels (name + protocol badge) from the current
/// selection. No-op when the pill was never built (Lockscreen mode).
fn update_session_pill(st: &LockState) {
    let sessions = st.sessions.borrow();
    let Some(item) = sessions.get(st.selected_session.get()) else {
        return;
    };
    if let Some(lbl) = &st.session_name_lbl {
        lbl.set_text(&item.name);
    }
    if let Some(lbl) = &st.session_badge_lbl {
        lbl.set_text(item.badge());
    }
}
