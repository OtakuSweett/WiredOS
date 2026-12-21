//! Columna central (QuickControls + Calendar + scroll interno, 272px).
//! `dashboard/mod.rs`.
use super::*;

// Tuple de retorno: celda del panel QC activo + toggle compartido (los
// consume el wiring de unmap en `new()`).
#[allow(clippy::type_complexity)]
pub(super) fn build_mid_column(widgets_tab: &Box) -> (Rc<Cell<i8>>, Rc<dyn Fn(i8)>) {
    // wifi/bluetooth panel.
    let mid_col = Box::new(Orientation::Vertical, 8);
    mid_col.set_size_request(324, -1);
    mid_col.set_hexpand(false);
    mid_col.set_overflow(gtk4::Overflow::Hidden);
    let q_root = crate::components::StyledRect::new("pane");
    // User request: the Quick Toggles card spans 100% of column 3 so it
    // sits flush with the calendar below it (was centered at natural width).
    q_root.overlay.set_halign(gtk4::Align::Fill);
    q_root.overlay.set_hexpand(true);
    q_root.overlay.add_css_class("dash-pane-box");
    q_root.set_radius(crate::theme::styling_radius(4));
    let q_col = Box::new(Orientation::Vertical, 0);
    q_col.set_margin_start(4);
    q_col.set_margin_end(4);
    q_col.set_margin_top(4);
    q_col.set_margin_bottom(4);
    q_root.set_child(&q_col);

    // radius(0), holding the 5-button row (spacing 4) distributed evenly.
    let q_inner = crate::components::StyledRect::new("internalbg");
    q_inner.overlay.set_hexpand(true);
    q_inner.overlay.set_halign(gtk4::Align::Fill);
    q_inner.set_radius(crate::theme::styling_radius(0));
    let q_row = Box::new(Orientation::Horizontal, 4);
    q_row.set_hexpand(true);
    q_row.set_halign(gtk4::Align::Fill);
    q_row.set_homogeneous(true);
    q_row.set_margin_start(4);
    q_row.set_margin_end(4);
    q_row.set_margin_top(4);
    q_row.set_margin_bottom(4);
    q_inner.set_child(&q_row);
    q_col.append(&q_inner.overlay);

    // that mutually exclusively replaces the Calendar block below `q_root`.
    let panel_pane = crate::components::StyledRect::new("pane");
    panel_pane.overlay.set_vexpand(true);
    panel_pane.overlay.set_hexpand(true);
    panel_pane.overlay.add_css_class("dash-pane-box");
    panel_pane.set_radius(crate::theme::styling_radius(4));
    panel_pane.overlay.set_visible(false);
    let q_panel_bg = crate::components::StyledRect::new("internalbg");
    q_panel_bg.set_radius(crate::theme::styling_radius(0));
    q_panel_bg.overlay.set_vexpand(true);
    q_panel_bg.overlay.set_hexpand(true);
    q_panel_bg.overlay.set_margin_start(4);
    q_panel_bg.overlay.set_margin_end(4);
    q_panel_bg.overlay.set_margin_top(4);
    q_panel_bg.overlay.set_margin_bottom(4);
    let q_sub_box = Box::new(Orientation::Vertical, 0);
    q_sub_box.set_vexpand(true);
    q_sub_box.set_hexpand(true);
    q_sub_box.set_margin_start(8);
    q_sub_box.set_margin_end(8);
    q_sub_box.set_margin_top(8);
    q_sub_box.set_margin_bottom(8);
    q_panel_bg.set_child(&q_sub_box);
    panel_pane.set_child(&q_panel_bg.overlay);

    let qc_states = Rc::new(RefCell::new(QcStates::default()));
    let q_active_panel = Rc::new(Cell::new(-1i8));

    // tooltips are refreshed from `qc_states` by `render_qc`; night/
    // caffeine/game mode/AI by their appliers below.
    let wifi_ctrl = control_button(icons::WIFI_HIGH, &crate::shell::i18n::t("wifi.tooltip_off"));
    let bt_ctrl = control_button(
        icons::BLUETOOTH,
        &crate::shell::i18n::t("controls.bluetooth_off"),
    );
    let night_ctrl = control_button(
        icons::MOON,
        &crate::shell::i18n::t("controls.night_light_off"),
    );
    let caf_ctrl = control_button(
        icons::CAFFEINE,
        &crate::shell::i18n::t("controls.caffeine_off"),
    );
    let game_ctrl = control_button(
        icons::GAME_MODE,
        &crate::shell::i18n::t("controls.game_mode_off"),
    );
    let ai_ctrl = control_button(icons::ROBOT, &crate::shell::i18n::t("controls.ai_mode_off"));
    for ctrl in [
        &wifi_ctrl,
        &bt_ctrl,
        &night_ctrl,
        &caf_ctrl,
        &game_ctrl,
        &ai_ctrl,
    ] {
        ctrl.rect.overlay.set_hexpand(true);
        ctrl.rect.overlay.set_halign(gtk4::Align::Fill);
        ctrl.area.set_hexpand(true);
        ctrl.area.set_halign(gtk4::Align::Fill);
        q_row.append(&ctrl.rect.overlay);
    }

    // wifi + bluetooth buttons (state-driven pair).
    let render_qc: Rc<dyn Fn()> = {
        let states = Rc::clone(&qc_states);
        let panel = Rc::clone(&q_active_panel);
        let wifi = Rc::clone(&wifi_ctrl);
        let bt = Rc::clone(&bt_ctrl);
        Rc::new(move || {
            let s = states.borrow();
            wifi.active
                .set((s.wifi_enabled && s.wifi_connected) || panel.get() == 0);
            *wifi.glyph.borrow_mut() =
                qc_wifi_icon(s.wifi_enabled, s.wifi_connected, s.wifi_strength).to_string();
            *wifi.tooltip.borrow_mut() = if s.wifi_enabled {
                if s.wifi_name.is_empty() {
                    crate::shell::i18n::t("wifi.tooltip_on")
                } else {
                    s.wifi_name.clone()
                }
            } else {
                crate::shell::i18n::t("wifi.tooltip_off")
            };
            wifi.sync();
            bt.active.set(s.bt_enabled || panel.get() == 1);
            *bt.glyph.borrow_mut() = qc_bt_icon(s.bt_enabled, s.bt_connected).to_string();
            *bt.tooltip.borrow_mut() = crate::shell::i18n::t(if !s.bt_enabled {
                "controls.bluetooth_off"
            } else if s.bt_connected {
                "controls.bluetooth_connected"
            } else {
                "controls.bluetooth_on"
            });
            bt.sync();
        })
    };

    let cal_pane = crate::components::StyledRect::new("pane");
    cal_pane.overlay.set_vexpand(true);
    cal_pane.overlay.add_css_class("dash-pane-box");

    // exclusive with `cal_pane` — expanding Wi-Fi (0) or Bluetooth (1)
    // cleanly replaces the Calendar block without stacking or clipping.
    let toggle_qc_panel: Rc<dyn Fn(i8)> = {
        let cal_overlay = cal_pane.overlay.downgrade();
        let panel_overlay = panel_pane.overlay.downgrade();
        let panel = Rc::clone(&q_active_panel);
        let sub_box = q_sub_box.downgrade();
        let render = Rc::clone(&render_qc);
        Rc::new(move |idx: i8| {
            let next_panel = if panel.get() == idx { -1 } else { idx };
            panel.set(next_panel);
            let (cal_vis, panel_vis) = qc_panel_visibility(next_panel);
            if let Some(sub_box) = sub_box.upgrade() {
                while let Some(c) = sub_box.first_child() {
                    sub_box.remove(&c);
                }
                if next_panel == 1 {
                    sub_box.append(&crate::surfaces::bluetooth::panel::build_bluetooth_panel(
                        248,
                    ));
                } else if next_panel == 0 {
                    sub_box.append(&crate::surfaces::network::wifi::build_wifi_panel(248));
                }
            }
            if let Some(cal) = cal_overlay.upgrade() {
                cal.set_visible(cal_vis);
            }
            if let Some(pnl) = panel_overlay.upgrade() {
                pnl.set_visible(panel_vis);
            }
            render();
        })
    };

    // long-press toggle wifi (`NetworkService.toggleWifi` = enable(!x)).
    let wifi_toggle: Rc<dyn Fn()> = {
        let states = Rc::clone(&qc_states);
        Rc::new(move || {
            let enabled = states.borrow().wifi_enabled;
            crate::shell::backend::async_call(
                "network.enable",
                serde_json::json!({"enabled": !enabled}),
                |_| {},
            );
        })
    };
    wifi_ctrl.set_click({
        let states = Rc::clone(&qc_states);
        let toggle = Rc::clone(&toggle_qc_panel);
        Rc::new(move || {
            if !states.borrow().wifi_enabled {
                crate::shell::backend::async_call(
                    "network.enable",
                    serde_json::json!({"enabled": true}),
                    |_| {},
                );
            }
            toggle(0);
        })
    });
    wifi_ctrl.set_right(Rc::clone(&wifi_toggle));
    wifi_ctrl.set_long(Rc::clone(&wifi_toggle));

    // implements the intent with `bluetooth.toggle`.
    let bt_toggle: Rc<dyn Fn()> = Rc::new(|| {
        crate::shell::backend::async_call("bluetooth.toggle", serde_json::json!({}), |_| {});
    });
    bt_ctrl.set_click({
        let states = Rc::clone(&qc_states);
        let toggle = Rc::clone(&toggle_qc_panel);
        Rc::new(move || {
            if !states.borrow().bt_enabled {
                crate::shell::backend::async_call(
                    "bluetooth.toggle",
                    serde_json::json!({}),
                    |_| {},
                );
            }
            toggle(1);
        })
    });
    bt_ctrl.set_right(Rc::clone(&bt_toggle));
    bt_ctrl.set_long(Rc::clone(&bt_toggle));

    // Night light / caffeine / game mode / AI mode
    // server confirmation through the shared applier.
    let night_applier = quick_toggle_applier(
        &night_ctrl,
        "controls.night_light_on",
        "controls.night_light_off",
        None,
    );
    let caf_applier = quick_toggle_applier(
        &caf_ctrl,
        "controls.caffeine_on",
        "controls.caffeine_off",
        None,
    );
    let game_applier = quick_toggle_applier(
        &game_ctrl,
        "controls.game_mode_on",
        "controls.game_mode_off",
        Some(crate::shell::animation::set_game_mode),
    );
    let ai_applier = quick_toggle_applier(
        &ai_ctrl,
        "controls.ai_mode_on",
        "controls.ai_mode_off",
        // shell (como game mode), además del override Hyprland del daemon.
        Some(crate::shell::animation::set_ai_mode),
    );
    night_ctrl.set_click(quick_toggle_click(2, &night_ctrl, &night_applier));
    caf_ctrl.set_click(quick_toggle_click(3, &caf_ctrl, &caf_applier));
    game_ctrl.set_click(quick_toggle_click(4, &game_ctrl, &game_applier));
    ai_ctrl.set_click(quick_toggle_click(5, &ai_ctrl, &ai_applier));

    // Wi-Fi state: initial fetch + live `network.state` broadcast (the
    // broadcast reuses the `network.status` payload builder).
    let apply_net: Rc<dyn Fn(serde_json::Value)> = {
        let states = Rc::clone(&qc_states);
        let render = Rc::clone(&render_qc);
        Rc::new(move |status: serde_json::Value| {
            let (enabled, connected, strength, name) = qc_network_fields(&status);
            {
                let mut s = states.borrow_mut();
                s.wifi_enabled = enabled;
                s.wifi_connected = connected;
                s.wifi_strength = strength;
                s.wifi_name = name;
            }
            render();
        })
    };
    let init_net = Rc::clone(&apply_net);
    crate::shell::backend::async_call("network.status", serde_json::json!({}), move |result| {
        if let Ok(status) = result {
            init_net(status);
        }
    });
    let sub_net = Rc::clone(&apply_net);
    let net_handle =
        crate::shell::backend::add_subscription(vec!["network".to_string()], move |svc, data| {
            if svc == "network.state" {
                sub_net(data);
            }
        });
    let net_holder = Rc::new(RefCell::new(Some(net_handle)));
    q_root.overlay.connect_destroy(move |_| {
        net_holder.borrow_mut().take();
    });

    // Bluetooth state: initial fetch only (the daemon has no
    // `bluetooth.state` broadcast).
    let apply_bt: Rc<dyn Fn(serde_json::Value)> = {
        let states = Rc::clone(&qc_states);
        let render = Rc::clone(&render_qc);
        Rc::new(move |status: serde_json::Value| {
            {
                let mut s = states.borrow_mut();
                s.bt_enabled = status
                    .get("enabled")
                    .and_then(serde_json::Value::as_bool)
                    .unwrap_or(false);
                s.bt_connected = status
                    .get("connected")
                    .and_then(serde_json::Value::as_bool)
                    .unwrap_or(false);
            }
            render();
        })
    };
    let init_bt = Rc::clone(&apply_bt);
    crate::shell::backend::async_call("bluetooth.status", serde_json::json!({}), move |result| {
        if let Ok(status) = result {
            init_bt(status);
        }
    });

    // Night light / caffeine / game mode / AI mode reactive bindings.
    bind_quick_state(
        &night_ctrl,
        "nightlight.get",
        "nightlight",
        "nightlight.state",
        "active",
        night_applier,
    );
    bind_quick_state(
        &caf_ctrl,
        "caffeine.get",
        "caffeine",
        "caffeine.state",
        "inhibit",
        caf_applier,
    );
    bind_quick_state(
        &game_ctrl,
        "gamemode.get",
        "gamemode",
        "gamemode.state",
        "enabled",
        game_applier,
    );
    bind_quick_state(
        &ai_ctrl,
        "ai-mode.get",
        "ai-mode",
        "ai-mode.state",
        "enabled",
        ai_applier,
    );

    mid_col.append(&q_root.overlay);
    let cal_inner = Box::new(Orientation::Vertical, 4);
    cal_inner.set_margin_start(4);
    cal_inner.set_margin_end(4);
    cal_inner.set_margin_top(4);
    cal_inner.set_margin_bottom(4);
    cal_pane.set_child(&cal_inner);

    let cal_hdr = Box::new(Orientation::Horizontal, 4);
    cal_hdr.set_size_request(-1, 32);
    let cal_title = crate::components::StyledRect::new("internalbg");
    cal_title.overlay.set_hexpand(true);
    cal_title.overlay.add_css_class("dash-inner-box");
    let cal_title_lbl = Label::new(None);
    cal_title_lbl.add_css_class("dash-cal-title");
    cal_title_lbl.set_halign(gtk4::Align::Center);
    cal_title_lbl.set_valign(gtk4::Align::Center);
    cal_title.set_child(&cal_title_lbl);
    let (cal_prev, prev_click) = calendar_nav_button(icons::CARET_LEFT);
    let (cal_next, next_click) = calendar_nav_button(icons::CARET_RIGHT);
    cal_hdr.append(&cal_title.overlay);
    cal_hdr.append(&cal_prev.overlay);
    cal_hdr.append(&cal_next.overlay);
    cal_inner.append(&cal_hdr);

    let cal_body = crate::components::StyledRect::new("internalbg");
    cal_body.overlay.set_vexpand(true);
    cal_body.overlay.add_css_class("dash-inner-box");
    cal_inner.append(&cal_body.overlay);
    let cal_grid = Box::new(Orientation::Vertical, 0);
    cal_grid.set_vexpand(true);
    cal_grid.set_valign(gtk4::Align::Fill);
    cal_grid.set_margin_start(8);
    cal_grid.set_margin_end(8);
    cal_grid.set_margin_top(8);
    cal_grid.set_margin_bottom(8);
    cal_body.set_child(&cal_grid);

    let cal_shift = Rc::new(Cell::new(0i32));
    let render_cal = {
        let cal_shift = Rc::clone(&cal_shift);
        let cal_title_lbl = cal_title_lbl.clone();
        let cal_grid = cal_grid.clone();
        Rc::new(move || {
            while let Some(c) = cal_grid.first_child() {
                cal_grid.remove(&c);
            }
            let today = chrono::Local::now().date_naive();
            let shift = cal_shift.get();
            let viewing = cal_date_in_x_months(shift, today);
            let (layout, current_week_row) = cal_layout(viewing, shift == 0);
            let month_key = cal_month_keys()[(viewing.month() - 1) as usize];
            cal_title_lbl.set_text(&format!(
                "{} {}",
                crate::shell::i18n::t(month_key),
                viewing.year()
            ));
            let current_dow = if shift != 0 {
                -1
            } else {
                today.weekday().num_days_from_monday() as i32
            };
            let hdr_row = Box::new(Orientation::Horizontal, 0);
            hdr_row.set_hexpand(true);
            for (i, key) in cal_day_abbrev_keys().iter().enumerate() {
                let cell = calendar_day_cell(
                    &crate::shell::i18n::t(key),
                    0,
                    true,
                    i as i32 == current_dow,
                );
                hdr_row.append(&cell);
            }
            cal_grid.append(&hdr_row);
            cal_grid.append(&calendar_separator());
            for (row_idx, row) in layout.iter().enumerate() {
                cal_grid.append(&calendar_week_row(*row, row_idx as i32 == current_week_row));
            }
        })
    };
    render_cal();
    {
        let rc = Rc::clone(&render_cal);
        let shift = Rc::clone(&cal_shift);
        prev_click.connect_released(move |_, _, _, _| {
            shift.set(shift.get() - 1);
            rc();
        });
    }
    {
        let rc = Rc::clone(&render_cal);
        let shift = Rc::clone(&cal_shift);
        next_click.connect_released(move |_, _, _, _| {
            shift.set(shift.get() + 1);
            rc();
        });
    }
    // actually changed while viewing the current month (no visual
    // deviation, less CPU).
    {
        let rc = Rc::clone(&render_cal);
        let shift = Rc::clone(&cal_shift);
        let today = chrono::Local::now().date_naive();
        let last = Rc::new(Cell::new((today.year(), today.month(), today.day())));
        let timer_holder: Rc<RefCell<Option<glib::SourceId>>> = Rc::new(RefCell::new(None));
        *timer_holder.borrow_mut() = Some(glib::timeout_add_local(
            Duration::from_secs(60),
            move || {
                let now = chrono::Local::now().date_naive();
                let key = (now.year(), now.month(), now.day());
                if shift.get() == 0 && last.get() != key {
                    last.set(key);
                    rc();
                }
                glib::ControlFlow::Continue
            },
        ));
        let th = Rc::clone(&timer_holder);
        cal_pane.overlay.connect_destroy(move |_| {
            if let Some(id) = th.borrow_mut().take() {
                crate::shell::animation::safe_remove_source(id);
            }
        });
    }
    mid_col.append(&cal_pane.overlay);
    mid_col.append(&panel_pane.overlay);
    // transparent ClippingRectangle — vertical-only scroll, no visible
    // scrollbar, content scrolls when taller than the tab.
    let widgets_scroll = ScrolledWindow::new();
    widgets_scroll.set_vexpand(true);
    widgets_scroll.set_overflow(gtk4::Overflow::Hidden);
    // `contentWidth: width` + `clip: true`: horizontal content clips and
    // the column keeps its implicit width. That implicit width is
    // `QuickControls.implicitWidth` = buttonRow (6×48 + 5×4 = 308) + 8
    // Policy Automatic decouples the child natural width (Never would
    // propagate it and inflate the layer window, measured 779 vs 664);
    // the fixed size_request pins the implicit width as the column minimum
    // — 220 previously clipped the 256px button row.
    widgets_scroll.set_hscrollbar_policy(gtk4::PolicyType::Never);
    widgets_scroll.set_propagate_natural_width(false);
    widgets_scroll.set_size_request(324, -1);
    widgets_scroll.set_min_content_width(324);
    widgets_scroll.set_max_content_width(324);
    widgets_scroll.set_child(Some(&mid_col));
    widgets_tab.append(&widgets_scroll);
    (q_active_panel, toggle_qc_panel)
}
