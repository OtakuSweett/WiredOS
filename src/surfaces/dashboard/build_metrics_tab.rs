//! Tab 2: MetricsTab (recursos, gráficas y monitor del sistema).
//! `dashboard/mod.rs`.
use super::*;

/// Estado del tab de métricas consumido por el wiring de `new()`
/// (sync/unmap/destroy) y por `DashboardSurface`.
pub(super) struct MetricsTabState {
    pub sync_sys_monitor: Rc<dyn Fn()>,
    pub res_scroll: ScrolledWindow,
    pub mon_active: Rc<Cell<bool>>,
    pub sys_sub_handle: Rc<RefCell<Option<crate::shell::backend::SubscriptionHandle>>>,
    pub sys_res: Rc<RefCell<crate::shared::metrics::SystemResourcesState>>,
    pub chart_zoom: Rc<Cell<f64>>,
    pub gpu_state: Rc<RefCell<Vec<DynMetricRow>>>,
    pub disk_state: Rc<RefCell<Vec<DynMetricRow>>>,
}

fn read_local_net_summary() -> String {
    let Ok(content) = std::fs::read_to_string("/proc/net/dev") else {
        return "Network: unavailable".to_owned();
    };
    let mut lines = Vec::new();
    for line in content.lines().skip(2) {
        let Some((raw_iface, rest)) = line.split_once(':') else {
            continue;
        };
        let iface = raw_iface.trim();
        if iface == "lo" || iface.starts_with("docker") || iface.starts_with("veth") {
            continue;
        }
        let oper = std::fs::read_to_string(format!("/sys/class/net/{iface}/operstate"))
            .unwrap_or_default();
        if oper.trim() != "up" {
            continue;
        }
        let cols: Vec<&str> = rest.split_whitespace().collect();
        let rx_mb = cols
            .first()
            .and_then(|s| s.parse::<u64>().ok())
            .unwrap_or(0) as f64
            / (1024.0 * 1024.0);
        let tx_mb =
            cols.get(8).and_then(|s| s.parse::<u64>().ok()).unwrap_or(0) as f64 / (1024.0 * 1024.0);
        lines.push(format!("{iface}: ↓{rx_mb:.1}M ↑{tx_mb:.1}M"));
    }
    if lines.is_empty() {
        "Network: offline".to_owned()
    } else {
        lines.join("\n")
    }
}

