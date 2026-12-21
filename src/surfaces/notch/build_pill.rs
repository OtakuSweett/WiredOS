use super::*;

pub(super) struct PillParts {
    pub wp_area: DrawingArea,
    pub title_label: Label,
    pub ctl_state: Rc<RefCell<DefaultViewPlayerCtl>>,
    pub pill_controls: Box,
    pub ctl_artwork: DrawingArea,
    pub ctl_prev: DrawingArea,
    pub ctl_slider: PositionSlider,
    pub ctl_next: DrawingArea,
    pub ctl_mode_glyph: Rc<RefCell<Option<&'static str>>>,
    pub ctl_mode: DrawingArea,
    pub ctl_player_glyph: Rc<RefCell<Option<&'static str>>>,
    pub ctl_pill_sync: PillSync,
    pub ctl_player_icon: DrawingArea,
    pub osd_area: DrawingArea,
    pub osd_state: Rc<RefCell<crate::surfaces::overlays::osd::OsdStateMachine>>,
}

#[allow(clippy::type_complexity, clippy::too_many_arguments)]
pub(super) fn build_pill(
    active_window_title: &Rc<RefCell<String>>,
    default_view_has_player: &Rc<Cell<bool>>,
    show_mpris_view: &Rc<Cell<bool>>,
    monitor_focused: &Rc<Cell<bool>>,
    mpris_art_cache: &Rc<RefCell<Option<(String, Pixbuf, Pixbuf)>>>,
    reset_hover_on_window_cb: &PillSync,
    top_row: &Box,
    compact_mon: bool,
) -> PillParts {
    // 2. Active window title pill (CompactPlayer slot)
    let pill_overlay = Overlay::new();
    pill_overlay.add_css_class("notch-title-pill");
    pill_overlay.set_hexpand(true);
    pill_overlay.set_valign(gtk4::Align::Center);
    pill_overlay.set_size_request(if compact_mon { 180 } else { 200 }, 32);
    pill_overlay.set_overflow(gtk4::Overflow::Hidden);

    let wp_area = DrawingArea::new();
    wp_area.set_size_request(-1, 32);
    {
        // con cover-scale a alpha 0.5 en ≤384 px). Decodificar el wallpaper
        // nativo (2548×1596 ≈ 16 MiB + glycin ≈ 12 MiB por monitor) para este
        // fondo era el mayor desperdicio de memoria del shell.
        let wp_cache: Rc<
            RefCell<(
                u64,
                Option<std::path::PathBuf>,
                Option<gtk4::gdk_pixbuf::Pixbuf>,
            )>,
        > = Rc::new(RefCell::new((u64::MAX, None, None)));
        let art_c = Rc::clone(mpris_art_cache);
        let has_pl = Rc::clone(default_view_has_player);
        let show_m = Rc::clone(show_mpris_view);
        let mon_f = Rc::clone(monitor_focused);
        wp_area.set_draw_func(move |_, cr, w, h| {
            let gen_now = crate::surfaces::wallpaper::wallpaper_generation();
            if wp_cache.borrow().0 != gen_now {
                let focused_mon = crate::surfaces::wallpaper::focused_monitor_name();
                let current_wp = crate::surfaces::wallpaper::resolve_wallpaper_path_for_monitor(
                    focused_mon.as_deref(),
                );
                let pb = current_wp
                    .as_deref()
                    .and_then(|p| crate::surfaces::wallpaper::wallpaper_thumbnail(p, 512));
                *wp_cache.borrow_mut() = (gen_now, current_wp, pb);
            }
            let wp_guard = wp_cache.borrow();
            let art_guard = art_c.borrow();
            let (pb_opt, is_art) = if has_pl.get() && show_m.get() {
                if let Some((_, _, ref apb)) = *art_guard {
                    (Some(apb), true)
                } else {
                    (wp_guard.2.as_ref(), false)
                }
            } else {
                (wp_guard.2.as_ref(), false)
            };
            let _ = mon_f;
            if let Some(pb) = pb_opt {
                let bw = f64::from(pb.width().max(1));
                let bh = f64::from(pb.height().max(1));
                let scale = (f64::from(w) / bw).max(f64::from(h) / bh);
                let dx = (f64::from(w) - bw * scale) * 0.5;
                let dy = (f64::from(h) - bh * scale) * 0.5;
                let _ = cr.save();
                cr.translate(dx, dy);
                cr.scale(scale, scale);
                cr.set_source_pixbuf(pb, 0.0, 0.0);
                let _ = cr.paint_with_alpha(if is_art { 0.92 } else { 0.5 });
                let _ = cr.restore();
                if is_art {
                    cr.set_source_rgba(0.06, 0.06, 0.09, 0.28);
                    let _ = cr.paint();
                }
            }
        });
    }
    pill_overlay.set_child(Some(&wp_area));

    let title_label = Label::new(Some("wiredos"));
    title_label.add_css_class("notch-title");
    title_label.set_halign(gtk4::Align::Center);
    title_label.set_valign(gtk4::Align::Center);
    title_label.set_ellipsize(pango::EllipsizeMode::End);
    title_label.set_max_width_chars(24);
    pill_overlay.add_overlay(&title_label);

    // centered title fades out and the transport row fades IN inside the
    // same 32px pill: 24x24 artwork (wallpaper + play glyph), previous
    // glyph (16px), 4px position slider (fills), next glyph, mode glyph,
    // player icon (20px). Row margins 4, spacing 4. All controls are bare
    // icon glyphs — no boxed buttons.
    let ctl_state = Rc::new(RefCell::new(DefaultViewPlayerCtl::default()));
    let pill_controls = Box::new(Orientation::Horizontal, 4);
    pill_controls.set_margin_start(4);
    pill_controls.set_margin_end(4);
    pill_controls.set_halign(gtk4::Align::Fill);
    pill_controls.set_hexpand(true);
    pill_controls.set_valign(gtk4::Align::Center);
    pill_controls.set_visible(false);

    // `*ScaleTimer` + `Behavior on scale` OutBack overshoot 1.5).
    let ctl_art_pop = Rc::new(PopScale::new());
    let ctl_prev_pop = Rc::new(PopScale::new());
    let ctl_next_pop = Rc::new(PopScale::new());
    let ctl_mode_pop = Rc::new(PopScale::new());
    let ctl_player_pop = Rc::new(PopScale::new());

    // Shared hover-state cell per glyph area: repaints with the primary
    let make_glyph_area = |w: i32,
                           size: f64,
                           glyph: Rc<RefCell<Option<&'static str>>>,
                           hov: Rc<Cell<bool>>,
                           pop: Rc<PopScale>,
                           pop_value: f64,
                           click: Option<Rc<dyn Fn()>>| {
        let area = DrawingArea::new();
        area.set_size_request(w, 32);
        area.set_valign(gtk4::Align::Center);
        let hov_w = hov;
        let hov_draw = Rc::clone(&hov_w);
        let pop_track = Rc::clone(&pop.track);
        area.set_draw_func(move |_, cr, _w, h| {
            let pal = ThemePalette::load();
            let g = glyph.borrow().unwrap_or_default();
            let (hex, alpha) = if hov_draw.get() {
                (pal.primary.clone(), 1.0)
            } else {
                (pal.over_background.clone(), 1.0)
            };
            let (r, g_, b) = parse_hex_rgb(&hex);
            crate::components::draw_phosphor_icon(
                cr,
                f64::from(w) * 0.5,
                f64::from(h) * 0.5,
                g,
                size * pop_track.borrow().current,
                0.0,
                alpha,
                (r, g_, b),
            );
        });
        let hov_in = Rc::clone(&hov_w);
        let area_in = area.downgrade();
        let mot = gtk4::EventControllerMotion::new();
        mot.connect_enter(move |_, _, _| {
            hov_in.set(true);
            if let Some(a) = area_in.upgrade() {
                a.queue_draw();
            }
        });
        let hov_out = Rc::clone(&hov_w);
        let area_out = area.downgrade();
        mot.connect_leave(move |_| {
            hov_out.set(false);
            if let Some(a) = area_out.upgrade() {
                a.queue_draw();
            }
        });
        area.add_controller(mot);
        if let Some(f) = click {
            let tap = GestureClick::new();
            let area_w = area.downgrade();
            let ps = Rc::clone(&pop);
            tap.connect_released(move |gesture, _, _, _| {
                gesture.set_state(gtk4::EventSequenceState::Claimed);
                f();
                ps.press(pop_value, &area_w);
            });
            area.add_controller(tap);
            area.set_cursor_from_name(Some("pointer"));
        }
        area
    };

    // 24x32 play/pause button over the blurred Notch background (100%
    // transparent background — no cover artwork or tinted box behind `⏸`/`▶`).
    let ctl_artwork = DrawingArea::new();
    ctl_artwork.set_size_request(24, 32);
    ctl_artwork.set_valign(gtk4::Align::Center);
    ctl_artwork.set_cursor_from_name(Some("pointer"));
    {
        let st_w = Rc::clone(&ctl_state);
        let hov_w = Rc::new(Cell::new(false));
        let hov_area = Rc::clone(&hov_w);
        let art_pop_track = Rc::clone(&ctl_art_pop.track);
        ctl_artwork.set_draw_func(move |_, cr, _w, h| {
            let st = st_w.borrow();
            if st.can_pause {
                let pal = ThemePalette::load();
                let hex = if hov_area.get() {
                    &pal.primary
                } else {
                    &pal.over_background
                };
                let (r, g2, b) = parse_hex_rgb(hex);
                crate::components::draw_phosphor_icon(
                    cr,
                    12.0,
                    f64::from(h) * 0.5,
                    if st.is_playing {
                        icons::PAUSE
                    } else {
                        icons::PLAY
                    },
                    16.0 * art_pop_track.borrow().current,
                    0.0,
                    1.0,
                    (r, g2, b),
                );
            }
        });
        let hov_in = Rc::clone(&hov_w);
        let art_down = ctl_artwork.downgrade();
        let mot = gtk4::EventControllerMotion::new();
        mot.connect_enter(move |_, _, _| {
            hov_in.set(true);
            if let Some(a) = art_down.upgrade() {
                a.queue_draw();
            }
        });
        let hov_out = Rc::clone(&hov_w);
        let art_out = ctl_artwork.downgrade();
        mot.connect_leave(move |_| {
            hov_out.set(false);
            if let Some(a) = art_out.upgrade() {
                a.queue_draw();
            }
        });
        ctl_artwork.add_controller(mot);
        let tap = GestureClick::new();
        let art_ps = Rc::clone(&ctl_art_pop);
        let art_w = ctl_artwork.downgrade();
        tap.connect_released(move |_, _, _, _| {
            MprisService::play_pause();
            art_ps.press(1.1, &art_w);
        });
        ctl_artwork.add_controller(tap);
    }
    pill_controls.append(&ctl_artwork);

    let ctl_prev_glyph = Rc::new(RefCell::new(Some(icons::PREVIOUS)));
    let ctl_prev_hover = Rc::new(Cell::new(false));
    let ctl_prev = make_glyph_area(
        18,
        16.0,
        Rc::clone(&ctl_prev_glyph),
        Rc::clone(&ctl_prev_hover),
        Rc::clone(&ctl_prev_pop),
        1.5,
        Some(Rc::new(MprisService::previous)),
    );
    pill_controls.append(&ctl_prev);

    // the shared `PositionSlider` component (drag + wavy progress + seek).
    let ctl_slider = PositionSlider::new(PositionSliderConfig::default());
    ctl_slider.area.set_vexpand(false);
    ctl_slider.area.set_hexpand(true);
    ctl_slider.area.set_valign(gtk4::Align::Center);
    ctl_slider.area.set_size_request(48, 20);
    pill_controls.append(&ctl_slider.area);

    let ctl_next_glyph = Rc::new(RefCell::new(Some(icons::NEXT)));
    let ctl_next_hover = Rc::new(Cell::new(false));
    let ctl_next = make_glyph_area(
        18,
        16.0,
        Rc::clone(&ctl_next_glyph),
        Rc::clone(&ctl_next_hover),
        Rc::clone(&ctl_next_pop),
        1.1,
        Some(Rc::new(MprisService::next)),
    );
    pill_controls.append(&ctl_next);

    let ctl_mode_glyph = Rc::new(RefCell::new(Some(icons::SHUFFLE)));
    let ctl_mode_hover = Rc::new(Cell::new(false));
    let ctl_mode = make_glyph_area(
        18,
        16.0,
        Rc::clone(&ctl_mode_glyph),
        Rc::clone(&ctl_mode_hover),
        Rc::clone(&ctl_mode_pop),
        1.1,
        Some(Rc::new(MprisService::cycle_mode)),
    );
    pill_controls.append(&ctl_mode);

    let ctl_player_glyph = Rc::new(RefCell::new(Some(icons::PLAYER)));
    let ctl_player_hover = Rc::new(Cell::new(false));
    let ctl_pill_sync: PillSync = Rc::new(RefCell::new(None));
    let ctl_player_click_cb: Rc<dyn Fn()> = {
        let show_m = Rc::clone(show_mpris_view);
        let title_w = title_label.downgrade();
        let active_w = Rc::downgrade(active_window_title);
        let wp_w = wp_area.downgrade();
        let ps_w = Rc::downgrade(&ctl_pill_sync);
        let rst_w = Rc::downgrade(reset_hover_on_window_cb);
        let ctl_hov_w = Rc::downgrade(&ctl_player_hover);
        Rc::new(move || {
            let next = MprisService::cycle_shared_source_or_window();
            show_m.set(next);
            if !next {
                if let Some(ch) = ctl_hov_w.upgrade() {
                    ch.set(false);
                }
                if let Some(rst) = rst_w.upgrade()
                    && let Some(f) = rst.borrow().as_ref()
                {
                    f();
                }
            }
            if let Some(lbl) = title_w.upgrade() {
                if next {
                    let track = MprisService::get_current_track();
                    let t = if track.title.is_empty() {
                        "No media playing".to_string()
                    } else if track.artist.is_empty() {
                        track.title
                    } else {
                        format!("{} - {}", track.artist, track.title)
                    };
                    lbl.set_text(&t);
                } else if let Some(aw) = active_w.upgrade() {
                    let cur = aw.borrow().clone();
                    lbl.set_text(if cur.is_empty() { "wiredos" } else { &cur });
                }
            }
            if let Some(wp) = wp_w.upgrade() {
                wp.queue_draw();
            }
            if let Some(ps) = ps_w.upgrade()
                && let Some(f) = ps.borrow().as_ref()
            {
                f();
            }
        })
    };
    let ctl_player_icon = make_glyph_area(
        20,
        18.0,
        Rc::clone(&ctl_player_glyph),
        Rc::clone(&ctl_player_hover),
        Rc::clone(&ctl_player_pop),
        1.1,
        Some(ctl_player_click_cb),
    );
    ctl_player_icon.set_margin_end(4);
    pill_controls.append(&ctl_player_icon);

    pill_overlay.add_overlay(&pill_controls);
    pill_overlay.set_measure_overlay(&pill_controls, false);

    // 3. Notch-integrated M3 Expressive OSD overlay (hidden / 0 Hz at rest)
    let osd_state = Rc::new(RefCell::new(
        crate::surfaces::overlays::osd::OsdStateMachine::default(),
    ));
    let osd_area = DrawingArea::new();
    osd_area.set_hexpand(true);
    osd_area.set_vexpand(true);
    osd_area.set_can_target(false);
    osd_area.set_visible(false);
    {
        let osd_draw = Rc::clone(&osd_state);
        osd_area.set_draw_func(move |_, cr, w, h| {
            let st = osd_draw.borrow();
            if !st.is_visible() {
                return;
            }
            let pal = ThemePalette::load();
            crate::surfaces::overlays::osd::draw_notch_osd_pill(
                cr,
                f64::from(w),
                f64::from(h),
                &st,
                &pal,
            );
        });
    }
    pill_overlay.add_overlay(&osd_area);
    pill_overlay.set_measure_overlay(&osd_area, false);

    let pill_click = GestureClick::new();
    let pill_ctl_vis = pill_controls.downgrade();
    pill_click.connect_released(move |_, _, _, _| {
        if pill_ctl_vis.upgrade().is_some_and(|c| c.is_visible()) {
            return;
        }
        let _ = crate::shell::ipc_server::send_ipc_command("toggle dashboard");
    });
    pill_overlay.add_controller(pill_click);
    top_row.append(&pill_overlay);

    PillParts {
        wp_area,
        title_label,
        ctl_state,
        pill_controls,
        ctl_artwork,
        ctl_prev,
        ctl_slider,
        ctl_next,
        ctl_mode_glyph,
        ctl_mode,
        ctl_player_glyph,
        ctl_pill_sync,
        ctl_player_icon,
        osd_area,
        osd_state,
    }
}
