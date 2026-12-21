//! Toolbars HTML/Markdown y campo de tamaño de fuente.

use super::*;

/// Hover-only 32×32 toolbar button (markdown toolbar / font-size steppers):
/// hover → `surface` variant, glyph always `overSurface`.
#[allow(clippy::too_many_arguments)]
pub(super) fn md_tool_button(
    glyph: &str,
    family: &str,
    px: i32,
    weight: Option<i32>,
    italic: bool,
    underline: bool,
    strike: bool,
    tooltip: &str,
    on_click: Rc<dyn Fn()>,
) -> StyledRect {
    let rect = StyledRect::new("transparent");
    rect.set_radius(styling_radius(-4));
    rect.overlay.set_size_request(32, 32);
    let label = Label::new(None);
    label.set_halign(gtk4::Align::Center);
    label.set_valign(gtk4::Align::Center);
    rect.set_child(&label);
    label.set_markup(&tool_glyph_markup(
        glyph,
        family,
        px,
        weight,
        italic,
        underline,
        strike,
        &theme_common::resolve_color("overSurface"),
    ));
    rect.overlay.set_tooltip_text(Some(tooltip));
    {
        let hover = Rc::new(Cell::new(false));
        let motion = EventControllerMotion::new();
        {
            let rect2 = rect.clone();
            let hover2 = Rc::clone(&hover);
            motion.connect_enter(move |_, _, _| {
                hover2.set(true);
                rect2.set_variant("surface");
                rect2.set_radius(styling_radius(-4));
            });
        }
        {
            let rect2 = rect.clone();
            let hover2 = Rc::clone(&hover);
            motion.connect_leave(move |_| {
                hover2.set(false);
                rect2.set_variant("transparent");
                rect2.set_radius(styling_radius(-4));
            });
        }
        rect.overlay.add_controller(motion);
    }
    {
        let gesture = gtk4::GestureClick::new();
        gesture.connect_released(move |g, _, _, _| {
            if g.current_button() == gdk::BUTTON_PRIMARY {
                on_click();
            }
        });
        rect.overlay.add_controller(gesture);
    }
    rect
}

/// Rich-text toolbar button with an active state (B/I/U/S + alignment).
/// `isBold() ? srItem("overprimary") : transparent`); hover only shows the
/// `surface` variant while inactive. The sync closure is registered in
/// `html_toolbar_syncs` and captures a `Weak<NotesUi>` (no Rc cycle).
#[allow(clippy::too_many_arguments)]
pub(super) fn fmt_button(
    ui: &Rc<NotesUi>,
    glyph: &str,
    family: &str,
    px: i32,
    weight: Option<i32>,
    italic: bool,
    underline: bool,
    strike: bool,
    tooltip: &str,
    bit: u8,
    align: Option<u8>,
    on_click: Rc<dyn Fn()>,
) -> StyledRect {
    let rect = StyledRect::new("transparent");
    rect.set_radius(styling_radius(-4));
    rect.overlay.set_size_request(32, 32);
    let label = Label::new(None);
    label.set_halign(gtk4::Align::Center);
    label.set_valign(gtk4::Align::Center);
    rect.set_child(&label);
    rect.overlay.set_tooltip_text(Some(tooltip));

    let hover = Rc::new(Cell::new(false));
    let hover_c = Rc::clone(&hover);
    let ui_weak = Rc::downgrade(ui);
    let rect_c = rect.clone();
    let label_c = label.clone();
    let glyph_c = glyph.to_string();
    let family_c = family.to_string();
    let sync: Rc<dyn Fn()> = Rc::new(move || {
        let Some(ui) = ui_weak.upgrade() else {
            return;
        };
        let active = match align {
            Some(idx) => html_align_active(&ui) == idx,
            None => html_fmt_active(&ui, bit),
        };
        let variant = if active {
            "overprimary"
        } else if hover_c.get() {
            "surface"
        } else {
            "transparent"
        };
        rect_c.set_variant(variant);
        // `set_variant` resets the radius to the variant default.
        rect_c.set_radius(styling_radius(-4));
        let color = if active {
            theme_common::resolve_color("overPrimary")
        } else {
            theme_common::resolve_color("overSurface")
        };
        label_c.set_markup(&tool_glyph_markup(
            &glyph_c, &family_c, px, weight, italic, underline, strike, &color,
        ));
    });
    ui.html_toolbar_syncs.borrow_mut().push(Rc::clone(&sync));
    sync();

    {
        let motion = EventControllerMotion::new();
        {
            let sync2 = Rc::clone(&sync);
            let hover2 = Rc::clone(&hover);
            motion.connect_enter(move |_, _, _| {
                hover2.set(true);
                sync2();
            });
        }
        {
            let sync2 = Rc::clone(&sync);
            let hover2 = Rc::clone(&hover);
            motion.connect_leave(move |_| {
                hover2.set(false);
                sync2();
            });
        }
        rect.overlay.add_controller(motion);
    }
    {
        let gesture = gtk4::GestureClick::new();
        gesture.connect_released(move |g, _, _, _| {
            if g.current_button() == gdk::BUTTON_PRIMARY {
                on_click();
            }
        });
        rect.overlay.add_controller(gesture);
    }
    rect
}

