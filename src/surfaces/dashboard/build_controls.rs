//! Columna derecha de controles (v_col: brillo, volumen, mic y
//! de `new()` en `dashboard/mod.rs`.
use super::*;

pub(super) fn build_controls(widgets_tab: &Box) {
    let v_col = Box::new(Orientation::Vertical, 8);
    v_col.set_size_request(64, -1);
    v_col.set_margin_start(4);
    v_col.set_margin_end(8);

    // ── Shared state for the brightness / volume / mic controls ──
    let volume_protection = Rc::new(Cell::new(true));
    let bright_value = Rc::new(Cell::new(0.0f64));
    let bright_sync = Rc::new(Cell::new(false));
    let bright_feedback = Rc::new(Cell::new(false));
    let bright_pending = Rc::new(Cell::new(0i64));
    let bright_timer: Rc<RefCell<Option<glib::SourceId>>> = Rc::new(RefCell::new(None));
    let bright_slider: Rc<RefCell<Option<crate::components::StyledSlider>>> =
        Rc::new(RefCell::new(None));
    let bright_icon: Rc<RefCell<Option<DrawingArea>>> = Rc::new(RefCell::new(None));
    let vol_value = Rc::new(Cell::new(0.5f64));
    let vol_muted = Rc::new(Cell::new(false));
    let vol_pending = Rc::new(Cell::new(50u16));
    let vol_timer: Rc<RefCell<Option<glib::SourceId>>> = Rc::new(RefCell::new(None));
    let vol_control: Rc<RefCell<Option<crate::components::CircularControl>>> =
        Rc::new(RefCell::new(None));
    let mic_value = Rc::new(Cell::new(0.5f64));
    let mic_muted = Rc::new(Cell::new(false));
    let mic_pending = Rc::new(Cell::new(50u16));
    let mic_timer: Rc<RefCell<Option<glib::SourceId>>> = Rc::new(RefCell::new(None));
    let mic_control: Rc<RefCell<Option<crate::components::CircularControl>>> =
        Rc::new(RefCell::new(None));

    // Debounced `brightness.set` scheduler shared by the slider and the icon wheel.
    let schedule_brightness: Rc<dyn Fn()> = {
        let pending = Rc::clone(&bright_pending);
        let timer = Rc::clone(&bright_timer);
        let sync = Rc::clone(&bright_sync);
        Rc::new(move || {
            if let Some(id) = timer.borrow_mut().take() {
                crate::shell::animation::safe_remove_source(id);
            }
            let pending_later = Rc::clone(&pending);
            let timer_later = Rc::clone(&timer);
            let sync_later = Rc::clone(&sync);
            let id = glib::timeout_add_local_once(Duration::from_millis(120), move || {
                *timer_later.borrow_mut() = None;
                crate::shell::backend::async_call(
                    "brightness.set",
                    serde_json::json!({
                        "value": format!("{}", pending_later.get()),
                        "sync": sync_later.get(),
                    }),
                    |_| {},
                );
            });
            *timer.borrow_mut() = Some(id);
        })
    };

    // icon 18px. `BRIGHT_BTN_R` is re-applied after every `set_variant`.
    const BRIGHT_BTN: i32 = 48;
    const BRIGHT_BTN_R: f64 = 24.0;
    let bright_rect = crate::components::StyledRect::new("pane");
    bright_rect.overlay.set_size_request(BRIGHT_BTN, BRIGHT_BTN);
    bright_rect.overlay.set_halign(gtk4::Align::Center);
    bright_rect.overlay.set_valign(gtk4::Align::Center);
    // Radius never animates on this control: it is always a perfect circle,
    // and an animated radius would wobble when the hover variant re-applies it.
    bright_rect.set_animate_radius(false);
    bright_rect.set_radius(BRIGHT_BTN_R);
    let bright_area = DrawingArea::new();
    bright_area.set_content_width(BRIGHT_BTN);
    bright_area.set_content_height(BRIGHT_BTN);
    bright_area.set_can_target(true);
    bright_area.set_cursor_from_name(Some("pointer"));
    {
        let bv = Rc::clone(&bright_value);
        let bf = Rc::clone(&bright_feedback);
        let bs = Rc::clone(&bright_sync);
        bright_area.set_draw_func(move |_, cr, w, h| {
            let value = bv.get();
            let rotation = crate::surfaces::bar::brightness_icon_rotation(value);
            let scale = crate::surfaces::bar::brightness_icon_scale(value);
            let pal = ThemePalette::load();
            // Sync -> active StyledRect overprimary token, otherwise overBackground.
            let hex = if bs.get() {
                pal.sr_item("overprimary")
            } else {
                pal.over_background.clone()
            };
            let rgb = parse_hex_rgb(&hex);
            let glyph = if bf.get() { icons::SYNC } else { icons::SUN };
            crate::components::draw_phosphor_icon(
                cr,
                f64::from(w) / 2.0,
                f64::from(h) / 2.0,
                glyph,
                18.0,
                rotation,
                scale,
                rgb,
            );
        });
    }
    let bright_hover = Rc::new(Cell::new(false));
    let variant_sync: Rc<dyn Fn()> = {
        let hover = Rc::clone(&bright_hover);
        let sync_ref = Rc::clone(&bright_sync);
        let rect = bright_rect.clone();
        Rc::new(move || {
            let variant = if hover.get() && sync_ref.get() {
                "primaryfocus"
            } else if sync_ref.get() {
                "primary"
            } else if hover.get() {
                "focus"
            } else {
                "pane"
            };
            rect.set_variant(variant);
            // `set_variant` restores the theme variant's radius; re-apply the
            // circle radius so the button stays a perfect circle on hover/sync.
            rect.set_radius(BRIGHT_BTN_R);
        })
    };
    {
        let hover_enter = Rc::clone(&bright_hover);
        let hover_leave = Rc::clone(&bright_hover);
        let enter_sync = Rc::clone(&variant_sync);
        let leave_sync = Rc::clone(&variant_sync);
        let motion = gtk4::EventControllerMotion::new();
        motion.connect_enter(move |_, _, _| {
            hover_enter.set(true);
            enter_sync();
        });
        motion.connect_leave(move |_| {
            hover_leave.set(false);
            leave_sync();
        });
        bright_area.add_controller(motion);
    }
    {
        let bv = Rc::clone(&bright_value);
        let pending = Rc::clone(&bright_pending);
        let schedule = Rc::clone(&schedule_brightness);
        let slider_ref = Rc::clone(&bright_slider);
        let icon_ref = bright_area.downgrade();
        let scroll = gtk4::EventControllerScroll::new(gtk4::EventControllerScrollFlags::VERTICAL);
        scroll.connect_scroll(move |_, _dx, delta_y| {
            let next = dash_brightness_wheel(bv.get(), delta_y < 0.0);
            bv.set(next);
            pending.set((next * 100.0).round() as i64);
            if let Some(s) = slider_ref.borrow().as_ref() {
                s.set_value(next);
            }
            if let Some(a) = icon_ref.upgrade() {
                a.queue_draw();
            }
            schedule();
            glib::Propagation::Stop
        });
        bright_area.add_controller(scroll);
    }
    // Icon click toggles sync-across-monitors with a brief SYNC feedback glyph.
    {
        let bs = Rc::clone(&bright_sync);
        let bf = Rc::clone(&bright_feedback);
        let icon_ref = bright_area.downgrade();
        let variant_sync = Rc::clone(&variant_sync);
        let click = gtk4::GestureClick::new();
        click.connect_pressed(move |_, _, _, _| {
            bs.set(!bs.get());
            bf.set(true);
            variant_sync();
            if let Some(a) = icon_ref.upgrade() {
                a.queue_draw();
            }
            let icon_later = icon_ref.clone();
            let bf_later = Rc::clone(&bf);
            glib::timeout_add_local_once(Duration::from_millis(600), move || {
                bf_later.set(false);
                if let Some(a) = icon_later.upgrade() {
                    a.queue_draw();
                }
            });
        });
        bright_area.add_controller(click);
    }
    bright_rect.set_child(&bright_area);
    *bright_icon.borrow_mut() = Some(bright_area.clone());
    v_col.append(&bright_rect.overlay);

    let brightness_slider =
        crate::components::StyledSlider::new(crate::components::StyledSliderConfig {
            vertical: true,
            resize_parent: false,
            slider_visible: true,
            icon_clickable: false,
            ..Default::default()
        });
    {
        let bv = Rc::clone(&bright_value);
        let pending = Rc::clone(&bright_pending);
        let schedule = Rc::clone(&schedule_brightness);
        let icon_holder = Rc::clone(&bright_icon);
        brightness_slider.on_value_changed(move |value| {
            bv.set(value);
            pending.set((value * 100.0).round() as i64);
            if let Some(a) = icon_holder.borrow().as_ref() {
                a.queue_draw();
            }
            schedule();
        });
    }
    // `minimumHeight: 100` — the slider must NOT propagate its natural
    // track height into the column (that grew the morph window past the
    brightness_slider.area.set_vexpand(true);
    brightness_slider.area.set_size_request(-1, 100);
    v_col.append(&brightness_slider.area);
    *bright_slider.borrow_mut() = Some(brightness_slider);
    let volume_control =
        crate::components::CircularControl::new(crate::components::CircularControlConfig {
            icon: dash_volume_icon(false, 0.5).to_string(),
            value: 0.5,
            accent_color: "sr:overprimary".to_string(),
            is_toggleable: true,
            is_toggled: true,
            arc_radius: 16.0,
            icon_size: 18.0,
            line_width: 4.0,
            size: 48,
            ..Default::default()
        });
    volume_control.container.add_css_class("dash-circle");
    {
        let vv = Rc::clone(&vol_value);
        let vp = Rc::clone(&vol_pending);
        let vt = Rc::clone(&vol_timer);
        volume_control.on_value_changed(move |new_value| {
            vv.set(new_value);
            vp.set((new_value * 100.0).round().clamp(0.0, 200.0) as u16);
            if let Some(id) = vt.borrow_mut().take() {
                crate::shell::animation::safe_remove_source(id);
            }
            let vp_later = Rc::clone(&vp);
            let vt_later = Rc::clone(&vt);
            let id = glib::timeout_add_local_once(Duration::from_millis(120), move || {
                *vt_later.borrow_mut() = None;
                crate::shell::backend::async_call(
                    "volume.set",
                    serde_json::json!({"action": format!("{}%", vp_later.get()), "source": false}),
                    |_| {},
                );
            });
            *vt.borrow_mut() = Some(id);
        });
    }
    volume_control.on_toggled({
        let vm = Rc::clone(&vol_muted);
        move || {
            let action = if vm.get() { "mute-off" } else { "mute-on" };
            crate::shell::backend::async_call(
                "volume.set",
                serde_json::json!({"action": action, "source": false}),
                |_| {},
            );
        }
    });
    v_col.append(&volume_control.container);
    *vol_control.borrow_mut() = Some(volume_control);

    let mic_ctrl =
        crate::components::CircularControl::new(crate::components::CircularControlConfig {
            icon: icons::MIC.to_string(),
            value: 0.5,
            accent_color: "sr:overprimary".to_string(),
            is_toggleable: true,
            is_toggled: true,
            arc_radius: 16.0,
            icon_size: 18.0,
            line_width: 4.0,
            size: 48,
            ..Default::default()
        });
    mic_ctrl.container.add_css_class("dash-circle");
    {
        let mv = Rc::clone(&mic_value);
        let mp = Rc::clone(&mic_pending);
        let mt = Rc::clone(&mic_timer);
        mic_ctrl.on_value_changed(move |new_value| {
            mv.set(new_value);
            mp.set((new_value * 100.0).round().clamp(0.0, 200.0) as u16);
            if let Some(id) = mt.borrow_mut().take() {
                crate::shell::animation::safe_remove_source(id);
            }
            let mp_later = Rc::clone(&mp);
            let mt_later = Rc::clone(&mt);
            let id = glib::timeout_add_local_once(Duration::from_millis(120), move || {
                *mt_later.borrow_mut() = None;
                crate::shell::backend::async_call(
                    "volume.set",
                    serde_json::json!({"action": format!("{}%", mp_later.get()), "source": true}),
                    |_| {},
                );
            });
            *mt.borrow_mut() = Some(id);
        });
    }
    mic_ctrl.on_toggled({
        let mm = Rc::clone(&mic_muted);
        move || {
            let action = if mm.get() { "mute-off" } else { "mute-on" };
            crate::shell::backend::async_call(
                "volume.set",
                serde_json::json!({"action": action, "source": true}),
                |_| {},
            );
        }
    });
    v_col.append(&mic_ctrl.container);
    *mic_control.borrow_mut() = Some(mic_ctrl);
    let protection_button = Button::with_label(crate::shell::icons::SHIELD_CHECK);
    protection_button.add_css_class("dash-qbtn");
    protection_button.add_css_class("phosphor-icon");
    protection_button.add_css_class("active");
    protection_button.set_tooltip_text(Some("Volume jump protection enabled"));
    {
        let protection = Rc::clone(&volume_protection);
        protection_button.connect_clicked(move |button| {
            let enabled = !protection.get();
            protection.set(enabled);
            button.set_label(if enabled {
                crate::shell::icons::SHIELD_CHECK
            } else {
                crate::shell::icons::SHIELD
            });
            button.set_tooltip_text(Some(if enabled {
                "Volume jump protection enabled"
            } else {
                "Volume jump protection disabled"
            }));
            if enabled {
                button.add_css_class("active");
            } else {
                button.remove_css_class("active");
            }
            crate::shell::backend::async_call(
                "config.stateSet",
                serde_json::json!({"key":"volumeProtectionEnabled","value":enabled}),
                |_| {},
            );
        });
    }
    protection_button.set_visible(false);
    v_col.append(&protection_button);
    {
        let vol_control = Rc::clone(&vol_control);
        let mic_control = Rc::clone(&mic_control);
        let bright_slider = Rc::clone(&bright_slider);
        let bright_icon = Rc::clone(&bright_icon);
        let vol_value = Rc::clone(&vol_value);
        let vol_muted = Rc::clone(&vol_muted);
        let mic_value = Rc::clone(&mic_value);
        let mic_muted = Rc::clone(&mic_muted);
        let bright_value = Rc::clone(&bright_value);
        let sub_handle = crate::shell::backend::add_subscription(
            vec!["audio".to_string(), "brightness".to_string()],
            move |service, data| match service.as_str() {
                "audio.volumeChanged" => {
                    let volume = data.get("volume").and_then(|v| v.as_u64()).unwrap_or(0);
                    let muted = data.get("muted").and_then(|v| v.as_bool()).unwrap_or(false);
                    let value = (volume as f64 / 100.0).clamp(0.0, 1.0);
                    vol_value.set(value);
                    vol_muted.set(muted);
                    if let Some(c) = vol_control.borrow().as_ref() {
                        c.set_value(value);
                        c.set_icon(dash_volume_icon(muted, value), 0.0, 1.0);
                        let accent = if muted { "outline" } else { "sr:overprimary" };
                        c.set_accent_color(accent);
                        c.set_toggled(!muted);
                    }
                }
                "audio.micVolumeChanged" => {
                    let volume = data.get("volume").and_then(|v| v.as_u64()).unwrap_or(0);
                    let muted = data.get("muted").and_then(|v| v.as_bool()).unwrap_or(false);
                    let value = (volume as f64 / 100.0).clamp(0.0, 1.0);
                    mic_value.set(value);
                    mic_muted.set(muted);
                    if let Some(c) = mic_control.borrow().as_ref() {
                        c.set_value(value);
                        c.set_icon(if muted { icons::MIC_SLASH } else { icons::MIC }, 0.0, 1.0);
                        let accent = if muted { "outline" } else { "sr:overprimary" };
                        c.set_accent_color(accent);
                        c.set_toggled(!muted);
                    }
                }
                "brightness.changed" => {
                    let current = data.get("current").and_then(|v| v.as_f64()).unwrap_or(0.0);
                    let max = data.get("max").and_then(|v| v.as_f64()).unwrap_or(1.0);
                    let value = if max > 0.0 {
                        (current / max).clamp(0.0, 1.0)
                    } else {
                        0.0
                    };
                    bright_value.set(value);
                    if let Some(s) = bright_slider.borrow().as_ref() {
                        s.set_value(value);
                    }
                    if let Some(a) = bright_icon.borrow().as_ref() {
                        a.queue_draw();
                    }
                }
                _ => {}
            },
        );
        let sub_holder: Rc<RefCell<Option<crate::shell::backend::SubscriptionHandle>>> =
            Rc::new(RefCell::new(Some(sub_handle)));
        let sub_destroy = Rc::clone(&sub_holder);
        v_col.connect_destroy(move |_| {
            sub_destroy.borrow_mut().take();
        });
    }

    // ── Initial state fetch (volume + mic + brightness + protection) ──
    {
        let vol_control = Rc::clone(&vol_control);
        let mic_control = Rc::clone(&mic_control);
        let bright_slider = Rc::clone(&bright_slider);
        let bright_icon = Rc::clone(&bright_icon);
        let vol_value = Rc::clone(&vol_value);
        let vol_muted = Rc::clone(&vol_muted);
        let mic_value = Rc::clone(&mic_value);
        let mic_muted = Rc::clone(&mic_muted);
        let bright_value = Rc::clone(&bright_value);
        let protection = Rc::clone(&volume_protection);
        let protection_ref = protection_button.downgrade();
        crate::shell::backend::async_call("volume.get", serde_json::json!({}), move |result| {
            let Ok(state) = result else { return };
            if let Some(volume) = state.get("volume").and_then(|v| v.as_u64()) {
                let value = (volume as f64 / 100.0).clamp(0.0, 1.0);
                let muted = state
                    .get("muted")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false);
                vol_value.set(value);
                vol_muted.set(muted);
                if let Some(c) = vol_control.borrow().as_ref() {
                    c.set_value(value);
                    c.set_icon(dash_volume_icon(muted, value), 0.0, 1.0);
                    let accent = if muted { "outline" } else { "sr:overprimary" };
                    c.set_accent_color(accent);
                    c.set_toggled(!muted);
                }
            }
            if let Some(source_volume) = state.get("source_volume").and_then(|v| v.as_u64()) {
                let value = (source_volume as f64 / 100.0).clamp(0.0, 1.0);
                let muted = state
                    .get("source_muted")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false);
                mic_value.set(value);
                mic_muted.set(muted);
                if let Some(c) = mic_control.borrow().as_ref() {
                    c.set_value(value);
                    c.set_icon(if muted { icons::MIC_SLASH } else { icons::MIC }, 0.0, 1.0);
                    let accent = if muted { "outline" } else { "sr:overprimary" };
                    c.set_accent_color(accent);
                    c.set_toggled(!muted);
                }
            }
        });
        crate::shell::backend::async_call("brightness.get", serde_json::json!({}), move |result| {
            let Ok(state) = result else { return };
            let current = state.get("current").and_then(|v| v.as_f64()).unwrap_or(0.0);
            let max = state.get("max").and_then(|v| v.as_f64()).unwrap_or(1.0);
            let value = if max > 0.0 {
                (current / max).clamp(0.0, 1.0)
            } else {
                0.0
            };
            bright_value.set(value);
            if let Some(s) = bright_slider.borrow().as_ref() {
                s.set_value(value);
            }
            if let Some(a) = bright_icon.borrow().as_ref() {
                a.queue_draw();
            }
        });
        crate::shell::backend::async_call(
            "config.statesGet",
            serde_json::json!({}),
            move |result| {
                let enabled = result
                    .ok()
                    .and_then(|state| {
                        state
                            .get("volumeProtectionEnabled")
                            .and_then(serde_json::Value::as_bool)
                    })
                    .unwrap_or(true);
                protection.set(enabled);
                if let Some(button) = protection_ref.upgrade() {
                    button.set_label(if enabled {
                        crate::shell::icons::SHIELD_CHECK
                    } else {
                        crate::shell::icons::SHIELD
                    });
                    button.set_tooltip_text(Some(if enabled {
                        "Volume jump protection enabled"
                    } else {
                        "Volume jump protection disabled"
                    }));
                    if enabled {
                        button.add_css_class("active");
                    } else {
                        button.remove_css_class("active");
                    }
                }
            },
        );
    }
    widgets_tab.append(&v_col);
}
