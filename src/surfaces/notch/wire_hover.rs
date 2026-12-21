//! Controladores de hover del notch: cuerpo + strip (`DefaultView.expandedState`).
use super::*;

#[allow(clippy::too_many_arguments)]
pub(super) fn wire_hover(
    window: &gtk4::ApplicationWindow,
    config: &Rc<RefCell<NotchSurfaceConfig>>,
    overlay: &Overlay,
    hover_hitbox: &Box,
    hover_state: &Rc<Cell<bool>>,
    parent_hovered: &Rc<Cell<bool>>,
    child_hover_cb: &Rc<RefCell<Option<HoverObserver>>>,
    runtime: &Rc<RefCell<RevealRuntime>>,
    retarget_default_width: &Rc<dyn Fn()>,
    sync_media_hover_timer: &Rc<dyn Fn()>,
    default_notification_view: &Rc<RefCell<Option<NotchNotificationView>>>,
    notification_view: &Rc<RefCell<Option<NotchNotificationView>>>,
) {
    let notch_hover_ctrl = gtk4::EventControllerMotion::new();
    let hover_in = Rc::downgrade(hover_state);
    let parent_in = Rc::downgrade(parent_hovered);
    let cb_in = Rc::downgrade(child_hover_cb);
    let rt_in = Rc::downgrade(runtime);
    let cfg_in = Rc::downgrade(config);
    let sync_in = Rc::downgrade(sync_media_hover_timer);
    let retarget_in = Rc::downgrade(retarget_default_width);
    notch_hover_ctrl.connect_enter(move |_, _, _| {
        if let Some(h) = hover_in.upgrade() {
            h.set(true);
        }
        if let (Some(h), Some(p), Some(cb)) =
            (hover_in.upgrade(), parent_in.upgrade(), cb_in.upgrade())
            && let Some(f) = cb.borrow().as_ref()
        {
            f(h.get() || p.get());
        }
        if let (Some(rt), Some(cfg)) = (rt_in.upgrade(), cfg_in.upgrade()) {
            set_surface_mouse_over(&rt, &cfg, true, true);
        }
        if let Some(sync_fn) = sync_in.upgrade() {
            sync_fn();
        }
        if let Some(ret_fn) = retarget_in.upgrade() {
            ret_fn();
        }
    });

    let hover_out = Rc::downgrade(hover_state);
    let parent_out = Rc::downgrade(parent_hovered);
    let cb_out = Rc::downgrade(child_hover_cb);
    let rt_out = Rc::downgrade(runtime);
    let cfg_out = Rc::downgrade(config);
    let sync_out = Rc::downgrade(sync_media_hover_timer);
    let retarget_out = Rc::downgrade(retarget_default_width);
    notch_hover_ctrl.connect_leave(move |_| {
        if let Some(h) = hover_out.upgrade() {
            h.set(false);
        }
        if let (Some(h), Some(p), Some(cb)) =
            (hover_out.upgrade(), parent_out.upgrade(), cb_out.upgrade())
            && let Some(f) = cb.borrow().as_ref()
        {
            f(h.get() || p.get());
        }
        if let (Some(rt), Some(cfg)) = (rt_out.upgrade(), cfg_out.upgrade()) {
            set_surface_mouse_over(&rt, &cfg, true, false);
        }
        if let Some(sync_fn) = sync_out.upgrade() {
            sync_fn();
        }
        if let Some(ret_fn) = retarget_out.upgrade() {
            ret_fn();
        }
    });
    overlay.add_controller(notch_hover_ctrl);

    // plus arrow-key notification paging (`Up`/`Left` prev, `Down`/`Right` next) when >1 popup.
    {
        let key_ctrl = EventControllerKey::new();
        let hov_k = Rc::downgrade(hover_state);
        let phov_k = Rc::downgrade(parent_hovered);
        let def_nv_k = Rc::downgrade(default_notification_view);
        let pop_nv_k = Rc::downgrade(notification_view);
        key_ctrl.connect_key_pressed(move |_, key, _, _| {
            let expanded = hov_k.upgrade().is_some_and(|h| h.get())
                || phov_k.upgrade().is_some_and(|p| p.get());
            let delta = match key {
                gdk::Key::Up | gdk::Key::Left => Some(-1),
                gdk::Key::Down | gdk::Key::Right => Some(1),
                _ => None,
            };
            if let Some(d) = delta {
                let stepped_pop = pop_nv_k
                    .upgrade()
                    .and_then(|c| c.try_borrow().ok().and_then(|b| b.clone()))
                    .is_some_and(|nv| nv.step_page(d));
                let stepped_def = !stepped_pop
                    && def_nv_k
                        .upgrade()
                        .and_then(|c| c.try_borrow().ok().and_then(|b| b.clone()))
                        .is_some_and(|nv| nv.step_page(d));
                if stepped_pop || stepped_def {
                    return glib::Propagation::Stop;
                }
            }
            let track = MprisService::get_current_track();
            let has_player = !track.dbus_name.is_empty();
            match default_view_media_key_action(
                key,
                expanded,
                has_player,
                track.can_seek,
                track.can_go_previous,
                track.can_go_next,
                track.position_us,
                track.duration_us,
            ) {
                Some(DefaultViewMediaKeyAction::TogglePlaying) => {
                    MprisService::play_pause();
                    glib::Propagation::Stop
                }
                Some(DefaultViewMediaKeyAction::SeekUs(pos_us)) => {
                    MprisService::seek(pos_us);
                    glib::Propagation::Stop
                }
                Some(DefaultViewMediaKeyAction::Previous) => {
                    MprisService::previous();
                    glib::Propagation::Stop
                }
                Some(DefaultViewMediaKeyAction::Next) => {
                    MprisService::next();
                    glib::Propagation::Stop
                }
                None => glib::Propagation::Proceed,
            }
        });
        window.add_controller(key_ctrl);
    }

    // 2) Thin edge hover strip (`notchMouseAreaHover`) to unhide hidden notch.
    // The hitbox sits ABOVE the content overlay and covers the island body,
    // includes `notchHovered`, therefore strip enter/leave must drive the
    // same width expansion as the body controller.
    let strip_hover_ctrl = gtk4::EventControllerMotion::new();
    let rt_s_in = Rc::downgrade(runtime);
    let cfg_s_in = Rc::downgrade(config);
    let hov_s_in = Rc::downgrade(hover_state);
    let sync_s_in = Rc::downgrade(sync_media_hover_timer);
    let ret_s_in = Rc::downgrade(retarget_default_width);
    strip_hover_ctrl.connect_enter(move |_, _, _| {
        if let (Some(rt), Some(cfg)) = (rt_s_in.upgrade(), cfg_s_in.upgrade()) {
            set_surface_mouse_over(&rt, &cfg, false, true);
        }
        if let Some(h) = hov_s_in.upgrade() {
            h.set(true);
        }
        if let Some(f) = sync_s_in.upgrade() {
            f();
        }
        if let Some(f) = ret_s_in.upgrade() {
            f();
        }
    });
    let rt_s_out = Rc::downgrade(runtime);
    let cfg_s_out = Rc::downgrade(config);
    let hov_s_out = Rc::downgrade(hover_state);
    let sync_s_out = Rc::downgrade(sync_media_hover_timer);
    let ret_s_out = Rc::downgrade(retarget_default_width);
    strip_hover_ctrl.connect_leave(move |_| {
        if let (Some(rt), Some(cfg)) = (rt_s_out.upgrade(), cfg_s_out.upgrade()) {
            set_surface_mouse_over(&rt, &cfg, false, false);
        }
        if let Some(h) = hov_s_out.upgrade() {
            h.set(false);
        }
        if let Some(f) = sync_s_out.upgrade() {
            f();
        }
        if let Some(f) = ret_s_out.upgrade() {
            f();
        }
    });
    hover_hitbox.add_controller(strip_hover_ctrl);
}
