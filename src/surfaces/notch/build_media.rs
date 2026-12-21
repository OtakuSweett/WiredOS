use super::*;

pub(super) struct MediaParts {
    pub media_revealer: Revealer,
    pub prev_btn: Button,
    pub play_btn: Button,
    pub next_btn: Button,
    pub media_meta: Label,
    pub hover_state: Rc<Cell<bool>>,
    pub parent_hovered: Rc<Cell<bool>>,
    pub pill_sync: PillSync,
    pub child_hover_cb: Rc<RefCell<Option<HoverObserver>>>,
    pub media_hover_timer: Rc<RefCell<Option<glib::SourceId>>>,
    pub default_w_anim: Rc<RefCell<AnimTrack>>,
    pub default_w_tick_active: Rc<Cell<bool>>,
    pub attached_popup_rev: Rc<RefCell<Option<glib::WeakRef<Revealer>>>>,
    pub runtime: Rc<RefCell<RevealRuntime>>,
    pub notification_sync: NotificationSync,
    pub notification_background: Rc<RefCell<Option<StyledRect>>>,
    pub notification_view: Rc<RefCell<Option<NotchNotificationView>>>,
    pub default_notification_view: Rc<RefCell<Option<NotchNotificationView>>>,
}

#[allow(clippy::too_many_arguments)]
pub(super) fn build_media(
    cfg_init: &NotchSurfaceConfig,
    active_window_title: &Rc<RefCell<String>>,
    window: &gtk4::ApplicationWindow,
    outer: &Box,
    root_overlay: &Overlay,
    overlay: &Overlay,
    reveal_revealer: &Revealer,
    hover_hitbox: &Box,
    bg: &DrawingArea,
    content_box: &Box,
    init_ear: i32,
    default_view_has_player: &Rc<Cell<bool>>,
    show_mpris_view: &Rc<Cell<bool>>,
    monitor_focused: &Rc<Cell<bool>>,
    reset_hover_on_window_cb: &PillSync,
    init_w: i32,
    avatar_click: &GestureClick,
    wp_area: &DrawingArea,
    title_label: &Label,
    pill_controls: &Box,
    ctl_pill_sync: &PillSync,
) -> MediaParts {
    let media_revealer = Revealer::new();
    media_revealer.set_transition_type(RevealerTransitionType::SlideDown);
    media_revealer.set_transition_duration(Motion::load().duration(1.0));
    media_revealer.set_reveal_child(false);
    media_revealer.set_visible(false);

    let drawer = Box::new(Orientation::Horizontal, 8);
    drawer.add_css_class("notch-media-drawer");
    drawer.set_halign(gtk4::Align::Center);

    let prev_btn = Button::with_label(icons::PREVIOUS);
    prev_btn.add_css_class("control-btn");
    prev_btn.connect_clicked(|_| MprisService::previous());

    let play_btn = Button::with_label(icons::PLAY);
    play_btn.add_css_class("control-btn");
    let play_weak = play_btn.downgrade();
    play_btn.connect_clicked(move |_| {
        MprisService::play_pause();
        if let Some(btn) = play_weak.upgrade() {
            let cur = btn.label().map(|s| s.to_string()).unwrap_or_default();
            btn.set_label(if cur == icons::PLAY {
                icons::PAUSE
            } else {
                icons::PLAY
            });
        }
    });

    let next_btn = Button::with_label(icons::NEXT);
    next_btn.add_css_class("control-btn");
    next_btn.connect_clicked(|_| MprisService::next());

    drawer.append(&prev_btn);
    drawer.append(&play_btn);
    drawer.append(&next_btn);
    let media_meta = Label::new(Some("No media playing"));
    media_meta.add_css_class("notch-sub");
    media_meta.set_ellipsize(pango::EllipsizeMode::End);
    media_meta.set_max_width_chars(28);
    drawer.append(&media_meta);
    media_revealer.set_child(Some(&drawer));

    let hover_state = Rc::new(Cell::new(false));
    let parent_hovered = Rc::new(Cell::new(false));
    // with `notchHovered && player` the title fades out and the controls
    // fade in inside the same pill). Driven by the hover sync path and the
    // MPRIS listener, never by a polling timer.
    let pill_sync: PillSync = Rc::new(RefCell::new(None));
    {
        let ps_title = title_label.downgrade();
        let ps_ctl = pill_controls.downgrade();
        let ps_hov = Rc::clone(&hover_state);
        let ps_phov = Rc::clone(&parent_hovered);
        let ps_player = Rc::clone(default_view_has_player);
        let ps_show_mpris = Rc::clone(show_mpris_view);
        let ps_mon_f = Rc::clone(monitor_focused);
        let sync: Rc<dyn Fn()> = Rc::new(move || {
            let mpris_allowed = ps_player.get()
                && ps_show_mpris.get()
                && (!crate::shell::config::WiredConfig::notch_mpris_per_monitor()
                    || ps_mon_f.get());
            let on = (ps_hov.get() || ps_phov.get()) && mpris_allowed;
            if let Some(t) = ps_title.upgrade() {
                t.set_visible(!on);
            }
            if let Some(c) = ps_ctl.upgrade() {
                c.set_visible(on);
            }
        });
        *pill_sync.borrow_mut() = Some(sync.clone());
        *ctl_pill_sync.borrow_mut() = Some(sync.clone());
        sync();
    }
    {
        let has_pl = Rc::clone(default_view_has_player);
        let show_m = Rc::clone(show_mpris_view);
        let mon_f = Rc::clone(monitor_focused);
        let title_w = title_label.downgrade();
        let active_w = Rc::downgrade(active_window_title);
        let wp_w = wp_area.downgrade();
        let ps_w = Rc::downgrade(&pill_sync);
        let rst_w = Rc::downgrade(reset_hover_on_window_cb);
        avatar_click.connect_released(move |_, _, _, _| {
            let mpris_avail = has_pl.get()
                && (!crate::shell::config::WiredConfig::notch_mpris_per_monitor() || mon_f.get());
            if mpris_avail {
                let next = MprisService::cycle_shared_source_or_window();
                show_m.set(next);
                if !next
                    && let Some(rst) = rst_w.upgrade()
                    && let Some(f) = rst.borrow().as_ref()
                {
                    f();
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
            } else {
                let _ = crate::shell::ipc_server::send_ipc_command("user cycle");
            }
        });
    }
    let child_hover_cb: Rc<RefCell<Option<HoverObserver>>> = Rc::new(RefCell::new(None));
    let media_hover_timer: Rc<RefCell<Option<glib::SourceId>>> = Rc::new(RefCell::new(None));
    let default_w_anim = Rc::new(RefCell::new(AnimTrack::new(
        f64::from(init_w + init_ear * 2),
        EasingCurve::OutCubic,
    )));
    let default_w_tick_active = Rc::new(Cell::new(false));
    let attached_popup_rev: Rc<RefCell<Option<glib::WeakRef<Revealer>>>> =
        Rc::new(RefCell::new(None));

    let init_ctx = NotchContentContext {
        bar_position: cfg_init.bar_position.clone(),
        notch_position: cfg_init.position.clone(),
        bar_pinned: cfg_init.bar_pinned_on_startup,
        bar_available_on_fullscreen: cfg_init.bar_available_on_fullscreen,
        notch_keep_hidden: cfg_init.keep_hidden,
        notch_theme: NotchTheme::from_str_cfg(&cfg_init.theme),
        ..NotchContentContext::default()
    };
    let runtime = Rc::new(RefCell::new(RevealRuntime {
        reveal_revealer: reveal_revealer.clone(),
        hover_hitbox: hover_hitbox.clone(),
        bg_drawing: bg.clone(),
        context: init_ctx,
        notch_hover: false,
        hitbox_hover: false,
        hide_delay_timer: None,
        open_on_hover_cb: None,
    }));
    let notification_sync = Rc::new(RefCell::new(None));
    let notification_background = Rc::new(RefCell::new(None));
    let notification_view = Rc::new(RefCell::new(None));
    let default_notification_view: Rc<RefCell<Option<NotchNotificationView>>> =
        Rc::new(RefCell::new(None));

    overlay.add_overlay(content_box);
    overlay.set_measure_overlay(content_box, true);
    overlay.set_clip_overlay(content_box, true);
    reveal_revealer.set_child(Some(overlay));
    root_overlay.set_child(Some(reveal_revealer));
    root_overlay.add_overlay(hover_hitbox);
    root_overlay.set_measure_overlay(hover_hitbox, false);
    outer.append(root_overlay);
    window.set_child(Some(outer));

    MediaParts {
        media_revealer,
        prev_btn,
        play_btn,
        next_btn,
        media_meta,
        hover_state,
        parent_hovered,
        pill_sync,
        child_hover_cb,
        media_hover_timer,
        default_w_anim,
        default_w_tick_active,
        attached_popup_rev,
        runtime,
        notification_sync,
        notification_background,
        notification_view,
        default_notification_view,
    }
}
