//! y badge de layout.

use super::*;

/// Category row (`root.categories` :386-397 + delegate :604-653): wiredos
/// (`Icons.widgets`) + custom (`Icons.gear`), h36 radius(-2), width
/// content+32, variant selected?primary:hover?focus:common, label
/// `fontSize(0)` Bold selected / Normal, icon 14px.
pub(super) fn build_category_row(ui: &Rc<BindsUi>) -> Box {
    let row = Box::new(Orientation::Horizontal, 4);
    row.set_hexpand(true);
    row.set_halign(gtk4::Align::Center);

    for (cat, icon, label_key) in [
        (Category::WiredOs, icons::WIDGETS, "binds.wiredos"),
        (Category::Custom, icons::GEAR, "binds.custom"),
    ] {
        let selected = ui.category.get() == cat;
        let rect = StyledRect::new(if selected { "primary" } else { "common" });
        rect.set_radius(styling_radius(-2));
        rect.overlay.set_size_request(-1, 36);
        rect.set_enable_shadow(true);

        let hover = Rc::new(Cell::new(false));
        let icon_color = Rc::new(RefCell::new(item_color(if selected {
            "primary"
        } else {
            "common"
        })));
        let content = Box::new(Orientation::Horizontal, 6);
        content.set_margin_start(16);
        content.set_margin_end(16);
        let icon_area = phosphor_icon(icon, 14.0, 14, 14, Rc::clone(&icon_color));
        icon_area.set_valign(gtk4::Align::Center);
        content.append(&icon_area);
        let label = markup_label(
            &crate::shell::i18n::t(label_key),
            font_size(0),
            Some(if selected { 700 } else { 400 }),
            &icon_color.borrow().clone(),
        );
        label.set_valign(gtk4::Align::Center);
        content.append(&label);
        rect.set_child(&content);

        {
            let rect_c = rect.clone();
            let hover_c = Rc::clone(&hover);
            let icon_c = Rc::clone(&icon_color);
            let selected_copy = selected;
            let sync: Rc<dyn Fn()> = Rc::new(move || {
                if selected_copy {
                    return;
                }
                let variant = if hover_c.get() { "focus" } else { "common" };
                rect_c.set_variant(variant);
                rect_c.set_radius(styling_radius(-2));
                *icon_c.borrow_mut() = item_color(variant);
                rect_c.overlay.queue_draw();
            });
            add_motion_hover(&rect, &hover, &sync);
        }
        {
            let ui = Rc::clone(ui);
            let gesture = GestureClick::new();
            gesture.connect_released(move |g, _, _, _| {
                if g.current_button() == gdk::BUTTON_PRIMARY {
                    ui.category.set(cat);
                    rebuild_list(&ui);
                }
            });
            rect.overlay.add_controller(gesture);
        }
        row.append(&rect.overlay);
    }
    row
}

