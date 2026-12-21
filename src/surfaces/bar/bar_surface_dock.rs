//! BarSurface — clúster dock integrado: actualización de clientes del dock

use super::*;

impl BarSurface {
    pub(crate) fn update_integrated_dock(
        &self,
        clients: &[crate::surfaces::dock::RunningClient],
        active_addr: Option<&str>,
    ) {
        let same_clients = *self.state.dock_raw_clients.borrow() == clients;
        let same_active = self.state.dock_active_addr.borrow().as_deref() == active_addr;
        if same_clients && same_active {
            return;
        }
        *self.state.dock_raw_clients.borrow_mut() = clients.to_vec();
        *self.state.dock_active_addr.borrow_mut() = active_addr.map(str::to_owned);
        Self::render_integrated_dock_items(&self.state);
    }

    pub(super) fn render_integrated_dock_items(state: &Rc<BarShellState>) {
        use crate::surfaces::dock::{DockSurface, DockVisualConfig};
        let cfg = state.bg_config.borrow().clone();
        if !cfg.integrated_dock {
            return;
        }
        let dock_cfg = DockVisualConfig::load();
        let pinned = DockSurface::load_pinned_apps_with(&state.desktop_apps);
        let raw_clients = state.dock_raw_clients.borrow().clone();
        let visible_clients =
            DockSurface::filter_ignored_clients(raw_clients, &dock_cfg.ignored_app_regexes);
        let active_addr = state.dock_active_addr.borrow().clone();
        let next_items = DockSurface::merge_items(
            &pinned,
            &state.desktop_apps,
            &visible_clients,
            active_addr.as_deref(),
        );
        if *state.dock_items.borrow() == next_items {
            return;
        }
        *state.dock_items.borrow_mut() = next_items.clone();

        let is_vert = cfg.is_vertical();
        let tint_icons = WiredConfig::qml_theme_bool("tintIcons", false);
        let container = &state.widgets.integrated_dock_items_box;
        while let Some(child) = container.first_child() {
            container.remove(&child);
        }

        for item in next_items {
            if item.id == "SEPARATOR" {
                let (sw, sh) = integrated_dock_button_dimensions(true, is_vert, 18);
                let sep = Box::new(Orientation::Vertical, 0);
                sep.add_css_class("qml-sep");
                sep.set_size_request(sw, sh);
                sep.set_valign(gtk4::Align::Center);
                sep.set_halign(gtk4::Align::Center);
                container.append(&sep);
                continue;
            }

            let (bw, bh) = integrated_dock_button_dimensions(false, is_vert, 18);
            let (area_w, area_h) = if is_vert { (32, bh) } else { (bw, 32) };

            let btn_wrap = Overlay::new();
            btn_wrap.set_size_request(area_w, area_h);
            btn_wrap.set_valign(gtk4::Align::Center);
            btn_wrap.set_halign(gtk4::Align::Center);
            btn_wrap.set_cursor_from_name(Some("pointer"));
            btn_wrap.set_tooltip_text(Some(&item.name));

            let bg_area = DrawingArea::new();
            bg_area.set_size_request(area_w, area_h);
            bg_area.set_can_target(false);
            btn_wrap.set_child(Some(&bg_area));

            let img = dock_icon_widget(&item.icon_name, tint_icons);
            img.set_pixel_size(18);
            img.set_halign(gtk4::Align::Center);
            img.set_valign(gtk4::Align::Center);
            img.set_can_target(false);
            btn_wrap.add_overlay(&img);

            struct IntDockBtnAnim {
                active: bool,
                hovered: bool,
                pressed: bool,
                bg_alpha: AnimTrack,
                tick_active: bool,
            }
            let init_alpha = integrated_dock_button_bg_alpha(item.is_focused, false, false);
            let btn_anim = Rc::new(RefCell::new(IntDockBtnAnim {
                active: item.is_focused,
                hovered: false,
                pressed: false,
                bg_alpha: AnimTrack::new(init_alpha, EasingCurve::Linear),
                tick_active: false,
            }));

            let active = item.is_focused;
            let show_ind = dock_cfg.show_running_indicators && item.is_running;
            let instance_count = item.window_addresses.len();

            let ba_draw = Rc::downgrade(&btn_anim);
            bg_area.set_draw_func(move |_, cr, w, h| {
                let Some(ba) = ba_draw.upgrade() else {
                    return;
                };
                if w <= 1 || h <= 1 {
                    return;
                }
                let pal = ThemePalette::load();
                let bx = if is_vert { 3.0 } else { 0.0 };
                let by = if is_vert { 0.0 } else { 3.0 };
                let bwf = f64::from(bw);
                let bhf = f64::from(bh);

                let alpha = ba.borrow().bg_alpha.current.clamp(0.0, 1.0);
                if alpha > 0.001 {
                    let (ar, ag, ab) = parse_hex_rgb(&pal.sr_item("overprimary"));
                    let r = styling_radius(-3).min(bwf / 2.0);
                    rounded_rect(cr, bx, by, bwf, bhf, r);
                    cr.set_source_rgba(ar, ag, ab, alpha);
                    let _ = cr.fill();
                }

                // Running instance indicator pills/dots (`min(count, 3)`, `-2px` edge offset)
                if show_ind && instance_count > 0 {
                    let (count, dot_len) = integrated_dock_indicator_layout(instance_count);
                    let (ir, ig, ib, ia) = integrated_dock_indicator_rgba(&pal, active);
                    cr.set_source_rgba(ir, ig, ib, ia);
                    let total = (count as f64) * dot_len + ((count.saturating_sub(1)) as f64) * 2.0;
                    for i in 0..count {
                        let off = (i as f64) * (dot_len + 2.0);
                        if is_vert {
                            let dy = (bhf - total) / 2.0 + off;
                            rounded_rect(cr, 1.0, dy, 4.0, dot_len, 2.0);
                        } else {
                            let dx = (bwf - total) / 2.0 + off;
                            rounded_rect(cr, dx, by + bhf - 2.0, dot_len, 4.0, 2.0);
                        }
                        let _ = cr.fill();
                    }
                }
            });

            fn retarget_btn(ba: &Rc<RefCell<IntDockBtnAnim>>, area: &DrawingArea) {
                let dur = Motion::load().duration_ms / 2;
                let now = glib::monotonic_time();
                let need = {
                    let mut b = ba.borrow_mut();
                    let target = integrated_dock_button_bg_alpha(b.active, b.hovered, b.pressed);
                    b.bg_alpha.set_target(target, dur, now)
                };
                area.queue_draw();
                if need && !ba.borrow().tick_active {
                    ba.borrow_mut().tick_active = true;
                    let ba_t = Rc::downgrade(ba);
                    let ar_t = area.downgrade();
                    area.add_tick_callback(move |_, _| {
                        let (Some(ba), Some(ar)) = (ba_t.upgrade(), ar_t.upgrade()) else {
                            return glib::ControlFlow::Break;
                        };
                        let now = glib::monotonic_time();
                        let still = ba.borrow_mut().bg_alpha.advance(now);
                        ar.queue_draw();
                        if !still {
                            ba.borrow_mut().tick_active = false;
                            glib::ControlFlow::Break
                        } else {
                            glib::ControlFlow::Continue
                        }
                    });
                }
            }

            let motion = EventControllerMotion::new();
            let ba_e = Rc::downgrade(&btn_anim);
            let ar_e = bg_area.downgrade();
            motion.connect_enter(move |_, _, _| {
                if let (Some(ba), Some(ar)) = (ba_e.upgrade(), ar_e.upgrade()) {
                    ba.borrow_mut().hovered = true;
                    retarget_btn(&ba, &ar);
                }
            });
            let ba_l = Rc::downgrade(&btn_anim);
            let ar_l = bg_area.downgrade();
            motion.connect_leave(move |_| {
                if let (Some(ba), Some(ar)) = (ba_l.upgrade(), ar_l.upgrade()) {
                    ba.borrow_mut().hovered = false;
                    ba.borrow_mut().pressed = false;
                    retarget_btn(&ba, &ar);
                }
            });
            btn_wrap.add_controller(motion);

            let click = GestureClick::new();
            click.set_button(0);
            let ba_p = Rc::downgrade(&btn_anim);
            let ar_p = bg_area.downgrade();
            click.connect_pressed(move |_, _, _, _| {
                if let (Some(ba), Some(ar)) = (ba_p.upgrade(), ar_p.upgrade()) {
                    ba.borrow_mut().pressed = true;
                    retarget_btn(&ba, &ar);
                }
            });
            let st_c = Rc::downgrade(state);
            let c_item = item.clone();
            let ba_r = Rc::downgrade(&btn_anim);
            let ar_r = bg_area.downgrade();
            click.connect_released(move |g, _, x, y| {
                if let (Some(ba), Some(ar)) = (ba_r.upgrade(), ar_r.upgrade()) {
                    ba.borrow_mut().pressed = false;
                    retarget_btn(&ba, &ar);
                }
                let inside = g
                    .widget()
                    .map(|w| {
                        x >= 0.0
                            && y >= 0.0
                            && x <= f64::from(w.width())
                            && y <= f64::from(w.height())
                    })
                    .unwrap_or(false);
                if !inside {
                    return;
                }
                let button = g.current_button();
                if button == gdk::BUTTON_MIDDLE {
                    DockSurface::launch_item(&c_item.id, &c_item.exec_cmd, &c_item.name);
                } else if button == gdk::BUTTON_SECONDARY {
                    if let Some(st) = st_c.upgrade() {
                        let cur_pinned = DockSurface::load_pinned_apps_with(&st.desktop_apps);
                        DockSurface::toggle_pin_for_item(&c_item, &cur_pinned);
                        Self::render_integrated_dock_items(&st);
                    }
                } else if button == gdk::BUTTON_PRIMARY
                    && let Some(st) = st_c.upgrade()
                {
                    if c_item.window_addresses.is_empty() {
                        DockSurface::launch_item(&c_item.id, &c_item.exec_cmd, &c_item.name);
                        return;
                    }
                    let idx = {
                        let mut map = st.dock_focus_cycle.borrow_mut();
                        let next = map
                            .get(&c_item.class_match)
                            .map(|prev| (prev + 1) % c_item.window_addresses.len())
                            .unwrap_or(0);
                        map.insert(c_item.class_match.clone(), next);
                        next
                    };
                    if let Some(addr) = c_item.window_addresses.get(idx)
                        && let Some(ref ipc_conn) = *st.hypr.borrow()
                    {
                        let _ = ipc_conn.dispatch(&format!("focuswindow address:{addr}"));
                    }
                }
            });
            btn_wrap.add_controller(click);

            container.append(&btn_wrap);
        }
        state.widgets.integrated_dock_bg.queue_draw();
    }
}
