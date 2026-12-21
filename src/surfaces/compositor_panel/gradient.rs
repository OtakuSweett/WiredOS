use super::*;

pub(super) fn gradient_row(
    ui: &Rc<Ui>,
    label_key: &str,
    comp_key: &str,
    colors: Vec<String>,
    dialog_title: &str,
    enabled: bool,
) -> Box {
    let column = Box::new(Orientation::Vertical, 8);
    column.set_hexpand(true);
    if !enabled {
        column.set_opacity(0.5);
    }

    let header = Box::new(Orientation::Horizontal, 0);
    header.set_hexpand(true);
    let label = text_label(
        &crate::shell::i18n::t(label_key),
        &ui_font(),
        font_size(0),
        None,
        &theme_common::resolve_color("overBackground"),
    );
    label.set_halign(gtk4::Align::Start);
    label.set_hexpand(true);
    header.append(&label);
    if colors.len() > 1 {
        let hint = text_label(
            &crate::shell::i18n::t("compositor.right_click_remove"),
            &ui_font(),
            font_size(-2),
            None,
            &theme_common::resolve_color("overSurfaceVariant"),
        );
        hint.set_valign(gtk4::Align::Center);
        header.append(&hint);
    }
    column.append(&header);

    let flow = FlowBox::new();
    flow.set_selection_mode(gtk4::SelectionMode::None);
    flow.set_row_spacing(8);
    flow.set_column_spacing(8);
    flow.set_max_children_per_line(64);
    flow.set_hexpand(true);
    for (index, color) in colors.iter().enumerate() {
        flow.insert(
            &swatch(
                ui,
                color.clone(),
                index,
                colors.clone(),
                comp_key,
                dialog_title,
            ),
            -1,
        );
    }
    flow.insert(&add_button(ui, colors, comp_key), -1);
    column.append(&flow);
    column
}

/// 32×32 circular swatch: resolved fill, 2px border (hover → overprimary,
fn swatch(
    ui: &Rc<Ui>,
    color: String,
    index: usize,
    colors: Vec<String>,
    comp_key: &str,
    dialog_title: &str,
) -> DrawingArea {
    let area = DrawingArea::new();
    area.set_size_request(32, 32);
    area.set_cursor_from_name(Some("pointer"));
    let hover = Rc::new(Cell::new(false));
    let color_draw = color.clone();
    {
        let area2 = area.clone();
        let hover2 = Rc::clone(&hover);
        area2.set_draw_func(move |_, cr, w, h| {
            let pal = crate::theme::ThemePalette::load();
            let wf = f64::from(w);
            let hf = f64::from(h);
            let cx = wf / 2.0;
            let cy = hf / 2.0;
            let radius = wf / 2.0;
            let (r, g, b) = crate::theme::parse_hex_rgb(&theme_common::resolve_color(&color_draw));
            cr.arc(cx, cy, radius, 0.0, std::f64::consts::TAU);
            cr.set_source_rgb(r, g, b);
            let _ = cr.fill();
            let border_hex = if hover2.get() {
                pal.sr_item("overprimary")
            } else {
                pal.outline.clone()
            };
            let (br, bg, bb) = crate::theme::parse_hex_rgb(&border_hex);
            cr.set_line_width(2.0);
            cr.arc(cx, cy, radius - 1.0, 0.0, std::f64::consts::TAU);
            cr.set_source_rgb(br, bg, bb);
            let _ = cr.stroke();
            let (sr, sg, sb) = crate::theme::parse_hex_rgb(&pal.surface);
            cr.set_line_width(1.0);
            cr.arc(cx, cy, radius - 2.5, 0.0, std::f64::consts::TAU);
            cr.set_source_rgba(sr, sg, sb, 0.3);
            let _ = cr.stroke();
        });
    }
    {
        let motion = gtk4::EventControllerMotion::new();
        let area2 = area.clone();
        let hover2 = Rc::clone(&hover);
        motion.connect_enter(move |_, _, _| {
            hover2.set(true);
            area2.queue_draw();
        });
        let area3 = area.clone();
        motion.connect_leave(move |_| {
            hover.set(false);
            area3.queue_draw();
        });
        area.add_controller(motion);
    }
    // wrapper must outlive this function, so it parks on the Ui.
    let tooltip = StyledToolTip::new(&area, StyledToolTipConfig::default());
    tooltip.set_text(&color, "");
    tooltip.attach_hover(&area);
    ui.tooltips.borrow_mut().push(tooltip);
    {
        let gesture = gtk4::GestureClick::new();
        let ui = Rc::clone(ui);
        let comp_key = comp_key.to_string();
        let color_for_picker = color.clone();
        let dialog_title = dialog_title.to_string();
        gesture.connect_released(move |g, _, _, _| {
            if g.current_button() == gdk::BUTTON_PRIMARY {
                // Edit color: the picker callback swaps the slot
                let colors_cb = colors.clone();
                let index_cb = index;
                let comp_key_cb = comp_key.clone();
                let current = color_for_picker.clone();
                let dialog_title_cb = dialog_title.clone();
                let ui_cb = Rc::clone(&ui);
                open_picker(
                    &ui,
                    &current,
                    &dialog_title_cb,
                    Rc::new(move |selected: String| {
                        let mut next = colors_cb.clone();
                        next[index_cb] = selected;
                        write_comp(
                            &comp_key_cb,
                            Value::Array(next.iter().map(|c| Value::String(c.clone())).collect()),
                        );
                        rebuild(&ui_cb);
                    }),
                );
            } else if g.current_button() == gdk::BUTTON_SECONDARY {
                // Right click removes (only while more than one color).
                if colors.len() > 1 {
                    let mut next = colors.clone();
                    next.remove(index);
                    write_comp(
                        &comp_key,
                        Value::Array(next.iter().map(|c| Value::String(c.clone())).collect()),
                    );
                    rebuild(&ui);
                }
            }
        });
        area.add_controller(gesture);
    }
    area
}

