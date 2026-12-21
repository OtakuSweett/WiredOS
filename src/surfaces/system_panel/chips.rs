//! Chips compartidos (selectores de unidad weather + language).

use super::*;

// ── Chips (weather unit + language selectors) ──

pub(super) struct ChipState {
    pub(super) rect: StyledRect,
    label: Label,
    value: String,
    text: String,
    hovered: Rc<Cell<bool>>,
}

/// `width: label.implicitWidth + 24` ≡ centered label + 12px margins;
/// h36, `radius(-2)`, `fontSize(0)`, bold when selected.
pub(super) fn chip_widget(value: &str, text: &str) -> ChipState {
    let rect = StyledRect::new("common");
    rect.set_radius(styling_radius(-2));
    rect.overlay.set_size_request(-1, 36);
    rect.overlay.set_cursor_from_name(Some("pointer"));
    let label = text_label(text, &ui_font(), font_size(0), None, &rect.item_color());
    label.set_halign(gtk4::Align::Center);
    label.set_valign(gtk4::Align::Center);
    label.set_margin_start(12);
    label.set_margin_end(12);
    rect.set_child(&label);
    ChipState {
        rect,
        label,
        value: value.to_string(),
        text: text.to_string(),
        hovered: Rc::new(Cell::new(false)),
    }
}

/// Shared sync: selected→primary (bold) / hovered→focus / else common, then
pub(super) fn chip_sync(
    chips: &Rc<RefCell<Vec<ChipState>>>,
    is_selected: Rc<dyn Fn(&str) -> bool>,
) -> Rc<dyn Fn()> {
    let chips2 = Rc::clone(chips);
    Rc::new(move || {
        for chip in chips2.borrow().iter() {
            let selected = is_selected(&chip.value);
            let variant = if selected {
                "primary"
            } else if chip.hovered.get() {
                "focus"
            } else {
                "common"
            };
            chip.rect.set_variant(variant);
            chip.rect.set_radius(styling_radius(-2));
            chip.label.set_markup(&markup(
                &chip.text,
                &ui_font(),
                font_size(0),
                if selected { Some(700) } else { None },
                &chip.rect.item_color(),
            ));
        }
    })
}

pub(super) fn attach_chip(chip: &ChipState, sync: &Rc<dyn Fn()>, on_click: Rc<dyn Fn()>) {
    let sync_hover = Rc::clone(sync);
    let hovered = Rc::clone(&chip.hovered);
    add_motion_hover(&chip.rect, &hovered, &sync_hover);
    let gesture = gtk4::GestureClick::new();
    gesture.connect_released(move |g, _, _, _| {
        if g.current_button() == gdk::BUTTON_PRIMARY {
            on_click();
        }
    });
    chip.rect.overlay.add_controller(gesture);
}
