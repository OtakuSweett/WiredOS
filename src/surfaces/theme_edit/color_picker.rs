//! (307 lines): inline colour picker shown by `ThemePanel` as a slide-in
//! overlay. Header (back + title), custom HEX row (swatch + `#` + validated
//! entry + native colour dialog button), separator and a 4-column scrollable
//! palette grid. Emits `colorSelected(color)` (stays open) and `closed`.
//!
//! Deviations: the Qt `ColorDialog` maps to the native GTK
//! `ColorChooserDialog` (accepted user-initiated dialog precedent); the
//! `GridView` maps to a homogeneous 4-column `Grid` inside a `ScrolledWindow`.

use crate::components::StyledRect;
use crate::shell::icons;
use crate::surfaces::theme_common;
use gtk4::gdk;
use gtk4::glib;
use gtk4::prelude::*;
use gtk4::{Box, DrawingArea, Entry, EventControllerKey, Grid, Label, Orientation, ScrolledWindow};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

struct ColorCell {
    name: String,
    rect: StyledRect,
    label: Label,
    hovered: Cell<bool>,
}

pub struct ColorPickerView {
    pub root: Box,
    current: Rc<RefCell<String>>,
    syncing: Rc<Cell<bool>>,
    hex_entry: Entry,
    hex_swatch: Rc<DrawingArea>,
    title_label: Label,
    cells: Rc<RefCell<Vec<Rc<ColorCell>>>>,
}

