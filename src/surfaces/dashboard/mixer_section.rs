//! AudioMixerPanel 1:1 embebido en la pestaña de ajustes
use super::*;
/// output/input segments + protection/pavucontrol actions), device list, main
/// volume entry and per-app entries. Reactive through the "audio" subscription
/// topic (`audio.volumeChanged` / `audio.micVolumeChanged` /
/// `audio.nodesChanged` / `audio.protection`).
pub fn build_audio_mixer_section() -> Box {
    let section = Box::new(Orientation::Vertical, 8);

    let ui = Rc::new(RefCell::new(MixerUi::default()));
    let render_cell: MixerRenderCell = Rc::new(RefCell::new(None));
    let main_entry: Rc<RefCell<Option<Rc<MixerVolumeEntry>>>> = Rc::new(RefCell::new(None));
    let main_for_output = Rc::new(Cell::new(true));
    let prot_timer: Rc<RefCell<Option<glib::SourceId>>> = Rc::new(RefCell::new(None));

    let titlebar = Box::new(Orientation::Horizontal, 8);
    titlebar.set_size_request(-1, 36);
    let title = Label::new(Some(&crate::shell::i18n::t("mixer.title")));
    title.add_css_class("mixer-title");
    title.set_hexpand(true);
    title.set_halign(gtk4::Align::Start);
    title.set_valign(gtk4::Align::Center);
    titlebar.append(&title);

    let out_seg = MixerSegment::new(icons::SPEAKER_HIGH, &crate::shell::i18n::t("mixer.output"));
    let in_seg = MixerSegment::new(icons::MIC, &crate::shell::i18n::t("mixer.input"));
    out_seg.selected.set(true);
    out_seg.sync();
    let seg_row = Box::new(Orientation::Horizontal, 4);
    seg_row.set_valign(gtk4::Align::Center);
    seg_row.append(&out_seg.rect.overlay);
    seg_row.append(&in_seg.rect.overlay);
    titlebar.append(&seg_row);

    {
        let ui_c = Rc::clone(&ui);
        let render_c = Rc::clone(&render_cell);
        let gesture = gtk4::GestureClick::new();
        gesture.connect_released(move |g, _, _, _| {
            if g.current_button() == gdk::BUTTON_PRIMARY {
                ui_c.borrow_mut().show_output = true;
                if let Some(render) = render_c.borrow().clone() {
                    render();
                }
            }
        });
        out_seg.rect.overlay.add_controller(gesture);
    }
    {
        let ui_c = Rc::clone(&ui);
        let render_c = Rc::clone(&render_cell);
        let gesture = gtk4::GestureClick::new();
        gesture.connect_released(move |g, _, _, _| {
            if g.current_button() == gdk::BUTTON_PRIMARY {
                ui_c.borrow_mut().show_output = false;
                if let Some(render) = render_c.borrow().clone() {
                    render();
                }
            }
        });
        in_seg.rect.overlay.add_controller(gesture);
    }
    for seg in [&out_seg, &in_seg] {
        let seg_w = Rc::downgrade(seg);
        let sync: Rc<dyn Fn()> = Rc::new(move || {
            if let Some(seg) = seg_w.upgrade() {
                seg.sync();
            }
        });
        mixer_add_hover(&seg.rect, Rc::clone(&seg.hover), sync);
    }

    let (prot_overlay, prot_glyph, prot_area) =
        mixer_action_button(icons::SHIELD, "mixer.protection_enabled", {
            let ui_c = Rc::clone(&ui);
            Rc::new(move || {
                let enabled = !ui_c.borrow().protection_enabled;
                crate::shell::backend::notify(
                    "audio.protection.set",
                    serde_json::json!({ "enabled": enabled }),
                );
            })
        });
    titlebar.append(&prot_overlay);
    let (pavu_overlay, _pavu_glyph, _pavu_area) = mixer_action_button(
        icons::POP_OPEN,
        "mixer.open_pavucontrol",
        Rc::new(|| {
            // User-initiated external app, 1:1 with
            let _ = crate::shared::app_launch::launch_exec(
                "pavucontrol",
                "PulseAudio Volume Control",
                false,
            );
        }),
    );
    titlebar.append(&pavu_overlay);
    section.append(&titlebar);

    let section_label = Label::new(Some(&crate::shell::i18n::t("mixer.output_device")));
    section_label.add_css_class("mixer-section");
    section_label.set_halign(gtk4::Align::Start);
    section.append(&section_label);

    let device_list = Box::new(Orientation::Vertical, 4);
    section.append(&device_list);

    // 2px `Colors.overBackground` @ opacity 0.1, radius(0)) with top/bottom
    // margins 8. A plain `gtk4::Separator` would render the theme's 1px line
    let separator = DrawingArea::new();
    separator.set_content_height(2);
    separator.set_hexpand(true);
    separator.set_margin_top(8);
    separator.set_margin_bottom(8);
    separator.set_draw_func(|_, cr, w, h| {
        let pal = ThemePalette::load();
        let (r, g, b) = parse_hex_rgb(&pal.over_background);
        cr.set_source_rgba(r, g, b, 0.1);
        cr.rectangle(0.0, 0.0, f64::from(w), f64::from(h));
        let _ = cr.fill();
    });
    section.append(&separator);

    let volume_label = Label::new(Some(&crate::shell::i18n::t("mixer.volume_mixer")));
    volume_label.add_css_class("mixer-section");
    volume_label.set_halign(gtk4::Align::Start);
    section.append(&volume_label);

    let main_slot = Box::new(Orientation::Vertical, 0);
    section.append(&main_slot);

    let app_list = Box::new(Orientation::Vertical, 0);
    section.append(&app_list);

    let empty_label = Label::new(Some(&crate::shell::i18n::t("mixer.no_apps")));
    empty_label.add_css_class("mixer-empty");
    empty_label.set_halign(gtk4::Align::Center);
    empty_label.set_margin_top(16);
    empty_label.set_visible(false);
    section.append(&empty_label);

    // ── Render: rebuilds every dynamic part from `ui` state ──
    let render: Rc<dyn Fn()> = {
        let ui_c = Rc::clone(&ui);
        let out_seg_w = Rc::downgrade(&out_seg);
        let in_seg_w = Rc::downgrade(&in_seg);
        let section_label_c = section_label.clone();
        let device_list_c = device_list.clone();
        let app_list_c = app_list.clone();
        let main_slot_c = main_slot.clone();
        let empty_label_c = empty_label.clone();
        let prot_glyph_c = Rc::clone(&prot_glyph);
        let prot_area_c = prot_area.clone();
        let main_entry_c = Rc::clone(&main_entry);
        let main_for_output_c = Rc::clone(&main_for_output);
        Rc::new(move || {
            let st = ui_c.borrow();
            if let Some(seg) = out_seg_w.upgrade() {
                seg.selected.set(st.show_output);
                seg.sync();
            }
            if let Some(seg) = in_seg_w.upgrade() {
                seg.selected.set(!st.show_output);
                seg.sync();
            }
            section_label_c.set_text(&crate::shell::i18n::t(if st.show_output {
                "mixer.output_device"
            } else {
                "mixer.input_device"
            }));
            *prot_glyph_c.borrow_mut() = if st.protection_enabled {
                icons::SHIELD_CHECK.to_string()
            } else {
                icons::SHIELD.to_string()
            };
            prot_area_c.set_tooltip_text(Some(&crate::shell::i18n::t(if st.protection_enabled {
                "mixer.protection_enabled"
            } else {
                "mixer.protection_disabled"
            })));
            prot_area_c.queue_draw();
            while let Some(child) = device_list_c.first_child() {
                device_list_c.remove(&child);
            }
            let is_sink = st.show_output;
            let devices = if is_sink {
                &st.output_devices
            } else {
                &st.input_devices
            };
            for dev in devices {
                let row = MixerDeviceRow::new(is_sink, &dev.friendly_name, dev.is_default);
                row.sync();
                {
                    let name = dev.name.clone();
                    let gesture = gtk4::GestureClick::new();
                    gesture.connect_released(move |g, _, _, _| {
                        if g.current_button() == gdk::BUTTON_PRIMARY {
                            crate::shell::backend::notify(
                                "audio.default.set",
                                serde_json::json!({ "name": name, "is_sink": is_sink }),
                            );
                        }
                    });
                    row.rect.overlay.add_controller(gesture);
                }
                {
                    let row_w = Rc::downgrade(&row);
                    let sync: Rc<dyn Fn()> = Rc::new(move || {
                        if let Some(row) = row_w.upgrade() {
                            row.sync();
                        }
                    });
                    mixer_add_hover(&row.rect, Rc::clone(&row.hover), sync);
                }
                device_list_c.append(&row.rect.overlay);
            }
            // Main volume entry: rebuilt on output/input switch, updated in
            let (vol, muted) = if is_sink {
                (st.sink_volume, st.sink_muted)
            } else {
                (st.source_volume, st.source_muted)
            };
            let name = devices
                .iter()
                .find(|d| d.is_default)
                .map(|d| d.friendly_name.clone())
                .unwrap_or_default();
            let base_icon: &'static str = if is_sink {
                icons::SPEAKER_HIGH
            } else {
                icons::MIC
            };
            {
                let mut slot = main_entry_c.borrow_mut();
                if slot.is_none() || main_for_output_c.get() != is_sink {
                    while let Some(child) = main_slot_c.first_child() {
                        main_slot_c.remove(&child);
                    }
                    let source = !is_sink;
                    let entry = MixerVolumeEntry::new(
                        true,
                        base_icon,
                        &name,
                        vol,
                        muted,
                        st.protection_triggered,
                        {
                            Rc::new(move |pct: i64| {
                                crate::shell::backend::notify(
                                    "volume.set",
                                    serde_json::json!({
                                        "action": pct.to_string(),
                                        "source": source,
                                    }),
                                );
                            })
                        },
                        {
                            Rc::new(move || {
                                crate::shell::backend::notify(
                                    "volume.set",
                                    serde_json::json!({
                                        "action": "toggle-mute",
                                        "source": source,
                                    }),
                                );
                            })
                        },
                    );
                    main_slot_c.append(&entry.row);
                    *slot = Some(entry);
                    main_for_output_c.set(is_sink);
                } else if let Some(entry) = slot.as_ref() {
                    entry.set_name(&name);
                    entry.set_volume_pct(vol, muted);
                    entry.sync_colors(true, st.protection_triggered);
                }
            }
            while let Some(child) = app_list_c.first_child() {
                app_list_c.remove(&child);
            }
            let nodes = if is_sink {
                &st.output_nodes
            } else {
                &st.input_nodes
            };
            empty_label_c.set_visible(nodes.is_empty());
            for node in nodes {
                let index = node.index;
                let entry = MixerVolumeEntry::new(
                    false,
                    icons::SPEAKER_HIGH,
                    &node.display_name,
                    node.volume,
                    node.muted,
                    false,
                    {
                        Rc::new(move |pct: i64| {
                            crate::shell::backend::notify(
                                "audio.stream.set",
                                serde_json::json!({
                                    "index": index,
                                    "is_sink": is_sink,
                                    "action": pct.to_string(),
                                }),
                            );
                        })
                    },
                    {
                        Rc::new(move || {
                            crate::shell::backend::notify(
                                "audio.stream.set",
                                serde_json::json!({
                                    "index": index,
                                    "is_sink": is_sink,
                                    "action": "toggle-mute",
                                }),
                            );
                        })
                    },
                );
                app_list_c.append(&entry.row);
            }
        })
    };
    *render_cell.borrow_mut() = Some(Rc::clone(&render));

    {
        let ui_c = Rc::clone(&ui);
        let render_c = Rc::clone(&render_cell);
        let main_entry_c = Rc::clone(&main_entry);
        let prot_timer_c = Rc::clone(&prot_timer);
        let handle =
            crate::shell::backend::add_subscription(vec!["audio".to_string()], move |svc, data| {
                match svc.as_str() {
                    "audio.volumeChanged" | "audio.micVolumeChanged" => {
                        let vol = mixer_json_u16(&data, "volume");
                        let muted = data
                            .get("muted")
                            .and_then(serde_json::Value::as_bool)
                            .unwrap_or(false);
                        let mut st = ui_c.borrow_mut();
                        if svc == "audio.volumeChanged" {
                            st.sink_volume = vol;
                            st.sink_muted = muted;
                        } else {
                            st.source_volume = vol;
                            st.source_muted = muted;
                        }
                        // Update the main entry in place — no rebuild, so an active
                        // slider drag is not interrupted.
                        let (v, m) = if st.show_output {
                            (st.sink_volume, st.sink_muted)
                        } else {
                            (st.source_volume, st.source_muted)
                        };
                        if let Some(entry) = main_entry_c.borrow().as_ref() {
                            entry.set_volume_pct(v, m);
                            entry.sync_colors(true, st.protection_triggered);
                        }
                    }
                    "audio.nodesChanged" => {
                        for method in ["audio.devices", "audio.streams"] {
                            let ui_r = Rc::clone(&ui_c);
                            let render_r = Rc::clone(&render_c);
                            crate::shell::backend::async_call(
                                method,
                                serde_json::json!({}),
                                move |resp| {
                                    let Ok(resp) = resp else { return };
                                    mixer_apply_response(method, &resp, &mut ui_r.borrow_mut());
                                    if let Some(render) = render_r.borrow().clone() {
                                        render();
                                    }
                                },
                            );
                        }
                    }
                    "audio.protection" => {
                        ui_c.borrow_mut().protection_triggered = true;
                        if let Some(entry) = main_entry_c.borrow().as_ref() {
                            entry.sync_colors(true, true);
                        }
                        if let Some(render) = render_c.borrow().clone() {
                            render();
                        }
                        // protectionResetTimer).
                        if let Some(id) = prot_timer_c.borrow_mut().take() {
                            crate::shell::animation::safe_remove_source(id);
                        }
                        let ui_t = Rc::clone(&ui_c);
                        let main_t = Rc::clone(&main_entry_c);
                        let timer_t = Rc::clone(&prot_timer_c);
                        let id =
                            glib::timeout_add_local_once(Duration::from_millis(1500), move || {
                                *timer_t.borrow_mut() = None;
                                ui_t.borrow_mut().protection_triggered = false;
                                if let Some(entry) = main_t.borrow().as_ref() {
                                    entry.sync_colors(true, false);
                                }
                            });
                        *prot_timer_c.borrow_mut() = Some(id);
                    }
                    _ => {}
                }
            });
        let holder = Rc::new(RefCell::new(Some(handle)));
        section.connect_destroy(move |_| {
            holder.borrow_mut().take();
        });
    }

    render();
    for method in ["volume.get", "audio.devices", "audio.streams"] {
        let ui_c = Rc::clone(&ui);
        let render_c = Rc::clone(&render_cell);
        crate::shell::backend::async_call(method, serde_json::json!({}), move |resp| {
            let Ok(resp) = resp else { return };
            mixer_apply_response(method, &resp, &mut ui_c.borrow_mut());
            if let Some(render) = render_c.borrow().clone() {
                render();
            }
        });
    }

    // (`contentWidth = min(width, 480)`, centered via `sideMargin`), and
    // `:24-28` the whole column (titlebar included) lives in a `Flickable`
    // (`contentHeight: contentColumn.implicitHeight`, `clip`). Same scroller
    // pattern as the wifi/bluetooth panels (`set_max_content_width`).
    let scroller = gtk4::ScrolledWindow::new();
    scroller.set_policy(gtk4::PolicyType::Never, gtk4::PolicyType::Automatic);
    scroller.set_hexpand(true);
    scroller.set_vexpand(true);
    scroller.set_max_content_width(480);
    let root = Box::new(Orientation::Vertical, 0);
    root.set_hexpand(true);
    root.set_vexpand(true);
    root.append(&scroller);
    scroller.set_child(Some(&section));
    root
}
