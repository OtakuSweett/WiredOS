//! Controles del overview: navegación teclado, selección, ciclo
//! de espacios, contador, glow, thumbnails y firma de polling.

use super::data::overview_matching_indices;
use super::geom::step_workspace_in_group;
use super::state::OverviewUi;
use super::*;

thread_local! {
    static ACTIVE_OVERVIEW_UI: RefCell<Option<Weak<OverviewUi>>> = const { RefCell::new(None) };
}

impl OverviewUi {
    pub(super) fn query(&self) -> String {
        self.entry.text().to_string()
    }

    fn selected_addr(&self) -> Option<String> {
        let sh = self.shared.borrow();
        if sh.selected_idx < 0 || sh.selected_idx >= sh.match_addrs.len() as i32 {
            None
        } else {
            Some(sh.match_addrs[sh.selected_idx as usize].clone())
        }
    }

    /// Captures live window thumbnails on a background thread via
    /// `hyprland_toplevel_export_manager_v1` and updates the overview cells.
    pub(super) fn request_thumbnail_refresh(self: &Rc<Self>) {
        let targets = {
            let mut sh = self.shared.borrow_mut();
            if sh.capture_in_flight || sh.capture_targets.is_empty() {
                return;
            }
            sh.capture_in_flight = true;
            sh.capture_targets.clone()
        };
        ACTIVE_OVERVIEW_UI.with(|cell| {
            *cell.borrow_mut() = Some(Rc::downgrade(self));
        });
        std::thread::spawn(move || {
            let captured = crate::shell::toplevel_capture::capture_windows(&targets);
            glib::MainContext::default().invoke(move || {
                let Some(ui) = ACTIVE_OVERVIEW_UI
                    .with(|cell| cell.borrow().as_ref().and_then(|w| w.upgrade()))
                else {
                    return;
                };
                {
                    let mut sh = ui.shared.borrow_mut();
                    sh.capture_in_flight = false;
                    for item in captured {
                        if item.width > 0 && item.height > 0 {
                            let bytes = glib::Bytes::from_owned(item.rgba);
                            let pb = Pixbuf::from_bytes(
                                &bytes,
                                gtk4::gdk_pixbuf::Colorspace::Rgb,
                                true,
                                8,
                                item.width,
                                item.height,
                                item.width * 4,
                            );
                            sh.thumbnails.insert(item.address, pb);
                        }
                    }
                    for (addr, center_icon, corner_icon) in sh.delegate_icons.iter() {
                        let has_thumb = sh.thumbnails.contains_key(addr);
                        center_icon.set_visible(!has_thumb);
                        if let Some(ci) = corner_icon {
                            ci.set_visible(has_thumb);
                        }
                    }
                }
                for area in ui.shared.borrow().delegate_areas.iter() {
                    area.queue_draw();
                }
            });
        });
    }

    /// Recompute matches on query change without a compositor re-query.
    /// Recomputes the fuzzy-match list from the current query. Returns
    /// `false` when the shared state cell was temporarily borrowed by a
    /// re-entrant signal path so the caller can defer to the next idle tick
    /// instead of panicking (zero `BorrowMutError` rule).
    pub(super) fn recompute_matches(&self) -> bool {
        let q = self.query().to_lowercase();
        let matches = {
            let Ok(sh) = self.shared.try_borrow() else {
                return false;
            };
            overview_matching_indices(&sh.windows, &q)
        };
        {
            let Ok(mut sh) = self.shared.try_borrow_mut() else {
                return false;
            };
            sh.match_addrs = matches
                .iter()
                .map(|&i| sh.windows[i].address.clone())
                .collect();
            sh.selected_idx = if sh.match_addrs.is_empty() { -1 } else { 0 };
        }
        if let Ok(sh) = self.shared.try_borrow() {
            for area in sh.delegate_areas.iter() {
                area.queue_draw();
            }
        }
        self.update_counter();
        self.update_glow();
        true
    }

    fn select_match(&self, delta: i32) {
        let len = self.shared.borrow().match_addrs.len();
        if len == 0 {
            return;
        }
        {
            let mut sh = self.shared.borrow_mut();
            let cur = if sh.selected_idx < 0 {
                0
            } else {
                sh.selected_idx
            };
            sh.selected_idx = (cur + delta).rem_euclid(len as i32);
        }
        for area in self.shared.borrow().delegate_areas.iter() {
            area.queue_draw();
        }
        self.update_counter();
        self.update_glow();
    }

    /// then focus the matched window (`Qt.callLater` equivalent). If no search
    /// query is active, close the overview and switch to `selected_ws`.
    fn navigate_selected(&self) {
        let query_empty = self.query().trim().is_empty();
        let sh = self.shared.borrow();
        if query_empty {
            let target_ws = if sh.selected_ws > 0 {
                sh.selected_ws
            } else {
                sh.active_ws
            };
            let active_ws = sh.active_ws;
            drop(sh);
            if target_ws != active_ws {
                let ipc = Rc::clone(&self.ipc);
                crate::surfaces::effects::morph::close_immediate_and_then(move || {
                    if let Some(conn) = ipc.borrow().as_ref() {
                        let _ = conn.dispatch(&format!("workspace {}", target_ws));
                    }
                });
            } else {
                crate::surfaces::effects::morph::request_close();
            }
            return;
        }
        if sh.match_addrs.is_empty() || sh.selected_idx < 0 {
            return;
        }
        let addr = sh.match_addrs[sh.selected_idx as usize].clone();
        drop(sh);
        let ipc = Rc::clone(&self.ipc);
        crate::surfaces::effects::morph::close_immediate_and_then(move || {
            if let Some(conn) = ipc.borrow().as_ref() {
                let _ = conn.dispatch(&format!("focuswindow address:{}", addr));
            }
        });
    }