/// Rebuilds the list content for the current category (≡ the two Repeaters
/// + empty state, :700-797).
pub(super) fn rebuild_list(ui: &Rc<BindsUi>) {
    let Some(list) = ui.list_box.borrow().as_ref().cloned() else {
        return;
    };
    let mut child = list.first_child();
    while let Some(c) = child {
        let next = c.next_sibling();
        list.remove(&c);
        child = next;
    }

    let doc = ui.doc.borrow().clone();
    match ui.category.get() {
        Category::WiredOs => {
            let entries = wiredos_bind_entries(&doc);
            if entries.is_empty() {
                list.append(&empty_state_label("No WiredOS binds configured"));
            }
            for (name, path, bind) in entries {
                // :705-719 — `keybindText: formatKeybind(bind)`,
                // `dispatcher: describeAction(bind.action || bind)`;
                // `displaySubtitle = argument || dispatcher` (:1859) and
                // `argument` is always "" → the subtitle IS the dispatcher.
                let dispatcher = describe_action(bind.get("action").unwrap_or(&bind));
                let row = bind_item_row(
                    &name,
                    &dispatcher,
                    &format_keybind(&bind),
                    true,
                    true,
                    Vec::new(),
                    {
                        let ui = Rc::clone(ui);
                        let bind = bind.clone();
                        let path = path.clone();
                        let name = name.clone();
                        Rc::new(move || {
                            open_edit(&ui, bind.clone(), path.clone(), name.clone(), -1, true)
                        })
                    },
                    None,
                );
                list.append(&row.overlay);
            }
        }
        Category::Custom => {
            let binds = doc
                .get("custom")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();
            if binds.is_empty() {
                list.append(&empty_state_label("No custom binds configured"));
            }
            for (index, bind) in binds.iter().enumerate() {
                // :727-784 — firstDispatcher, customName, layouts badges.
                let first_dispatcher = match bind.get("actions").and_then(Value::as_array) {
                    Some(actions) if !actions.is_empty() => describe_action(&actions[0]),
                    _ => describe_action(bind),
                };
                let custom_name = bind
                    .get("name")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string();
                let enabled = bind.get("enabled") != Some(&json!(false));
                let display_name = if custom_name.is_empty() {
                    first_dispatcher.clone()
                } else {
                    custom_name.clone()
                };
                // `displaySubtitle`: "" when a custom name exists, else
                // `argument || dispatcher` (argument is always "" here).
                let subtitle = if custom_name.is_empty() {
                    first_dispatcher.clone()
                } else {
                    String::new()
                };
                let row = bind_item_row(
                    &display_name,
                    &subtitle,
                    &format_keybind(bind),
                    false,
                    enabled,
                    unique_layouts(bind),
                    {
                        let ui = Rc::clone(ui);
                        let bind = bind.clone();
                        Rc::new(move || {
                            open_edit(
                                &ui,
                                bind.clone(),
                                String::new(),
                                String::new(),
                                index as i32,
                                false,
                            )
                        })
                    },
                    Some({
                        let ui = Rc::clone(ui);
                        Rc::new(move || toggle_enabled(&ui, index))
                    }),
                );
                list.append(&row.overlay);
            }
        }
    }
    list.queue_draw();
}

/// Empty state (:787-796) — LITERAL texts, `fontSize(0)` overSurfaceVariant,
/// hcenter, topMargin 20.
pub(super) fn empty_state_label(text: &str) -> Label {
    let label = markup_label(
        text,
        font_size(0),
        None,
        &ThemePalette::load().over_surface_variant,
    );
    label.set_halign(gtk4::Align::Center);
    label.set_margin_top(20);
    label
}

