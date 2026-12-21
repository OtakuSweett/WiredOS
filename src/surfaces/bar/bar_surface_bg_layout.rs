//! BarSurface — apply_bg_layout: aplicación del BarBgConfig a la
//! geometría del layer shell, overlays, dock, botones, workspaces y

use super::*;

impl BarSurface {
    pub(super) fn apply_bg_layout(state: &BarShellState) {
        let cfg = state.bg_config.borrow();
        let window = &state.window;
        for edge in [Edge::Top, Edge::Bottom, Edge::Left, Edge::Right] {
            window.set_anchor(edge, false);
            window.set_margin(edge, 0);
        }
        let edge_m = cfg.frame_offset() + cfg.outer_margin();
        let hitbox = cfg.hitbox_size();
        let is_vert = cfg.is_vertical();

        state.outer_overlay.set_hexpand(!is_vert);
        state.outer_overlay.set_vexpand(is_vert);
        state.revealer.set_hexpand(!is_vert);
        state.revealer.set_vexpand(is_vert);
        state.bg_overlay.set_hexpand(!is_vert);
        state.bg_overlay.set_vexpand(is_vert);
        state.bg_overlay.set_margin_top(0);
        state.bg_overlay.set_margin_bottom(0);
        state.bg_overlay.set_margin_start(0);
        state.bg_overlay.set_margin_end(0);
        state.root_box.set_hexpand(!is_vert);
        state.root_box.set_vexpand(is_vert);
        state.root_box.set_halign(if is_vert {
            gtk4::Align::Center
        } else {
            gtk4::Align::Fill
        });
        state.root_box.set_valign(if is_vert {
            gtk4::Align::Fill
        } else {
            gtk4::Align::Center
        });

        match cfg.position.as_str() {
            "bottom" => {
                window.set_anchor(Edge::Bottom, true);
                window.set_anchor(Edge::Left, true);
                window.set_anchor(Edge::Right, true);
                window.set_margin(Edge::Left, edge_m);
                window.set_margin(Edge::Right, edge_m);
                state.bg_overlay.set_margin_bottom(edge_m);
                state
                    .revealer
                    .set_transition_type(RevealerTransitionType::SlideUp);
                state.hover_strip.set_halign(gtk4::Align::Fill);
                state.hover_strip.set_valign(gtk4::Align::End);
                state.hover_strip.set_size_request(-1, hitbox);
            }
            "left" => {
                window.set_anchor(Edge::Left, true);
                window.set_anchor(Edge::Top, true);
                window.set_anchor(Edge::Bottom, true);
                window.set_margin(Edge::Top, edge_m);
                window.set_margin(Edge::Bottom, edge_m);
                state.bg_overlay.set_margin_start(edge_m);
                state
                    .revealer
                    .set_transition_type(RevealerTransitionType::SlideRight);
                state.hover_strip.set_halign(gtk4::Align::Start);
                state.hover_strip.set_valign(gtk4::Align::Fill);
                state.hover_strip.set_size_request(hitbox, -1);
            }
            "right" => {
                window.set_anchor(Edge::Right, true);
                window.set_anchor(Edge::Top, true);
                window.set_anchor(Edge::Bottom, true);
                window.set_margin(Edge::Top, edge_m);
                window.set_margin(Edge::Bottom, edge_m);
                state.bg_overlay.set_margin_end(edge_m);
                state
                    .revealer
                    .set_transition_type(RevealerTransitionType::SlideLeft);
                state.hover_strip.set_halign(gtk4::Align::End);
                state.hover_strip.set_valign(gtk4::Align::Fill);
                state.hover_strip.set_size_request(hitbox, -1);
            }
            _ => {
                window.set_anchor(Edge::Top, true);
                window.set_anchor(Edge::Left, true);
                window.set_anchor(Edge::Right, true);
                window.set_margin(Edge::Left, edge_m);
                window.set_margin(Edge::Right, edge_m);
                state.bg_overlay.set_margin_top(edge_m);
                state
                    .revealer
                    .set_transition_type(RevealerTransitionType::SlideDown);
                state.hover_strip.set_halign(gtk4::Align::Fill);
                state.hover_strip.set_valign(gtk4::Align::Start);
                state.hover_strip.set_size_request(-1, hitbox);
            }
        }

        let pad = cfg.padding();
        let spad = cfg.shadow_pad();
        state
            .root_box
            .set_margin_top(pad + if cfg.position == "bottom" { spad } else { 0 });
        state.root_box.set_margin_bottom(
            pad + if !matches!(cfg.position.as_str(), "bottom" | "left" | "right") {
                spad
            } else {
                0
            },
        );
        state
            .root_box
            .set_margin_start(pad + if cfg.position == "right" { spad } else { 0 });
        state
            .root_box
            .set_margin_end(pad + if cfg.position == "left" { spad } else { 0 });

        state.widgets.pin_btn.set_visible(cfg.show_pin_button);
        state
            .widgets
            .integrated_dock_wrap
            .set_visible(cfg.integrated_dock);

        let (min_w, min_h) = integrated_dock_preferred_dimensions(is_vert, 28);
        if is_vert {
            state
                .widgets
                .integrated_dock_scroll
                .set_size_request(min_w, -1);
            state
                .widgets
                .integrated_dock_scroll
                .set_policy(PolicyType::Never, PolicyType::External);
            state
                .widgets
                .integrated_dock_scroll
                .set_propagate_natural_width(false);
            state
                .widgets
                .integrated_dock_scroll
                .set_propagate_natural_height(true);
            state
                .widgets
                .integrated_dock_scroll
                .set_min_content_height(min_h);
            state
                .widgets
                .integrated_dock_scroll
                .set_max_content_height(360);
            state
                .widgets
                .integrated_dock_items_box
                .set_orientation(Orientation::Vertical);
            state.widgets.integrated_dock_items_box.set_margin_top(4);
            state.widgets.integrated_dock_items_box.set_margin_bottom(4);
            state.widgets.integrated_dock_items_box.set_margin_start(0);
            state.widgets.integrated_dock_items_box.set_margin_end(0);
        } else {
            state
                .widgets
                .integrated_dock_scroll
                .set_size_request(-1, min_h);
            state
                .widgets
                .integrated_dock_scroll
                .set_policy(PolicyType::External, PolicyType::Never);
            state
                .widgets
                .integrated_dock_scroll
                .set_propagate_natural_width(true);
            state
                .widgets
                .integrated_dock_scroll
                .set_propagate_natural_height(false);
            state
                .widgets
                .integrated_dock_scroll
                .set_min_content_width(min_w);
            state
                .widgets
                .integrated_dock_scroll
                .set_max_content_width(480);
            state
                .widgets
                .integrated_dock_items_box
                .set_orientation(Orientation::Horizontal);
            state.widgets.integrated_dock_items_box.set_margin_start(4);
            state.widgets.integrated_dock_items_box.set_margin_end(4);
            state.widgets.integrated_dock_items_box.set_margin_top(0);
            state.widgets.integrated_dock_items_box.set_margin_bottom(0);
        }
        state.widgets.integrated_dock_bg.queue_draw();

        state.widgets.clock_h_row.set_visible(!is_vert);
        state.widgets.clock_v_col.set_visible(is_vert);
        state.widgets.clock_bg.queue_draw();
        state
            .widgets
            .logo_btn
            .update_config(launcher_button_config(&cfg));
        state
            .widgets
            .power_btn
            .update_config(power_button_config(&cfg));

        Self::rebuild_root_layout_if_changed(state, &cfg, is_vert);

        let tray_orient = if is_vert {
            Orientation::Vertical
        } else {
            Orientation::Horizontal
        };
        state.systray.inner_box.set_orientation(tray_orient);
        state.systray.visible_box.set_orientation(tray_orient);
        state.systray.pill_bg_area.queue_draw();
        state.systray.chevron_area.queue_draw();
        state.widgets.ws_slots_box.set_orientation(tray_orient);
        state.widgets.ws_special_name.set_visible(!is_vert);
        state.widgets.ws_bg_area.queue_draw();
        {
            let count = state.widgets.ws_slots.borrow().len().max(1) as i32;
            state.ws_anim.borrow_mut().vertical = is_vert;
            if is_vert {
                state
                    .ws_area
                    .set_size_request(WS_H as i32, (WS_SLOT_W as i32) * count);
            } else {
                state
                    .ws_area
                    .set_size_request((WS_SLOT_W as i32) * count, WS_H as i32);
            }
            state.ws_area.queue_draw();
        }

        // bindings to `bar.barPosition` and `Config.bar.frame*`; push the
        // current context into every bar popup (called from construction and
        // from `refresh_bg` on config/orientation changes).
        {
            let cfg = state.bg_config.borrow();
            let pos = BarPopupPosition::parse(&cfg.position);
            state.layout.layout_popup.set_bar_context(
                pos,
                cfg.frame_enabled,
                cfg.contain_bar,
                cfg.frame_thickness,
            );
            state.ctrl.ctrl_popup.set_bar_context(
                pos,
                cfg.frame_enabled,
                cfg.contain_bar,
                cfg.frame_thickness,
            );
            state.bat_popup.set_bar_context(
                pos,
                cfg.frame_enabled,
                cfg.contain_bar,
                cfg.frame_thickness,
            );
            state.clock.clock_pop.set_bar_context(
                pos,
                cfg.frame_enabled,
                cfg.contain_bar,
                cfg.frame_thickness,
            );
            state.systray.overflow_pop.set_bar_context(
                pos,
                cfg.frame_enabled,
                cfg.contain_bar,
                cfg.frame_thickness,
            );
            // Tanda 2 (user request): let the grab exclude the bar strip so a
            // visible tray icon can be dragged into the open overflow popup.
            state.systray.overflow_pop.set_bar_window(&state.window);
            let mon = state.monitor.borrow().clone();
            let edge_m = cfg.frame_offset() + cfg.outer_margin();
            for pop in [
                &state.layout.layout_popup,
                &state.ctrl.ctrl_popup,
                &state.bat_popup,
                &state.clock.clock_pop,
                &state.systray.overflow_pop,
            ] {
                pop.set_placement(mon.as_ref(), edge_m, &cfg.position);
            }
        }
    }
}