impl ColorPickerView {
    /// the picker open so the user can continue selecting), `on_closed` fires
    /// from the back button and the Escape key.
    #[allow(clippy::too_many_lines)]
    pub fn new(
        dialog_title: &str,
        on_color_selected: &Rc<dyn Fn(String)>,
        on_closed: &Rc<dyn Fn()>,
    ) -> Rc<Self> {
        let current: Rc<RefCell<String>> = Rc::new(RefCell::new(String::new()));
        let syncing = Rc::new(Cell::new(false));

        let root = Box::new(Orientation::Vertical, 8);
        root.set_hexpand(true);
        root.set_vexpand(true);

        let header = Box::new(Orientation::Horizontal, 8);
        let back = StyledRect::new("common");
        back.set_radius(crate::theme::styling_radius(-2));
        back.set_enable_shadow(true);
        back.overlay.set_size_request(36, 36);
        let back_icon = Label::new(None);
        back_icon.add_css_class("phosphor-icon");
        back_icon.add_css_class("tp-back-icon");
        back_icon.set_markup(&format!(
            "<span foreground=\"{}\">{}</span>",
            back.item_color(),
            icons::ARROW_LEFT
        ));
        back.set_child(&back_icon);
        {
            let motion = gtk4::EventControllerMotion::new();
            let back2 = back.clone();
            motion.connect_enter(move |_, _, _| {
                back2.set_variant("focus");
                update_back_icon(&back2);
            });
            let back3 = back.clone();
            motion.connect_leave(move |_| {
                back3.set_variant("common");
                update_back_icon(&back3);
            });
            back.overlay.add_controller(motion);
            let gesture = gtk4::GestureClick::new();
            let on_closed = Rc::clone(on_closed);
            gesture.connect_released(move |g, _, _, _| {
                if g.current_button() == gdk::BUTTON_PRIMARY {
                    on_closed();
                }
            });
            back.overlay.add_controller(gesture);
            back.overlay.set_cursor_from_name(Some("pointer"));
        }
        header.append(&back.overlay);

        let title_label = Label::new(Some(dialog_title));
        title_label.add_css_class("tp-title-lg");
        title_label.set_halign(gtk4::Align::Start);
        title_label.set_hexpand(true);
        header.append(&title_label);
        root.append(&header);

        let hex_rect = StyledRect::new("common");
        hex_rect.set_radius(crate::theme::styling_radius(-2));
        hex_rect.overlay.set_size_request(-1, 48);
        let hex_row = Box::new(Orientation::Horizontal, 8);
        hex_row.set_margin_start(10);
        hex_row.set_margin_end(10);
        hex_row.set_margin_top(10);
        hex_row.set_margin_bottom(10);

        let swatch = theme_common::color_swatch_dyn(
            28.0,
            crate::theme::styling_radius(-4),
            Rc::new({
                let current = Rc::clone(&current);
                move || current.borrow().clone()
            }),
            1.0,
            "outline",
        );
        swatch.set_valign(gtk4::Align::Center);
        hex_row.append(&swatch);
        let swatch_queue = Rc::new(swatch);

        let hash = Label::new(Some("#"));
        hash.add_css_class("tp-mono");
        hash.set_opacity(0.6);
        hash.set_valign(gtk4::Align::Center);
        hex_row.append(&hash);

        let hex_entry = Entry::new();
        hex_entry.add_css_class("tp-mono");
        hex_entry.add_css_class("tp-input");
        hex_entry.set_max_length(8);
        hex_entry.set_hexpand(true);
        hex_entry.set_valign(gtk4::Align::Center);
        gtk4::prelude::EditableExt::set_alignment(&hex_entry, 0.5);
        hex_entry.set_has_frame(false);
        {
            // Validator `[0-9A-Fa-f]{0,8}` + `onTextEdited` emit on 6/8 chars
            let syncing = Rc::clone(&syncing);
            let current_a = Rc::clone(&current);
            let on_color_selected_a = Rc::clone(on_color_selected);
            hex_entry.connect_changed(move |entry| {
                if syncing.get() {
                    return;
                }
                let text = entry.text().to_string();
                let filtered: String = text.chars().filter(char::is_ascii_hexdigit).collect();
                if filtered != text {
                    syncing.set(true);
                    entry.set_text(&filtered);
                    syncing.set(false);
                    return;
                }
                if filtered.len() == 6 || filtered.len() == 8 {
                    on_color_selected_a(format!("#{}", filtered.to_uppercase()));
                    *current_a.borrow_mut() = format!("#{}", filtered.to_uppercase());
                }
            });
            // when >= 6 chars, then drop focus.
            let on_color_selected2 = Rc::clone(on_color_selected);
            let current2 = Rc::clone(&current);
            hex_entry.connect_activate(move |entry| {
                let text = entry.text().to_string();
                if text.len() >= 6 {
                    let upper = format!("#{}", text.to_uppercase());
                    on_color_selected2(upper.clone());
                    *current2.borrow_mut() = upper;
                }
                // `focus = false` — drop focus via the root window.
                if let Some(root) = entry.root() {
                    root.set_focus(None::<&Entry>);
                }
            });
        }
        hex_row.append(&hex_entry);

        let custom = Label::new(Some(&crate::shell::i18n::t("color_picker.custom")));
        // `.tp-faint` is the shared `fontSize(-1)`/`over_background` class
        // (`wifi_action_font_size = fontSize - 1`); `tp-caption` is `fontSize(-2)`.
        custom.add_css_class("tp-faint");
        custom.set_opacity(0.5);
        custom.set_valign(gtk4::Align::Center);
        hex_row.append(&custom);

        // Native colour dialog button (`ColorDialog` counterpart).
        let picker = StyledRect::new("common");
        picker.set_radius(crate::theme::styling_radius(-3));
        picker.set_enable_shadow(true);
        picker.overlay.set_size_request(32, 32);
        let picker_icon = Label::new(None);
        picker_icon.add_css_class("phosphor-icon");
        picker_icon.add_css_class("tp-picker-icon");
        picker_icon.set_markup(&format!(
            "<span foreground=\"{}\">{}</span>",
            picker.item_color(),
            icons::PICKER
        ));
        picker.set_child(&picker_icon);
        picker
            .overlay
            .set_tooltip_text(Some(&crate::shell::i18n::t("color_picker.picker")));
        {
            let motion = gtk4::EventControllerMotion::new();
            let p2 = picker.clone();
            motion.connect_enter(move |_, _, _| {
                p2.set_variant("focus");
                update_picker_icon(&p2);
            });
            let p3 = picker.clone();
            motion.connect_leave(move |_| {
                p3.set_variant("common");
                update_picker_icon(&p3);
            });
            picker.overlay.add_controller(motion);
            let gesture = gtk4::GestureClick::new();
            let current = Rc::clone(&current);
            let on_color_selected = Rc::clone(on_color_selected);
            gesture.connect_released(move |g, _, _, _| {
                if g.current_button() != gdk::BUTTON_PRIMARY {
                    return;
                }
                present_color_dialog(&current.borrow(), &on_color_selected);
            });
            picker.overlay.add_controller(gesture);
            picker.overlay.set_cursor_from_name(Some("pointer"));
        }
        hex_row.append(&picker.overlay);

        hex_rect.set_child(&hex_row);
        root.append(&hex_rect.overlay);

        let sep = Box::new(Orientation::Horizontal, 0);
        sep.add_css_class("cp-sep");
        sep.set_size_request(-1, 1);
        root.append(&sep);

        // cellHeight 44, vertical scroll as needed ──
        let scroller = ScrolledWindow::new();
        scroller.set_policy(gtk4::PolicyType::Never, gtk4::PolicyType::Automatic);
        scroller.set_hexpand(true);
        scroller.set_vexpand(true);
        let grid = Grid::new();
        grid.set_column_homogeneous(true);
        let cells: Rc<RefCell<Vec<Rc<ColorCell>>>> = Rc::new(RefCell::new(Vec::new()));
        for (index, name) in theme_common::available_color_names().iter().enumerate() {
            let cell = build_cell(name, &current, on_color_selected);
            grid.attach(
                &cell.rect.overlay,
                i32::try_from(index % 4).unwrap_or(0),
                i32::try_from(index / 4).unwrap_or(0),
                1,
                1,
            );
            cells.borrow_mut().push(cell);
        }
        scroller.set_child(Some(&grid));
        root.append(&scroller);

        {
            let keys = EventControllerKey::new();
            let on_closed = Rc::clone(on_closed);
            keys.connect_key_pressed(move |_, keyval, _, _| {
                if keyval == gdk::Key::Escape {
                    on_closed();
                    return glib::Propagation::Stop;
                }
                glib::Propagation::Proceed
            });
            root.add_controller(keys);
        }

        Rc::new(Self {
            root,
            current,
            syncing,
            hex_entry,
            hex_swatch: swatch_queue,
            title_label,
            cells,
        })
    }