/// `BindItem` component (:1839-2056) — h56 row: optional checkbox (custom),
/// info column (name + subtitle + layout badges), keybind pill.
#[allow(clippy::too_many_arguments)]
pub(super) fn bind_item_row(
    display_name: &str,
    subtitle: &str,
    keybind_text: &str,
    is_wiredos: bool,
    enabled: bool,
    layouts: Vec<String>,
    on_edit: Rc<dyn Fn()>,
    on_toggle: Option<Rc<dyn Fn()>>,
) -> StyledRect {
    let rect = StyledRect::new("common");
    rect.set_radius(styling_radius(-2));
    rect.overlay.set_size_request(-1, 56);
    rect.set_enable_shadow(true);

    let row = Box::new(Orientation::Horizontal, 12);
    row.set_margin_start(12);
    row.set_margin_end(12);
    row.set_margin_top(8);
    row.set_margin_bottom(8);

    // Checkbox (custom binds only, :1880-1931 + :2038-2055): 32×32
    // radius(-4); disabled → `Colors.background` fill, enabled → primary +
    // accept glyph 16px `srItem("primary")`. The opacity/scale Behaviors
    // (:1904-1927) are transient — the list rebuilds on toggle, so the
    // final state is what matters (documented limitation).
    if !is_wiredos {
        let check_area = {
            let enabled_cell = Rc::new(Cell::new(enabled));
            let area = DrawingArea::new();
            area.set_content_width(32);
            area.set_content_height(32);
            area.set_tooltip_text(None);
            let en = Rc::clone(&enabled_cell);
            area.set_draw_func(move |_, cr, w, h| {
                let pal = ThemePalette::load();
                let radius = styling_radius(-4);
                if en.get() {
                    let (r, g, b) = parse_hex_rgb(&pal.primary);
                    rounded_rect(cr, f64::from(w), f64::from(h), radius, (r, g, b), 1.0);
                    let (ir, ig, ib) = parse_hex_rgb(&pal.sr_item("primary"));
                    crate::components::draw_phosphor_icon(
                        cr,
                        f64::from(w) / 2.0,
                        f64::from(h) / 2.0,
                        icons::ACCEPT,
                        16.0,
                        0.0,
                        1.0,
                        (ir, ig, ib),
                    );
                } else {
                    let (r, g, b) = parse_hex_rgb(&pal.background);
                    rounded_rect(cr, f64::from(w), f64::from(h), radius, (r, g, b), 1.0);
                }
            });
            area
        };
        if let Some(toggle) = on_toggle {
            let gesture = GestureClick::new();
            gesture.connect_released(move |g, _, _, _| {
                if g.current_button() == gdk::BUTTON_PRIMARY {
                    toggle();
                }
            });
            check_area.add_controller(gesture);
        }
        check_area.set_valign(gtk4::Align::Center);
        row.append(&check_area);
    }

    // Info column (:1933-2006): name (fontSize(0) Medium elide) + subtitle
    // row (fontSize(-2) overSurfaceVariant + layout badges, custom only).
    let info = Box::new(Orientation::Vertical, 2);
    info.set_hexpand(true);
    info.set_valign(gtk4::Align::Center);
    let name = markup_label(
        display_name,
        font_size(0),
        Some(500),
        &ThemePalette::load().over_background,
    );
    name.set_halign(gtk4::Align::Start);
    name.set_ellipsize(pango::EllipsizeMode::End);
    name.set_hexpand(true);
    info.append(&name);

    let subtitle_row = Box::new(Orientation::Horizontal, 6);
    if !subtitle.is_empty() {
        let sub = markup_label(
            subtitle,
            font_size(-2),
            None,
            &ThemePalette::load().over_surface_variant,
        );
        sub.set_halign(gtk4::Align::Start);
        sub.set_ellipsize(pango::EllipsizeMode::End);
        sub.set_hexpand(true);
        subtitle_row.append(&sub);
    }
    if !is_wiredos {
        // Layout badges (:1962-2004): unique layouts, or all three when
        // unrestricted (`displayLayouts` :1861).
        let display_layouts = if layouts.is_empty() {
            vec![
                "dwindle".to_string(),
                "master".to_string(),
                "scrolling".to_string(),
            ]
        } else {
            layouts.clone()
        };
        let badges = Box::new(Orientation::Horizontal, 4);
        badges.set_valign(gtk4::Align::Center);
        for layout in &display_layouts {
            let badge = build_layout_badge(layout);
            badges.append(&badge);
        }
        subtitle_row.append(&badges);
    }
    info.append(&subtitle_row);
    row.append(&info);

    // Keybind pill (:2008-2024): internalbg h28 radius(-4), label
    // `fontSize(-1)` Medium `srItem("overprimary")`, width text+24.
    let pill = StyledRect::new("internalbg");
    pill.set_radius(styling_radius(-4));
    pill.overlay.set_size_request(-1, 28);
    pill.overlay.set_valign(gtk4::Align::Center);
    let pill_content = Box::new(Orientation::Horizontal, 0);
    pill_content.set_margin_start(12);
    pill_content.set_margin_end(12);
    let pill_label = markup_label(
        keybind_text,
        font_size(-1),
        Some(500),
        &ThemePalette::load().sr_item("overprimary"),
    );
    pill_content.append(&pill_label);
    pill.set_child(&pill_content);
    row.append(&pill.overlay);

    rect.set_child(&row);

    // Row click → edit (:2027-2036); the checkbox gesture above claims its
    // own clicks first (innermost widget wins in GTK4).
    {
        let hover = Rc::new(Cell::new(false));
        let rect_c = rect.clone();
        let hover_c = Rc::clone(&hover);
        let sync: Rc<dyn Fn()> = Rc::new(move || {
            rect_c.set_variant(if hover_c.get() { "focus" } else { "common" });
            rect_c.set_radius(styling_radius(-2));
            rect_c.overlay.queue_draw();
        });
        add_motion_hover(&rect, &hover, &sync);
        let gesture = GestureClick::new();
        gesture.connect_released(move |g, _, _, _| {
            if g.current_button() == gdk::BUTTON_PRIMARY {
                on_edit();
            }
        });
        rect.overlay.add_controller(gesture);
    }

    // Disabled opacity 0.5 (:1870) — applied to the whole row.
    if !enabled {
        rect.overlay.set_opacity(0.5);
    }
    rect
}

