use super::*;

/// `ActionButton` (:257-296): h34, radius(-2), content margins 14; surface
/// primary ? (engaged ? primaryfocus : primary) : (engaged ? (destructive ?
/// error : secondary) : focus); text fontSize(-1), weight primary ? DemiBold :
/// Medium, color primary||engaged ? srItem(surface) : destructive ? error :
/// overBackground. `engaged` = hovered || down || activeFocus (hover + press
/// + focus tracked; focus via EventControllerFocus).
pub(super) fn action_button(
    ui: &Rc<ModsUi>,
    text: &str,
    primary: bool,
    destructive: bool,
    dynamic: bool,
    extra_enabled: Option<Rc<dyn Fn() -> bool>>,
    on_click: Rc<dyn Fn()>,
) -> StyledRect {
    let rect = StyledRect::new(if primary { "primary" } else { "focus" });
    rect.set_radius(styling_radius(-2));
    rect.overlay.set_size_request(-1, 34);

    // Initial color mirrors `sync`'s computation for the initial state
    // (not engaged): primary surfaces use their item color, the rest fall
    // back to error / overBackground. An empty string here used to bake
    // `foreground=""` into the markup → Pango parse warning.
    let pal = ThemePalette::load();
    let initial_color = if primary {
        item_color("primary")
    } else if destructive {
        pal.error.clone()
    } else {
        pal.over_background.clone()
    };
    let label = markup_label(
        text,
        font_size(-1),
        Some(if primary { 600 } else { 500 }),
        &initial_color,
    );
    label.set_halign(gtk4::Align::Center);
    label.set_ellipsize(pango::EllipsizeMode::End);
    let content = Box::new(Orientation::Horizontal, 0);
    content.set_margin_start(14);
    content.set_margin_end(14);
    content.set_halign(gtk4::Align::Center);
    content.set_valign(gtk4::Align::Center);
    content.append(&label);
    rect.set_child(&content);

    let engaged = Rc::new(Cell::new(false));
    let hovered = Rc::new(Cell::new(false));
    let pressed = Rc::new(Cell::new(false));
    let focused = Rc::new(Cell::new(false));
    let enabled_cell = Rc::new(Cell::new(true));
    let rect_c = rect.clone();
    let label_c = label.clone();
    let text_owned = text.to_string();
    let engaged_c = Rc::clone(&engaged);
    let hovered_c = Rc::clone(&hovered);
    let pressed_c = Rc::clone(&pressed);
    let focused_c = Rc::clone(&focused);
    let enabled_c = Rc::clone(&enabled_cell);

    let sync: Rc<dyn Fn()> = Rc::new(move || {
        // `opacity: enabled ? 1 : 0.45` — `enabled` includes the extra
        // condition; the cell is maintained by `sync_action_buttons`.
        rect_c
            .overlay
            .set_opacity(if enabled_c.get() { 1.0 } else { 0.45 });
        engaged_c.set(hovered_c.get() || pressed_c.get() || focused_c.get());
        let surface = if primary {
            if engaged_c.get() {
                "primaryfocus"
            } else {
                "primary"
            }
        } else if engaged_c.get() {
            if destructive { "error" } else { "secondary" }
        } else {
            "focus"
        };
        rect_c.set_variant(surface);
        rect_c.set_radius(styling_radius(-2));
        let pal = ThemePalette::load();
        let color = if primary || engaged_c.get() {
            item_color(surface)
        } else if destructive {
            pal.error.clone()
        } else {
            pal.over_background.clone()
        };
        label_c.set_markup(&span_markup(
            &text_owned,
            font_size(-1),
            Some(if primary { 600 } else { 500 }),
            &color,
        ));
        rect_c.overlay.queue_draw();
    });

    {
        let gesture = GestureClick::new();
        {
            let pressed_in = Rc::clone(&pressed);
            let sync_in = Rc::clone(&sync);
            gesture.connect_pressed(move |_, _, _, _| {
                pressed_in.set(true);
                sync_in();
            });
        }
        {
            let pressed_in = Rc::clone(&pressed);
            let sync_in = Rc::clone(&sync);
            let click_in = Rc::clone(&on_click);
            let enabled_for_click = Rc::clone(&enabled_cell);
            gesture.connect_released(move |g, _, _, _| {
                pressed_in.set(false);
                sync_in();
                if g.current_button() == gdk::BUTTON_PRIMARY && enabled_for_click.get() {
                    click_in();
                }
            });
        }
        rect.overlay.add_controller(gesture);
    }

    {
        let focus = EventControllerFocus::new();
        {
            let focused_in = Rc::clone(&focused);
            let sync_in = Rc::clone(&sync);
            focus.connect_enter(move |_| {
                focused_in.set(true);
                sync_in();
            });
        }
        {
            let focused_in = Rc::clone(&focused);
            let sync_in = Rc::clone(&sync);
            focus.connect_leave(move |_| {
                focused_in.set(false);
                sync_in();
            });
        }
        rect.overlay.add_controller(focus);
    }

    sync();
    add_motion_hover(&rect, &hovered, &sync);

    let handle = ActionBtnHandle {
        rect: rect.clone(),
        extra_enabled,
        enabled: enabled_cell,
    };
    if dynamic {
        ui.dynamic_buttons.borrow_mut().push(handle);
    } else {
        ui.action_buttons.borrow_mut().push(handle);
    }
    rect
}

/// Recompute every registered `ActionButton`'s enabled state (`!busy &&
/// extra`) — opacity + click gate — plus the busy-sensitive non-ActionButton
/// widgets (source/settings entries, titlebar refresh icon).
pub(super) fn sync_action_buttons(ui: &Rc<ModsUi>) {
    let mut handles: Vec<ActionBtnHandle> = ui.action_buttons.borrow().clone();
    handles.extend(ui.dynamic_buttons.borrow().clone());
    for handle in &handles {
        let enabled = !ui.busy.get() && handle.extra_enabled.as_ref().map(|f| f()).unwrap_or(true);
        handle.enabled.set(enabled);
        handle
            .rect
            .overlay
            .set_opacity(if enabled { 1.0 } else { 0.45 });
    }
    if let Some(entry) = ui.source_input.borrow().as_ref() {
        entry.set_sensitive(!ui.busy.get());
    }
    for handle in ui.setting_inputs.borrow().iter() {
        handle
            .entry
            .set_sensitive(!ui.busy.get() && !ui.settings_busy.get());
    }
    if let (Some(rect), Some(color)) = (
        ui.titlebar_refresh.borrow().as_ref(),
        ui.refresh_icon_color.borrow().as_ref(),
    ) {
        let enabled = !ui.busy.get();
        *color.borrow_mut() = if enabled {
            ThemePalette::load().over_background
        } else {
            ThemePalette::load().outline
        };
        rect.overlay.queue_draw();
        rect.overlay.set_opacity(if enabled { 1.0 } else { 0.45 });
    }
}