    /// Updates the current colour: swatch repaints, HEX entry syncs only when
    /// refreshes.
    pub fn set_current_color(&self, color: &str) {
        *self.current.borrow_mut() = color.to_string();
        if !self.hex_entry.is_focus() {
            self.syncing.set(true);
            self.hex_entry.set_text(&theme_common::current_hex(color));
            self.syncing.set(false);
        }
        self.hex_swatch.queue_draw();
        self.refresh_cells();
    }

    pub fn set_dialog_title(&self, title: &str) {
        self.title_label.set_text(title);
    }

    fn refresh_cells(&self) {
        let current = self.current.borrow().clone();
        for cell in self.cells.borrow().iter() {
            let selected = cell.name == current;
            let variant = if selected {
                "primary"
            } else if cell.hovered.get() {
                "focus"
            } else {
                "common"
            };
            cell.rect.set_variant(variant);
            let item = cell.rect.item_color();
            cell.label.set_markup(&format!(
                "<span foreground=\"{item}\">{}</span>",
                glib::markup_escape_text(&cell.name)
            ));
        }
    }
}

fn build_cell(
    name: &str,
    current: &Rc<RefCell<String>>,
    on_color_selected: &Rc<dyn Fn(String)>,
) -> Rc<ColorCell> {
    // Cell wrapper: `Item { width: cellWidth; height: 44 }` with the rect
    // inset by 2 px margins.
    let wrapper = Box::new(Orientation::Horizontal, 0);
    wrapper.set_size_request(-1, 44);

    let rect = StyledRect::new("common");
    rect.set_radius(crate::theme::styling_radius(-2));
    rect.set_enable_shadow(true);
    rect.overlay.set_hexpand(true);
    rect.overlay.set_vexpand(true);
    // `anchors.margins: 2` inside the `cellWidth × 44` cell item.
    rect.overlay.set_margin_start(2);
    rect.overlay.set_margin_end(2);
    rect.overlay.set_margin_top(2);
    rect.overlay.set_margin_bottom(2);

    let row = Box::new(Orientation::Horizontal, 6);
    row.set_margin_start(6);
    row.set_margin_end(6);
    row.set_margin_top(6);
    row.set_margin_bottom(6);
    let swatch = theme_common::color_swatch(20.0, 10.0, name, 1.0, "outline");
    swatch.set_valign(gtk4::Align::Center);
    row.append(&swatch);
    let label = Label::new(None);
    label.add_css_class("tp-cell-label");
    label.set_halign(gtk4::Align::Start);
    label.set_ellipsize(gtk4::pango::EllipsizeMode::End);
    label.set_hexpand(true);
    let item = rect.item_color();
    label.set_markup(&format!(
        "<span foreground=\"{item}\">{}</span>",
        glib::markup_escape_text(name)
    ));
    row.append(&label);
    rect.set_child(&row);

    let cell = Rc::new(ColorCell {
        name: name.to_string(),
        rect: rect.clone(),
        label: label.clone(),
        hovered: Cell::new(false),
    });

    {
        let motion = gtk4::EventControllerMotion::new();
        let cell2 = Rc::clone(&cell);
        let current_enter = Rc::clone(current);
        motion.connect_enter(move |_, _, _| {
            cell2.hovered.set(true);
            refresh_cell(&cell2, &current_enter);
        });
        let cell3 = Rc::clone(&cell);
        let current_leave = Rc::clone(current);
        motion.connect_leave(move |_| {
            cell3.hovered.set(false);
            refresh_cell(&cell3, &current_leave);
        });
        rect.overlay.add_controller(motion);
    }

    {
        let gesture = gtk4::GestureClick::new();
        let name = name.to_string();
        // Own the `Rc` so the gesture callback (which must be `'static`)
        // does not borrow the parameter reference.
        let on_color_selected = Rc::clone(on_color_selected);
        gesture.connect_released(move |g, _, _, _| {
            if g.current_button() == gdk::BUTTON_PRIMARY {
                on_color_selected(name.clone());
            }
        });
        rect.overlay.add_controller(gesture);
        rect.overlay.set_cursor_from_name(Some("pointer"));
    }

    wrapper.append(&rect.overlay);
    cell
}

