//! BarSurface — clúster battery: sincronización de la UI de batería y su

use super::*;

impl BarSurface {
    pub(super) fn sync_battery_ui(state: &Rc<BarShellState>, animate: bool) {
        let snap = state.battery_snap.borrow().clone();
        let show_bat_cfg = state.bg_config.borrow().show_battery;
        state
            .widgets
            .battery_btn
            .set_visible(should_show_bar_battery(&snap, show_bat_cfg));
        if state.bat_popup_open.get() {
            state.widgets.battery_btn.set_tooltip_text(None);
        } else {
            state
                .widgets
                .battery_btn
                .set_tooltip_text(Some(&battery_tooltip_text(&snap)));
        }

        let target_deg = battery_arc_target_deg(snap.available, snap.percentage);
        if animate {
            let mut anim = state.bat_anim.borrow_mut();
            if (anim.target - target_deg).abs() > 0.1 {
                let dur_ms = if Motion::load().duration(1.0) > 0 {
                    400
                } else {
                    0
                };
                if dur_ms == 0 {
                    anim.angle_deg = target_deg;
                    anim.from = target_deg;
                    anim.target = target_deg;
                    anim.active = false;
                } else {
                    anim.from = anim.angle_deg;
                    anim.target = target_deg;
                    anim.start_us = -1;
                    let need_tick = !anim.active;
                    anim.active = true;
                    drop(anim);
                    if need_tick {
                        let anim_weak = Rc::downgrade(&state.bat_anim);
                        let dur_us = f64::from(dur_ms) * 1000.0;
                        state
                            .widgets
                            .battery_area
                            .add_tick_callback(move |w, clock| {
                                let Some(anim_rc) = anim_weak.upgrade() else {
                                    return glib::ControlFlow::Break;
                                };
                                let now = clock.frame_time();
                                let mut a = anim_rc.borrow_mut();
                                if !a.active {
                                    return glib::ControlFlow::Break;
                                }
                                if a.start_us < 0 {
                                    a.start_us = now;
                                }
                                let t = ((now - a.start_us) as f64 / dur_us).clamp(0.0, 1.0);
                                let eased = ws_out_cubic(t);
                                a.angle_deg = a.from + (a.target - a.from) * eased;
                                w.queue_draw();
                                if t >= 1.0 {
                                    a.angle_deg = a.target;
                                    a.active = false;
                                    return glib::ControlFlow::Break;
                                }
                                glib::ControlFlow::Continue
                            });
                    }
                }
            }
        }
        state.widgets.battery_area.queue_draw();

        // Sync popup details + PowerProfile buttons
        let pal = ThemePalette::load();
        let (cr, cg, cb) = battery_color_rgb(&pal, snap.available, snap.percentage);
        let color_css = format!(
            "#{:02x}{:02x}{:02x}",
            (cr * 255.0).round() as u8,
            (cg * 255.0).round() as u8,
            (cb * 255.0).round() as u8
        );

        let ui = &state.bat_pop_ui;
        ui.details_card.set_visible(snap.available);
        // 36 + popupPadding * 2` — inner column height tracks availability
        // (details card 60 + spacing 4 + profiles 36).
        state
            .bat_popup
            .set_content_size(264, if snap.available { 100 } else { 36 });
        if snap.available {
            ui.detail_icon.set_markup(&format!(
                "<span font_desc='Phosphor-Bold 24px' foreground='{}'>{}</span>",
                color_css,
                battery_detail_glyph(snap.available, snap.is_plugged_in, snap.percentage)
            ));
            let title = if snap.is_plugged_in {
                if snap.is_charging {
                    i18n::t("battery.charging")
                } else {
                    i18n::t("battery.full")
                }
            } else {
                i18n::t("battery.on_battery")
            };
            let sub = if snap.is_plugged_in {
                if !snap.time_to_full.is_empty() {
                    i18n::t("battery.full_in").replace("%1", &snap.time_to_full)
                } else {
                    i18n::t("battery.fully_charged")
                }
            } else if !snap.time_to_empty.is_empty() {
                i18n::t("battery.remaining").replace("%1", &snap.time_to_empty)
            } else {
                String::new()
            };
            ui.detail_title.set_text(&title);
            ui.detail_sub.set_text(&sub);
            ui.detail_pct.set_markup(&format!(
                "<span foreground='{}'>{}%</span>",
                color_css,
                snap.percentage.round() as i32
            ));
        }

        while let Some(c) = ui.profiles_row.first_child() {
            ui.profiles_row.remove(&c);
        }
        let n = snap.available_profiles.len();
        for (idx, prof) in snap.available_profiles.iter().enumerate() {
            let btn = Button::with_label(power_profile_icon(prof));
            btn.add_css_class("battery-profile-btn");
            btn.set_hexpand(true);
            btn.set_size_request(80, 36);
            if idx == 0 {
                btn.add_css_class("first");
            }
            if idx + 1 == n {
                btn.add_css_class("last");
            }
            if prof == &snap.current_profile {
                btn.add_css_class("selected");
            }
            btn.set_tooltip_text(Some(&power_profile_display_name(prof)));

            let prof_name = prof.clone();
            let st_weak = Rc::downgrade(state);
            btn.connect_clicked(move |_| {
                let _ = set_power_profile(&prof_name);
                if let Some(st) = st_weak.upgrade() {
                    let next = read_battery_snapshot();
                    *st.battery_snap.borrow_mut() = next;
                    Self::sync_battery_ui(&st, false);
                }
            });
            ui.profiles_row.append(&btn);
        }
    }
}