pub(super) fn build_metrics_tab(root: &Box, stack: &Stack, home: String) -> MetricsTabState {
    // ─── Tab 2: MetricsTab (1:1) ───────────────────────────────────────
    // panel (preferredWidth 250, fillHeight) + right chart ColumnLayout
    // (fillWidth, fillHeight). GtkBox would hand the left panel its
    // Fixed with the exact RowLayout math: content 398 = 250 + 8 + 140,
    // height = the dashboard's fixed 430.
    let metrics_tab = gtk4::Fixed::new();
    metrics_tab.set_size_request(830, DASH_CONTENT_H);
    let m_left = Box::new(Orientation::Vertical, 2);
    m_left.add_css_class("dash-metrics-left");
    m_left.set_size_request(250, DASH_CONTENT_H);

    // info Column (spacing 4, valign center) with user/hostname/OS rows.
    let info_row = Box::new(Orientation::Horizontal, 16);
    info_row.set_margin_start(16);
    info_row.set_margin_end(16);
    let roundness = crate::shell::config::WiredConfig::load_notch_surface_config().roundness;
    let avatar_radius = if roundness > 0 {
        (96.0 / 2.0) * (f64::from(roundness) / 16.0)
    } else {
        0.0
    };
    let avatar_box = Rc::new(crate::components::StyledRect::new("primary"));
    avatar_box.set_radius(avatar_radius);
    avatar_box.overlay.set_size_request(96, 96);
    avatar_box.overlay.set_cursor_from_name(Some("pointer"));
    let av_area = DrawingArea::new();
    av_area.set_size_request(92, 92);
    av_area.set_margin_start(2);
    av_area.set_margin_end(2);
    av_area.set_margin_top(2);
    av_area.set_margin_bottom(2);
    let face_icon_path = PathBuf::from(&home).join(".face.icon");
    let face_fallback_path = PathBuf::from(&home).join(".face");
    let load_metrics_avatar = {
        let icon_p = face_icon_path.clone();
        let fb_p = face_fallback_path.clone();
        move || {
            if icon_p.exists() {
                load_circle_pixbuf(&icon_p, 92)
            } else {
                load_circle_pixbuf(&fb_p, 92)
            }
        }
    };
    let av_pb = Rc::new(RefCell::new(load_metrics_avatar()));
    let av_hovered = Rc::new(Cell::new(false));
    {
        let av_pb_draw = Rc::clone(&av_pb);
        let av_hov_draw = Rc::clone(&av_hovered);
        av_area.set_draw_func(move |_, cr, w, h| {
            let (wf, hf) = (f64::from(w), f64::from(h));
            let r = if roundness > 0 {
                (hf / 2.0) * (f64::from(roundness) / 16.0)
            } else {
                0.0
            };
            crate::components::rounded_rect_corners(cr, 0.0, 0.0, wf, hf, r, r, r, r);
            cr.clip();
            let pal = ThemePalette::load();
            if let Some(ref pb) = *av_pb_draw.borrow() {
                let pw = f64::from(pb.width());
                let ph = f64::from(pb.height());
                let scale = (wf / pw).max(hf / ph);
                let dx = (wf - pw * scale) * 0.5;
                let dy = (hf - ph * scale) * 0.5;
                let _ = cr.save();
                cr.translate(dx, dy);
                cr.scale(scale, scale);
                cr.set_source_pixbuf(pb, 0.0, 0.0);
                let _ = cr.paint();
                let _ = cr.restore();
            } else {
                let rgb = parse_hex_rgb(&pal.surface_container);
                cr.set_source_rgb(rgb.0, rgb.1, rgb.2);
                let _ = cr.paint();
                let icon_rgb = parse_hex_rgb(&pal.over_surface_variant);
                crate::components::draw_phosphor_icon(
                    cr,
                    wf / 2.0,
                    hf / 2.0,
                    icons::USER,
                    48.0,
                    0.0,
                    1.0,
                    icon_rgb,
                );
            }
            if av_hov_draw.get() {
                let ov = parse_hex_rgb(&pal.over_surface);
                cr.set_source_rgba(ov.0, ov.1, ov.2, 0.1);
                cr.rectangle(0.0, 0.0, wf, hf);
                let _ = cr.fill();
            }
        });
    }
    avatar_box.set_child(&av_area);
    {
        let av_hover = gtk4::EventControllerMotion::new();
        let hov_enter = Rc::clone(&av_hovered);
        let av_w_enter = av_area.downgrade();
        av_hover.connect_enter(move |_, _, _| {
            hov_enter.set(true);
            if let Some(a) = av_w_enter.upgrade() {
                a.queue_draw();
            }
        });
        let hov_leave = Rc::clone(&av_hovered);
        let av_w_leave = av_area.downgrade();
        av_hover.connect_leave(move |_| {
            hov_leave.set(false);
            if let Some(a) = av_w_leave.upgrade() {
                a.queue_draw();
            }
        });
        avatar_box.overlay.add_controller(av_hover);
    }
    {
        let av_click = gtk4::GestureClick::new();
        av_click.set_button(1);
        av_click.connect_released(move |_, _, _, _| {
            crate::shell::global_states::GlobalStatesCoordinator::shared()
                .pick_user_avatar(None, None);
        });
        avatar_box.overlay.add_controller(av_click);
    }
    let metrics_avatar_observer: Rc<dyn Fn()> = {
        let av_w = av_area.downgrade();
        let pb_w = Rc::downgrade(&av_pb);
        let icon_p = face_icon_path.clone();
        let fb_p = face_fallback_path.clone();
        Rc::new(move || {
            if let Some(pb_rc) = pb_w.upgrade() {
                *pb_rc.borrow_mut() = if icon_p.exists() {
                    load_circle_pixbuf(&icon_p, 92)
                } else {
                    load_circle_pixbuf(&fb_p, 92)
                };
            }
            if let Some(area) = av_w.upgrade() {
                area.queue_draw();
            }
        })
    };
    crate::shell::global_states::GlobalStatesCoordinator::shared()
        .subscribe_avatar_updated(&metrics_avatar_observer);
    info_row.append(&avatar_box.overlay);
    let info_col = Box::new(Orientation::Vertical, 4);
    info_col.set_hexpand(true);
    info_col.set_valign(gtk4::Align::Center);
    let user = std::env::var("USER").unwrap_or_else(|_| "user".to_string());
    let mut cap = user.chars();
    let user_name: String =
        cap.next().unwrap_or('U').to_uppercase().collect::<String>() + cap.as_str();
    let real_host = read_real_hostname();
    let real_distro = read_real_distro_name();
    let host_lbl_ref = Rc::new(RefCell::new(None::<Label>));
    let os_lbl_ref = Rc::new(RefCell::new(None::<Label>));
    let os_icon_lbl = Label::new(Some(if real_distro.to_lowercase().contains("arch") {
        ""
    } else {
        ""
    }));
    os_icon_lbl.add_css_class("dash-metric-os-icon");
    for (row_idx, (icon, text)) in [
        (Some(icons::USER), user_name.clone()),
        (Some(icons::AT), real_host),
        (None, real_distro),
    ]
    .into_iter()
    .enumerate()
    {
        let row = Box::new(Orientation::Horizontal, 4);
        if let Some(g) = icon {
            let lbl = Label::new(Some(g));
            lbl.add_css_class("dash-metric-icon");
            lbl.add_css_class("phosphor-icon");
            row.append(&lbl);
        } else {
            row.append(&os_icon_lbl);
        }
        let t = Label::new(Some(&text));
        t.add_css_class("dash-metric-text");
        t.set_hexpand(true);
        t.set_xalign(0.0);
        t.set_ellipsize(pango::EllipsizeMode::End);
        if row_idx == 1 {
            *host_lbl_ref.borrow_mut() = Some(t.clone());
        } else if row_idx == 2 {
            *os_lbl_ref.borrow_mut() = Some(t.clone());
        }
        row.append(&t);
        info_col.append(&row);
    }
    info_row.append(&info_col);
    m_left.append(&info_row);

    // fillWidth) + fontSize(-2) label + separator, spacing 8, margins 16.
    let sys_row = Box::new(Orientation::Horizontal, 8);
    sys_row.set_margin_start(16);
    sys_row.set_margin_end(16);
    sys_row.append(&plain_separator_h());
    let sys_lbl = Label::new(Some(&crate::shell::i18n::t("settings.system")));
    sys_lbl.add_css_class("dash-metric-caption");
    sys_row.append(&sys_lbl);
    sys_row.append(&plain_separator_h());
    m_left.append(&sys_row);

    // dynamic GPU/disk rows, all via the shared `ResourceItem` builder.
    let cpu_group = Box::new(Orientation::Vertical, 4);
    let cpu_item = ResourceItem::new(icons::CPU, ThemePalette::load().red.clone());
    let cpu_detail_row = Box::new(Orientation::Horizontal, 4);
    let cpu_lbl = Label::new(Some("CPU"));
    cpu_lbl.add_css_class("dash-metric-detail");
    cpu_lbl.set_halign(gtk4::Align::Start);
    cpu_lbl.set_ellipsize(pango::EllipsizeMode::Middle);
    let cpu_pct_lbl = Label::new(Some("0%"));
    cpu_pct_lbl.add_css_class("dash-metric-pct");
    let cpu_temp_icon = Label::new(Some(icons::TEMPERATURE));
    cpu_temp_icon.add_css_class("phosphor-icon");
    cpu_temp_icon.add_css_class("dash-metric-detail");
    cpu_temp_icon.set_visible(false);
    let cpu_temp_lbl = Label::new(Some(""));
    cpu_temp_lbl.add_css_class("dash-metric-pct");
    cpu_temp_lbl.set_visible(false);
    cpu_detail_row.append(&cpu_lbl);
    cpu_detail_row.append(&plain_separator_h());
    cpu_detail_row.append(&cpu_pct_lbl);
    cpu_detail_row.append(&cpu_temp_icon);
    cpu_detail_row.append(&cpu_temp_lbl);
    cpu_group.append(&cpu_item.row);
    cpu_group.append(&cpu_detail_row);

    let ram_group = Box::new(Orientation::Vertical, 4);
    let ram_item = ResourceItem::new(icons::RAM, ThemePalette::load().cyan.clone());
    let ram_detail_row = Box::new(Orientation::Horizontal, 4);
    let ram_lbl = Label::new(Some("0.0 GB / 0.0 GB"));
    ram_lbl.add_css_class("dash-metric-detail");
    ram_lbl.set_halign(gtk4::Align::Start);
    ram_lbl.set_ellipsize(pango::EllipsizeMode::Middle);
    let ram_pct_lbl = Label::new(Some("0%"));
    ram_pct_lbl.add_css_class("dash-metric-pct");
    ram_detail_row.append(&ram_lbl);
    ram_detail_row.append(&plain_separator_h());
    ram_detail_row.append(&ram_pct_lbl);
    ram_group.append(&ram_item.row);
    ram_group.append(&ram_detail_row);

    // NET row (B4.1): iface | ↓rx ↑tx, barra auto-escalada al pico de tráfico.
    let net_group = Box::new(Orientation::Vertical, 4);
    let net_item = ResourceItem::new(icons::ETHERNET, ThemePalette::load().green.clone());
    let net_detail_row = Box::new(Orientation::Horizontal, 4);
    let net_lbl = Label::new(Some("NET"));
    net_lbl.add_css_class("dash-metric-detail");
    net_lbl.set_halign(gtk4::Align::Start);
    net_lbl.set_ellipsize(pango::EllipsizeMode::Middle);
    let net_rate_lbl = Label::new(Some("—"));
    net_rate_lbl.add_css_class("dash-metric-pct");
    net_detail_row.append(&net_lbl);
    net_detail_row.append(&plain_separator_h());
    net_detail_row.append(&net_rate_lbl);
    net_group.append(&net_item.row);
    net_group.append(&net_detail_row);

    let gpu_box = Box::new(Orientation::Vertical, 12);
    let disk_box = Box::new(Orientation::Vertical, 12);
    let m_resources = Box::new(Orientation::Vertical, 12);
    m_resources.set_margin_start(16); // Flickable left/right margins (QML:307-308)
    m_resources.set_margin_end(16);
    m_resources.append(&cpu_group);
    m_resources.append(&ram_group);
    m_resources.append(&net_group);
    m_resources.append(&gpu_box);
    m_resources.append(&disk_box);
    // (margins 16) that fills the remaining panel height and scrolls
    // vertically; vertical-only, no visible scrollbar.
    let res_scroll = ScrolledWindow::new();
    res_scroll.set_vexpand(true);
    res_scroll.set_policy(gtk4::PolicyType::Never, gtk4::PolicyType::Automatic);
    res_scroll.set_overflow(gtk4::Overflow::Hidden);
    res_scroll.set_child(Some(&m_resources));
    m_left.append(&res_scroll);

    type PiApplyFn = Rc<dyn Fn(&serde_json::Value)>;
    let pi_mode = Rc::new(Cell::new(false));
    let pi_needs_clear = Rc::new(Cell::new(false));
    let pc_needs_clear = Rc::new(Cell::new(false));
    let pi_timer: Rc<RefCell<Option<glib::SourceId>>> = Rc::new(RefCell::new(None));
    let pi_apply_cb: Rc<RefCell<Option<PiApplyFn>>> = Rc::new(RefCell::new(None));

    // Local network summary (reads /proc/net/dev natively)
    {
        let net_box = Box::new(Orientation::Vertical, 4);
        net_box.set_margin_start(12);
        net_box.set_margin_end(12);
        net_box.set_margin_top(4);
        net_box.set_margin_bottom(8);

        let sep = gtk4::Separator::new(Orientation::Horizontal);
        sep.set_opacity(0.16);
        sep.set_margin_bottom(2);
        net_box.append(&sep);

        let summary_lbl = Label::new(Some(&read_local_net_summary()));
        summary_lbl.add_css_class("metrics-node-summary");
        summary_lbl.set_halign(gtk4::Align::Start);
        summary_lbl.set_xalign(0.0);
        summary_lbl.set_wrap(true);
        summary_lbl.set_margin_start(2);

        net_box.append(&summary_lbl);
        m_left.append(&net_box);
    }

    metrics_tab.put(&m_left, 0.0, 0.0);

    // Dynamic row state (GPU/disk); kept alive by the dashboard destroy.
    let gpu_state: Rc<RefCell<Vec<DynMetricRow>>> = Rc::new(RefCell::new(Vec::new()));
    let disk_state: Rc<RefCell<Vec<DynMetricRow>>> = Rc::new(RefCell::new(Vec::new()));

    let sys_res = Rc::new(RefCell::new(crate::shared::metrics::SystemResourcesState {
        max_history_points: 250,
        valid_disks: crate::shared::metrics::validate_disks(
            &crate::shell::config::WiredConfig::system_disks(),
        ),
        ..crate::shared::metrics::SystemResourcesState::default()
    }));
    let chart_zoom = Rc::new(Cell::new(1.0_f64));
    let graph = DrawingArea::new();
    graph.set_hexpand(true);
    graph.set_vexpand(true);
    {
        let sys_res_draw = Rc::downgrade(&sys_res);
        let zoom_draw = Rc::downgrade(&chart_zoom);
        graph.set_draw_func(move |_, cr, w, h| {
            let (wf, hf) = (f64::from(w), f64::from(h));
            let pal = ThemePalette::load();
            let (Some(sys_rc), Some(zoom_rc)) = (sys_res_draw.upgrade(), zoom_draw.upgrade())
            else {
                return;
            };
            let snap = sys_rc.borrow();
            if snap.cpu_history.len() < 2 {
                // Still draw the 8-division horizontal grid in rest/initial state
                let surf = parse_hex_rgb(&pal.surface);
                cr.set_source_rgb(surf.0, surf.1, surf.2);
                cr.set_line_width(1.0);
                for i in 1..8 {
                    let y = hf * (f64::from(i) / 8.0);
                    cr.move_to(0.0, y);
                    cr.line_to(wf, y);
                }
                let _ = cr.stroke();
                return;
            }

            let zoomed_max_points = crate::shared::metrics::zoomed_max_points(zoom_rc.get());
            let point_spacing = wf / (zoomed_max_points.saturating_sub(1).max(1) as f64);
            let actual_points = zoomed_max_points.min(snap.cpu_history.len());
            let graph_offset = wf - ((actual_points.saturating_sub(1) as f64) * point_spacing);

            let surf = parse_hex_rgb(&pal.surface);
            cr.set_source_rgb(surf.0, surf.1, surf.2);
            cr.set_line_width(1.0);
            for i in 1..8 {
                let y = hf * (f64::from(i) / 8.0);
                cr.move_to(0.0, y);
                cr.line_to(wf, y);
            }
            let _ = cr.stroke();

            cr.set_source_rgb(surf.0, surf.1, surf.2);
            cr.set_line_width(2.0);
            let total_data_points = snap.total_data_points as i64;
            let window_start = total_data_points - actual_points as i64;
            let first_grid_line = (window_start.div_euclid(10)) * 10;
            let mut abs_idx = first_grid_line;
            while abs_idx <= total_data_points + 10 {
                let vis_idx = abs_idx - window_start;
                if vis_idx >= 0 && (vis_idx as usize) < actual_points {
                    let x = graph_offset + (vis_idx as f64 * point_spacing);
                    cr.move_to(x, 0.0);
                    cr.line_to(x, hf);
                }
                abs_idx += 10;
            }
            let _ = cr.stroke();

            let draw_series = |series: &[f64], rgb: (f64, f64, f64)| {
                if series.len() < 2 {
                    return;
                }
                let visible_pts = zoomed_max_points.min(series.len());
                let recent = &series[series.len() - visible_pts..];

                let grad = gtk4::cairo::LinearGradient::new(0.0, 0.0, 0.0, hf);
                grad.add_color_stop_rgba(0.0, rgb.0, rgb.1, rgb.2, 0.4);
                grad.add_color_stop_rgba(0.5, rgb.0, rgb.1, rgb.2, 0.2);
                grad.add_color_stop_rgba(1.0, rgb.0, rgb.1, rgb.2, 0.0);
                let _ = cr.set_source(&grad);
                cr.new_path();
                cr.move_to(graph_offset, hf);
                for (idx, &v) in recent.iter().enumerate() {
                    let x = graph_offset + (idx as f64 * point_spacing);
                    let y = hf - (v.clamp(0.0, 1.0) * hf);
                    cr.line_to(x, y);
                }
                let last_x = graph_offset + ((recent.len() - 1) as f64 * point_spacing);
                cr.line_to(last_x, hf);
                cr.close_path();
                let _ = cr.fill();

                cr.set_source_rgb(rgb.0, rgb.1, rgb.2);
                cr.set_line_width(2.0);
                cr.set_line_join(gtk4::cairo::LineJoin::Round);
                cr.set_line_cap(gtk4::cairo::LineCap::Round);
                for (idx, &v) in recent.iter().enumerate() {
                    let x = graph_offset + (idx as f64 * point_spacing);
                    let y = hf - (v.clamp(0.0, 1.0) * hf);
                    if idx == 0 {
                        cr.move_to(x, y);
                    } else {
                        cr.line_to(x, y);
                    }
                }
                let _ = cr.stroke();
            };
            draw_series(&snap.cpu_history, parse_hex_rgb(&pal.red));
            draw_series(&snap.ram_history, parse_hex_rgb(&pal.cyan));
            for (i, g_hist) in snap.gpu_histories.iter().enumerate() {
                let vendor = snap.gpu_vendors.get(i).map(String::as_str).unwrap_or("");
                let tok = metric_gpu_vendor_token(vendor);
                draw_series(g_hist, parse_hex_rgb(&pal.resolve_color(tok)));
            }
        });
    }
    // chart card ("pane" radius(4) -> "internalbg" radius(0) margins 4) +
    // controls card ("pane" height 48 radius(4) -> "internalbg" margins 4).
    let right_col = Box::new(Orientation::Vertical, 8);
    right_col.set_size_request(572, DASH_CONTENT_H);

    let chart_pane = crate::components::StyledRect::new("pane");
    chart_pane.set_radius(crate::theme::styling_radius(4));
    chart_pane.overlay.set_hexpand(true);
    chart_pane.overlay.set_vexpand(true);
    let chart_inner_rect = crate::components::StyledRect::new("internalbg");
    chart_inner_rect.set_radius(crate::theme::styling_radius(0));
    chart_inner_rect.overlay.set_margin_start(4);
    chart_inner_rect.overlay.set_margin_end(4);
    chart_inner_rect.overlay.set_margin_top(4);
    chart_inner_rect.overlay.set_margin_bottom(4);
    chart_inner_rect.set_child(&graph);
    chart_pane.set_child(&chart_inner_rect.overlay);
    right_col.append(&chart_pane.overlay);

    let controls_pane = crate::components::StyledRect::new("pane");
    controls_pane.set_radius(crate::theme::styling_radius(4));
    controls_pane.overlay.set_size_request(-1, 48);
    let controls_inner = crate::components::StyledRect::new("internalbg");
    controls_inner.set_radius(crate::theme::styling_radius(0));
    controls_inner.overlay.set_margin_start(4);
    controls_inner.overlay.set_margin_end(4);
    controls_inner.overlay.set_margin_top(4);
    controls_inner.overlay.set_margin_bottom(4);

    let controls_bar = Box::new(Orientation::Horizontal, 8);
    controls_bar.set_margin_start(4);
    controls_bar.set_margin_end(4);
    controls_bar.set_margin_top(4);
    controls_bar.set_margin_bottom(4);
    controls_bar.set_hexpand(true);
    controls_bar.set_valign(gtk4::Align::Center);

    let zoom_out_lbl = Label::new(Some(icons::GLASS_MINUS));
    zoom_out_lbl.add_css_class("phosphor-icon");
    zoom_out_lbl.add_css_class("dash-metric-zoom-icon");
    zoom_out_lbl.set_size_request(32, 32);
    zoom_out_lbl.set_cursor_from_name(Some("pointer"));

    let zoom_slider = gtk4::Scale::with_range(Orientation::Horizontal, 0.2, 3.0, 0.1);
    zoom_slider.add_css_class("dash-metric-slider");
    zoom_slider.set_value(1.0);
    zoom_slider.set_draw_value(false);
    zoom_slider.set_hexpand(true);
    zoom_slider.set_tooltip_text(Some("1.0×"));

    let zoom_in_lbl = Label::new(Some(icons::GLASS_PLUS));
    zoom_in_lbl.add_css_class("phosphor-icon");
    zoom_in_lbl.add_css_class("dash-metric-zoom-icon");
    zoom_in_lbl.set_size_request(32, 32);
    zoom_in_lbl.set_cursor_from_name(Some("pointer"));
    {
        let slider_w = zoom_slider.downgrade();
        let click_out = gtk4::GestureClick::new();
        click_out.set_button(1);
        click_out.connect_released(move |_, _, _, _| {
            if let Some(s) = slider_w.upgrade() {
                s.set_value(crate::shared::metrics::clamp_chart_zoom(s.value() - 0.2));
            }
        });
        zoom_out_lbl.add_controller(click_out);
    }
    {
        let slider_w = zoom_slider.downgrade();
        let click_in = gtk4::GestureClick::new();
        click_in.set_button(1);
        click_in.connect_released(move |_, _, _, _| {
            if let Some(s) = slider_w.upgrade() {
                s.set_value(crate::shared::metrics::clamp_chart_zoom(s.value() + 0.2));
            }
        });
        zoom_in_lbl.add_controller(click_in);
    }
    {
        let zoom_w = Rc::downgrade(&chart_zoom);
        let graph_w = graph.downgrade();
        zoom_slider.connect_value_changed(move |s| {
            let z = crate::shared::metrics::clamp_chart_zoom(s.value());
            s.set_tooltip_text(Some(&format!("{z:.1}×")));
            if let Some(zc) = zoom_w.upgrade() {
                zc.set(z);
            }
            if let Some(g) = graph_w.upgrade() {
                g.queue_draw();
            }
        });
    }

    let ctrl_sep = plain_separator_v();
    ctrl_sep.set_margin_top(4);
    ctrl_sep.set_margin_bottom(4);

    let make_interval_btn = |glyph: &str| {
        let rect = Rc::new(crate::components::StyledRect::new("pane"));
        rect.set_radius(crate::theme::styling_radius(-4));
        rect.overlay.set_size_request(32, 32);
        rect.overlay.set_cursor_from_name(Some("pointer"));
        let lbl = Label::new(Some(glyph));
        lbl.add_css_class("phosphor-icon");
        lbl.add_css_class("dash-metric-zoom-icon");
        lbl.set_halign(gtk4::Align::Center);
        lbl.set_valign(gtk4::Align::Center);
        rect.set_child(&lbl);
        let hover = Rc::new(Cell::new(false));
        let sync: Rc<dyn Fn()> = {
            let r = Rc::clone(&rect);
            let h = Rc::clone(&hover);
            Rc::new(move || {
                r.set_variant(if h.get() { "focus" } else { "pane" });
                r.set_radius(crate::theme::styling_radius(-4));
            })
        };
        crate::surfaces::network::wifi::add_motion_hover(&rect, &hover, &sync);
        rect
    };
    let int_minus_rect = make_interval_btn(icons::MINUS);
    let int_lbl = Label::new(Some("2000ms"));
    int_lbl.add_css_class("dash-metric-interval");
    let int_plus_rect = make_interval_btn(icons::PLUS);

    controls_bar.append(&zoom_out_lbl);
    controls_bar.append(&zoom_slider);
    controls_bar.append(&zoom_in_lbl);
    controls_bar.append(&ctrl_sep);
    controls_bar.append(&int_minus_rect.overlay);
    controls_bar.append(&int_lbl);
    controls_bar.append(&int_plus_rect.overlay);
    controls_inner.set_child(&controls_bar);
    controls_pane.set_child(&controls_inner.overlay);
    right_col.append(&controls_pane.overlay);

    metrics_tab.put(&right_col, 258.0, 0.0);
    stack.add_named(&metrics_tab, Some("metrics"));

    let mon_active = Rc::new(Cell::new(false));
    {
        let wire_interval = |rect: &Rc<crate::components::StyledRect>, delta: i64| {
            let sys_w = Rc::downgrade(&sys_res);
            let lbl_w = int_lbl.downgrade();
            let act_w = Rc::downgrade(&mon_active);
            let click = gtk4::GestureClick::new();
            click.set_button(1);
            click.connect_released(move |_, _, _, _| {
                let Some(sys_rc) = sys_w.upgrade() else {
                    return;
                };
                let next_ms = {
                    let mut st = sys_rc.borrow_mut();
                    let next = crate::shared::metrics::step_update_interval_ms(
                        st.update_interval_ms,
                        delta,
                    );
                    st.update_interval_ms = next;
                    next
                };
                if let Some(l) = lbl_w.upgrade() {
                    l.set_text(&format!("{next_ms}ms"));
                }
                if act_w.upgrade().is_some_and(|a| a.get()) {
                    let payload = sys_rc.borrow().configure_payload(true);
                    crate::shell::backend::notify("systemmonitor.configure", payload);
                }
            });
            rect.overlay.add_controller(click);
        };
        wire_interval(&int_minus_rect, -100);
        wire_interval(&int_plus_rect, 100);
    }
    {
        let sys_w = Rc::downgrade(&sys_res);
        let host_w = Rc::downgrade(&host_lbl_ref);
        let os_w = Rc::downgrade(&os_lbl_ref);
        let os_icon_w = os_icon_lbl.downgrade();
        crate::shell::backend::async_call(
            "systemmonitor.static",
            serde_json::json!({}),
            move |res| {
                let Ok(val) = res else {
                    return;
                };
                if let Some(sys_rc) = sys_w.upgrade() {
                    sys_rc
                        .borrow_mut()
                        .handle_event("systemmonitor.static", &val, false);
                }
                if let Some(host) = val.get("hostname").and_then(|v| v.as_str())
                    && let Some(lbl_ref) = host_w.upgrade()
                    && let Some(lbl) = lbl_ref.borrow().as_ref()
                {
                    let mut c = host.chars();
                    let cap: String = c
                        .next()
                        .map(|ch| ch.to_uppercase().collect::<String>())
                        .unwrap_or_default()
                        + c.as_str();
                    lbl.set_text(&cap);
                }
                if let Some(os_name) = val.get("os_name").and_then(|v| v.as_str()) {
                    if let Some(lbl_ref) = os_w.upgrade()
                        && let Some(lbl) = lbl_ref.borrow().as_ref()
                    {
                        lbl.set_text(os_name);
                    }
                    if let Some(icon_lbl) = os_icon_w.upgrade()
                        && let Some(logos) = val.get("linux_logos").and_then(|v| v.as_object())
                    {
                        let icon = logos
                            .get(os_name)
                            .and_then(|v| v.as_str())
                            .or_else(|| {
                                let low = os_name.to_lowercase();
                                logos.iter().find_map(|(k, v)| {
                                    low.contains(&k.to_lowercase())
                                        .then(|| v.as_str())
                                        .flatten()
                                })
                            })
                            .or_else(|| logos.get("Linux").and_then(|v| v.as_str()))
                            .unwrap_or("");
                        icon_lbl.set_text(icon);
                    }
                }
            },
        );
    }
    let sys_sub_handle: Rc<RefCell<Option<crate::shell::backend::SubscriptionHandle>>> =
        Rc::new(RefCell::new(None));
    {
        let sys_w = Rc::downgrade(&sys_res);
        let active_w = Rc::downgrade(&mon_active);
        let cpu_lbl_w = cpu_lbl.downgrade();
        let cpu_pct_w = cpu_pct_lbl.downgrade();
        let cpu_temp_icon_w = cpu_temp_icon.downgrade();
        let cpu_temp_lbl_w = cpu_temp_lbl.downgrade();
        let cpu_item_w = Rc::downgrade(&cpu_item);
        let ram_lbl_w = ram_lbl.downgrade();
        let ram_pct_w = ram_pct_lbl.downgrade();
        let ram_item_w = Rc::downgrade(&ram_item);
        let net_lbl_w = net_lbl.downgrade();
        let net_rate_w = net_rate_lbl.downgrade();
        let net_item_w = Rc::downgrade(&net_item);
        let gpu_box_w = gpu_box.downgrade();
        let disk_box_w = disk_box.downgrade();
        let gpu_state_w = Rc::downgrade(&gpu_state);
        let disk_state_w = Rc::downgrade(&disk_state);
        let graph_w = graph.downgrade();
        let pi_mode_sub = Rc::clone(&pi_mode);
        let pc_clr_sub = Rc::clone(&pc_needs_clear);
        let handle = crate::shell::backend::add_subscription(
            vec![
                "systemmonitor".to_string(),
                "systemmonitor.static".to_string(),
            ],
            move |svc, data| {
                let (Some(sys_rc), Some(active_cell)) = (sys_w.upgrade(), active_w.upgrade())
                else {
                    return;
                };
                if pi_mode_sub.get() {
                    return;
                }
                if pc_clr_sub.replace(false) {
                    let mut st = sys_rc.borrow_mut();
                    st.cpu_history.clear();
                    st.ram_history.clear();
                    st.gpu_histories.clear();
                }
                let changed = sys_rc
                    .borrow_mut()
                    .handle_event(&svc, &data, active_cell.get());
                if !changed || (svc != "systemmonitor" && svc != "systemmonitor.static") {
                    return;
                }
                let snap = sys_rc.borrow();
                if let Some(l) = cpu_lbl_w.upgrade() {
                    l.set_text(if snap.cpu_model.is_empty() {
                        "CPU"
                    } else {
                        snap.cpu_model.as_str()
                    });
                }
                if let Some(l) = cpu_pct_w.upgrade() {
                    l.set_text(&format!("{:.0}%", snap.cpu_usage));
                }
                let cpu_temp_vis = snap.cpu_temp >= 0;
                if let Some(ic) = cpu_temp_icon_w.upgrade() {
                    ic.set_visible(cpu_temp_vis);
                    if cpu_temp_vis {
                        let pal = ThemePalette::load();
                        ic.set_markup(&format!(
                            "<span foreground=\"{}\">{}</span>",
                            pal.red,
                            icons::TEMPERATURE
                        ));
                    }
                }
                if let Some(tl) = cpu_temp_lbl_w.upgrade() {
                    tl.set_visible(cpu_temp_vis);
                    if cpu_temp_vis {
                        tl.set_text(&format!("{}°", snap.cpu_temp));
                    }
                }
                if let Some(item) = cpu_item_w.upgrade() {
                    item.set_value(snap.cpu_usage / 100.0);
                }
                if let Some(l) = ram_lbl_w.upgrade() {
                    let used_gb = snap.ram_used / 1_073_741_824.0;
                    let tot_gb = snap.ram_total / 1_073_741_824.0;
                    l.set_text(&format!("{used_gb:.1} GB / {tot_gb:.1} GB"));
                }
                if let Some(l) = ram_pct_w.upgrade() {
                    l.set_text(&format!("{:.0}%", snap.ram_usage));
                }
                if let Some(item) = ram_item_w.upgrade() {
                    item.set_value(snap.ram_usage / 100.0);
                }
                // NET row (B4.1): iface | ↓rx ↑tx; barra auto-escalada al pico.
                if let Some(l) = net_lbl_w.upgrade() {
                    l.set_text(if snap.net_iface.is_empty() {
                        "NET"
                    } else {
                        snap.net_iface.as_str()
                    });
                }
                if let Some(l) = net_rate_w.upgrade() {
                    l.set_text(&format!(
                        "↓ {}  ↑ {}",
                        crate::shared::metrics::format_net_rate(snap.net_rx_bps),
                        crate::shared::metrics::format_net_rate(snap.net_tx_bps)
                    ));
                }
                if let Some(item) = net_item_w.upgrade() {
                    item.set_value(crate::shared::metrics::net_bar_fill(
                        snap.net_rx_bps,
                        snap.net_tx_bps,
                        snap.net_peak_bps,
                    ));
                }
                if let (Some(gpu_box), Some(gpu_state)) =
                    (gpu_box_w.upgrade(), gpu_state_w.upgrade())
                {
                    let pal = ThemePalette::load();
                    let count = snap.gpu_count;
                    let mut rows = gpu_state.borrow_mut();
                    sync_metric_rows(
                        &mut rows,
                        &gpu_box,
                        count,
                        &|i| {
                            let vendor = snap.gpu_vendors.get(i).cloned().unwrap_or_default();
                            let item = ResourceItem::new(
                                icons::GPU,
                                pal.resolve_color(metric_gpu_vendor_token(&vendor)),
                            );
                            let group = Box::new(Orientation::Vertical, 4);
                            let detail_row = Box::new(Orientation::Horizontal, 4);
                            let detail = Label::new(Some("GPU"));
                            detail.add_css_class("dash-metric-detail");
                            detail.set_halign(gtk4::Align::Start);
                            detail.set_ellipsize(pango::EllipsizeMode::Middle);
                            let pct = Label::new(Some("0%"));
                            pct.add_css_class("dash-metric-pct");
                            let temp_icon = Label::new(Some(icons::TEMPERATURE));
                            temp_icon.add_css_class("phosphor-icon");
                            temp_icon.add_css_class("dash-metric-detail");
                            temp_icon.set_visible(false);
                            let temp_lbl = Label::new(Some(""));
                            temp_lbl.add_css_class("dash-metric-pct");
                            temp_lbl.set_visible(false);
                            detail_row.append(&detail);
                            detail_row.append(&plain_separator_h());
                            detail_row.append(&pct);
                            detail_row.append(&temp_icon);
                            detail_row.append(&temp_lbl);
                            group.append(&item.row);
                            group.append(&detail_row);
                            DynMetricRow {
                                group,
                                item,
                                detail,
                                pct,
                                temp_icon,
                                temp_lbl,
                            }
                        },
                        &|row, i| {
                            let usage = snap.gpu_usages.get(i).copied().unwrap_or(-1.0);
                            row.item.set_value(usage.max(0.0) / 100.0);
                            let name = snap.gpu_names.get(i).cloned().unwrap_or_default();
                            let base = if name.is_empty() {
                                "GPU".to_string()
                            } else {
                                name
                            };
                            row.detail.set_text(&base);
                            row.pct.set_text(&format!("{:.0}%", usage.max(0.0)));
                            let temp = snap.gpu_temps.get(i).copied().unwrap_or(-1);
                            let temp_vis = temp >= 0;
                            row.temp_icon.set_visible(temp_vis);
                            row.temp_lbl.set_visible(temp_vis);
                            if temp_vis {
                                let vendor =
                                    snap.gpu_vendors.get(i).map(String::as_str).unwrap_or("");
                                let color = pal.resolve_color(metric_gpu_vendor_token(vendor));
                                row.temp_icon.set_markup(&format!(
                                    "<span foreground=\"{color}\">{}</span>",
                                    icons::TEMPERATURE
                                ));
                                row.temp_lbl.set_text(&format!("{temp}°"));
                            }
                        },
                    );
                }
                if let (Some(disk_box), Some(disk_state)) =
                    (disk_box_w.upgrade(), disk_state_w.upgrade())
                {
                    let pal = ThemePalette::load();
                    let count = snap.valid_disks.len();
                    let mut rows = disk_state.borrow_mut();
                    sync_metric_rows(
                        &mut rows,
                        &disk_box,
                        count,
                        &|i| {
                            let mount = snap.valid_disks.get(i).cloned().unwrap_or_default();
                            let disk_type = snap
                                .disk_types
                                .get(&mount)
                                .map(String::as_str)
                                .unwrap_or("");
                            let item =
                                ResourceItem::new(metric_disk_icon(disk_type), pal.yellow.clone());
                            let group = Box::new(Orientation::Vertical, 4);
                            let detail_row = Box::new(Orientation::Horizontal, 4);
                            let detail = Label::new(Some(&mount));
                            detail.add_css_class("dash-metric-detail");
                            detail.set_halign(gtk4::Align::Start);
                            detail.set_ellipsize(pango::EllipsizeMode::Middle);
                            let pct = Label::new(Some("0%"));
                            pct.add_css_class("dash-metric-pct");
                            let temp_icon = Label::new(None);
                            temp_icon.set_visible(false);
                            let temp_lbl = Label::new(None);
                            temp_lbl.set_visible(false);
                            detail_row.append(&detail);
                            detail_row.append(&plain_separator_h());
                            detail_row.append(&pct);
                            group.append(&item.row);
                            group.append(&detail_row);
                            DynMetricRow {
                                group,
                                item,
                                detail,
                                pct,
                                temp_icon,
                                temp_lbl,
                            }
                        },
                        &|row, i| {
                            let mount = snap.valid_disks.get(i).cloned().unwrap_or_default();
                            let usage = snap.disk_usage.get(&mount).copied().unwrap_or(0.0);
                            row.item.set_value(usage / 100.0);
                            row.detail.set_text(&mount);
                            row.pct.set_text(&format!("{:.0}%", usage));
                        },
                    );
                }
                if let Some(g) = graph_w.upgrade() {
                    g.queue_draw();
                }
            },
        );
        handle.set_active(false);
        *sys_sub_handle.borrow_mut() = Some(handle);
    }

    // Suppress unused remote-hook placeholder warnings in public build.
    let _ = (&pi_mode, &pi_timer, &pi_apply_cb, &pi_needs_clear);
    {
        let sys_w = Rc::downgrade(&sys_res);
        let graph_w = graph.downgrade();
        let cpu_name_w = cpu_lbl.downgrade();
        let cpu_pct_w = cpu_pct_lbl.downgrade();
        let cpu_temp_icon_w = cpu_temp_icon.downgrade();
        let cpu_temp_lbl_w = cpu_temp_lbl.downgrade();
        let cpu_item_w = Rc::downgrade(&cpu_item);
        let ram_lbl_w = ram_lbl.downgrade();
        let ram_pct_w = ram_pct_lbl.downgrade();
        let ram_item_w = Rc::downgrade(&ram_item);
        let gpu_box_w = gpu_box.downgrade();
        let gpu_state_w = Rc::downgrade(&gpu_state);
        let disk_box_w = disk_box.downgrade();
        let disk_state_w = Rc::downgrade(&disk_state);

        *pi_apply_cb.borrow_mut() = Some(Rc::new(move |v: &serde_json::Value| {
            let cpu = v.get("cpu_pct").and_then(|x| x.as_f64()).unwrap_or(0.0);
            let mem_used_mb = v.get("mem_used_mb").and_then(|x| x.as_f64()).unwrap_or(0.0);
            let mem_total_mb = v
                .get("mem_total_mb")
                .and_then(|x| x.as_f64())
                .unwrap_or(1.0)
                .max(1.0);
            let ram_pct = (mem_used_mb / mem_total_mb * 100.0).clamp(0.0, 100.0);
            let temp_c = v.get("temp_c").and_then(|x| x.as_f64()).unwrap_or(-1.0);
            let disk_used = v
                .get("disk_used_gb")
                .and_then(|x| x.as_f64())
                .unwrap_or(0.0);
            let disk_total = v
                .get("disk_total_gb")
                .and_then(|x| x.as_f64())
                .unwrap_or(1.0)
                .max(1.0);
            let disk_pct = (disk_used / disk_total * 100.0).clamp(0.0, 100.0);

            let pi_clr_apply = Rc::clone(&pi_needs_clear);
            if let Some(sys_rc) = sys_w.upgrade() {
                let mut st = sys_rc.borrow_mut();
                if pi_clr_apply.replace(false) {
                    st.cpu_history.clear();
                    st.ram_history.clear();
                    st.gpu_histories.clear();
                }
                st.cpu_usage = cpu;
                st.cpu_temp = temp_c.round() as i32;
                st.ram_usage = ram_pct;
                st.ram_used = mem_used_mb * 1_048_576.0;
                st.ram_total = mem_total_mb * 1_048_576.0;
                st.gpu_count = 0;
                st.gpu_histories.clear();
                // Chart series are normalized to [0.0, 1.0] (not 0..100).
                st.cpu_history.push((cpu / 100.0).clamp(0.0, 1.0));
                st.ram_history.push((ram_pct / 100.0).clamp(0.0, 1.0));
                if st.cpu_history.len() > st.max_history_points {
                    st.cpu_history.remove(0);
                }
                if st.ram_history.len() > st.max_history_points {
                    st.ram_history.remove(0);
                }
            }
            if let Some(l) = cpu_name_w.upgrade() {
                l.set_text("CPU");
            }
            if let Some(l) = cpu_pct_w.upgrade() {
                l.set_text(&format!("{cpu:.0}%"));
            }
            if let Some(ic) = cpu_temp_icon_w.upgrade() {
                ic.set_visible(temp_c >= 0.0);
            }
            if let Some(tl) = cpu_temp_lbl_w.upgrade() {
                tl.set_visible(temp_c >= 0.0);
                if temp_c >= 0.0 {
                    tl.set_text(&format!("{temp_c:.0}°"));
                }
            }
            if let Some(item) = cpu_item_w.upgrade() {
                item.set_value(cpu / 100.0);
            }
            if let Some(l) = ram_lbl_w.upgrade() {
                l.set_text(&format!(
                    "{:.1} GB / {:.1} GB",
                    mem_used_mb / 1024.0,
                    mem_total_mb / 1024.0
                ));
            }
            if let Some(l) = ram_pct_w.upgrade() {
                l.set_text(&format!("{ram_pct:.0}%"));
            }
            if let Some(item) = ram_item_w.upgrade() {
                item.set_value(ram_pct / 100.0);
            }
            if let (Some(gpu_box), Some(gpu_state)) = (gpu_box_w.upgrade(), gpu_state_w.upgrade()) {
                let mut rows = gpu_state.borrow_mut();
                while let Some(r) = rows.pop() {
                    gpu_box.remove(&r.group);
                }
            }
            if let (Some(disk_box), Some(disk_state)) =
                (disk_box_w.upgrade(), disk_state_w.upgrade())
            {
                let pal = ThemePalette::load();
                let mut rows = disk_state.borrow_mut();
                sync_metric_rows(
                    &mut rows,
                    &disk_box,
                    1,
                    &|_| {
                        let item = ResourceItem::new(icons::DISK, pal.yellow.clone());
                        let group = Box::new(Orientation::Vertical, 4);
                        let detail_row = Box::new(Orientation::Horizontal, 4);
                        let detail = Label::new(Some("Pi /"));
                        detail.add_css_class("dash-metric-detail");
                        detail.set_halign(gtk4::Align::Start);
                        let pct = Label::new(Some("0%"));
                        pct.add_css_class("dash-metric-pct");
                        let temp_icon = Label::new(None);
                        temp_icon.set_visible(false);
                        let temp_lbl = Label::new(None);
                        temp_lbl.set_visible(false);
                        detail_row.append(&detail);
                        detail_row.append(&plain_separator_h());
                        detail_row.append(&pct);
                        group.append(&item.row);
                        group.append(&detail_row);
                        DynMetricRow {
                            group,
                            item,
                            detail,
                            pct,
                            temp_icon,
                            temp_lbl,
                        }
                    },
                    &|row, _| {
                        row.item.set_value(disk_pct / 100.0);
                        row.detail
                            .set_text(&format!("Pi / ({disk_used:.0}/{disk_total:.0}G)"));
                        row.pct.set_text(&format!("{disk_pct:.0}%"));
                    },
                );
            }
            if let Some(g) = graph_w.upgrade() {
                g.queue_draw();
            }
        }));
    }

    let sync_sys_monitor: Rc<dyn Fn()> = {
        let root_w = root.downgrade();
        let stack_w = stack.downgrade();
        let sys_w = Rc::downgrade(&sys_res);
        let active_w = Rc::downgrade(&mon_active);
        let sub_w = Rc::downgrade(&sys_sub_handle);
        Rc::new(move || {
            let (Some(root_w), Some(stack_w), Some(sys_rc), Some(active_cell), Some(sub_rc)) = (
                root_w.upgrade(),
                stack_w.upgrade(),
                sys_w.upgrade(),
                active_w.upgrade(),
                sub_w.upgrade(),
            ) else {
                return;
            };
            let new_disks = crate::shared::metrics::validate_disks(
                &crate::shell::config::WiredConfig::system_disks(),
            );
            let disks_changed = {
                let mut st = sys_rc.borrow_mut();
                let changed = st.valid_disks != new_disks;
                if changed {
                    st.valid_disks = new_disks;
                }
                changed
            };
            let next_active = (root_w.is_mapped()
                || crate::surfaces::effects::morph::is_module_active("dashboard"))
                && stack_w.visible_child_name().as_deref() == Some("metrics");
            let was_active = active_cell.replace(next_active);
            if was_active != next_active {
                if let Some(ref handle) = *sub_rc.borrow() {
                    handle.set_active(next_active);
                }
                let payload = sys_rc.borrow().configure_payload(next_active);
                crate::shell::backend::notify("systemmonitor.configure", payload.clone());
                if next_active {
                    let sys_recheck = Rc::downgrade(&sys_rc);
                    let active_recheck = Rc::downgrade(&active_cell);
                    glib::timeout_add_local_once(Duration::from_millis(160), move || {
                        if active_recheck.upgrade().is_some_and(|a| a.get())
                            && let Some(s) = sys_recheck.upgrade()
                            && (s.borrow().ram_total <= 0.0 || s.borrow().cpu_model.is_empty())
                        {
                            let p = s.borrow().configure_payload(true);
                            crate::shell::backend::notify("systemmonitor.configure", p);
                        }
                    });
                }
            } else if disks_changed && next_active {
                let payload = sys_rc.borrow().configure_payload(true);
                crate::shell::backend::notify("systemmonitor.configure", payload);
            }
        })
    };
    MetricsTabState {
        sync_sys_monitor,
        res_scroll,
        mon_active,
        sys_sub_handle,
        sys_res,
        chart_zoom,
        gpu_state,
        disk_state,
    }
}
