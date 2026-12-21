//! Controles del editor: `PillVariant` / `pill_button`, selectores de acción,
//! modificadores y layout, `update_current_key`.

use super::*;

/// Pill variant modes used across the panel.
#[derive(Clone, Copy)]
pub(super) enum PillVariant {
    /// `hovered ? "focus" : "common"`
    CommonFocus,
    /// `hovered ? "primaryfocus" : "primary"`
    Primary,
    /// `pressed ? "primary" : (hovered ? "focus" : "common")` (reset button)
    Pressable,
    /// Always "primary" — selected category/mod/layout tags ignore hover.
    StaticPrimary,
}

/// Styled pill button: `StyledRect` + centered content (glyph and/or label),
/// hover (and optional press) syncs the variant + the `item`-colored icon and
/// label markup. `fixed_color != ""` pins the icon color (delete/remove use
/// geometry; the rect's natural width becomes content + 2×margin (≡
#[allow(clippy::too_many_arguments)]
pub(super) fn pill_button(
    size: (i32, i32),
    radius_delta: i32,
    glyph: Option<(&str, f64)>,
    label: Option<(&str, i32, Option<i32>)>,
    variant: PillVariant,
    fixed_color: &str,
    content_margin: i32,
    content_spacing: i32,
    tooltip: Option<&str>,
    on_click: Rc<dyn Fn()>,
) -> StyledRect {
    // Owned so the `sync` closure (Rc<dyn Fn()> = 'static) can capture it.
    let fixed_color = fixed_color.to_string();
    let rect = StyledRect::new(if matches!(variant, PillVariant::Primary) {
        "primary"
    } else {
        "common"
    });
    rect.set_radius(styling_radius(radius_delta));
    rect.overlay.set_size_request(size.0, size.1);
    if let Some(tooltip) = tooltip {
        rect.overlay.set_tooltip_text(Some(tooltip));
    }

    let icon_color = Rc::new(RefCell::new(if fixed_color.is_empty() {
        item_color(if matches!(variant, PillVariant::Primary) {
            "primary"
        } else {
            "common"
        })
    } else {
        fixed_color.to_string()
    }));
    let content = Box::new(Orientation::Horizontal, content_spacing);
    content.set_margin_start(content_margin);
    content.set_margin_end(content_margin);
    content.set_halign(gtk4::Align::Center);
    if let Some((glyph, icon_px)) = glyph {
        let area = phosphor_icon(glyph, icon_px, 0, 0, Rc::clone(&icon_color));
        // Icon areas size to their glyph: use the pixel size as content box.
        area.set_content_width(icon_px.ceil() as i32 + 4);
        area.set_content_height(icon_px.ceil() as i32 + 4);
        area.set_valign(gtk4::Align::Center);
        content.append(&area);
    }
    let label_widget = if let Some((text, px, weight)) = label {
        let color = if fixed_color.is_empty() {
            item_color(if matches!(variant, PillVariant::Primary) {
                "primary"
            } else {
                "common"
            })
        } else {
            fixed_color.to_string()
        };
        let widget = markup_label(text, px, weight, &color);
        widget.set_valign(gtk4::Align::Center);
        content.append(&widget);
        Some(widget)
    } else {
        None
    };
    rect.set_child(&content);

    let pressed = Rc::new(Cell::new(false));
    {
        let hover = Rc::new(Cell::new(false));
        let rect_c = rect.clone();
        let icon_c = Rc::clone(&icon_color);
        let pressed_c = Rc::clone(&pressed);
        let hover_c = Rc::clone(&hover);
        let label_c = label_widget.clone();
        let label_text = label.map(|(t, _, _)| t.to_string());
        let label_px = label.map(|(_, p, _)| p);
        let label_weight = label.and_then(|(_, _, w)| w);
        let sync: Rc<dyn Fn()> = Rc::new(move || {
            let variant_name = match variant {
                PillVariant::CommonFocus => {
                    if hover_c.get() {
                        "focus"
                    } else {
                        "common"
                    }
                }
                PillVariant::Primary => {
                    if hover_c.get() {
                        "primaryfocus"
                    } else {
                        "primary"
                    }
                }
                PillVariant::Pressable => {
                    if pressed_c.get() {
                        "primary"
                    } else if hover_c.get() {
                        "focus"
                    } else {
                        "common"
                    }
                }
                PillVariant::StaticPrimary => "primary",
            };
            rect_c.set_variant(variant_name);
            rect_c.set_radius(styling_radius(radius_delta));
            if fixed_color.is_empty() {
                let color = item_color(variant_name);
                *icon_c.borrow_mut() = color.clone();
                if let (Some(label), Some(text), Some(px)) =
                    (label_c.as_ref(), label_text.as_deref(), label_px)
                {
                    label.set_markup(&span_markup(text, px, label_weight, &color));
                }
            }
            rect_c.overlay.queue_draw();
        });
        add_motion_hover(&rect, &hover, &sync);
        if matches!(variant, PillVariant::Pressable) {
            let gesture = GestureClick::new();
            let pressed_in = Rc::clone(&pressed);
            let sync_in = Rc::clone(&sync);
            gesture.connect_pressed(move |g, _, _, _| {
                if g.current_button() == gdk::BUTTON_PRIMARY {
                    pressed_in.set(true);
                    sync_in();
                }
            });
            let pressed_out = Rc::clone(&pressed);
            let sync_out = Rc::clone(&sync);
            gesture.connect_released(move |g, _, _, _| {
                if g.current_button() == gdk::BUTTON_PRIMARY {
                    pressed_out.set(false);
                    sync_out();
                    on_click();
                }
            });
            rect.overlay.add_controller(gesture);
        } else {
            let gesture = GestureClick::new();
            gesture.connect_released(move |g, _, _, _| {
                if g.current_button() == gdk::BUTTON_PRIMARY {
                    on_click();
                }
            });
            rect.overlay.add_controller(gesture);
        }
    }
    rect
}