/// field has focus, else `surface`) + centred 14px entry, IntValidator 8..200
/// (clamp/reset on commit — documented deviation), Escape resets.
pub(super) fn build_font_size_field(ui: &Rc<NotesUi>) -> StyledRect {
    let rect = StyledRect::new("surface");
    rect.set_radius(styling_radius(-4));
    rect.overlay.set_size_request(40, 32);
    rect.overlay.set_hexpand(false);

    let field = Entry::new();
    field.add_css_class("nt-size-field");
    field.set_has_frame(false);
    field.set_width_chars(3);
    field.set_max_width_chars(4);
    field.set_size_request(32, -1);
    gtk4::prelude::EditableExt::set_alignment(&field, 0.5);
    field.set_text(&get_current_font_size(ui).to_string());
    rect.set_child(&field);
    *ui.font_size_field.borrow_mut() = Some(field.clone());

    {
        let focus = gtk4::EventControllerFocus::new();
        {
            let rect2 = rect.clone();
            focus.connect_enter(move |_| {
                rect2.set_variant("primary");
                rect2.set_radius(styling_radius(-4));
            });
        }
        {
            let rect2 = rect.clone();
            focus.connect_leave(move |_| {
                rect2.set_variant("surface");
                rect2.set_radius(styling_radius(-4));
            });
        }
        field.add_controller(focus);
    }
    // then refocus the editor.
    {
        let ui = Rc::clone(ui);
        field.connect_activate(move |e| {
            let current = get_current_font_size(&ui);
            match e.text().parse::<i32>() {
                Ok(size) if (8..=200).contains(&size) => set_font_size(&ui, size),
                _ => e.set_text(&current.to_string()),
            }
            if let Some(tv) = ui.html_editor.borrow().as_ref() {
                tv.grab_focus();
            }
        });
    }
    {
        let ui = Rc::clone(ui);
        let field2 = field.clone();
        let key = EventControllerKey::new();
        key.connect_key_pressed(move |_, keyval, _, _| {
            if keyval == gdk::Key::Escape {
                let current = get_current_font_size(&ui);
                field2.set_text(&current.to_string());
                if let Some(tv) = ui.html_editor.borrow().as_ref() {
                    tv.grab_focus();
                }
                glib::Propagation::Stop
            } else {
                glib::Propagation::Proceed
            }
        });
        field.add_controller(key);
    }
    rect
}