/// Cairo rounded-rect fill (checkbox states).
pub(super) fn rounded_rect(
    cr: &gtk4::cairo::Context,
    w: f64,
    h: f64,
    radius: f64,
    rgb: (f64, f64, f64),
    opacity: f64,
) {
    let r = radius.clamp(0.0, (w.min(h)) / 2.0);
    cr.set_source_rgba(rgb.0, rgb.1, rgb.2, opacity);
    let d = std::f64::consts::PI / 180.0;
    cr.new_sub_path();
    cr.arc(w - r, r, r, -90.0 * d, 0.0 * d);
    cr.arc(w - r, h - r, r, 0.0 * d, 90.0 * d);
    cr.arc(r, h - r, r, 90.0 * d, 180.0 * d);
    cr.arc(r, r, r, 180.0 * d, 270.0 * d);
    cr.close_path();
    let _ = cr.fill();
}

/// Layout badge (:1971-2002): h16 radius 4 filled with
/// `Styling.srItem("overprimary")` (NOT the "overprimary" variant background
/// — a plain `Rectangle` with that color), opacity 0.8 (1.0 hover), first
/// character `fontSize(-3)` Bold `srItem("primary")`, width text+8, tooltip
/// "X layout" (LITERAL).
pub(super) fn build_layout_badge(layout: &str) -> Overlay {
    let pal = ThemePalette::load();
    let overlay = Overlay::new();
    overlay.set_size_request(-1, 16);
    let bg = DrawingArea::new();
    bg.set_hexpand(true);
    bg.set_vexpand(true);
    bg.set_draw_func(move |_, cr, w, h| {
        let bg_color = ThemePalette::load().sr_item("overprimary");
        let (r, g, b) = parse_hex_rgb(&bg_color);
        rounded_rect(cr, f64::from(w), f64::from(h), 4.0, (r, g, b), 1.0);
    });
    overlay.set_child(Some(&bg));
    let label = markup_label(
        &capitalize(layout),
        font_size(-3),
        Some(700),
        &pal.sr_item("primary"),
    );
    label.set_halign(gtk4::Align::Center);
    label.set_valign(gtk4::Align::Center);
    label.set_margin_start(4);
    label.set_margin_end(4);
    overlay.add_overlay(&label);
    overlay.set_measure_overlay(&label, true);
    // `opacity: isHovered ? 1.0 : 0.8` (:1979).
    overlay.set_opacity(0.8);
    {
        let motion = gtk4::EventControllerMotion::new();
        let ov_in = overlay.clone();
        motion.connect_enter(move |_, _, _| {
            ov_in.set_opacity(1.0);
        });
        let ov_out = overlay.clone();
        motion.connect_leave(move |_| {
            ov_out.set_opacity(0.8);
        });
        overlay.add_controller(motion);
    }
    overlay.set_tooltip_text(Some(&format!("{} layout", capitalize(layout))));
    overlay
}
