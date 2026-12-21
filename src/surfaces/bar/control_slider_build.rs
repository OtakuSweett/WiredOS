//! Control slider de la barra — construcción del widget fila
//! draw funcs y controllers son port textuales como funcs libres.

use super::*;

impl ControlSliderRow {
    pub fn new(icon: &str, initial_value: f64) -> Self {
        let clamped = initial_value.clamp(0.0, 1.0);
        // `implicitHeight: 36`, `implicitWidth: 200`; `RowLayout spacing: 8` with `24×24` icon
        // and `-4` hitbox margins (`28×32` interactive area + `4px` spacing = exact `32px` offset).
        let container = Box::new(Orientation::Horizontal, 4);
        container.set_size_request(200, 36);
        container.set_hexpand(true);

        let icon_area = DrawingArea::new();
        icon_area.set_size_request(28, 32);
        icon_area.set_valign(gtk4::Align::Center);
        icon_area.set_cursor_from_name(Some("pointer"));

        let slider_area = DrawingArea::new();
        slider_area.set_size_request(168, 32);
        slider_area.set_hexpand(true);
        slider_area.set_valign(gtk4::Align::Center);
        slider_area.set_cursor_from_name(Some("pointer"));

        let tip_pop = gtk4::Popover::new();
        tip_pop.set_parent(&slider_area);
        // DrawingArea is a plain widget, not a container: GTK never releases
        // a popover parented to one ("Finalizing GtkDrawingArea ... still has
        // children left"), leaking tooltip + label. Detach it while the area
        // is being destroyed instead (verified with a lifecycle probe).
        let tip_pop_weak = tip_pop.downgrade();
        slider_area.connect_destroy(move |_| {
            if let Some(p) = tip_pop_weak.upgrade() {
                p.unparent();
            }
        });
        tip_pop.add_css_class("control-slider-tooltip");
        tip_pop.set_has_arrow(false);
        tip_pop.set_autohide(false);
        tip_pop.set_can_target(false);
        tip_pop.set_can_focus(false);
        tip_pop.set_position(gtk4::PositionType::Top);
        tip_pop.set_offset(0, -5);
        let tip_label = Label::new(Some(&control_slider_tooltip_text(clamped)));
        tip_pop.set_child(Some(&tip_label));

        container.append(&icon_area);
        container.append(&slider_area);

        let state = Rc::new(RefCell::new(ControlSliderRowState {
            icon: icon.to_owned(),
            slider_value: clamped,
            progress_color: None,
            wavy: false,
            wavy_amplitude: AnimTrack::new(0.8, EasingCurve::OutQuart),
            wavy_frequency: AnimTrack::new(8.0, EasingCurve::OutQuart),
            animated_progress: AnimTrack::new(clamped, EasingCurve::OutQuart),
            icon_rotation: AnimTrack::new(0.0, EasingCurve::OutCubic),
            icon_scale: AnimTrack::new(1.0, EasingCurve::OutCubic),
            handle_w: AnimTrack::new(4.0, EasingCurve::OutQuart),
            handle_h: AnimTrack::new(16.0, EasingCurve::OutQuart),
            icon_hover_t: AnimTrack::new(0.0, EasingCurve::Linear),
            pressed: false,
            drag_start_x: 0.0,
            wave_phase: 0.0,
            last_tick_us: None,
            tick_active: false,
            tip_pop,
            tip_label,
            on_value_changed: None,
            on_icon_clicked: None,
            tooltip_formatter: None,
        }));
        attach_icon_draw(&icon_area, &state);
        attach_slider_draw(&slider_area, &state);
        attach_icon_controllers(&icon_area, &slider_area, &state);
        attach_drag_controller(&slider_area, &icon_area, &state);

        // Mouse wheel (`step = 0.05`)
        let scroll = EventControllerScroll::new(EventControllerScrollFlags::VERTICAL);
        let st_scroll = Rc::downgrade(&state);
        let icon_scroll_w = icon_area.downgrade();
        let slider_scroll_w = slider_area.downgrade();
        scroll.connect_scroll(move |_, _, dy| {
            if let (Some(st), Some(ic), Some(sl)) = (
                st_scroll.upgrade(),
                icon_scroll_w.upgrade(),
                slider_scroll_w.upgrade(),
            ) {
                let dur = Motion::load().duration_ms;
                let now = glib::monotonic_time();
                let action = {
                    let mut st_mut = st.borrow_mut();
                    control_slider_wheel_step(st_mut.slider_value, dy).map(|next| {
                        st_mut.slider_value = next;
                        let need = st_mut.animated_progress.set_target(next, dur, now);
                        (next, st_mut.on_value_changed.clone(), need)
                    })
                };
                if let Some((next, cb, need)) = action {
                    sl.queue_draw();
                    if need {
                        Self::ensure_tick(&st, &ic, &sl);
                    }
                    if let Some(cb) = cb {
                        cb(next);
                    }
                    return glib::Propagation::Stop;
                }
            }
            glib::Propagation::Proceed
        });
        slider_area.add_controller(scroll);

        // Resume wavy tick cleanly when mapped
        let st_map = Rc::downgrade(&state);
        let icon_map_w = icon_area.downgrade();
        slider_area.connect_map(move |sl| {
            if let (Some(st), Some(ic)) = (st_map.upgrade(), icon_map_w.upgrade())
                && st.borrow().needs_animation()
            {
                Self::ensure_tick(&st, &ic, sl);
            }
        });

        Self {
            container,
            state,
            icon_area,
            slider_area,
        }
    }
}