/// B/I/U/S with active states, alignment L/C/R/J, spacer. Registers the
/// in-place refresh closure in `ui.html_toolbar_refresh`.
pub(super) fn build_html_toolbar(ui: &Rc<NotesUi>) -> Box {
    let row = Box::new(Orientation::Horizontal, 4);
    row.set_margin_start(8);
    row.set_margin_end(8);
    row.set_size_request(-1, 40);

    {
        let ui = Rc::clone(ui);
        row.append(
            &md_tool_button(
                icons::MINUS,
                PHOSPHOR_FAMILY,
                14,
                None,
                false,
                false,
                false,
                "Decrease font size (Alt+Down)",
                Rc::new(move || {
                    let current = get_current_font_size(&ui);
                    set_font_size(&ui, (current - 2).max(8));
                }),
            )
            .overlay,
        );
    }
    row.append(&build_font_size_field(ui).overlay);
    {
        let ui = Rc::clone(ui);
        row.append(
            &md_tool_button(
                icons::PLUS,
                PHOSPHOR_FAMILY,
                14,
                None,
                false,
                false,
                false,
                "Increase font size (Alt+Up)",
                Rc::new(move || {
                    let current = get_current_font_size(&ui);
                    set_font_size(&ui, (current + 2).min(200));
                }),
            )
            .overlay,
        );
    }
    row.append(&tool_separator());

    {
        let ui = Rc::clone(ui);
        let ui_cb = Rc::clone(&ui);
        row.append(
            &fmt_button(
                &ui,
                "B",
                &ui_font(),
                14,
                Some(700),
                false,
                false,
                false,
                "Bold (Ctrl+B)",
                1,
                None,
                Rc::new(move || toggle_html_fmt(&ui_cb, 1)),
            )
            .overlay,
        );
    }
    {
        let ui = Rc::clone(ui);
        let ui_cb = Rc::clone(&ui);
        row.append(
            &fmt_button(
                &ui,
                "I",
                &ui_font(),
                14,
                None,
                true,
                false,
                false,
                "Italic (Ctrl+I)",
                2,
                None,
                Rc::new(move || toggle_html_fmt(&ui_cb, 2)),
            )
            .overlay,
        );
    }
    {
        let ui = Rc::clone(ui);
        let ui_cb = Rc::clone(&ui);
        row.append(
            &fmt_button(
                &ui,
                "U",
                &ui_font(),
                14,
                None,
                false,
                true,
                false,
                "Underline (Ctrl+U)",
                4,
                None,
                Rc::new(move || toggle_html_fmt(&ui_cb, 4)),
            )
            .overlay,
        );
    }
    {
        let ui = Rc::clone(ui);
        let ui_cb = Rc::clone(&ui);
        row.append(
            &fmt_button(
                &ui,
                "S",
                &ui_font(),
                14,
                None,
                false,
                false,
                true,
                "Strikethrough (Ctrl+D)",
                8,
                None,
                Rc::new(move || toggle_html_fmt(&ui_cb, 8)),
            )
            .overlay,
        );
    }
    row.append(&tool_separator());

    {
        let ui = Rc::clone(ui);
        let ui_cb = Rc::clone(&ui);
        row.append(
            &fmt_button(
                &ui,
                icons::ALIGN_LEFT,
                PHOSPHOR_FAMILY,
                14,
                None,
                false,
                false,
                false,
                "Align Left (Alt+Left)",
                0,
                Some(0),
                Rc::new(move || set_alignment(&ui_cb, 0)),
            )
            .overlay,
        );
    }
    {
        let ui = Rc::clone(ui);
        let ui_cb = Rc::clone(&ui);
        row.append(
            &fmt_button(
                &ui,
                icons::ALIGN_CENTER,
                PHOSPHOR_FAMILY,
                14,
                None,
                false,
                false,
                false,
                "Align Center (Alt+Left/Right)",
                0,
                Some(1),
                Rc::new(move || set_alignment(&ui_cb, 1)),
            )
            .overlay,
        );
    }
    {
        let ui = Rc::clone(ui);
        let ui_cb = Rc::clone(&ui);
        row.append(
            &fmt_button(
                &ui,
                icons::ALIGN_RIGHT,
                PHOSPHOR_FAMILY,
                14,
                None,
                false,
                false,
                false,
                "Align Right (Alt+Left/Right)",
                0,
                Some(2),
                Rc::new(move || set_alignment(&ui_cb, 2)),
            )
            .overlay,
        );
    }
    {
        let ui = Rc::clone(ui);
        let ui_cb = Rc::clone(&ui);
        row.append(
            &fmt_button(
                &ui,
                icons::ALIGN_JUSTIFY,
                PHOSPHOR_FAMILY,
                14,
                None,
                false,
                false,
                false,
                "Justify (Alt+Right)",
                0,
                Some(3),
                Rc::new(move || set_alignment(&ui_cb, 3)),
            )
            .overlay,
        );
    }

    let spacer = Box::new(Orientation::Horizontal, 0);
    spacer.set_hexpand(true);
    row.append(&spacer);

    // In-place refresh (no rebuild): re-run every button sync + refresh the
    // size field while it is unfocused. Captures only a `Weak<NotesUi>`; the
    // sync closures live in `ui.html_toolbar_syncs`.
    let ui_weak = Rc::downgrade(ui);
    let refresh: Rc<dyn Fn()> = Rc::new(move || {
        let Some(ui) = ui_weak.upgrade() else {
            return;
        };
        let syncs = ui.html_toolbar_syncs.borrow().clone();
        for sync in &syncs {
            sync();
        }
        let field = ui.font_size_field.borrow().clone();
        if let Some(field) = field
            && !field.has_focus()
        {
            field.set_text(&get_current_font_size(&ui).to_string());
        }
    });
    *ui.html_toolbar_refresh.borrow_mut() = Some(refresh);

    row
}

