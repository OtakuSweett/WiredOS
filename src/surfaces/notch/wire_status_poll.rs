use super::*;

#[allow(clippy::too_many_arguments)]
pub(super) fn wire_status_poll(
    default_view_net_connected: &Rc<Cell<bool>>,
    default_view_bat_state: &Rc<RefCell<Option<(i32, bool)>>>,
    top_row: &Box,
    net_glyph: &Rc<Cell<&'static str>>,
    net_area: &DrawingArea,
    bat_area: &DrawingArea,
    retarget_default_width: &Rc<dyn Fn()>,
) {
    {
        let animate_badge_width = |area: &DrawingArea, target_w: i32| {
            let start_w = area.width_request().max(0);
            if target_w > 0 {
                area.set_visible(true);
            }
            let dur = Motion::load().duration(1.0);
            if dur == 0 || start_w == target_w {
                area.set_size_request(target_w, 24);
                area.set_visible(target_w > 0);
                area.queue_draw();
                return;
            }
            let t0 = area
                .frame_clock()
                .map_or_else(glib::monotonic_time, |fc| fc.frame_time());
            let area_w = area.downgrade();
            area.add_tick_callback(move |a, clock| {
                let Some(ar) = area_w.upgrade() else {
                    return glib::ControlFlow::Break;
                };
                let p = (((clock.frame_time() - t0) as f64) / (f64::from(dur) * 1000.0))
                    .clamp(0.0, 1.0);
                let eased = crate::shell::animation::Motion::ease_out_back(p, 1.70158);
                let cur = (f64::from(start_w) + f64::from(target_w - start_w) * eased)
                    .round()
                    .max(0.0) as i32;
                ar.set_size_request(cur, 24);
                ar.queue_draw();
                if p >= 1.0 {
                    ar.set_size_request(target_w, 24);
                    ar.set_visible(target_w > 0);
                    ar.queue_draw();
                    glib::ControlFlow::Break
                } else {
                    let _ = a;
                    glib::ControlFlow::Continue
                }
            });
        };

        let net_w = net_area.downgrade();
        let net_glyph_w = Rc::downgrade(net_glyph);
        let net_conn_w = Rc::downgrade(default_view_net_connected);
        let bat_area_w = bat_area.downgrade();
        let bat_state_w = Rc::downgrade(default_view_bat_state);
        let retarget_nb = Rc::downgrade(retarget_default_width);
        let refresh_status = Rc::new(move || {
            if let (Some(b_area), Some(b_rc)) = (bat_area_w.upgrade(), bat_state_w.upgrade()) {
                let next_bat = read_battery_state();
                if *b_rc.borrow() != next_bat {
                    let was_avail = b_rc.borrow().is_some();
                    *b_rc.borrow_mut() = next_bat;
                    let now_avail = next_bat.is_some();
                    if was_avail != now_avail {
                        animate_badge_width(&b_area, if now_avail { 24 } else { 0 });
                        if let Some(retarget) = retarget_nb.upgrade() {
                            retarget();
                        }
                    } else {
                        b_area.queue_draw();
                    }
                }
            }

            let net_cb = net_w.clone();
            let glyph_cb = net_glyph_w.clone();
            let conn_cb = net_conn_w.clone();
            let ret_cb = retarget_nb.clone();
            crate::shell::backend::async_call(
                "network.status",
                serde_json::json!({}),
                move |res| {
                    let (Some(area), Some(g_rc), Some(c_rc)) =
                        (net_cb.upgrade(), glyph_cb.upgrade(), conn_cb.upgrade())
                    else {
                        return;
                    };
                    let (connected, icon) = match res.ok() {
                        Some(ref status) => {
                            let ethernet = status
                                .get("ethernet")
                                .and_then(serde_json::Value::as_bool)
                                .unwrap_or(false);
                            let wifi_present = status
                                .get("wifi")
                                .and_then(serde_json::Value::as_bool)
                                .unwrap_or(true);
                            let wifi_conn = status
                                .get("wifi_status")
                                .and_then(serde_json::Value::as_str)
                                == Some("connected");
                            let strength = status
                                .get("strength")
                                .and_then(serde_json::Value::as_u64)
                                .unwrap_or(0);
                            (
                                ethernet || (wifi_present && wifi_conn),
                                default_view_network_icon(ethernet, strength),
                            )
                        }
                        None => (false, icons::WIFI_NONE),
                    };
                    let prev_conn = c_rc.replace(connected);
                    let prev_icon = g_rc.replace(icon);
                    if prev_conn != connected {
                        animate_badge_width(&area, if connected { 20 } else { 0 });
                        if let Some(retarget) = ret_cb.upgrade() {
                            retarget();
                        }
                    } else if prev_icon != icon {
                        area.queue_draw();
                    }
                },
            );
        });
        refresh_status();
        unsafe {
            top_row.set_data("notch_status_refresh", refresh_status);
        }
    }
}