fn attach_icon_draw(icon_area: &DrawingArea, state: &Rc<RefCell<ControlSliderRowState>>) {
    // Icon draw func
    let st_icon_draw = Rc::downgrade(state);
    icon_area.set_draw_func(move |_area, cr, w, h| {
        let Some(st) = st_icon_draw.upgrade() else {
            return;
        };
        if w <= 1 || h <= 1 {
            return;
        }
        let st = st.borrow();
        let pal = ThemePalette::load();
        let (base_r, base_g, base_b) = parse_hex_rgb(&pal.over_background);
        let (hov_r, hov_g, hov_b) = parse_hex_rgb(&pal.sr_item("overprimary"));
        let t = st.icon_hover_t.current.clamp(0.0, 1.0);
        let rgb = (
            base_r + (hov_r - base_r) * t,
            base_g + (hov_g - base_g) * t,
            base_b + (hov_b - base_b) * t,
        );
        draw_phosphor_icon(
            cr,
            12.0,
            f64::from(h) / 2.0,
            &st.icon,
            18.0,
            st.icon_rotation.current,
            st.icon_scale.current,
            rgb,
        );
    });
}

fn attach_slider_draw(slider_area: &DrawingArea, state: &Rc<RefCell<ControlSliderRowState>>) {
    // Slider draw func
    let st_slider_draw = Rc::downgrade(state);
    slider_area.set_draw_func(move |_area, cr, w, h| {
        let Some(st) = st_slider_draw.upgrade() else {
            return;
        };
        if w <= 1 || h <= 1 {
            return;
        }
        let st = st.borrow();
        let wf = f64::from(w);
        let hf = f64::from(h);
        let cy = hf / 2.0;
        let pal = ThemePalette::load();
        let r0 = styling_radius(0);
        let geom = compute_control_slider_geometry(
            wf,
            st.animated_progress.current,
            st.handle_w.current,
            st.handle_h.current,
            r0,
        );

        // Background track (`dragHandle.right + 4` .. `parent.right`)
        let bg_w = wf - geom.bg_start;
        if bg_w > 0.5 {
            let (sb_r, sb_g, sb_b) = parse_hex_rgb(&pal.surface_bright);
            rounded_rect(cr, geom.bg_start, cy - 2.0, bg_w, 4.0, geom.track_radius);
            cr.set_source_rgba(sb_r, sb_g, sb_b, 1.0);
            let _ = cr.fill();
        }

        // Progress fill (`parent.left` .. `dragHandle.left - 4`)
        if geom.fill_end > 0.5 {
            let prog_hex = st
                .progress_color
                .clone()
                .unwrap_or_else(|| pal.sr_item("overprimary"));
            let rgb = parse_hex_rgb(&prog_hex);
            if st.wavy {
                draw_wavy_wave_bar(
                    cr,
                    0.0,
                    cy,
                    geom.fill_end,
                    wf,
                    st.wavy_amplitude.current,
                    st.wavy_frequency.current,
                    st.wave_phase,
                    rgb,
                );
            } else {
                cr.set_source_rgba(rgb.0, rgb.1, rgb.2, 1.0);
                rounded_rect(cr, 0.0, cy - 2.0, geom.fill_end, 4.0, geom.track_radius);
                let _ = cr.fill();
            }
        }

        // Drag handle (`z: 2`)
        let (ob_r, ob_g, ob_b) = parse_hex_rgb(&pal.over_background);
        rounded_rect(
            cr,
            geom.handle_x,
            cy - geom.handle_h / 2.0,
            geom.handle_w,
            geom.handle_h,
            geom.handle_radius,
        );
        cr.set_source_rgba(ob_r, ob_g, ob_b, 1.0);
        let _ = cr.fill();
    });
}