pub(super) fn build_md_toolbar(ui: &Rc<NotesUi>) -> Box {
    let row = Box::new(Orientation::Horizontal, 4);
    row.set_margin_start(8);
    row.set_margin_end(8);
    row.set_size_request(-1, 40);

    {
        let ui = Rc::clone(ui);
        row.append(
            &md_tool_button(
                icons::MINUS,
                PHOSPHOR_FAMILY,
                14,
                None,
                false,
                false,
                false,
                "Decrease heading (Alt+Down)",
                Rc::new(move || md_decrease_heading(&ui)),
            )
            .overlay,
        );
    }
    {
        let rect = StyledRect::new("surface");
        rect.set_radius(styling_radius(-4));
        rect.overlay.set_size_request(40, 32);
        let label = text_label(
            &ui.md_current_heading.borrow().clone(),
            &ui_font(),
            14,
            Some(700),
            &theme_common::resolve_color("overSurface"),
        );
        label.set_halign(gtk4::Align::Center);
        label.set_valign(gtk4::Align::Center);
        rect.set_child(&label);
        *ui.md_heading_label.borrow_mut() = Some(label.clone());
        row.append(&rect.overlay);
    }
    {
        let ui = Rc::clone(ui);
        row.append(
            &md_tool_button(
                icons::PLUS,
                PHOSPHOR_FAMILY,
                14,
                None,
                false,
                false,
                false,
                "Increase heading (Alt+Up)",
                Rc::new(move || md_increase_heading(&ui)),
            )
            .overlay,
        );
    }
    row.append(&tool_separator());

    {
        let ui = Rc::clone(ui);
        row.append(
            &md_tool_button(
                "B",
                &ui_font(),
                14,
                Some(700),
                false,
                false,
                false,
                "Bold (Ctrl+B)",
                Rc::new(move || md_toggle_bold(&ui)),
            )
            .overlay,
        );
    }
    {
        let ui = Rc::clone(ui);
        row.append(
            &md_tool_button(
                "I",
                &ui_font(),
                14,
                None,
                true,
                false,
                false,
                "Italic (Ctrl+I)",
                Rc::new(move || md_toggle_italic(&ui)),
            )
            .overlay,
        );
    }
    {
        let ui = Rc::clone(ui);
        row.append(
            &md_tool_button(
                "U",
                &ui_font(),
                14,
                None,
                false,
                true,
                false,
                "Underline (Ctrl+U)",
                Rc::new(move || md_toggle_underline(&ui)),
            )
            .overlay,
        );
    }
    {
        let ui = Rc::clone(ui);
        row.append(
            &md_tool_button(
                "S",
                &ui_font(),
                14,
                None,
                false,
                false,
                true,
                "Strikethrough (Ctrl+D)",
                Rc::new(move || md_toggle_strikethrough(&ui)),
            )
            .overlay,
        );
    }
    row.append(&tool_separator());

    {
        let ui = Rc::clone(ui);
        row.append(
            &md_tool_button(
                "<>",
                "monospace",
                12,
                None,
                false,
                false,
                false,
                "Inline code (Ctrl+E)",
                Rc::new(move || md_toggle_code(&ui)),
            )
            .overlay,
        );
    }
    {
        let ui = Rc::clone(ui);
        row.append(
            &md_tool_button(
                icons::LINK,
                PHOSPHOR_FAMILY,
                14,
                None,
                false,
                false,
                false,
                "Insert link (Ctrl+K)",
                Rc::new(move || md_insert_link(&ui)),
            )
            .overlay,
        );
    }

    let spacer = Box::new(Orientation::Horizontal, 0);
    spacer.set_hexpand(true);
    row.append(&spacer);

    row
}
