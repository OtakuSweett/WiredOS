//! BarSurface — constructor del clúster Workspaces (sección 2 de
//! gestures del special bar hacen downgrade del Rc).

use super::*;

impl BarSurface {
    pub(super) fn build_workspaces(
        ipc: &Rc<RefCell<Option<HyprIpc>>>,
    ) -> (
        Box,
        DrawingArea,
        Overlay,
        Box,
        Button,
        Label,
        DrawingArea,
        Rc<RefCell<WsAnimState>>,
    ) {
        let ws_cfg = WiredConfig::load_bar_workspaces();
        let init_count = ws_cfg.shown.max(1) as usize;
        let ws_pill_wrap = Box::new(Orientation::Horizontal, 0);
        ws_pill_wrap.set_valign(gtk4::Align::Center);
        ws_pill_wrap.set_halign(gtk4::Align::Center);

        let ws_outer_overlay = Overlay::new();
        let ws_bg_area = DrawingArea::new();
        ws_bg_area.set_can_target(false);
        ws_outer_overlay.set_child(Some(&ws_bg_area));

        let ws_inner_overlay = Overlay::new();
        ws_inner_overlay.set_margin_top(4);
        ws_inner_overlay.set_margin_bottom(4);
        ws_inner_overlay.set_margin_start(4);
        ws_inner_overlay.set_margin_end(4);

        let ws_anim = Rc::new(RefCell::new(WsAnimState {
            occupied: vec![false; init_count],
            vertical: false,
            idx1: 0.0,
            idx2: 0.0,
            from1: 0.0,
            from2: 0.0,
            target: 0.0,
            t0: -1,
            r#gen: 0,
            caps: Vec::new(),
            cap_gen: 0,
        }));

        let ws_area = DrawingArea::new();
        ws_area.set_size_request((WS_SLOT_W * init_count as f64) as i32, WS_H as i32);
        ws_area.set_can_target(false);
        let ws_anim_draw = Rc::downgrade(&ws_anim);
        ws_area.set_draw_func(move |_, cr, _, _| {
            let Some(st_rc) = ws_anim_draw.upgrade() else {
                return;
            };
            let st = st_rc.borrow();
            let palette = ThemePalette::load();
            let primary_sr = palette.styled_rect_config("primary");
            let is_vert = st.vertical;
            let base_r = WiredConfig::qml_theme_integer("roundness", 16).max(0) as f64;

            // Occupied contiguous capsules (`rgba(0.92, 0.92, 0.98, 0.12)`
            // fill, `rgba(1, 1, 1, 0.16)` 1px border, opacity 0.95), driven
            for cap in st.caps.iter() {
                let cx = cap.x.current;
                let cw = cap.w.current;
                let (x, y, w, h) = if is_vert {
                    (0.0, cx, WS_SLOT_W, cw)
                } else {
                    (cx, 0.0, cw, WS_SLOT_W)
                };
                fill_rounded_rect(cr, x + 0.5, y + 0.5, w - 1.0, h - 1.0, WS_SLOT_W * 0.5);
                cr.set_source_rgba(0.92, 0.92, 0.98, 0.12 * 0.95);
                let _ = cr.fill_preserve();
                cr.set_source_rgba(1.0, 1.0, 1.0, 0.16 * 0.95);
                cr.set_line_width(1.0);
                let _ = cr.stroke();
            }

            // Stretchy primary active highlight (`margin 4` horizontal / `margin 2` vertical, `radius == 0 ? 0 : max(r - 4 - margin, 6)`)
            let margin = if is_vert { 2.0 } else { 4.0 };
            let hl_rad = if base_r <= 0.0 {
                0.0
            } else {
                (base_r - 4.0 - margin).max(6.0)
            };
            let span_min = st.idx1.min(st.idx2);
            let span_max = st.idx1.max(st.idx2);
            let span_px = (span_max - span_min) * WS_SLOT_W + WS_SLOT_W - margin * 2.0;
            let cross_px = WS_SLOT_W - margin * 2.0;
            let (hx, hy, hw, hh) = if is_vert {
                (
                    margin,
                    span_min * WS_SLOT_W + margin,
                    cross_px,
                    span_px.max(cross_px),
                )
            } else {
                (
                    span_min * WS_SLOT_W + margin,
                    margin,
                    span_px.max(cross_px),
                    cross_px,
                )
            };
            let _ = cr.save();
            fill_rounded_rect(cr, hx, hy, hw, hh, hl_rad.min(hw.min(hh) * 0.5));
            cr.clip();
            cr.translate(hx, hy);
            crate::components::fill_styled_rect_pattern(
                cr,
                hw,
                hh,
                &primary_sr,
                primary_sr.opacity,
            );
            let _ = cr.restore();
        });

        let ws_slots_box = Box::new(Orientation::Horizontal, 0);
        let scroll = EventControllerScroll::new(EventControllerScrollFlags::VERTICAL);
        let ipc_scroll = Rc::downgrade(ipc);
        scroll.connect_scroll(move |_, _, dy| {
            if let Some(ipc_rc) = ipc_scroll.upgrade()
                && let Some(ref ipc_conn) = *ipc_rc.borrow()
            {
                let target = if dy < 0.0 {
                    "workspace r+1"
                } else {
                    "workspace r-1"
                };
                let _ = ipc_conn.dispatch(target);
            }
            gtk4::glib::Propagation::Stop
        });
        ws_pill_wrap.add_controller(scroll);

        // Mouse BackButton (button 8) anywhere on widget -> `togglespecialworkspace`
        let back_click = GestureClick::new();
        back_click.set_button(8);
        let ipc_back = Rc::downgrade(ipc);
        back_click.connect_pressed(move |_, _, _, _| {
            if let Some(ipc_rc) = ipc_back.upgrade()
                && let Some(ref ipc_conn) = *ipc_rc.borrow()
            {
                let _ = ipc_conn.dispatch("togglespecialworkspace");
            }
        });
        ws_pill_wrap.add_controller(back_click);

        ws_inner_overlay.set_child(Some(&ws_area));
        ws_inner_overlay.add_overlay(&ws_slots_box);
        ws_inner_overlay.set_measure_overlay(&ws_slots_box, true);

        // Special Workspace pill (`visible: isSpecialActive`, `"primary"`, star + stripped name)
        let ws_special_btn = Button::new();
        ws_special_btn.add_css_class("ws-special-btn");
        ws_special_btn.set_cursor_from_name(Some("pointer"));
        ws_special_btn.set_visible(false);
        let sp_row = Box::new(Orientation::Horizontal, 3);
        sp_row.set_halign(gtk4::Align::Center);
        sp_row.set_valign(gtk4::Align::Center);
        let sp_star = Label::new(Some("★"));
        sp_star.add_css_class("ws-special-star");
        let ws_special_name = Label::new(Some("special"));
        ws_special_name.add_css_class("ws-special-name");
        ws_special_name.set_ellipsize(gtk4::pango::EllipsizeMode::End);
        sp_row.append(&sp_star);
        sp_row.append(&ws_special_name);
        ws_special_btn.set_child(Some(&sp_row));
        let ipc_sp = Rc::downgrade(ipc);
        ws_special_btn.connect_clicked(move |_| {
            if let Some(ipc_rc) = ipc_sp.upgrade()
                && let Some(ref ipc_conn) = *ipc_rc.borrow()
            {
                let _ = ipc_conn.dispatch("togglespecialworkspace");
            }
        });

        ws_outer_overlay.add_overlay(&ws_inner_overlay);
        ws_outer_overlay.set_measure_overlay(&ws_inner_overlay, true);
        ws_outer_overlay.add_overlay(&ws_special_btn);
        ws_pill_wrap.append(&ws_outer_overlay);

        (
            ws_pill_wrap,
            ws_bg_area,
            ws_inner_overlay,
            ws_slots_box,
            ws_special_btn,
            ws_special_name,
            ws_area,
            ws_anim,
        )
    }
}