/// 32×32 add button: `common` rect, custom fill (hover → surfaceBright,
fn add_button(ui: &Rc<Ui>, colors: Vec<String>, comp_key: &str) -> DrawingArea {
    let area = DrawingArea::new();
    area.set_size_request(32, 32);
    area.set_cursor_from_name(Some("pointer"));
    let hover = Rc::new(Cell::new(false));
    {
        let area2 = area.clone();
        let hover2 = Rc::clone(&hover);
        area2.set_draw_func(move |_, cr, w, h| {
            let pal = crate::theme::ThemePalette::load();
            let wf = f64::from(w);
            let hf = f64::from(h);
            let fill_hex = if hover2.get() {
                pal.surface_bright.clone()
            } else {
                pal.surface.clone()
            };
            let (r, g, b) = crate::theme::parse_hex_rgb(&fill_hex);
            crate::surfaces::network::wifi::rounded_rect(cr, 0.5, 0.5, wf - 1.0, hf - 1.0, 16.0);
            cr.set_source_rgb(r, g, b);
            let _ = cr.fill_preserve();
            let (or_, og, ob) = crate::theme::parse_hex_rgb(&pal.outline);
            cr.set_line_width(1.0);
            cr.set_source_rgb(or_, og, ob);
            let _ = cr.stroke();
            let (pr, pg, pb) = crate::theme::parse_hex_rgb(&pal.over_surface_variant);
            draw_phosphor_icon(
                cr,
                wf / 2.0,
                hf / 2.0,
                icons::PLUS,
                16.0,
                0.0,
                1.0,
                (pr, pg, pb),
            );
        });
    }
    {
        let motion = gtk4::EventControllerMotion::new();
        let area2 = area.clone();
        let hover2 = Rc::clone(&hover);
        motion.connect_enter(move |_, _, _| {
            hover2.set(true);
            area2.queue_draw();
        });
        let area3 = area.clone();
        motion.connect_leave(move |_| {
            hover.set(false);
            area3.queue_draw();
        });
        area.add_controller(motion);
    }
    {
        let gesture = gtk4::GestureClick::new();
        let ui = Rc::clone(ui);
        let comp_key = comp_key.to_string();
        gesture.connect_released(move |g, _, _, _| {
            if g.current_button() != gdk::BUTTON_PRIMARY {
                return;
            }
            // Duplicate the last color, or default to `primary`
            let mut next = colors.clone();
            let to_add = next
                .last()
                .cloned()
                .unwrap_or_else(|| "primary".to_string());
            next.push(to_add);
            write_comp(
                &comp_key,
                Value::Array(next.iter().map(|c| Value::String(c.clone())).collect()),
            );
            // Swatch count changed: rebuild the page under the click.
            rebuild(&ui);
        });
        area.add_controller(gesture);
    }
    area
}
