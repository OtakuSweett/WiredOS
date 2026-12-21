use super::*;

pub(super) struct NotifParts {
    pub notif_indicator_silent_obs: Rc<dyn Fn()>,
    pub notif_indicator_sync: NotifIndicatorCallback,
}

pub(super) fn build_notif(content_box: &Box, top_row: &Box) -> NotifParts {
    let notif_ind_hovered = Rc::new(Cell::new(false));
    let notif_ind_has_notifs = Rc::new(Cell::new(false));
    let notif_ind_prev_popups = Rc::new(Cell::new(0usize));
    let notif_ind_shake_t0 = Rc::new(Cell::new(0i64));
    let notif_ind_area = DrawingArea::new();
    notif_ind_area.set_size_request(24, 24);
    notif_ind_area.set_valign(gtk4::Align::Center);
    notif_ind_area.set_halign(gtk4::Align::Center);
    notif_ind_area.set_cursor_from_name(Some("pointer"));
    {
        let hov_w = Rc::downgrade(&notif_ind_hovered);
        let has_w = Rc::downgrade(&notif_ind_has_notifs);
        let shake_w = Rc::downgrade(&notif_ind_shake_t0);
        notif_ind_area.set_draw_func(move |area, cr, w, h| {
            let silent = crate::surfaces::notifications::is_silent();
            let has_notifs = has_w.upgrade().is_some_and(|c| c.get());
            let hovered = hov_w.upgrade().is_some_and(|c| c.get());
            let pal = ThemePalette::load();
            let (glyph, color_hex) =
                notification_indicator_glyph_and_color(silent, has_notifs, hovered, &pal);
            let (r, g, b) = parse_hex_rgb(&color_hex);

            let angle_deg = shake_w
                .upgrade()
                .map(|c| c.get())
                .filter(|&t0| t0 > 0)
                .map(|t0| {
                    let elapsed_ms = ((area
                        .frame_clock()
                        .map_or_else(glib::monotonic_time, |fc| fc.frame_time())
                        - t0) as f64)
                        / 1000.0;
                    if elapsed_ms >= 360.0 {
                        0.0
                    } else {
                        notification_indicator_shake_angle_deg(elapsed_ms)
                    }
                })
                .unwrap_or(0.0);

            crate::components::draw_phosphor_icon(
                cr,
                f64::from(w) * 0.5,
                f64::from(h) * 0.5,
                glyph,
                13.0,
                angle_deg,
                1.0,
                (r, g, b),
            );
        });
    }
    {
        let mot = gtk4::EventControllerMotion::new();
        let hov_e = Rc::downgrade(&notif_ind_hovered);
        let area_e = notif_ind_area.downgrade();
        mot.connect_enter(move |_, _, _| {
            if let (Some(h), Some(a)) = (hov_e.upgrade(), area_e.upgrade()) {
                h.set(true);
                a.queue_draw();
            }
        });
        let hov_l = Rc::downgrade(&notif_ind_hovered);
        let area_l = notif_ind_area.downgrade();
        mot.connect_leave(move |_| {
            if let (Some(h), Some(a)) = (hov_l.upgrade(), area_l.upgrade()) {
                h.set(false);
                a.queue_draw();
            }
        });
        notif_ind_area.add_controller(mot);

        let tap = GestureClick::new();
        tap.set_button(0);
        tap.connect_released(|g, _, _, _| {
            if g.current_button() == gdk::BUTTON_SECONDARY {
                let _ = crate::shell::ipc_server::send_ipc_command("toggle dashboard");
            } else {
                let next = !crate::surfaces::notifications::is_silent();
                crate::surfaces::notifications::set_silent(next);
            }
        });
        notif_ind_area.add_controller(tap);
    }
    let notif_indicator_silent_obs: Rc<dyn Fn()> = {
        let area_w = notif_ind_area.downgrade();
        Rc::new(move || {
            if let Some(area) = area_w.upgrade() {
                area.queue_draw();
            }
        })
    };
    crate::surfaces::notifications::subscribe_silent(&notif_indicator_silent_obs);

    let notif_ind_initialized = Rc::new(Cell::new(false));
    let notif_ind_shaking = Rc::new(Cell::new(false));
    let notif_indicator_sync: NotifIndicatorCallback = {
        let area_w = notif_ind_area.downgrade();
        let has_rc = Rc::clone(&notif_ind_has_notifs);
        let init_rc = Rc::clone(&notif_ind_initialized);
        let prev_rc = Rc::clone(&notif_ind_prev_popups);
        let shake_t0_rc = Rc::clone(&notif_ind_shake_t0);
        let shaking_rc = Rc::clone(&notif_ind_shaking);
        Rc::new(move |popup_count, has_any_notifs| {
            has_rc.set(has_any_notifs);
            let prev = prev_rc.replace(popup_count);
            let first = !init_rc.replace(true);
            let Some(area) = area_w.upgrade() else {
                return;
            };
            if !first && popup_count > prev {
                let now = area
                    .frame_clock()
                    .map_or_else(glib::monotonic_time, |fc| fc.frame_time());
                shake_t0_rc.set(now);
                if !shaking_rc.replace(true) {
                    let t0_w = Rc::downgrade(&shake_t0_rc);
                    let shaking_w = Rc::downgrade(&shaking_rc);
                    area.add_tick_callback(move |a, clock| {
                        let (Some(t0_c), Some(sh_c)) = (t0_w.upgrade(), shaking_w.upgrade()) else {
                            return glib::ControlFlow::Break;
                        };
                        let elapsed_ms = ((clock.frame_time() - t0_c.get()) as f64) / 1000.0;
                        a.queue_draw();
                        if elapsed_ms >= 360.0 {
                            t0_c.set(0);
                            sh_c.set(false);
                            glib::ControlFlow::Break
                        } else {
                            glib::ControlFlow::Continue
                        }
                    });
                }
            } else {
                area.queue_draw();
            }
        })
    };
    top_row.append(&notif_ind_area);

    content_box.append(top_row);

    NotifParts {
        notif_indicator_silent_obs,
        notif_indicator_sync,
    }
}
