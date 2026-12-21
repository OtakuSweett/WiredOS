//! BarSurface — rebuild del root_box según la firma de layout

use super::*;

impl BarSurface {
    pub(super) fn rebuild_root_layout_if_changed(
        state: &BarShellState,
        cfg: &BarBgConfig,
        is_vert: bool,
    ) {
        let slot = cfg.integrated_dock_slot();
        let layout_sig = (is_vert, cfg.integrated_dock, slot);
        if state.last_layout_sig.get() != Some(layout_sig) {
            state.last_layout_sig.set(Some(layout_sig));
            let detach = |w: &gtk4::Widget| {
                if let Some(p) = w.parent().and_then(|p| p.downcast::<Box>().ok()) {
                    p.remove(w);
                }
            };
            detach(state.widgets.logo_btn.widget.upcast_ref());
            detach(state.widgets.ws_pill_wrap.upcast_ref());
            detach(state.widgets.layout_btn.upcast_ref());
            detach(state.widgets.pin_btn.upcast_ref());
            detach(state.widgets.tray_box.upcast_ref());
            detach(state.widgets.theme_btn.widget.upcast_ref());
            detach(state.widgets.tools_btn.widget.upcast_ref());
            detach(state.widgets.integrated_dock_wrap.upcast_ref());
            detach(state.widgets.controls_btn.upcast_ref());
            detach(state.widgets.battery_btn.upcast_ref());
            detach(state.widgets.clock_btn.upcast_ref());
            detach(state.widgets.power_btn.widget.upcast_ref());
            while let Some(c) = state.root_box.first_child() {
                state.root_box.remove(&c);
            }

            if is_vert {
                state.root_box.set_orientation(Orientation::Vertical);
                state.root_box.set_spacing(4);

                // [LauncherButton, SysTray, filler]; the filler holds ONE
                // absolutely-centered column containing
                // layout/ws/pin/[dock]/controls/battery/clock/power. The dock
                // (:688) is ALWAYS appended after the pin button in vertical
                // bars regardless of `Config.dock.position`
                // (`integratedDockPosition` falls back to "center", :167-168).
                let top_g = Box::new(Orientation::Vertical, 4);
                top_g.set_halign(gtk4::Align::Center);
                top_g.set_valign(gtk4::Align::Start);
                top_g.append(&state.widgets.logo_btn.widget);
                top_g.append(&state.widgets.tray_box);
                if cfg.show_tools_button {
                    top_g.append(&state.widgets.tools_btn.widget);
                }
                if cfg.show_theme_button {
                    top_g.append(&state.widgets.theme_btn.widget);
                }

                let mid_wrap = Box::new(Orientation::Vertical, 0);
                mid_wrap.set_vexpand(true);
                mid_wrap.set_valign(gtk4::Align::Center);
                let mid_g = Box::new(Orientation::Vertical, 4);
                mid_g.set_halign(gtk4::Align::Center);
                mid_g.append(&state.widgets.layout_btn);
                mid_g.append(&state.widgets.ws_pill_wrap);
                mid_g.append(&state.widgets.pin_btn);
                if cfg.integrated_dock {
                    mid_g.append(&state.widgets.integrated_dock_wrap);
                }
                mid_wrap.append(&mid_g);

                let bottom_g = Box::new(Orientation::Vertical, 4);
                bottom_g.set_halign(gtk4::Align::Center);
                bottom_g.set_valign(gtk4::Align::End);
                bottom_g.append(&state.widgets.controls_btn);
                if cfg.show_battery {
                    bottom_g.append(&state.widgets.battery_btn);
                }
                bottom_g.append(&state.widgets.clock_btn);
                bottom_g.append(&state.widgets.power_btn.widget);

                state.root_box.append(&top_g);
                state.root_box.append(&mid_wrap);
                state.root_box.append(&bottom_g);
            } else {
                let mon_w = state
                    .monitor
                    .borrow()
                    .as_ref()
                    .map_or(1920, |m| m.geometry().width());
                let is_narrow = mon_w <= crate::surfaces::notch::NARROW_MONITOR_WIDTH_PX;
                let h_spacing = if is_narrow { 2 } else { 4 };
                state.root_box.set_orientation(Orientation::Horizontal);
                state.root_box.set_spacing(h_spacing);

                let left_g = Box::new(Orientation::Horizontal, h_spacing);
                left_g.set_hexpand(false);
                left_g.set_halign(gtk4::Align::Start);
                left_g.set_valign(gtk4::Align::Center);
                left_g.append(&state.widgets.logo_btn.widget);
                left_g.append(&state.widgets.ws_pill_wrap);
                left_g.append(&state.widgets.layout_btn);
                left_g.append(&state.widgets.pin_btn);
                if cfg.integrated_dock && slot == IntegratedDockSlot::Start {
                    left_g.append(&state.widgets.integrated_dock_wrap);
                }

                let right_g = Box::new(Orientation::Horizontal, h_spacing);
                right_g.set_hexpand(false);
                right_g.set_halign(gtk4::Align::End);
                right_g.set_valign(gtk4::Align::Center);
                if cfg.integrated_dock && slot == IntegratedDockSlot::End {
                    right_g.append(&state.widgets.integrated_dock_wrap);
                }
                if cfg.show_theme_button && !is_narrow {
                    right_g.append(&state.widgets.theme_btn.widget);
                }
                if cfg.show_tools_button && !is_narrow {
                    right_g.append(&state.widgets.tools_btn.widget);
                }
                right_g.append(&state.widgets.tray_box);
                right_g.append(&state.widgets.controls_btn);
                if cfg.show_battery {
                    right_g.append(&state.widgets.battery_btn);
                }
                right_g.append(&state.widgets.clock_btn);
                right_g.append(&state.widgets.power_btn.widget);

                state.root_box.append(&left_g);
                if cfg.integrated_dock && slot == IntegratedDockSlot::Center {
                    let s1 = Box::new(Orientation::Horizontal, 0);
                    s1.set_hexpand(true);
                    let s2 = Box::new(Orientation::Horizontal, 0);
                    s2.set_hexpand(true);
                    state.root_box.append(&s1);
                    state.root_box.append(&state.widgets.integrated_dock_wrap);
                    state.root_box.append(&s2);
                } else {
                    let spacer = Box::new(Orientation::Horizontal, 0);
                    spacer.set_hexpand(true);
                    state.root_box.append(&spacer);
                }
                state.root_box.append(&right_g);
            }
        }
    }
}