    /// Moves the workspace selection highlight (`selected_ws`) within the
    /// monitor's workspace group with wraparound, without switching workspaces
    /// until Enter or double-click.
    fn cycle_ws(&self, delta: i32) {
        let shown =
            crate::shell::config::WiredConfig::qml_module_integer("workspaces", "shown", 10).max(1);
        let mut sh = self.shared.borrow_mut();
        let current = if sh.selected_ws > 0 {
            sh.selected_ws
        } else {
            sh.active_ws
        };
        let next = step_workspace_in_group(current, delta, sh.group, shown);
        sh.selected_ws = next;
        if let Some(ind) = sh.indicator.as_ref() {
            ind.queue_draw();
        }
    }

    pub(super) fn handle_key(&self, keyval: gdk::Key, shift: bool) -> bool {
        let text = self.entry.text().to_string();
        let cols = self.shared.borrow().cols.max(1);
        match keyval {
            gdk::Key::Escape => {
                if !text.is_empty() {
                    self.entry.set_text("");
                } else {
                    crate::surfaces::effects::morph::request_close();
                }
                true
            }
            gdk::Key::Return | gdk::Key::KP_Enter => {
                self.navigate_selected();
                true
            }
            gdk::Key::Up => {
                if text.is_empty() {
                    self.cycle_ws(-cols);
                } else {
                    self.select_match(-1);
                }
                true
            }
            gdk::Key::Down => {
                if text.is_empty() {
                    self.cycle_ws(cols);
                } else {
                    self.select_match(1);
                }
                true
            }
            gdk::Key::Tab => {
                if text.is_empty() {
                    self.cycle_ws(if shift { -1 } else { 1 });
                } else {
                    self.select_match(if shift { -1 } else { 1 });
                }
                true
            }
            gdk::Key::ISO_Left_Tab => {
                if text.is_empty() {
                    self.cycle_ws(-1);
                } else {
                    self.select_match(-1);
                }
                true
            }
            gdk::Key::Left => {
                if text.is_empty() {
                    self.cycle_ws(-1);
                } else {
                    self.select_match(-1);
                }
                true
            }
            gdk::Key::Right => {
                if text.is_empty() {
                    self.cycle_ws(1);
                } else {
                    self.select_match(1);
                }
                true
            }
            _ => false,
        }
    }

    pub(super) fn update_counter(&self) {
        if self.query().trim().is_empty() {
            self.counter.set_visible(false);
            return;
        }
        self.counter.set_visible(true);
        let sh = self.shared.borrow();
        let total = sh.match_addrs.len();
        let text = if total > 0 {
            format!("{}/{}", sh.selected_idx.max(0) + 1, total)
        } else {
            "0".to_string()
        };
        self.counter.set_text(&text);
        if total > 0 {
            self.counter.remove_css_class("ov-match-counter-none");
            self.counter.add_css_class("ov-match-counter");
        } else {
            self.counter.remove_css_class("ov-match-counter");
            self.counter.add_css_class("ov-match-counter-none");
        }
    }

    /// 0.6 opacity, 4px outside the delegate, hidden while dragging.
    pub(super) fn update_glow(&self) {
        if self.shared.borrow().dragging {
            self.glow.set_visible(false);
            return;
        }
        let addr = self.selected_addr();
        let layout_hit = addr.and_then(|a| {
            self.shared
                .borrow()
                .layout
                .iter()
                .find(|(la, _, _, _, _)| *la == a)
                .map(|(_, x, y, w, h)| (*x, *y, *w, *h))
        });
        if let Some((x, y, w, h)) = layout_hit {
            self.glow
                .set_size_request((w + 8.0).round() as i32, (h + 8.0).round() as i32);
            self.grid.move_(&self.glow, x - 4.0, y - 4.0);
            self.glow.set_visible(true);
            self.glow.queue_draw();
            return;
        }
        self.glow.set_visible(false);
    }

    /// Compositor signature for the poll refresh.
    pub(super) fn compute_signature(&self) -> String {
        let guard = self.ipc.borrow();
        let Some(conn) = guard.as_ref() else {
            if let Some(niri) = crate::shared::niri_ipc::NiriIpc::new() {
                let raw_w = niri.workspaces();
                let raw_c = niri.windows();
                return format!("{raw_w:?}|{raw_c:?}");
            }
            if let Some(sway) = crate::shared::sway_ipc::SwayIpc::new() {
                let raw_w = sway.workspaces();
                let raw_t = sway.tree();
                return format!("{raw_w:?}|{raw_t:?}");
            }
            return String::new();
        };
        let mut sig = String::new();
        if let Ok(clients) = conn.query_clients() {
            for c in clients.iter() {
                sig.push_str(c.get("address").and_then(|v| v.as_str()).unwrap_or(""));
                sig.push('|');
                for field in ["at", "size"] {
                    if let Some(arr) = c.get(field).and_then(|v| v.as_array()) {
                        for v in arr.iter() {
                            sig.push_str(&v.to_string());
                            sig.push(',');
                        }
                    }
                    sig.push(';');
                }
                sig.push_str(
                    c.get("workspace")
                        .and_then(|w| w.get("id"))
                        .and_then(|v| v.as_i64())
                        .map(|v| v.to_string())
                        .unwrap_or_default()
                        .as_str(),
                );
                sig.push_str(
                    c.get("floating")
                        .and_then(|v| v.as_bool())
                        .map(|b| if b { "f" } else { "" })
                        .unwrap_or(""),
                );
                sig.push(';');
            }
        }
        if let Ok(aw) = conn.query_json("activeworkspace") {
            sig.push_str(&aw);
        }
        sig
    }
}