/// `gdk::RGBA` component (0.0–1.0) → hex byte. The clamp bounds the result
/// to 0–255, so the cast cannot truncate or flip sign.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn rgba_component_to_byte(v: f32) -> u8 {
    (v.clamp(0.0, 1.0) * 255.0).round() as u8
}

/// GTK's `ColorChooserDialog`. The whole `GtkColorChooser*` family is
/// deprecated since GTK 4.10 with no drop-in modal replacement, so the
/// deprecation is intentionally allowed here (documented deviation).
#[allow(deprecated)]
fn present_color_dialog(current_hex: &str, on_color_selected: &Rc<dyn Fn(String)>) {
    let (r, g, b) = crate::theme::parse_hex_rgb(&theme_common::resolve_color(current_hex));
    let dialog = gtk4::ColorChooserDialog::new(
        Some(&crate::shell::i18n::t("color_picker.picker")),
        Option::<&gtk4::Window>::None,
    );
    dialog.set_rgba(&gdk::RGBA::new(
        theme_common::f32_from_unit(r),
        theme_common::f32_from_unit(g),
        theme_common::f32_from_unit(b),
        1.0,
    ));
    let on_color_selected = Rc::clone(on_color_selected);
    dialog.connect_response(move |dialog, response| {
        if response == gtk4::ResponseType::Accept {
            let rgba = dialog.rgba();
            let hex = format!(
                "#{:02X}{:02X}{:02X}",
                rgba_component_to_byte(rgba.red()),
                rgba_component_to_byte(rgba.green()),
                rgba_component_to_byte(rgba.blue())
            );
            on_color_selected(hex);
        }
        dialog.destroy();
    });
    dialog.present();
}

fn refresh_cell(cell: &ColorCell, current: &RefCell<String>) {
    let selected = cell.name == *current.borrow();
    let variant = if selected {
        "primary"
    } else if cell.hovered.get() {
        "focus"
    } else {
        "common"
    };
    cell.rect.set_variant(variant);
    let item = cell.rect.item_color();
    cell.label.set_markup(&format!(
        "<span foreground=\"{item}\">{}</span>",
        glib::markup_escape_text(&cell.name)
    ));
}

fn update_back_icon(rect: &StyledRect) {
    if let Some(child) = rect.overlay.first_child()
        && let Some(label) = child.downcast_ref::<Label>()
    {
        label.set_markup(&format!(
            "<span foreground=\"{}\">{}</span>",
            rect.item_color(),
            icons::ARROW_LEFT
        ));
    }
}

fn update_picker_icon(rect: &StyledRect) {
    if let Some(child) = rect.overlay.first_child()
        && let Some(label) = child.downcast_ref::<Label>()
    {
        label.set_markup(&format!(
            "<span foreground=\"{}\">{}</span>",
            rect.item_color(),
            icons::PICKER
        ));
    }
}

#[cfg(test)]
#[path = "../../../test/surfaces/theme_edit/color_picker/tests.rs"]
mod tests;
