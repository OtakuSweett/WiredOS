//! `OverviewUi::rebuild` 1:1 (query compositor + rejilla de
//! cohesión documentada (precedente `build_edit_view` 888L).

use super::css::{aspect_fill_pixbuf, rr_path};
use super::data::{WinInfo, lockscreen_frame_path, overview_matching_indices, parse_clients};
use super::geom::{compute_overview_grid_geom, compute_overview_window_rect};
use super::state::OverviewUi;
use super::*;

impl OverviewUi {
    /// Full rebuild from a fresh compositor query (open + poll change).
    pub(super) fn rebuild(self: &Rc<Self>) {
        let query = self.query();

        // ── Compositor query ──
        let mut active_ws = 1i32;
        let mut monitors: Vec<serde_json::Value> = Vec::new();
        let mut clients_json: Vec<serde_json::Value> = Vec::new();
        if let Some(conn) = self.ipc.borrow().as_ref() {
            if let Ok(aw) = conn.query_json("activeworkspace")
                && let Ok(v) = serde_json::from_str::<serde_json::Value>(&aw)
            {
                active_ws = v.get("id").and_then(|x| x.as_i64()).unwrap_or(1) as i32;
            }
            monitors = conn.query_monitors().unwrap_or_default();
            clients_json = conn.query_clients().unwrap_or_default();
        } else if let Some(niri) = crate::shared::niri_ipc::NiriIpc::new() {
            let raw_o = niri.outputs();
            let raw_w = niri.workspaces();
            let raw_c = niri.windows();
            monitors = crate::shared::niri_ipc::NiriIpc::normalize_outputs(&raw_o, &raw_w);
            clients_json =
                crate::shared::niri_ipc::NiriIpc::normalize_windows(&raw_c, &raw_w, &raw_o);
            if let Some(fw) = monitors.iter().find(|m| {
                m.get("focused")
                    .and_then(serde_json::Value::as_bool)
                    .unwrap_or(false)
            }) {
                active_ws = fw
                    .get("activeWorkspace")
                    .and_then(|w| w.get("id"))
                    .and_then(serde_json::Value::as_i64)
                    .unwrap_or(1) as i32;
            }
        } else if let Some(sway) = crate::shared::sway_ipc::SwayIpc::new() {
            let (norm_o, _, norm_c, _, _) = sway.snapshot();
            monitors = norm_o;
            clients_json = norm_c;
            if let Some(fw) = monitors.iter().find(|m| {
                m.get("focused")
                    .and_then(serde_json::Value::as_bool)
                    .unwrap_or(false)
            }) {
                active_ws = fw
                    .get("activeWorkspace")
                    .and_then(|w| w.get("id"))
                    .and_then(serde_json::Value::as_i64)
                    .unwrap_or(1) as i32;
            }
        }

        let focused = monitors
            .iter()
            .find(|m| m.get("focused").and_then(|v| v.as_bool()).unwrap_or(false));
        let monitor_name = focused
            .and_then(|m| m.get("name").and_then(|v| v.as_str()))
            .unwrap_or("")
            .to_string();
        let monitor_id = focused
            .and_then(|m| m.get("id").and_then(|v| v.as_i64()))
            .unwrap_or(0);
        let raw_w = focused
            .and_then(|m| m.get("width").and_then(|v| v.as_i64()))
            .unwrap_or(1920) as i32;
        let raw_h = focused
            .and_then(|m| m.get("height").and_then(|v| v.as_i64()))
            .unwrap_or(1080) as i32;
        let mon_x = focused
            .and_then(|m| m.get("x").and_then(|v| v.as_i64()))
            .unwrap_or(0) as f64;
        let mon_y = focused
            .and_then(|m| m.get("y").and_then(|v| v.as_i64()))
            .unwrap_or(0) as f64;
        let mon_scale = focused
            .and_then(|m| m.get("scale").and_then(|v| v.as_f64()))
            .unwrap_or(1.0)
            .max(0.1);
        let transform = focused
            .and_then(|m| m.get("transform").and_then(|v| v.as_i64()))
            .unwrap_or(0);
        let vertical_transform = matches!(transform, 1 | 3 | 5 | 7);
        let (mon_w, mon_h) = if vertical_transform {
            (raw_h, raw_w)
        } else {
            (raw_w, raw_h)
        };

        let windows = parse_clients(&clients_json);

        let cfg_rows = crate::shell::config::WiredConfig::qml_module_integer("overview", "rows", 2);
        let cfg_cols =
            crate::shell::config::WiredConfig::qml_module_integer("overview", "columns", 5);
        let cfg_scale = crate::shell::config::WiredConfig::qml_module_value("overview", "scale")
            .and_then(|v| v.as_f64())
            .unwrap_or(0.16);
        let spacing = crate::shell::config::WiredConfig::qml_module_integer(
            "overview",
            "workspaceSpacing",
            8,
        ) as f64;

        let bar_position =
            crate::shell::config::WiredConfig::qml_module_string("bar", "position", "top");
        let pinned =
            crate::shell::config::WiredConfig::qml_module_bool("bar", "pinnedOnStartup", true);
        let show_bg = crate::shell::config::WiredConfig::qml_show_background();
        let bar_reserved = if pinned {
            if show_bg { 44.0 } else { 40.0 }
        } else {
            0.0
        };

        let geom = compute_overview_grid_geom(
            mon_w,
            mon_h,
            mon_scale,
            vertical_transform,
            cfg_rows,
            cfg_cols,
            cfg_scale,
            spacing,
            &bar_position,
            bar_reserved,
        );
        let rows = geom.rows;
        let cols = geom.cols;
        let shown = geom.shown;
        let cell_w = geom.cell_w;
        let cell_h = geom.cell_h;
        let pad = geom.pad;
        let step_x = geom.step_x;
        let step_y = geom.step_y;
        let grid_w = geom.grid_w;
        let grid_h = geom.grid_h;

        let group = if monitor_name == "HDMI-A-2" {
            1
        } else if monitor_name == "DP-2" {
            0
        } else {
            (active_ws - 1).max(0) / shown
        };

        // Wallpaper cache (`TintedWallpaper` source: lockscreen frame).
        let wp_frame = crate::surfaces::wallpaper::resolve_wallpaper_path()
            .as_deref()
            .and_then(lockscreen_frame_path);
        {
            let mut wpc = self.wallpaper.borrow_mut();
            match wp_frame {
                Some(path) => {
                    let key = path.to_string_lossy().into_owned();
                    let changed = wpc.as_ref().map(|(k, _)| *k != key).unwrap_or(true);
                    if changed {
                        let decoded = crate::surfaces::dashboard::load_pixbuf_any_format(&path)
                            .and_then(|pb| {
                                let (pw, ph) =
                                    (pb.width().max(1) as f64, pb.height().max(1) as f64);
                                let scale = (640.0 / pw).min(360.0 / ph).min(1.0);
                                let tw = (pw * scale).round().max(1.0) as i32;
                                let th = (ph * scale).round().max(1.0) as i32;
                                if tw == pb.width() && th == pb.height() {
                                    Some(pb)
                                } else {
                                    pb.scale_simple(tw, th, gtk4::gdk_pixbuf::InterpType::Bilinear)
                                }
                            });
                        *wpc = decoded.map(|pb| (key, pb));
                    }
                }
                None => *wpc = None,
            }
        }
        let wallpaper = self.wallpaper.borrow().as_ref().map(|(_, pb)| pb.clone());

        let q = query.to_lowercase();
        let matches = overview_matching_indices(&windows, &q);
        let match_addrs: Vec<String> = matches
            .iter()
            .map(|&i| windows[i].address.clone())
            .collect();

        {
            let mut sh = self.shared.borrow_mut();
            sh.windows = windows.clone();
            sh.layout.clear();
            sh.active_ws = active_ws;
            if sh.selected_ws <= 0 {
                sh.selected_ws = active_ws;
            }
            sh.monitor_id = monitor_id;
            sh.cols = cols;
            sh.group = group;
            sh.drag_from = -1;
            sh.drag_target = -1;
            sh.dragging = false;
            sh.match_addrs = match_addrs;
            sh.selected_idx = if sh.match_addrs.is_empty() { -1 } else { 0 };
        }

        let pal = crate::theme::ThemePalette::load();

        // ── Rebuild grid children ──
        while let Some(child) = self.grid.first_child() {
            self.grid.remove(&child);
        }
        {
            let mut sh = self.shared.borrow_mut();
            sh.cells.clear();
            sh.delegate_areas.clear();
            sh.delegate_icons.clear();
            sh.capture_targets.clear();
            sh.indicator = None;
        }

        for row in 0..rows {
            for col in 0..cols {
                let ws_value = group * shown + row * cols + col + 1;
                let cell = DrawingArea::new();
                cell.set_size_request((cell_w + pad).round() as i32, (cell_h + pad).round() as i32);
                {
                    let shared = Rc::clone(&self.shared);
                    let wallpaper = wallpaper.clone();
                    let bg = parse_hex_rgb(&pal.background);
                    let outline = parse_hex_rgb(&pal.outline);
                    let radius = styling_radius(2);
                    cell.set_draw_func(move |_, cr, w, h| {
                        let wf = w as f64;
                        let hf = h as f64;
                        let _ = cr.save();
                        rr_path(cr, 0.0, 0.0, wf, hf, radius);
                        cr.clip();
                        cr.set_source_rgb(bg.0, bg.1, bg.2);
                        let _ = cr.paint();
                        if let Some(pb) = wallpaper.as_ref() {
                            aspect_fill_pixbuf(cr, pb, 0.0, 0.0, wf, hf);
                        }
                        let _ = cr.restore();
                        // Border (`:242`): outline while a drag hovers a
                        // different workspace (`hoveredWhileDragging`).
                        let sh = shared.borrow();
                        let drag_hover =
                            sh.dragging && sh.drag_target == ws_value && sh.drag_from != ws_value;
                        if drag_hover {
                            cr.set_source_rgb(outline.0, outline.1, outline.2);
                            cr.set_line_width(2.0);
                            rr_path(cr, 1.0, 1.0, wf - 2.0, hf - 2.0, radius);
                            let _ = cr.stroke();
                        }
                    });
                }
                {
                    let click = gtk4::GestureClick::new();
                    click.set_button(1);
                    let ipc = Rc::clone(&self.ipc);
                    let shared = Rc::clone(&self.shared);
                    click.connect_released(move |_, n_press, _, _| {
                        // `:264-276`: only when not dragging.
                        if shared.borrow().dragging {
                            return;
                        }
                        {
                            let mut sh = shared.borrow_mut();
                            sh.selected_ws = ws_value;
                            if let Some(ind) = sh.indicator.as_ref() {
                                ind.queue_draw();
                            }
                        }
                        if n_press == 2 {
                            // Double click closes the overview immediately and switches.
                            let ipc_c = Rc::clone(&ipc);
                            crate::surfaces::effects::morph::close_immediate_and_then(move || {
                                if let Some(conn) = ipc_c.borrow().as_ref() {
                                    let _ = conn.dispatch(&format!("workspace {}", ws_value));
                                }
                            });
                        }
                    });
                    cell.add_controller(click);
                    cell.set_cursor_from_name(Some("pointer"));
                }
                self.grid.put(
                    &cell,
                    (col as f64 * step_x).round(),
                    (row as f64 * step_y).round(),
                );
                self.shared.borrow_mut().cells.push(cell.clone());
            }
        }

        // Glow behind delegates but above cells (selected match,
        self.grid.put(&self.glow, 0.0, 0.0);

        let min_ws = group * shown;
        let max_ws = (group + 1) * shown;
        let pal_bg = parse_hex_rgb(&pal.background);
        let pal_surface = parse_hex_rgb(&pal.surface);
        let pal_bright = parse_hex_rgb(&pal.surface_bright);
        let pal_over_primary = parse_hex_rgb(&pal.over_primary);
        let pal_tertiary = parse_hex_rgb(&pal.tertiary);
        let pal_error = parse_hex_rgb(&pal.error);
        let win_radius = styling_radius(-2);
        let apps = Rc::clone(&self.apps);
        let idx_windows: Vec<WinInfo> = self.shared.borrow().windows.clone();
        for win in idx_windows.iter() {
            if win.workspace_id <= min_ws || win.workspace_id > max_ws {
                continue;
            }
            if win.monitor_id != monitor_id {
                continue;
            }

            let (init_x, init_y, target_w, target_h) = compute_overview_window_rect(
                win.at,
                win.size,
                win.workspace_id,
                (mon_x, mon_y),
                &bar_position,
                bar_reserved,
                &geom,
            );
            let compact = target_h < 60.0 || target_w < 60.0;
            let col_index = (win.workspace_id - 1).rem_euclid(cols);
            let row_index = ((win.workspace_id - 1).rem_euclid(shown)) / cols;
            let x_off = (step_x * col_index as f64 + pad / 2.0).round();
            let y_off = (step_y * row_index as f64 + pad / 2.0).round();

            if let Some(handle) =
                crate::shell::toplevel_capture::parse_toplevel_handle(&win.address)
            {
                self.shared.borrow_mut().capture_targets.push(
                    crate::shell::toplevel_capture::CaptureTarget {
                        address: win.address.clone(),
                        handle,
                        max_w: target_w.round() as i32,
                        max_h: target_h.round() as i32,
                    },
                );
            }

            self.shared.borrow_mut().layout.push((
                win.address.clone(),
                init_x,
                init_y,
                target_w,
                target_h,
            ));

            let delegate = gtk4::Overlay::new();
            delegate.set_size_request(target_w.round() as i32, target_h.round() as i32);
            let area = DrawingArea::new();
            area.set_hexpand(true);
            area.set_vexpand(true);
            let hovered = Rc::new(Cell::new(false));
            let pressed = Rc::new(Cell::new(false));
            let addr = win.address.clone();
            let is_xwayland = win.xwayland;
            {
                let shared = Rc::clone(&self.shared);
                let hovered = Rc::clone(&hovered);
                let pressed = Rc::clone(&pressed);
                let addr_c = addr.clone();
                area.set_draw_func(move |_, cr, w, h| {
                    let wf = w as f64;
                    let hf = h as f64;
                    let (is_match, is_selected, thumb) = {
                        let sh = shared.borrow();
                        let m = sh.match_addrs.contains(&addr_c);
                        let s = sh.selected_idx >= 0
                            && sh.selected_idx < sh.match_addrs.len() as i32
                            && sh.match_addrs[sh.selected_idx as usize] == addr_c;
                        (m, s, sh.thumbnails.get(&addr_c).cloned())
                    };
                    let _ = cr.save();
                    rr_path(cr, 0.0, 0.0, wf, hf, win_radius);
                    cr.clip();
                    if let Some(pb) = thumb.as_ref() {
                        let pw = pb.width() as f64;
                        let ph = pb.height() as f64;
                        if pw > 0.0 && ph > 0.0 && wf > 0.0 && hf > 0.0 {
                            let _ = cr.save();
                            cr.scale(wf / pw, hf / ph);
                            cr.set_source_pixbuf(pb, 0.0, 0.0);
                            let _ = cr.paint();
                            let _ = cr.restore();
                        }
                        if pressed.get() {
                            cr.set_source_rgba(pal_bright.0, pal_bright.1, pal_bright.2, 0.35);
                            let _ = cr.paint();
                        } else if hovered.get() {
                            cr.set_source_rgba(pal_surface.0, pal_surface.1, pal_surface.2, 0.15);
                            let _ = cr.paint();
                        }
                    } else {
                        // hovered → surface, else background.
                        let (r, g, b) = if pressed.get() {
                            (pal_bright.0, pal_bright.1, pal_bright.2)
                        } else if hovered.get() {
                            (pal_surface.0, pal_surface.1, pal_surface.2)
                        } else {
                            (pal_bg.0, pal_bg.1, pal_bg.2)
                        };
                        cr.set_source_rgb(r, g, b);
                        let _ = cr.paint();
                    }
                    let _ = cr.restore();
                    // `:154-155`: selected → tertiary 3px; match/hovered →
                    // overprimary 2px; else none.
                    let (bc, bw) = if is_selected {
                        (pal_tertiary, 3.0)
                    } else if is_match || hovered.get() {
                        (pal_over_primary, 2.0)
                    } else {
                        ((0.0, 0.0, 0.0), 0.0)
                    };
                    if bw > 0.0 {
                        cr.set_source_rgb(bc.0, bc.1, bc.2);
                        cr.set_line_width(bw);
                        let inset = bw / 2.0;
                        rr_path(cr, inset, inset, wf - bw, hf - bw, win_radius);
                        let _ = cr.stroke();
                    }
                    // XWayland indicator (`:237-247`): 6×6 error dot.
                    if is_xwayland {
                        cr.set_source_rgb(pal_error.0, pal_error.1, pal_error.2);
                        cr.arc(wf - 5.0, 5.0, 3.0, 0.0, std::f64::consts::TAU);
                        let _ = cr.fill();
                    }
                });
            }
            delegate.set_child(Some(&area));

            let has_thumb = self.shared.borrow().thumbnails.contains_key(&win.address);

            // Centered app icon (fallback path; `:174-186`).
            let icon_size = (target_w.min(target_h) * if compact { 0.6 } else { 0.35 })
                .round()
                .max(8.0) as i32;
            let resolved_icon = crate::surfaces::resolve_gtk_icon_for_class(&apps, &win.class);
            let icon = if Path::new(&resolved_icon).is_file() {
                Image::from_file(&resolved_icon)
            } else {
                Image::from_icon_name(&resolved_icon)
            };
            icon.set_pixel_size(icon_size);
            icon.set_halign(gtk4::Align::Center);
            icon.set_valign(gtk4::Align::Center);
            icon.set_visible(!has_thumb);
            delegate.add_overlay(&icon);
            delegate.set_measure_overlay(&icon, false);

            let corner_icon = if !compact {
                let ci = if Path::new(&resolved_icon).is_file() {
                    Image::from_file(&resolved_icon)
                } else {
                    Image::from_icon_name(&resolved_icon)
                };
                ci.set_pixel_size(16);
                ci.set_halign(gtk4::Align::End);
                ci.set_valign(gtk4::Align::End);
                ci.set_margin_end(4);
                ci.set_margin_bottom(4);
                ci.set_opacity(0.85);
                ci.set_visible(has_thumb);
                delegate.add_overlay(&ci);
                delegate.set_measure_overlay(&ci, false);
                Some(ci)
            } else {
                None
            };
            self.shared
                .borrow_mut()
                .delegate_icons
                .push((win.address.clone(), icon, corner_icon));

            // Native tooltip (`:388-409` custom Rectangle → convention).
            let xway_suffix = if win.xwayland { " [XWayland]" } else { "" };
            delegate.set_tooltip_text(Some(&format!(
                "{}\n[{}]{}",
                win.title, win.class, xway_suffix
            )));

            // Hover tracking (`:255-259`).
            {
                let motion = gtk4::EventControllerMotion::new();
                let hovered_in = Rc::clone(&hovered);
                let area_in = area.clone();
                motion.connect_enter(move |_, _, _| {
                    hovered_in.set(true);
                    area_in.queue_draw();
                });
                let hovered_out = Rc::clone(&hovered);
                let area_out = area.clone();
                motion.connect_leave(move |_| {
                    hovered_out.set(false);
                    area_out.queue_draw();
                });
                delegate.add_controller(motion);
            }

            // Clicks (`:364-384`): left → focus (no close); middle → close;
            // double left → close + focus.
            let drag_moved = Rc::new(Cell::new(false));
            {
                let click = gtk4::GestureClick::new();
                click.set_button(0);
                let button = Rc::new(Cell::new(0i32));
                let pressed_c = Rc::clone(&pressed);
                let area_p = area.clone();
                let moved = Rc::clone(&drag_moved);
                let button_p = Rc::clone(&button);
                click.connect_pressed(move |_, btn, _, _| {
                    button_p.set(btn);
                    moved.set(false);
                    pressed_c.set(true);
                    area_p.queue_draw();
                });
                let ipc_ck = Rc::clone(&self.ipc);
                let addr_r = addr.clone();
                let area_r = area.clone();
                let moved_r = Rc::clone(&drag_moved);
                let pressed_r = Rc::clone(&pressed);
                let button_r = Rc::clone(&button);
                click.connect_released(move |_, n_press, _, _| {
                    pressed_r.set(false);
                    area_r.queue_draw();
                    if moved_r.get() {
                        return; // drag drop already handled
                    }
                    let btn = button_r.get();
                    if btn == 2 {
                        // Middle click closes the window (`:377-379`).
                        if let Some(conn) = ipc_ck.borrow().as_ref() {
                            let _ = conn.dispatch(&format!("closewindow address:{}", addr_r));
                        }
                    } else if btn == 1 {
                        if n_press == 2 {
                            // Double click: close overview immediately then focus
                            // (`Qt.callLater` equivalent).
                            let ipc_f = Rc::clone(&ipc_ck);
                            let addr_f = addr_r.clone();
                            crate::surfaces::effects::morph::close_immediate_and_then(move || {
                                if let Some(conn) = ipc_f.borrow().as_ref() {
                                    let _ =
                                        conn.dispatch(&format!("focuswindow address:{}", addr_f));
                                }
                            });
                        } else if let Some(conn) = ipc_ck.borrow().as_ref() {
                            // Single click focuses without closing.
                            let _ = conn.dispatch(&format!("focuswindow address:{}", addr_r));
                        }
                    }
                });
                delegate.add_controller(click);
                delegate.set_cursor_from_name(Some("pointer"));
            }

            // Drag between workspaces (`:249-362`).
            {
                let drag = gtk4::GestureDrag::new();
                let start_x = Rc::new(Cell::new(init_x));
                let start_y = Rc::new(Cell::new(init_y));
                {
                    // drag_begin: mark the drag source.
                    let shared_b = Rc::clone(&self.shared);
                    let from = win.workspace_id;
                    drag.connect_drag_begin(move |_, _, _| {
                        let mut sh = shared_b.borrow_mut();
                        sh.dragging = true;
                        sh.drag_from = from;
                        sh.drag_target = -1;
                    });
                }
                {
                    // drag_update: move the delegate + track the target cell.
                    let shared_u = Rc::clone(&self.shared);
                    let grid_u = self.grid.downgrade();
                    let delegate_u = delegate.clone();
                    let area_u = area.clone();
                    let moved_u = Rc::clone(&drag_moved);
                    let pos_x = Rc::clone(&start_x);
                    let pos_y = Rc::clone(&start_y);
                    let win_ws = win.workspace_id;
                    drag.connect_drag_update(move |_, dx, dy| {
                        moved_u.set(true);
                        let nx = pos_x.get() + dx;
                        let ny = pos_y.get() + dy;
                        if let Some(grid) = grid_u.upgrade() {
                            grid.move_(&delegate_u, nx, ny);
                        }
                        let col = ((nx - x_off + cell_w / 2.0) / step_x).floor() as i32;
                        let row = ((ny - y_off + cell_h / 2.0) / step_y).floor() as i32;
                        let target = if col >= 0 && col < cols && row >= 0 && row < rows {
                            group * shown + row * cols + col + 1
                        } else {
                            win_ws
                        };
                        {
                            let mut sh = shared_u.borrow_mut();
                            sh.drag_target = target;
                        }
                        for cell_area in shared_u.borrow().cells.iter() {
                            cell_area.queue_draw();
                        }
                        area_u.queue_draw();
                    });
                }
                {
                    // drag_end: dispatch the move (`:291-362`).
                    let shared_e = Rc::clone(&self.shared);
                    let ipc_e = Rc::clone(&self.ipc);
                    let grid_e = self.grid.downgrade();
                    let delegate_e = delegate.clone();
                    let moved_e = Rc::clone(&drag_moved);
                    let pos_x = Rc::clone(&start_x);
                    let pos_y = Rc::clone(&start_y);
                    let addr_e = addr.clone();
                    let win_ws = win.workspace_id;
                    let floating = win.floating;
                    drag.connect_drag_end(move |_, dx, dy| {
                        let nx = pos_x.get() + dx;
                        let ny = pos_y.get() + dy;
                        let moved_now = moved_e.get();
                        let moved_pos = nx != init_x || ny != init_y;
                        let target = {
                            let sh = shared_e.borrow();
                            if sh.drag_target != -1 {
                                sh.drag_target
                            } else {
                                let col = ((nx - x_off + cell_w / 2.0) / step_x).floor() as i32;
                                let row = ((ny - y_off + cell_h / 2.0) / step_y).floor() as i32;
                                if col >= 0 && col < cols && row >= 0 && row < rows {
                                    group * shown + row * cols + col + 1
                                } else {
                                    win_ws
                                }
                            }
                        };
                        {
                            let mut sh = shared_e.borrow_mut();
                            sh.dragging = false;
                            sh.drag_from = -1;
                            sh.drag_target = -1;
                        }
                        for cell_area in shared_e.borrow().cells.iter() {
                            cell_area.queue_draw();
                        }
                        let conn = ipc_e.borrow().clone();
                        let Some(conn) = conn else {
                            return;
                        };
                        if target != -1 && target != win_ws {
                            if floating && moved_pos {
                                // `:296-322`: move + exact percentage reposition.
                                let tcol = (target - 1) % cols;
                                let trow = ((target - 1) % shown) / cols;
                                let tx = (step_x * tcol as f64 + pad / 2.0).round();
                                let ty = (step_y * trow as f64 + pad / 2.0).round();
                                let px = (((nx - tx) / cell_w) * 100.0).round() as i32;
                                let py = (((ny - ty) / cell_h) * 100.0).round() as i32;
                                let _ = conn.dispatch(&format!(
                                    "movetoworkspacesilent {}, address:{}",
                                    target, addr_e
                                ));
                                let _ = conn.dispatch(&format!(
                                    "movewindowpixel exact {}% {}%, address:{}",
                                    px, py, addr_e
                                ));
                            } else {
                                let _ = conn.dispatch(&format!(
                                    "movetoworkspacesilent {}, address:{}",
                                    target, addr_e
                                ));
                            }
                            // Reset to the init position (`:325-327`).
                            if let Some(grid) = grid_e.upgrade() {
                                grid.move_(&delegate_e, init_x, init_y);
                            }
                            pos_x.set(init_x);
                            pos_y.set(init_y);
                        } else if floating && moved_now && moved_pos {
                            // `:332-357`: same-workspace floating reposition.
                            let px = (((nx - x_off) / cell_w) * 100.0).round() as i32;
                            let py = (((ny - y_off) / cell_h) * 100.0).round() as i32;
                            let _ = conn.dispatch(&format!(
                                "movewindowpixel exact {}% {}%, address:{}",
                                px, py, addr_e
                            ));
                            // Keep the dragged position (override until the
                            // next poll refresh; documented deviation).
                            pos_x.set(nx);
                            pos_y.set(ny);
                        } else {
                            // Reset position (`:358-361`).
                            if let Some(grid) = grid_e.upgrade() {
                                grid.move_(&delegate_e, init_x, init_y);
                            }
                            pos_x.set(init_x);
                            pos_y.set(init_y);
                        }
                    });
                }
                delegate.add_controller(drag);
            }

            self.grid.put(&delegate, init_x, init_y);
            self.shared.borrow_mut().delegate_areas.push(area.clone());
        }

        {
            let indicator = DrawingArea::new();
            indicator.set_size_request(grid_w.round() as i32, grid_h.round() as i32);
            indicator.set_can_target(false);
            let shared = Rc::clone(&self.shared);
            let active_border = parse_hex_rgb(&pal.sr_item("overprimary"));
            let radius = styling_radius(2);
            indicator.set_draw_func(move |_, cr, _, _| {
                let sh = shared.borrow();
                let highlight_ws = if sh.selected_ws > 0 {
                    sh.selected_ws
                } else {
                    sh.active_ws
                };
                let in_group = highlight_ws - group * shown;
                if in_group < 1 || in_group > shown {
                    return;
                }
                let row = (in_group - 1) / cols;
                let col = (in_group - 1) % cols;
                let x = (step_x * col as f64).round();
                let y = (step_y * row as f64).round();
                let iw = (cell_w + pad).round();
                let ih = (cell_h + pad).round();
                cr.set_source_rgb(active_border.0, active_border.1, active_border.2);
                cr.set_line_width(2.0);
                rr_path(cr, x + 1.0, y + 1.0, iw - 2.0, ih - 2.0, radius);
                let _ = cr.stroke();
            });
            self.grid.put(&indicator, 0.0, 0.0);
            self.shared.borrow_mut().indicator = Some(indicator);
        }

        // Resize containers to the computed grid (morph host already provides
        // the outer `CONTENT_MARGIN` ring and background silhouette).
        let gw = grid_w.round() as i32;
        let gh = grid_h.round() as i32;
        let search_w = gw.clamp(260, 420);
        let search_h = 52;
        self.panel.set_size_request(gw, gh);
        self.grid.set_size_request(gw, gh);
        self.search_wrap.set_size_request(search_w, search_h);

        let total_w = gw.max(search_w);
        let total_h = search_h + 12 + gh;
        crate::surfaces::effects::morph::set_open_size("overview", total_w, total_h);
        if crate::surfaces::effects::morph::is_module_active("overview") {
            crate::surfaces::effects::morph::resize_active_to(total_w, total_h);
        }

        self.update_counter();
        self.update_glow();
        self.request_thumbnail_refresh();
    }
}