/// Current action id (`root.editActionId` :63).
pub(super) fn current_action_id(ui: &BindsUi) -> String {
    let actions = ui.edit_actions.borrow();
    actions
        .get(ui.current_action_page.get())
        .and_then(|a| a.get("id"))
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string()
}

/// `root.hasModifier` (:294-297).
pub(super) fn has_modifier(ui: &BindsUi, modifier: &str) -> bool {
    let keys = ui.edit_keys.borrow();
    keys.get(ui.current_key_page.get())
        .map(|k| string_vec(k.get("modifiers")).iter().any(|m| m == modifier))
        .unwrap_or(false)
}

/// `root.hasLayout` (:150-155).
pub(super) fn has_layout(ui: &BindsUi, layout: &str) -> bool {
    let actions = ui.edit_actions.borrow();
    actions
        .get(ui.current_action_page.get())
        .map(|a| string_vec(a.get("layouts")).iter().any(|l| l == layout))
        .unwrap_or(false)
}

/// `root.getActionLabel` (:141-147) — first option match, else "".
pub(super) fn action_label_for(options: &[(&str, &str, &str)], action_id: &str) -> String {
    options
        .iter()
        .find(|(id, _, _)| *id == action_id)
        .map(|(_, label, _)| label.to_string())
        .unwrap_or_default()
}

/// In-place key text update (`updateCurrentKey` :79-95 + the key input's
/// `onTextChanged` :1354-1362): replaces the current page's key while keeping
/// its modifiers, then refreshes the preview label (no structural rebuild, so
/// typing never loses focus).
/// Updates the key binding under edit. Returns `false` when the state cell
/// was temporarily borrowed by a re-entrant signal path so the caller can
/// defer to the next idle tick instead of panicking (zero `BorrowMutError`).
pub(super) fn update_current_key(ui: &Rc<BindsUi>, key: &str) -> bool {
    let page = ui.current_key_page.get();
    {
        let Ok(mut keys) = ui.edit_keys.try_borrow_mut() else {
            return false;
        };
        if let Some(key_obj) = keys.get_mut(page) {
            let modifiers = key_obj
                .get("modifiers")
                .cloned()
                .unwrap_or_else(|| json!([]));
            if let Some(obj) = key_obj.as_object_mut() {
                obj.insert("modifiers".to_string(), modifiers);
                obj.insert("key".to_string(), json!(key));
            }
        }
    }
    if let Ok(keys) = ui.edit_keys.try_borrow() {
        let preview = preview_keys_text(&keys);
        if let Ok(label) = ui.preview_label.try_borrow()
            && let Some(label) = label.as_ref()
        {
            label.set_text(&preview);
        }
    }
    true
}
