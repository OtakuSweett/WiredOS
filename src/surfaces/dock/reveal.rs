//! Lógica de reveal y geometría: `compute_reveal`, `update_reveal`,
//! `apply_geometry_and_anchors` y `sync_pin_visual`.

use super::*;

impl DockSurface {
    pub fn should_show_on_screen(cfg: &DockVisualConfig, connector: Option<&str>) -> bool {
        if !cfg.enabled || cfg.theme == "integrated" {
            return false;
        }
        if cfg.screen_list.is_empty() {
            return true;
        }
        connector.is_some_and(|conn| cfg.screen_list.iter().any(|s| s == conn))
    }

    pub fn compute_reveal(
        cfg: &DockVisualConfig,
        pinned: bool,
        hovered: bool,
        has_windows: bool,
        active_window_fullscreen: bool,
    ) -> bool {
        if active_window_fullscreen {
            return cfg.available_on_fullscreen && cfg.hover_to_reveal && hovered;
        }
        if cfg.keep_hidden {
            return cfg.hover_to_reveal && hovered;
        }
        pinned || (cfg.hover_to_reveal && hovered) || !has_windows
    }

    pub fn is_revealed(&self) -> bool {
        self.state.revealed.get()
    }

    pub fn reservation_inputs_part(
        &self,
    ) -> (
        bool,
        crate::surfaces::overlays::reservation::ReservationSide,
        bool,
        i32,
    ) {
        let cfg = self.state.config.borrow();
        let enabled = cfg.enabled
            && cfg.theme != "integrated"
            && Self::should_show_on_screen(&cfg, self.state.connector.as_deref());
        let position = crate::surfaces::overlays::reservation::ReservationSide::from_config(
            &cfg.position,
            crate::surfaces::overlays::reservation::ReservationSide::Bottom,
        );
        let pinned = self.state.pinned.get();
        let dock_height = cfg.height + cfg.edge_side_margin();
        (enabled, position, pinned, dock_height)
    }

    pub fn toggle(&self) {
        let next = !self.state.pinned.get();
        self.state.pinned.set(next);
        Self::sync_pin_visual(&self.state);
        Self::update_reveal(&self.state);
    }

    pub fn refresh(&self) {
        *self.state.pinned_apps.borrow_mut() = Self::load_pinned_apps();
        Self::sync_dock(&self.state);
    }

    pub(super) fn update_reveal(state: &Rc<DockState>) {
        let cfg = state.config.borrow().clone();
        let visible_on_screen = Self::should_show_on_screen(&cfg, state.connector.as_deref());
        if state.window.is_visible() != visible_on_screen {
            state.window.set_visible(visible_on_screen);
        }
        if !visible_on_screen {
            state.revealed.set(false);
            state.revealer.set_reveal_child(false);
            return;
        }

        let want_reveal = Self::compute_reveal(
            &cfg,
            state.pinned.get(),
            state.hovered.get(),
            state.has_windows.get(),
            state.active_window_fullscreen.get(),
        );
        state.revealed.set(want_reveal);
        state
            .revealer
            .set_transition_duration(Motion::load().duration(1.0 / 3.0));
        if state.revealer.reveals_child() != want_reveal {
            state.revealer.set_reveal_child(want_reveal);
        }
    }

