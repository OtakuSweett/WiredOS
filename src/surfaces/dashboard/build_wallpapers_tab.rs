//! Tab 1: WallpapersTab (Fixed + toolbar + FilterBar + grid).
//! `dashboard/mod.rs`.
use super::*;

pub(super) fn build_wallpapers_tab(stack: &Stack) -> ScrolledWindow {
    // ─── Tab 1: WallpapersTab ──────────────────────────────────────────
    let wall_tab = gtk4::Fixed::new();
    let wall_toolbar = Box::new(Orientation::Horizontal, 8);
    wall_toolbar.set_valign(gtk4::Align::Center);
    let w_search = Entry::new();
    w_search.set_placeholder_text(Some("Search wallpapers..."));
    w_search.add_css_class("wall-search-entry");
    w_search.set_hexpand(true);
    w_search.set_valign(gtk4::Align::Center);
    wall_toolbar.append(&w_search);

    // Monitor + Per-screen capsule (`eDP-1` / `DP-1` + circular ✓)
    let init_mon = crate::surfaces::wallpaper::focused_monitor_name().unwrap_or_default();
    let monitor_name = Rc::new(RefCell::new(init_mon.clone()));
    let mon_capsule = Box::new(Orientation::Horizontal, 8);
    mon_capsule.add_css_class("wall-pill-capsule");
    mon_capsule.set_valign(gtk4::Align::Center);
    let monitor_label = Label::new(Some(if init_mon.is_empty() {
        "Screen"
    } else {
        init_mon.as_str()
    }));
    monitor_label.add_css_class("wall-pill-label");
    monitor_label.set_valign(gtk4::Align::Center);
    mon_capsule.append(&monitor_label);
    let per_screen = gtk4::ToggleButton::with_label(icons::ACCEPT);
    per_screen.add_css_class("wall-pill-circle");
    per_screen.set_tooltip_text(Some("Per screen wallpaper"));
    per_screen.set_active(crate::surfaces::wallpaper::is_per_screen(&init_mon));
    per_screen.set_sensitive(!init_mon.is_empty());
    per_screen.set_valign(gtk4::Align::Center);
    mon_capsule.append(&per_screen);
    wall_toolbar.append(&mon_capsule);

    // OLED capsule (`OLED` + circular toggle)
    let oled_capsule = Box::new(Orientation::Horizontal, 8);
    oled_capsule.add_css_class("wall-pill-capsule");
    oled_capsule.set_valign(gtk4::Align::Center);
    let oled_lbl = Label::new(Some("OLED"));
    oled_lbl.add_css_class("wall-pill-label");
    oled_lbl.set_valign(gtk4::Align::Center);
    oled_capsule.append(&oled_lbl);
    let oled_mode = gtk4::ToggleButton::with_label(icons::ACCEPT);
    oled_mode.add_css_class("wall-pill-circle");
    oled_mode.set_valign(gtk4::Align::Center);
    let light_mode = crate::shell::config::WiredConfig::qml_theme_bool("lightMode", false);
    oled_mode.set_active(crate::shell::config::WiredConfig::qml_theme_bool(
        "oledMode", false,
    ));
    oled_mode.set_sensitive(!light_mode);
    oled_mode.set_tooltip_text(Some(
        "Use the QML theme's OLED color mode (disabled in light mode)",
    ));
    oled_mode.connect_toggled(|toggle| {
        let _ = crate::shell::config::WiredConfig::set_qml_theme_value(
            "oledMode",
            serde_json::Value::Bool(toggle.is_active()),
        );
        let _ = crate::shell::ipc_server::send_ipc_command("reload");
    });
    oled_capsule.append(&oled_mode);
    wall_toolbar.append(&oled_capsule);

    // Tint capsule (`Tint` + circular toggle)
    let tint_capsule = Box::new(Orientation::Horizontal, 8);
    tint_capsule.add_css_class("wall-pill-capsule");
    tint_capsule.set_valign(gtk4::Align::Center);
    let tint_label = Label::new(Some(&crate::shell::i18n::t("wallpapers.tint")));
    tint_label.add_css_class("wall-pill-label");
    tint_label.set_valign(gtk4::Align::Center);
    tint_capsule.append(&tint_label);
    let tint_switch = gtk4::ToggleButton::with_label(icons::ACCEPT);
    tint_switch.add_css_class("wall-pill-circle");
    tint_switch.set_valign(gtk4::Align::Center);
    tint_switch.set_active(crate::surfaces::wallpaper::effective_tint_enabled());
    tint_switch.connect_toggled(|toggle| {
        crate::surfaces::wallpaper::set_runtime_tint_override(Some(toggle.is_active()));
        let _ = crate::shell::ipc_server::send_ipc_command("reload");
    });
    tint_capsule.append(&tint_switch);
    wall_toolbar.append(&tint_capsule);

    // inside a fixed 200×48 slot). `onSchemeSelectorClosed` /
    // `onEscapePressedOnScheme` return focus to the search input
    // (`focusSearch()`); its Tab/Shift+Tab are intercepted by the tab-root
    // capture controller that drives the per-tab focus chain below.
    let scheme_selector = crate::surfaces::theme_edit::scheme_selector::SchemeSelector::new();
    {
        let search_focus = w_search.clone();
        scheme_selector.set_on_closed(Rc::new(move || {
            search_focus.grab_focus();
        }));
        let search_focus2 = w_search.clone();
        scheme_selector.set_on_escape(Rc::new(move || {
            search_focus2.grab_focus();
        }));
    }
    scheme_selector.widget().set_valign(gtk4::Align::Center);
    wall_toolbar.append(scheme_selector.widget());
    wall_toolbar.set_valign(gtk4::Align::Start);
    // the root ColumnLayout (no flickable); overflow clips at the content
    // width. The ScrolledWindow wrapper only exists to keep the minimum
    // width at 0 (GtkStack takes the max minimum across named children);
    // scrolling.
    let wall_toolbar_scroll = ScrolledWindow::new();
    // `Automatic` horizontal keeps the ScrolledWindow's MINIMUM at 0 (it
    // isolates the toolbar's 510px natural minimum from the GtkStack, which
    // takes the max minimum across named children); overlay scrollbars fade
    wall_toolbar_scroll.set_policy(gtk4::PolicyType::Automatic, gtk4::PolicyType::Never);
    wall_toolbar_scroll.set_overflow(gtk4::Overflow::Hidden);
    wall_toolbar_scroll.set_child(Some(&wall_toolbar));
    wall_toolbar_scroll.set_size_request(830, 48);
    wall_tab.put(&wall_toolbar_scroll, 0.0, 0.0);
    tint_switch.set_can_focus(true);

    let w_scroll = ScrolledWindow::new();
    w_scroll.set_vexpand(true);
    w_scroll.set_hexpand(true);
    // `Automatic` horizontal keeps the ScrolledWindow minimum at 0: the
    // GridView's 7×67=469 minimum must not leak into the Fixed/Stack
    // (the grid itself never overflows 464+8, so no scrollbar appears).
    w_scroll.set_hscrollbar_policy(gtk4::PolicyType::Never);
    let focused_monitor = crate::surfaces::wallpaper::focused_monitor_name();
    let cur_wall =
        crate::surfaces::wallpaper::resolve_wallpaper_path_for_monitor(focused_monitor.as_deref());
    let selected_wallpaper = Rc::new(RefCell::new(cur_wall.clone()));
    let wallpaper_model = gtk4::StringList::new(&[]);
    let wallpaper_query = Rc::new(RefCell::new(String::new()));
    let filter_query = Rc::clone(&wallpaper_query);
    let wall_active_filters: Rc<RefCell<Vec<String>>> = Rc::new(RefCell::new(Vec::new()));
    let filter_active = Rc::clone(&wall_active_filters);
    let wall_dir = crate::surfaces::wallpaper::configured_wallpaper_dir();
    let wallpaper_filter = gtk4::CustomFilter::new(move |item| {
        let Some(item) = item.downcast_ref::<gtk4::StringObject>() else {
            return false;
        };
        let item_text = item.string();
        let path = Path::new(item_text.as_str());
        let text_ok = {
            let query = filter_query.borrow();
            query.is_empty() || item_text.to_lowercase().contains(query.as_str())
        };
        if !text_ok {
            return false;
        }
        let active = filter_active.borrow();
        if active.is_empty() {
            return true;
        }
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.to_ascii_lowercase())
            .unwrap_or_default();
        let ftype = if matches!(
            ext.as_str(),
            "jpg" | "jpeg" | "png" | "webp" | "tif" | "tiff" | "bmp"
        ) {
            "image"
        } else if ext == "gif" {
            "gif"
        } else if matches!(ext.as_str(), "mp4" | "webm" | "mov" | "avi" | "mkv") {
            "video"
        } else {
            "unknown"
        };
        let subfolder = wall_dir.as_ref().and_then(|dir| {
            let rel = path.strip_prefix(dir.as_path()).ok()?;
            let parts: Vec<_> = rel.components().collect();
            (parts.len() > 1).then(|| parts[0].as_os_str().to_string_lossy().into_owned())
        });
        active.iter().any(|f| {
            if f == ftype {
                return true;
            }
            if let Some(rest) = f.strip_prefix("subfolder_") {
                return subfolder.as_deref() == Some(rest);
            }
            false
        })
    });

    // `activeFilters`; its Tab/Shift+Tab/Escape signals feed the per-tab
    // search(-1) → per-screen → OLED → tint → scheme → filters → search.
    let chain_next_cell: ChainCell = Rc::new(RefCell::new(None));
    let chain_prev_cell: ChainCell = Rc::new(RefCell::new(None));
    let next_cell_w = Rc::clone(&chain_next_cell);
    let prev_cell_w = Rc::clone(&chain_prev_cell);
    let search_focus_fb = w_search.clone();
    let filter_for_bar = wallpaper_filter.clone();
    let filter_bar = Rc::new(crate::surfaces::filter_bar::FilterBar::new(
        crate::surfaces::filter_bar::FilterBarArgs {
            active_filters: Rc::clone(&wall_active_filters),
            on_filter_toggled: Rc::new(move |_| {
                filter_for_bar.changed(gtk4::FilterChange::Different);
            }),
            on_escape: Rc::new(move || {
                search_focus_fb.grab_focus();
            }),
            on_shift_tab: Rc::new(move || {
                if let Some(f) = prev_cell_w.borrow().as_ref() {
                    f();
                }
            }),
            on_tab: Rc::new(move || {
                if let Some(f) = next_cell_w.borrow().as_ref() {
                    f();
                }
            }),
        },
    ));
    // centered Flickable is handled inside the FilterBar (`Align::Center`).
    // centers its content; place it centered under the toolbar (spacing 8).
    let (fw_min, fw_nat, _, _) = filter_bar.root.measure(gtk4::Orientation::Horizontal, 830);
    let (_, fh_nat, _, _) = filter_bar.root.measure(gtk4::Orientation::Vertical, 10000);
    let fw = fw_nat.max(fw_min);
    filter_bar.root.set_size_request(fw, fh_nat);
    wall_tab.put(&filter_bar.root, ((830 - fw) / 2) as f64, 56.0);
    let focus_index = Rc::new(Cell::new(-1i32));
    let chain_next: Rc<dyn Fn()> = {
        let fi = Rc::clone(&focus_index);
        let ps = per_screen.clone();
        let oled = oled_mode.clone();
        let tint = tint_switch.clone();
        let scheme = Rc::clone(&scheme_selector);
        let search = w_search.clone();
        let fb = Rc::clone(&filter_bar);
        Rc::new(move || {
            let i = fi.get();
            if i == -1 {
                fi.set(0);
                ps.grab_focus();
            } else if i == 4 {
                fi.set(-1);
                search.grab_focus();
            } else {
                fi.set(i + 1);
                match i + 1 {
                    1 => {
                        oled.grab_focus();
                    }
                    2 => {
                        tint.grab_focus();
                    }
                    3 => {
                        scheme.open_and_focus();
                    }
                    _ => {
                        fb.focus_filters();
                    }
                }
            }
        })
    };
    let chain_prev: Rc<dyn Fn()> = {
        let fi = Rc::clone(&focus_index);
        let ps = per_screen.clone();
        let oled = oled_mode.clone();
        let tint = tint_switch.clone();
        let scheme = Rc::clone(&scheme_selector);
        let search = w_search.clone();
        let fb = Rc::clone(&filter_bar);
        Rc::new(move || {
            let i = fi.get();
            if i <= 0 {
                fi.set(-1);
                search.grab_focus();
            } else {
                fi.set(i - 1);
                match i - 1 {
                    0 => {
                        ps.grab_focus();
                    }
                    1 => {
                        oled.grab_focus();
                    }
                    2 => {
                        tint.grab_focus();
                    }
                    3 => {
                        scheme.open_and_focus();
                    }
                    _ => {
                        fb.focus_filters();
                    }
                }
            }
        })
    };
    *chain_next_cell.borrow_mut() = Some(Rc::clone(&chain_next));
    *chain_prev_cell.borrow_mut() = Some(Rc::clone(&chain_prev));

    // intercepts them once in the capture phase on the tab root.
    let tab_keys = gtk4::EventControllerKey::new();
    tab_keys.set_propagation_phase(gtk4::PropagationPhase::Capture);
    let next_k = Rc::clone(&chain_next);
    let prev_k = Rc::clone(&chain_prev);
    tab_keys.connect_key_pressed(move |_, key, _, mods| {
        if key != gdk::Key::Tab {
            return glib::Propagation::Proceed;
        }
        if mods.contains(gdk::ModifierType::SHIFT_MASK) {
            prev_k();
        } else {
            next_k();
        }
        glib::Propagation::Stop
    });
    wall_tab.add_controller(tab_keys);
    let filtered_wallpapers = gtk4::FilterListModel::new(
        Some(wallpaper_model.clone()),
        Some(wallpaper_filter.clone()),
    );

    let wallpaper_flow = gtk4::FlowBox::new();
    wallpaper_flow.set_homogeneous(true);
    wallpaper_flow.set_min_children_per_line(7);
    wallpaper_flow.set_max_children_per_line(7);
    wallpaper_flow.set_row_spacing(6);
    wallpaper_flow.set_column_spacing(6);
    wallpaper_flow.set_halign(gtk4::Align::Start);
    wallpaper_flow.set_valign(gtk4::Align::Start);
    wallpaper_flow.set_hexpand(false);
    wallpaper_flow.set_vexpand(false);
    wallpaper_flow.set_selection_mode(gtk4::SelectionMode::None);
    wallpaper_flow.set_activate_on_single_click(true);

    let selected_for_bind = Rc::clone(&selected_wallpaper);
    let current_for_activate = Rc::clone(&selected_wallpaper);
    let per_screen_for_activate = per_screen.clone();
    let monitor_for_activate = monitor_name.clone();
    let flow_w = wallpaper_flow.downgrade();
    wallpaper_flow.bind_model(Some(&filtered_wallpapers), move |object| {
        let path_str = object
            .downcast_ref::<gtk4::StringObject>()
            .map(|s| s.string().to_string())
            .unwrap_or_default();
        let path = PathBuf::from(&path_str);
        let is_current = selected_for_bind.borrow().as_ref() == Some(&path);

        let button = Button::new();
        button.add_css_class("dash-wall-btn");
        if is_current {
            button.add_css_class("current");
        }
        button.set_size_request(110, 110);
        button.set_halign(gtk4::Align::Center);
        button.set_valign(gtk4::Align::Start);
        button.set_overflow(gtk4::Overflow::Hidden);
        button.set_tooltip_text(Some(&path_str));
        button.set_widget_name(&path_str);

        let card = gtk4::Overlay::new();
        card.add_css_class("dash-wall-card");
        card.set_size_request(106, 106);
        card.set_halign(gtk4::Align::Center);
        card.set_valign(gtk4::Align::Center);
        card.set_overflow(gtk4::Overflow::Hidden);
        let pic = Picture::new();
        pic.set_size_request(106, 106);
        pic.set_can_shrink(true);
        pic.set_content_fit(ContentFit::Cover);
        pic.set_hexpand(false);
        pic.set_vexpand(false);
        card.set_child(Some(&pic));

        let badge = Label::new(Some("CURRENT"));
        badge.add_css_class("dash-wall-current-badge");
        badge.set_halign(gtk4::Align::Fill);
        badge.set_valign(gtk4::Align::End);
        badge.set_visible(is_current);
        card.add_overlay(&badge);
        card.set_measure_overlay(&badge, false);

        let is_video = path.extension().and_then(|e| e.to_str()).is_some_and(|e| {
            matches!(
                e.to_ascii_lowercase().as_str(),
                "mp4" | "webm" | "mov" | "avi" | "mkv"
            )
        });
        let mut src = path.clone();
        let mut has_thumb = !is_video;
        if is_video && let Some(cand) = find_existing_video_thumbnail(&path) {
            src = cand;
            has_thumb = true;
        }
        if has_thumb {
            let thumb_path = src.to_string_lossy().into_owned();
            let pic_w = pic.downgrade();
            glib::MainContext::default().spawn_local(async move {
                let file = gtk4::gio::File::for_path(&thumb_path);
                let Ok(stream) = file.read_future(glib::Priority::LOW).await else {
                    return;
                };
                let Ok(pb) = Pixbuf::from_stream_at_scale_future(&stream, 160, 160, true).await
                else {
                    return;
                };
                if let Some(p) = pic_w.upgrade() {
                    let tex = gdk::Texture::for_pixbuf(&pb);
                    p.set_paintable(Some(&tex));
                }
            });
        } else {
            button.add_css_class("dash-wall-video-placeholder");
            let v_lbl = Label::new(Some("MP4"));
            v_lbl.add_css_class("dash-wall-current-badge");
            v_lbl.set_halign(gtk4::Align::Center);
            v_lbl.set_valign(gtk4::Align::Center);
            card.add_overlay(&v_lbl);
            card.set_measure_overlay(&v_lbl, false);
            if let Some(cache_path) = video_thumbnail_cache_path(&path) {
                enqueue_video_thumbnail(
                    path.clone(),
                    cache_path,
                    pic.downgrade(),
                    v_lbl.downgrade(),
                    button.downgrade(),
                );
            }
        }

        let cur_rc = Rc::clone(&current_for_activate);
        let ps_c = per_screen_for_activate.clone();
        let mon_c = Rc::clone(&monitor_for_activate);
        let fw = flow_w.clone();
        let path_c = path.clone();
        button.connect_clicked(move |_| {
            let cur_mon = crate::surfaces::wallpaper::focused_monitor_name()
                .unwrap_or_else(|| mon_c.borrow().clone());
            let (target_monitor, sync_all) =
                crate::surfaces::wallpaper::wallpaper_target_for_mode(ps_c.is_active(), &cur_mon);
            if crate::surfaces::wallpaper::set_wallpaper(&path_c, target_monitor, sync_all).is_ok()
            {
                let new_str = path_c.to_string_lossy().into_owned();
                *cur_rc.borrow_mut() = Some(path_c.clone());
                if let Some(flow) = fw.upgrade() {
                    let mut child = flow.first_child();
                    while let Some(c) = child {
                        let next = c.next_sibling();
                        if let Some(fb_child) = c.downcast_ref::<gtk4::FlowBoxChild>()
                            && let Some(btn) = fb_child.child().and_downcast::<Button>()
                        {
                            let matched = btn.widget_name().as_str() == new_str;
                            if matched {
                                btn.add_css_class("current");
                            } else {
                                btn.remove_css_class("current");
                            }
                            if let Some(ov) = btn.child().and_downcast::<gtk4::Overlay>() {
                                let mut oc = ov.first_child();
                                while let Some(o) = oc {
                                    let onext = o.next_sibling();
                                    if let Ok(lbl) = o.downcast::<Label>() {
                                        lbl.set_visible(matched);
                                    }
                                    oc = onext;
                                }
                            }
                        }
                        child = next;
                    }
                }
                refresh_wallpaper_surfaces();
            }
        });

        button.set_child(Some(&card));
        let child = gtk4::FlowBoxChild::new();
        child.set_size_request(110, 110);
        child.set_halign(gtk4::Align::Start);
        child.set_valign(gtk4::Align::Start);
        child.set_child(Some(&button));
        child.upcast()
    });

    w_scroll.set_child(Some(&wallpaper_flow));
    let grid_y = 56 + fh_nat + 8;
    w_scroll.set_size_request(830, DASH_CONTENT_H - grid_y);
    wall_tab.put(&w_scroll, 0.0, grid_y as f64);

    let query_state = Rc::clone(&wallpaper_query);
    let filter_for_search = wallpaper_filter.clone();
    w_search.connect_changed(move |entry| {
        let text = entry.text().to_lowercase();
        if let Ok(mut cur) = query_state.try_borrow_mut() {
            *cur = text;
        } else {
            // Re-entrant borrow: defer one idle tick (never panic).
            let qs = query_state.clone();
            glib::idle_add_local_once(move || {
                if let Ok(mut cur) = qs.try_borrow_mut() {
                    *cur = text;
                }
            });
        }
        filter_for_search.changed(gtk4::FilterChange::Different);
    });

    fn spawn_wallpaper_scan(model: gtk4::StringList, filter: gtk4::CustomFilter) {
        let (wall_tx, wall_rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let _ = wall_tx.send(crate::surfaces::wallpaper::list_wallpapers());
        });
        glib::timeout_add_local(Duration::from_millis(40), move || {
            match wall_rx.try_recv() {
                Ok(paths) => {
                    let next: Vec<String> = paths
                        .into_iter()
                        .filter_map(|p| p.to_str().map(str::to_owned))
                        .collect();
                    let n = model.n_items();
                    let unchanged = n as usize == next.len()
                        && (0..n).all(|i| {
                            model
                                .string(i)
                                .is_some_and(|s| s.as_str() == next[i as usize])
                        });
                    if !unchanged {
                        let refs: Vec<&str> = next.iter().map(String::as_str).collect();
                        model.splice(0, n, &refs);
                        filter.changed(gtk4::FilterChange::Different);
                    }
                    glib::ControlFlow::Break
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => glib::ControlFlow::Continue,
                Err(std::sync::mpsc::TryRecvError::Disconnected) => glib::ControlFlow::Break,
            }
        });
    }

    let _current_path = cur_wall.clone();
    spawn_wallpaper_scan(wallpaper_model.clone(), wallpaper_filter.clone());
    {
        let model_map = wallpaper_model.clone();
        let filter_map = wallpaper_filter.clone();
        wall_tab.connect_map(move |_| {
            spawn_wallpaper_scan(model_map.clone(), filter_map.clone());
        });
    }
    {
        let monitor = Rc::clone(&monitor_name);
        let mon_lbl = monitor_label.downgrade();
        let current = Rc::clone(&selected_wallpaper);
        per_screen.connect_toggled(move |switch| {
            let cur_mon = crate::surfaces::wallpaper::focused_monitor_name()
                .unwrap_or_else(|| monitor.borrow().clone());
            if !cur_mon.is_empty() {
                *monitor.borrow_mut() = cur_mon.clone();
                if let Some(lbl) = mon_lbl.upgrade() {
                    lbl.set_text(&cur_mon);
                }
            }
            let current = current.borrow().clone();
            if crate::surfaces::wallpaper::set_per_screen_mode(
                &cur_mon,
                switch.is_active(),
                current.as_deref(),
            )
            .is_ok()
            {
                refresh_wallpaper_surfaces();
            }
        });
    }
    // fixed tab (464×430) — toolbar, FilterBar and the grid container share
    // the allocation; there is NO outer scroll. The grid scrolls inside its
    // own `w_scroll` (≡ ClippingRectangle + GridView anchors.fill).
    stack.add_named(&wall_tab, Some("wallpapers"));
    w_scroll
}
