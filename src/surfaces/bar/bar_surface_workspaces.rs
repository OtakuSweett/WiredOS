//! BarSurface — clúster workspaces: entrada de datos del compositor y
//! sincronización del estado de workspaces (slots, animaciones, iconos)
//! cambios de comportamiento.

use super::*;

impl BarSurface {
    pub fn update_workspaces_from_compositor(
        &self,
        cd: &crate::shared::hypr_ipc::CompositorData,
        compositor_is_niri: bool,
    ) {
        Self::sync_workspaces_state(&self.state, cd, compositor_is_niri);
    }

    pub(super) fn sync_workspaces_state(
        state: &Rc<BarShellState>,
        cd: &crate::shared::hypr_ipc::CompositorData,
        compositor_is_niri: bool,
    ) {
        let ws_cfg = WiredConfig::load_bar_workspaces();
        let _ = compositor_is_niri;
        let dynamic_mode = ws_cfg.dynamic;
        let is_vert = state.bg_config.borrow().is_vertical();
        let mon = cd
            .monitors
            .iter()
            .find(|m| m.name == state.connector)
            .or_else(|| cd.monitors.iter().find(|m| m.focused))
            .or_else(|| cd.monitors.first());

        let mon_name = mon
            .map(|m| m.name.as_str())
            .unwrap_or(state.connector.as_str());
        let active_ws_id = mon.map(|m| m.active_workspace_id).unwrap_or(1);
        let mon_w = mon.map(|m| m.width).unwrap_or(1920);
        let mon_h = mon.map(|m| m.height).unwrap_or(1080);

        let special_name = mon.and_then(workspaces_special_name);
        let is_special = special_name.is_some();
        state.widgets.ws_inner_overlay.set_visible(!is_special);
        state.widgets.ws_special_btn.set_visible(is_special);
        if let Some(sp) = special_name {
            state.widgets.ws_special_name.set_text(&sp);
            state.widgets.ws_special_name.set_visible(!is_vert);
        }

        let group = workspaces_group_for_monitor(mon_name, active_ws_id, ws_cfg.shown);
        let (slot_ids, occ_flags, active_slot_idx) = workspaces_compute_slots(
            dynamic_mode,
            ws_cfg.shown,
            group,
            active_ws_id,
            &cd.workspaces,
            &cd.workspace_occupation,
        );

        let need_rebuild = state
            .widgets
            .ws_rendered_sig
            .borrow()
            .as_ref()
            .is_none_or(|(prev_ids, prev_vert)| *prev_ids != slot_ids || *prev_vert != is_vert);

        if need_rebuild {
            *state.widgets.ws_rendered_sig.borrow_mut() = Some((slot_ids.clone(), is_vert));
            while let Some(ch) = state.widgets.ws_slots_box.first_child() {
                state.widgets.ws_slots_box.remove(&ch);
            }
            let mut new_slots = Vec::with_capacity(slot_ids.len());
            for &ws_id in &slot_ids {
                let wrap = Overlay::new();
                wrap.set_size_request(WS_SLOT_W as i32, WS_H as i32);

                let btn = Button::new();
                btn.add_css_class("ws-btn");
                btn.set_size_request(WS_SLOT_W as i32, WS_H as i32);
                btn.set_cursor_from_name(Some("pointer"));
                let num_label = Label::new(Some(&workspaces_display_num(
                    ws_id,
                    dynamic_mode,
                    ws_cfg.shown,
                )));
                num_label.add_css_class("ws-num");
                num_label.set_halign(gtk4::Align::Center);
                num_label.set_valign(gtk4::Align::Center);
                btn.set_child(Some(&num_label));

                let ipc_w = Rc::downgrade(&state.hypr);
                btn.connect_clicked(move |_| {
                    if let Some(ipc_rc) = ipc_w.upgrade()
                        && let Some(ref ipc_conn) = *ipc_rc.borrow()
                    {
                        let _ = ipc_conn.dispatch(&format!("workspace {ws_id}"));
                    }
                });

                let h_icons_fixed = gtk4::Fixed::new();
                h_icons_fixed.set_can_target(false);
                h_icons_fixed.set_size_request(WS_SLOT_W as i32, WS_H as i32);

                let v_icons_col = Box::new(Orientation::Vertical, 2);
                v_icons_col.set_can_target(false);
                v_icons_col.set_halign(gtk4::Align::End);
                v_icons_col.set_valign(gtk4::Align::Center);
                v_icons_col.set_margin_end(1);

                wrap.set_child(Some(&btn));
                wrap.add_overlay(&h_icons_fixed);
                wrap.add_overlay(&v_icons_col);

                state.widgets.ws_slots_box.append(&wrap);
                new_slots.push(WorkspaceSlot {
                    ws_id,
                    wrap,
                    button: btn,
                    num_label,
                    h_icons_fixed,
                    v_icons_col,
                    last_icons_sig: String::new(),
                });
            }
            *state.widgets.ws_slots.borrow_mut() = new_slots;

            let cnt = slot_ids.len().max(1) as i32;
            if is_vert {
                state
                    .ws_area
                    .set_size_request(WS_H as i32, (WS_SLOT_W as i32) * cnt);
            } else {
                state
                    .ws_area
                    .set_size_request((WS_SLOT_W as i32) * cnt, WS_H as i32);
            }
        }

        // Update slot active/occupied classes, labels, and spatial micro-icons
        let icon_theme = gtk4::gdk::Display::default().map(|d| gtk4::IconTheme::for_display(&d));
        let mut slots = state.widgets.ws_slots.borrow_mut();
        for (idx, slot) in slots.iter_mut().enumerate() {
            let ws_id = slot.ws_id;
            let is_active = ws_id == active_ws_id;
            let is_occ = occ_flags.get(idx).copied().unwrap_or(false);
            slot.num_label
                .set_text(&workspaces_display_num(ws_id, dynamic_mode, ws_cfg.shown));
            if is_active {
                slot.button.add_css_class("active");
                slot.button.remove_css_class("occupied");
            } else if is_occ {
                slot.button.remove_css_class("active");
                slot.button.add_css_class("occupied");
            } else {
                slot.button.remove_css_class("active");
                slot.button.remove_css_class("occupied");
            }

            let empty_slice: &[crate::shared::hypr_ipc::CompositorClient] = &[];
            let clients = cd
                .workspace_windows
                .get(&ws_id)
                .map(Vec::as_slice)
                .unwrap_or(empty_slice);

            if !ws_cfg.show_app_icons || clients.is_empty() {
                if !slot.last_icons_sig.is_empty() {
                    slot.last_icons_sig.clear();
                    while let Some(c) = slot.h_icons_fixed.first_child() {
                        slot.h_icons_fixed.remove(&c);
                    }
                    while let Some(c) = slot.v_icons_col.first_child() {
                        slot.v_icons_col.remove(&c);
                    }
                    slot.h_icons_fixed.set_visible(false);
                    slot.v_icons_col.set_visible(false);
                }
                continue;
            }

            let resolve_fn = |cls: &str| -> Option<String> {
                let guessed =
                    crate::shared::app_search::guess_icon_with(&state.desktop_apps, cls, |name| {
                        icon_theme.as_ref().is_some_and(|t| t.has_icon(name))
                    });
                if guessed.is_empty() || guessed == "image-missing" {
                    return None;
                }
                let valid = std::path::Path::new(&guessed).is_file()
                    || icon_theme.as_ref().is_some_and(|t| t.has_icon(&guessed));
                if valid {
                    Some(guessed)
                } else {
                    icon_theme
                        .as_ref()
                        .is_some_and(|t| t.has_icon("application-x-executable"))
                        .then(|| "application-x-executable".to_owned())
                }
            };

            if is_vert {
                slot.h_icons_fixed.set_visible(false);
                let (icons, size) = workspaces_vertical_icons_with(clients, resolve_fn);
                let sig = format!("V:{size}:{}", icons.join("|"));
                if slot.last_icons_sig != sig {
                    slot.last_icons_sig = sig;
                    while let Some(c) = slot.v_icons_col.first_child() {
                        slot.v_icons_col.remove(&c);
                    }
                    for ic in &icons {
                        let img = if std::path::Path::new(ic).is_file() {
                            Image::from_file(ic)
                        } else {
                            Image::from_icon_name(ic)
                        };
                        img.set_pixel_size(size);
                        img.set_size_request(size, size);
                        slot.v_icons_col.append(&img);
                    }
                }
                slot.v_icons_col.set_visible(!icons.is_empty());
            } else {
                slot.v_icons_col.set_visible(false);
                let positions = workspaces_horizontal_icon_positions_with(
                    clients, mon_w, mon_h, WS_SLOT_W, resolve_fn,
                );
                let mut sig = String::from("H:");
                for (ic, x, y) in &positions {
                    use std::fmt::Write;
                    let _ = write!(sig, "{ic}@{x:.0},{y:.0};");
                }
                if slot.last_icons_sig != sig {
                    slot.last_icons_sig = sig;
                    while let Some(c) = slot.h_icons_fixed.first_child() {
                        slot.h_icons_fixed.remove(&c);
                    }
                    for (ic, x, y) in &positions {
                        let img = if std::path::Path::new(ic).is_file() {
                            Image::from_file(ic)
                        } else {
                            Image::from_icon_name(ic)
                        };
                        img.set_pixel_size(10);
                        img.set_size_request(10, 10);
                        slot.h_icons_fixed.put(&img, *x, *y);
                    }
                }
                slot.h_icons_fixed.set_visible(!positions.is_empty());
            }
            let _ = &slot.wrap;
        }
        drop(slots);

        // Animate stretchy active workspace highlight (`OutSine`, `anim/3` &
        // `anim`) and the occupied capsules (`OutQuad`, `anim - 100`) using
        // Weak only
        let target_idx = active_slot_idx as f64;
        let max_idx = slot_ids.len().saturating_sub(1) as f64;
        let ranges = workspaces_occupied_ranges(&occ_flags);
        // 100)`; `Behavior enabled: Config.animDuration > 0` → duration 0
        // snaps instantly (`AnimTrack::set_target`).
        let cap_dur_ms = {
            let motion = Motion::load();
            motion.duration(1.0).saturating_sub(100)
        };
        let (r#gen, cap_gen) = {
            let mut st = state.ws_anim.borrow_mut();
            st.occupied = occ_flags;
            st.vertical = is_vert;
            st.idx1 = st.idx1.min(max_idx);
            st.idx2 = st.idx2.min(max_idx);
            let r#gen = if (st.target - target_idx).abs() > f64::EPSILON {
                st.r#gen += 1;
                st.from1 = st.idx1;
                st.from2 = st.idx2;
                st.target = target_idx;
                st.t0 = -1;
                Some(st.r#gen)
            } else {
                None
            };
            // destroys the extra delegates instantly (truncate); growing
            // creates new delegates instantly at their final value (fresh
            // tracks with `current == target` never animate).
            st.caps.truncate(ranges.len());
            let now = glib::monotonic_time();
            let mut caps_changed = false;
            while st.caps.len() < ranges.len() {
                let (s, e) = ranges[st.caps.len()];
                st.caps.push(WsCapAnim {
                    x: AnimTrack::new(s as f64 * WS_SLOT_W, EasingCurve::OutQuad),
                    w: AnimTrack::new((e - s + 1) as f64 * WS_SLOT_W, EasingCurve::OutQuad),
                });
            }
            for (i, (s, e)) in ranges.iter().enumerate() {
                caps_changed |= st.caps[i]
                    .x
                    .set_target(*s as f64 * WS_SLOT_W, cap_dur_ms, now);
                caps_changed |= st.caps[i].w.set_target(
                    (*e as f64 - *s as f64 + 1.0) * WS_SLOT_W,
                    cap_dur_ms,
                    now,
                );
            }
            let cap_gen = if caps_changed {
                st.cap_gen += 1;
                Some(st.cap_gen)
            } else {
                None
            };
            (r#gen, cap_gen)
        };
        state.ws_area.queue_draw();
        state.widgets.ws_bg_area.queue_draw();

        if let Some(r#gen) = r#gen {
            let motion = Motion::load();
            let slow_us = (f64::from(motion.duration(1.0)) * 1000.0).max(1.0);
            let fast_us = (f64::from(motion.duration(1.0 / 3.0)) * 1000.0).max(1.0);
            let anim_weak = Rc::downgrade(&state.ws_anim);
            let area_weak = state.ws_area.downgrade();
            state.ws_area.add_tick_callback(move |_, clock| {
                let (Some(anim_rc), Some(area)) = (anim_weak.upgrade(), area_weak.upgrade()) else {
                    return glib::ControlFlow::Break;
                };
                let now = clock.frame_time();
                let mut st = anim_rc.borrow_mut();
                if st.r#gen != r#gen {
                    return glib::ControlFlow::Break;
                }
                if st.t0 < 0 {
                    st.t0 = now;
                }
                let el = (now - st.t0) as f64;
                let p1 = ws_out_sine((el / fast_us).clamp(0.0, 1.0));
                let p2 = ws_out_sine((el / slow_us).clamp(0.0, 1.0));
                st.idx1 = st.from1 + (st.target - st.from1) * p1;
                st.idx2 = st.from2 + (st.target - st.from2) * p2;
                drop(st);
                area.queue_draw();
                if el >= slow_us {
                    glib::ControlFlow::Break
                } else {
                    glib::ControlFlow::Continue
                }
            });
        }

        if let Some(cap_gen) = cap_gen {
            let anim_weak = Rc::downgrade(&state.ws_anim);
            let area_weak = state.ws_area.downgrade();
            state.ws_area.add_tick_callback(move |_, clock| {
                let (Some(anim_rc), Some(area)) = (anim_weak.upgrade(), area_weak.upgrade()) else {
                    return glib::ControlFlow::Break;
                };
                let now = clock.frame_time();
                let mut st = anim_rc.borrow_mut();
                if st.cap_gen != cap_gen {
                    return glib::ControlFlow::Break;
                }
                let mut any_active = false;
                for cap in st.caps.iter_mut() {
                    any_active |= cap.x.advance(now);
                    any_active |= cap.w.advance(now);
                }
                drop(st);
                area.queue_draw();
                if any_active {
                    glib::ControlFlow::Continue
                } else {
                    glib::ControlFlow::Break
                }
            });
        }
    }
}