    pub(super) fn apply_geometry_and_anchors(state: &Rc<DockState>, cfg: &DockVisualConfig) {
        for edge in [Edge::Top, Edge::Bottom, Edge::Left, Edge::Right] {
            state.window.set_anchor(edge, false);
            state.window.set_margin(edge, 0);
        }

        let cs = cfg.corner_size();
        let edge_off = cfg.total_edge_offset();
        let hitbox = cfg.hover_region_height + cfg.frame_offset();

        if cfg.is_left() {
            state.window.set_anchor(Edge::Left, true);
            state
                .revealer
                .set_transition_type(RevealerTransitionType::SlideRight);

            state.dock_holder.set_margin_start(edge_off);
            state.dock_holder.set_margin_end(0);
            state.dock_holder.set_margin_top(10);
            state.dock_holder.set_margin_bottom(10);

            state.hover_strip.set_halign(gtk4::Align::Start);
            state.hover_strip.set_valign(gtk4::Align::Fill);
            state.hover_strip.set_size_request(hitbox, -1);

            state.content_box.set_orientation(Orientation::Vertical);
            state.content_box.set_spacing(cfg.spacing);
            state.content_holder.set_size_request(cfg.height, -1);
            state.content_box.set_margin_start(0);
            state.content_box.set_margin_end(0);
            state.content_box.set_margin_top(cs + 8);
            state.content_box.set_margin_bottom(cs + 8);
        } else if cfg.is_right() {
            state.window.set_anchor(Edge::Right, true);
            state
                .revealer
                .set_transition_type(RevealerTransitionType::SlideLeft);

            state.dock_holder.set_margin_start(0);
            state.dock_holder.set_margin_end(edge_off);
            state.dock_holder.set_margin_top(10);
            state.dock_holder.set_margin_bottom(10);

            state.hover_strip.set_halign(gtk4::Align::End);
            state.hover_strip.set_valign(gtk4::Align::Fill);
            state.hover_strip.set_size_request(hitbox, -1);

            state.content_box.set_orientation(Orientation::Vertical);
            state.content_box.set_spacing(cfg.spacing);
            state.content_holder.set_size_request(cfg.height, -1);
            state.content_box.set_margin_start(0);
            state.content_box.set_margin_end(0);
            state.content_box.set_margin_top(cs + 8);
            state.content_box.set_margin_bottom(cs + 8);
        } else {
            state.window.set_anchor(Edge::Bottom, true);
            state
                .revealer
                .set_transition_type(RevealerTransitionType::SlideUp);

            state.dock_holder.set_margin_start(10);
            state.dock_holder.set_margin_end(10);
            state.dock_holder.set_margin_top(0);
            state.dock_holder.set_margin_bottom(edge_off);

            state.hover_strip.set_halign(gtk4::Align::Fill);
            state.hover_strip.set_valign(gtk4::Align::End);
            state.hover_strip.set_size_request(-1, hitbox);

            state.content_box.set_orientation(Orientation::Horizontal);
            state.content_box.set_spacing(cfg.spacing);
            state.content_holder.set_size_request(-1, cfg.height);
            state.content_box.set_margin_start(cs + 8);
            state.content_box.set_margin_end(cs + 8);
            state.content_box.set_margin_top(0);
            state.content_box.set_margin_bottom(0);
        }

        state.bg_area.queue_draw();
        state.outline_area.queue_draw();
    }

    pub(super) fn sync_pin_visual(state: &Rc<DockState>) {
        let pinned = state.pinned.get();
        let target = if pinned { 1.0 } else { 0.0 };

        if let Some(btn) = state.pin_button.borrow().as_ref() {
            if pinned {
                btn.add_css_class("pinned");
            } else {
                btn.remove_css_class("pinned");
            }
            let tip = if pinned {
                i18n::t("dock.tooltip.unpin_dock")
            } else {
                i18n::t("dock.tooltip.pin_dock")
            };
            btn.set_tooltip_text(Some(&tip));

            if let Some(area) = btn.child().and_then(|c| c.downcast::<DrawingArea>().ok()) {
                let dur_ms = Motion::load().duration(1.0 / 3.0);
                let now_us = glib::monotonic_time();
                let mut anim = state.pin_anim.borrow_mut();
                if (anim.target - target).abs() > 1e-6 || (anim.progress - target).abs() > 1e-6 {
                    if dur_ms == 0 {
                        anim.progress = target;
                        anim.from = target;
                        anim.target = target;
                        anim.active = false;
                        area.queue_draw();
                    } else {
                        anim.from = anim.progress;
                        anim.target = target;
                        anim.start_us = now_us;
                        let need_tick = !anim.active;
                        anim.active = true;
                        drop(anim);
                        if need_tick {
                            let anim_weak = Rc::downgrade(&state.pin_anim);
                            let dur_us = (dur_ms as f64) * 1000.0;
                            area.add_tick_callback(move |w, _| {
                                let Some(anim_rc) = anim_weak.upgrade() else {
                                    return glib::ControlFlow::Break;
                                };
                                let mut a = anim_rc.borrow_mut();
                                if !a.active {
                                    return glib::ControlFlow::Break;
                                }
                                let t = ((glib::monotonic_time() - a.start_us) as f64 / dur_us)
                                    .clamp(0.0, 1.0);
                                a.progress = a.from + (a.target - a.from) * t;
                                w.queue_draw();
                                if t >= 1.0 {
                                    a.progress = a.target;
                                    a.active = false;
                                    return glib::ControlFlow::Break;
                                }
                                glib::ControlFlow::Continue
                            });
                        }
                    }
                }
            }
        }
    }
}
