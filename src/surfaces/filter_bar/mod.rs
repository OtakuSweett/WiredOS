//! Horizontal strip of filter chips (Images / GIF / Videos + one chip per
//!
//! Structural map:
//! - `FocusScope` root → focusable `Box` + `EventControllerKey` (capture phase
//!   so Tab does not also trigger GTK's built-in focus navigation).
//! - `Flickable` (h32, horizontal, clip) → `ScrolledWindow`
//!   (`Automatic`/`Never`, native scrollbar hidden via `.fb-scroll` CSS).
//! - `Row` spacing 4 → horizontal `Box` spacing 4.
//! - chip delegate `StyledRect` (dynamic variant, width
//!   `text+24+(active?icon+4:0)`, h32, radius `active?radius(0)/2:radius(0)`,
//!   inner margins 8 with centered row, Phosphor `Icons.accept` 16px revealed
//!   only when active, label via i18n `wallpapers.filter_images` /
//!   `wallpapers.filter_videos` or the raw label) → `StyledRect` + overlay box
//! - custom `ScrollBar` (4px, track `Colors.surface`, thumb
//!   `Styling.srItem("overprimary")`, radius `Styling.radius(0)`, visible when
//!   `contentWidth > width`, drag → `contentX = position * contentWidth`) →
//! - `Keys.onPressed` (lines 58-111): Tab/Shift+Tab emit `tabPressed` /
//!   `shiftTabPressed`; Left/Right move `focusedFilterIndex` (+ `ensureVisible`);
//!   Return/Enter/Space toggle the focused chip; Escape emits
//!   `escapePressedOnFilters`.
//! - `focusFilters()` public entry → `FilterBar::focus_filters`.
//!
//! Documented deviations (shell-wide conventions):
//! - reactive `Connections` on `GlobalStates.wallpaperManager`
//!   (`subfolderFilters` / `wallpaperDir`, lines 199-216) → explicit async scan
//!   on construction + public `refresh_subfolders()`. Subfolders come from the
//!   daemon RPC `wallpaper.scan` (`{path}` → `{wallpapers, subfolders}`),
//!   manager that publishes `subfolderFilters`).
//! - `activeFilters` public property + two-way binding → shared
//!   `Rc<RefCell<Vec<String>>>` owned by the parent; the parent calls
//!   `refresh_chip_states()` after mutating it.
//! - smooth scroll animation (`NumberAnimation` `OutQuart` `animDuration/2`),
//!   icon opacity/width reveal and the width/color `Behavior`s → instant.
// is not consumed by any surface yet, so unused items are expected until then.
use crate::components::StyledRect;
use crate::surfaces::network::wifi;
use crate::surfaces::{text_common, theme_common};
use gtk4::gdk;
use gtk4::glib;
use gtk4::prelude::*;
use gtk4::{
    Box, DrawingArea, EventControllerKey, EventControllerMotion, GestureClick, GestureDrag, Label,
    Orientation, ScrolledWindow,
};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

mod css;
use css::ensure_filter_bar_css;

// ── Pure logic (unit-tested) ──

fn chip_variant(active: bool, has_focus: bool, hovered: bool) -> &'static str {
    if active && (has_focus || hovered) {
        "primaryfocus"
    } else if active {
        "primary"
    } else if has_focus || hovered {
        "focus"
    } else {
        "common"
    }
}

fn chip_width(text_width: f64, icon_width: f64, active: bool) -> f64 {
    text_width + 24.0 + if active { icon_width + 4.0 } else { 0.0 }
}

/// the item is already fully inside the viewport.
fn ensure_visible_target(
    item_x: f64,
    item_width: f64,
    content_x: f64,
    viewport_width: f64,
) -> Option<f64> {
    if item_x < content_x {
        Some(item_x)
    } else if item_x + item_width > content_x + viewport_width {
        Some(item_x + item_width - viewport_width)
    } else {
        None
    }
}

fn subfolder_filter_type(name: &str) -> String {
    format!("subfolder_{name}")
}

/// the filter was added (`false` when it was removed).
fn toggle_membership(active: &mut Vec<String>, ftype: &str) -> bool {
    if let Some(index) = active.iter().position(|t| t == ftype) {
        active.remove(index);
        false
    } else {
        active.push(ftype.to_owned());
        true
    }
}

/// (GIF and subfolder chips show their literal label).
fn chip_display_text(ftype: &str, label: &str) -> String {
    match ftype {
        "image" => crate::shell::i18n::t("wallpapers.filter_images"),
        "video" => crate::shell::i18n::t("wallpapers.filter_videos"),
        _ => label.to_owned(),
    }
}

// ── Font helpers (`Config.theme.font` / `Config.theme.fontSize`) ──

/// `Config.theme.font` — sanitized family (CSS/markup-safe characters only,
/// same filter the dashboard uses for its CSS blocks).
fn ui_font() -> String {
    text_common::sanitize_family(&crate::shell::config::WiredConfig::qml_theme_string(
        "font",
        "Roboto Condensed",
    ))
}

/// `Config.theme.fontSize` (floor 8) — compartido vía [`text_common`].
fn font_size() -> i32 {
    text_common::font_size(0)
}

/// `<span font_desc='Family Npx' foreground='color'>` — mismo shape que el
/// panel de tema (sin peso), compartido vía [`text_common::markup`].
fn markup_span(text: &str, family: &str, px: i32, color: &str) -> String {
    text_common::markup(text, family, px, None, color)
}

/// Width of `text` rendered with `family`/`px` through the widget's own pango
/// context (same font-matching path as the rendered label), in px.
fn pango_text_width(widget: &impl IsA<gtk4::Widget>, family: &str, px: i32, text: &str) -> f64 {
    let context = widget.pango_context();
    let description = gtk4::pango::FontDescription::from_string(&format!("{family} {px}px"));
    let layout = gtk4::pango::Layout::new(&context);
    layout.set_font_description(Some(&description));
    layout.set_text(text);
    f64::from(layout.width()) / f64::from(gtk4::pango::SCALE)
}

// ── Chip model ──

struct Chip {
    /// Raw model label (`filterModel.label`).
    label: String,
    ftype: String,
    index: Cell<i32>,
    /// Last computed chip width (px), used by `ensureVisible` (`item.x`).
    width_px: Cell<f64>,
    hovered: Cell<bool>,
    rect: StyledRect,
    row: Box,
    icon_label: Label,
    text_label: Label,
}

/// four signals and shares the `activeFilters` vector.
pub struct FilterBarArgs {
    pub active_filters: Rc<RefCell<Vec<String>>>,
    /// `signal filterToggled(string filterType)` (line 21).
    pub on_filter_toggled: Rc<dyn Fn(String)>,
    /// `signal escapePressedOnFilters` (line 22).
    pub on_escape: Rc<dyn Fn()>,
    /// `signal shiftTabPressed` (line 23).
    pub on_shift_tab: Rc<dyn Fn()>,
    /// `signal tabPressed` (line 24).
    pub on_tab: Rc<dyn Fn()>,
}

struct FilterBarState {
    chips: RefCell<Vec<Rc<Chip>>>,
    chips_box: Box,
    scroller: ScrolledWindow,
    /// Set by `FilterBar::new` once the custom scrollbar exists; read by the
    /// subfolder rebuild to re-evaluate `contentWidth > width`.
    scrollbar: RefCell<Option<DrawingArea>>,
    active_filters: Rc<RefCell<Vec<String>>>,
    focused_index: Cell<i32>,
    last_focused_index: Cell<i32>,
    keyboard_navigation_active: Cell<bool>,
    on_filter_toggled: Rc<dyn Fn(String)>,
    on_escape: Rc<dyn Fn()>,
    on_shift_tab: Rc<dyn Fn()>,
    on_tab: Rc<dyn Fn()>,
}

/// dynamic variant, inner margins 8, centered row (icon + label), hover and
/// click controllers.
fn build_chip(state: &Rc<FilterBarState>, label: &str, ftype: &str) -> Rc<Chip> {
    let rect = StyledRect::new("common");
    rect.overlay.set_size_request(-1, 32);
    rect.overlay.set_valign(gtk4::Align::Center);
    rect.overlay.set_cursor_from_name(Some("pointer"));

    // `Item { anchors.fill; anchors.margins: 8 }` + centered `Row`
    let row = Box::new(Orientation::Horizontal, 0);
    row.set_margin_start(8);
    row.set_margin_end(8);
    row.set_margin_top(8);
    row.set_margin_bottom(8);
    row.set_halign(gtk4::Align::Center);
    row.set_valign(gtk4::Align::Center);

    // `Icons.accept` 16px Phosphor, visible only when active
    let icon_label = Label::new(None);
    icon_label.set_visible(false);

    let text_label = Label::new(None);
    row.append(&icon_label);
    row.append(&text_label);
    rect.set_child(&row);

    let chip = Rc::new(Chip {
        label: label.to_owned(),
        ftype: ftype.to_owned(),
        index: Cell::new(-1),
        width_px: Cell::new(0.0),
        hovered: Cell::new(false),
        rect,
        row,
        icon_label,
        text_label,
    });

    {
        let motion = EventControllerMotion::new();
        let chip_enter = Rc::clone(&chip);
        let state_enter = Rc::clone(state);
        motion.connect_enter(move |_, _, _| {
            chip_enter.hovered.set(true);
            refresh_chip(&chip_enter, &state_enter);
        });
        let chip_leave = Rc::clone(&chip);
        let state_leave = Rc::clone(state);
        motion.connect_leave(move |_| {
            chip_leave.hovered.set(false);
            refresh_chip(&chip_leave, &state_leave);
        });
        chip.rect.overlay.add_controller(motion);
    }

    // resets first, then the filter toggles.
    {
        let gesture = GestureClick::new();
        let chip_click = Rc::clone(&chip);
        let state_click = Rc::clone(state);
        gesture.connect_released(move |g, _, _, _| {
            if g.current_button() != gdk::BUTTON_PRIMARY {
                return;
            }
            state_click.keyboard_navigation_active.set(false);
            state_click.focused_index.set(-1);
            toggle_filter(&state_click, &chip_click.ftype);
        });
        chip.rect.overlay.add_controller(gesture);
    }

    chip
}

/// Recomputes variant/radius/width/icon/label colour from the chip state
fn refresh_chip(chip: &Rc<Chip>, state: &FilterBarState) {
    let active = state.active_filters.borrow().contains(&chip.ftype);
    let has_focus =
        state.keyboard_navigation_active.get() && state.focused_index.get() == chip.index.get();

    // reset the radius from the variant config, so the explicit radius is
    let variant = chip_variant(active, has_focus, chip.hovered.get());
    chip.rect.set_variant(variant);
    let radius = crate::theme::styling_radius(0);
    chip.rect
        .set_radius(if active { radius / 2.0 } else { radius });

    // Label text colour follows the variant's `item` colour
    let item = chip.rect.item_color();
    let font = ui_font();
    let px = font_size();
    let display = chip_display_text(&chip.ftype, &chip.label);
    chip.text_label
        .set_markup(&markup_span(&display, &font, px, &item));

    chip.icon_label.set_visible(active);
    if active {
        chip.icon_label.set_markup(&markup_span(
            crate::shell::icons::ACCEPT,
            crate::shell::icons::FONT,
            16,
            &item,
        ));
    }
    chip.row.set_spacing(if active { 4 } else { 0 });

    let text_width = pango_text_width(&chip.text_label, &font, px, &display);
    let icon_width = if active {
        pango_text_width(
            &chip.icon_label,
            crate::shell::icons::FONT,
            16,
            crate::shell::icons::ACCEPT,
        )
    } else {
        0.0
    };
    let width = chip_width(text_width, icon_width, active);
    chip.width_px.set(width);
    // Bounded UI width (chips stay far below `i32::MAX`): rounding is safe.
    #[allow(clippy::cast_possible_truncation)]
    let width_i32 = width.round() as i32;
    chip.rect.overlay.set_size_request(width_i32, 32);
}

fn refresh_all_chips(state: &FilterBarState) {
    let chips = state.chips.borrow();
    for chip in chips.iter() {
        refresh_chip(chip, state);
    }
    // goes on the inner `chips_box` (the scrollable content), NOT on the
    // `ScrolledWindow`: putting it on the scroller raised its minimum to the full
    // content width and blocked horizontal scrolling (the viewport could never be
    // narrower than the content). With the min on `chips_box`, `propagate-natural-
    // width` reports the content width as the natural size for the parent's
    // `min(implicit, parent.width)` clamp, while the scroller stays scrollable.
    let mut total = 0.0;
    for (i, chip) in chips.iter().enumerate() {
        total += chip.width_px.get();
        if i + 1 < chips.len() {
            total += 4.0; // `Row { spacing: 4 }`
        }
    }
    #[allow(clippy::cast_possible_truncation)]
    state.chips_box.set_size_request(total.round() as i32, 32);
}

/// signal, then refresh every chip.
fn toggle_filter(state: &FilterBarState, ftype: &str) {
    toggle_membership(&mut state.active_filters.borrow_mut(), ftype);
    (state.on_filter_toggled)(ftype.to_owned());
    refresh_all_chips(state);
}

fn ensure_visible(state: &FilterBarState, index: usize) {
    let chips = state.chips.borrow();
    let Some(chip) = chips.get(index) else {
        return;
    };
    let mut item_x = 0.0;
    for (i, existing) in chips.iter().enumerate() {
        if i == index {
            break;
        }
        item_x += existing.width_px.get() + 4.0;
    }
    let item_width = chip.width_px.get();
    let adjustment = state.scroller.hadjustment();
    if let Some(target) = ensure_visible_target(
        item_x,
        item_width,
        adjustment.value(),
        adjustment.page_size(),
    ) {
        adjustment.set_value(target);
    }
}

fn update_scrollbar_visibility(state: &FilterBarState, area: &DrawingArea) {
    let adjustment = state.scroller.hadjustment();
    let visible = adjustment.upper() > adjustment.page_size();
    area.set_visible(visible);
    area.queue_draw();
}

/// Qt centres the thumb under the pointer on press.
fn apply_scrollbar_drag(state: &FilterBarState, area: &DrawingArea, x: f64) {
    let adjustment = state.scroller.hadjustment();
    let upper = adjustment.upper();
    let page = adjustment.page_size();
    let width = f64::from(area.allocated_width());
    if upper <= 0.0 || page <= 0.0 || width <= 0.0 {
        return;
    }
    let size = page / upper;
    let position = (x / width - size / 2.0).clamp(0.0, 1.0 - size);
    adjustment.set_value(position * upper);
}

/// thumb `Styling.srItem("overprimary")`, both radius `Styling.radius(0)`.
fn build_scrollbar(state: &Rc<FilterBarState>) -> DrawingArea {
    let area = DrawingArea::new();
    area.set_size_request(-1, 4);
    area.set_margin_top(4);
    area.set_visible(false);

    {
        let draw_state = Rc::clone(state);
        area.set_draw_func(move |_, cr, w, h| {
            let adjustment = draw_state.scroller.hadjustment();
            let upper = adjustment.upper();
            let page = adjustment.page_size();
            if upper <= 0.0 || page <= 0.0 || w <= 0 {
                return;
            }
            let radius = crate::theme::styling_radius(0);
            // Track (`Colors.surface`).
            wifi::rounded_rect(cr, 0.0, 0.0, f64::from(w), f64::from(h), radius);
            let (tr, tg, tb) = crate::theme::parse_hex_rgb(&theme_common::resolve_color("surface"));
            cr.set_source_rgb(tr, tg, tb);
            let _ = cr.fill();
            // Thumb (`Styling.srItem("overprimary")`), position/size per
            let position = adjustment.value() / upper;
            let size = page / upper;
            wifi::rounded_rect(
                cr,
                position * f64::from(w),
                0.0,
                size * f64::from(w),
                f64::from(h),
                radius,
            );
            let (sr, sg, sb) = crate::theme::parse_hex_rgb(&theme_common::sr_item("overprimary"));
            cr.set_source_rgb(sr, sg, sb);
            let _ = cr.fill();
        });
    }

    // Drag gesture (`onPressedChanged`/`onPositionChanged`, lines 372-380).
    {
        let drag = GestureDrag::new();
        let drag_begin_state = Rc::clone(state);
        let drag_begin_area = area.clone();
        drag.connect_drag_begin(move |_, x, _| {
            apply_scrollbar_drag(&drag_begin_state, &drag_begin_area, x);
        });
        let drag_state = Rc::clone(state);
        let drag_area = area.clone();
        drag.connect_drag_update(move |_, x, _| {
            apply_scrollbar_drag(&drag_state, &drag_area, x);
        });
        area.add_controller(drag);
    }

    area
}

/// `wallpaper.scan` on the configured wallpaper dir; the response `subfolders`
fn refresh_subfolders(state: &Rc<FilterBarState>) {
    let Some(dir) = crate::surfaces::wallpaper::configured_wallpaper_dir() else {
        rebuild_subfolder_chips(state, Vec::new());
        return;
    };
    let path = dir.to_string_lossy().into_owned();
    let state = Rc::clone(state);
    crate::shell::backend::async_call(
        "wallpaper.scan",
        serde_json::json!({ "path": path }),
        move |res| {
            let subfolders = res
                .ok()
                .and_then(|value| value.get("subfolders").cloned())
                .and_then(|value| serde_json::from_value::<Vec<String>>(value).ok())
                .unwrap_or_default();
            rebuild_subfolder_chips(&state, subfolders);
        },
    );
}

/// from index 3 onwards, then append one chip per subfolder.
fn rebuild_subfolder_chips(state: &Rc<FilterBarState>, subfolders: Vec<String>) {
    {
        let mut chips = state.chips.borrow_mut();
        for chip in chips.drain(3..) {
            state.chips_box.remove(&chip.rect.overlay);
        }
    }
    for name in subfolders {
        let ftype = subfolder_filter_type(&name);
        let chip = build_chip(state, &name, &ftype);
        state.chips.borrow_mut().push(Rc::clone(&chip));
        state.chips_box.append(&chip.rect.overlay);
    }
    for (index, chip) in state.chips.borrow().iter().enumerate() {
        chip.index.set(theme_common::state_index(index));
    }
    refresh_all_chips(state);
    // Content width changed → re-evaluate `contentWidth > width`.
    if let Some(area) = state.scrollbar.borrow().as_ref() {
        update_scrollbar_visibility(state, area);
    }
}

// ── Public component ──

pub struct FilterBar {
    /// Root widget to pack (`FocusScope` equivalent).
    pub root: Box,
    state: Rc<FilterBarState>,
}

impl FilterBar {
    // chips, scrollbar, keyboard controller, focus tracking): splitting it
    #[allow(clippy::too_many_lines)]
    pub fn new(args: FilterBarArgs) -> Self {
        ensure_filter_bar_css();

        let root = Box::new(Orientation::Vertical, 0);
        // `FocusScope` root: focusable so `Keys.onPressed` fires here.
        root.set_can_focus(true);

        // `Flickable { height: 32; contentWidth: filterRow.width; clip }`
        // `implicitWidth: filterRow.width` semantics; the parent's
        // `Math.min(implicitWidth, parent.width)` becomes GTK's
        // min(natural, allocation).
        let scroller = ScrolledWindow::new();
        scroller.set_policy(gtk4::PolicyType::Automatic, gtk4::PolicyType::Never);
        scroller.set_size_request(-1, 32);
        scroller.set_hexpand(false);
        // fills the available width (clamped by the parent), it is NOT centred on
        // the content width — centring made the custom scrollbar (a sibling that
        // fills the root) wider than the viewport.
        scroller.set_propagate_natural_width(true);
        scroller.add_css_class("fb-scroll");

        // `Row { id: filterRow; spacing: 4 }` (line 218-220).
        let chips_box = Box::new(Orientation::Horizontal, 4);
        scroller.set_child(Some(&chips_box));
        root.append(&scroller);

        let state = Rc::new(FilterBarState {
            chips: RefCell::new(Vec::new()),
            chips_box: chips_box.clone(),
            scroller: scroller.clone(),
            scrollbar: RefCell::new(None),
            active_filters: args.active_filters,
            focused_index: Cell::new(-1),
            last_focused_index: Cell::new(0),
            keyboard_navigation_active: Cell::new(false),
            on_filter_toggled: args.on_filter_toggled,
            on_escape: args.on_escape,
            on_shift_tab: args.on_shift_tab,
            on_tab: args.on_tab,
        });

        for (label, ftype) in [("Images", "image"), ("GIF", "gif"), ("Videos", "video")] {
            let chip = build_chip(&state, label, ftype);
            state.chips.borrow_mut().push(Rc::clone(&chip));
            chips_box.append(&chip.rect.overlay);
        }
        for (index, chip) in state.chips.borrow().iter().enumerate() {
            chip.index.set(theme_common::state_index(index));
        }
        refresh_all_chips(&state);

        // height grows 32 → 40 while it is visible (line 44).
        let scrollbar_area = build_scrollbar(&state);
        *state.scrollbar.borrow_mut() = Some(scrollbar_area.clone());
        root.append(&scrollbar_area);

        // Scrollbar visibility + thumb tracking.
        {
            let adjustment = scroller.hadjustment();
            let vis_state = Rc::clone(&state);
            let vis_area = scrollbar_area.clone();
            adjustment.connect_upper_notify(move |_| {
                update_scrollbar_visibility(&vis_state, &vis_area);
            });
            let vis_state2 = Rc::clone(&state);
            let vis_area2 = scrollbar_area.clone();
            adjustment.connect_page_size_notify(move |_| {
                update_scrollbar_visibility(&vis_state2, &vis_area2);
            });
            let paint_area = scrollbar_area.clone();
            adjustment.connect_value_notify(move |_| {
                paint_area.queue_draw();
            });
        }

        // `Keys.onPressed` (lines 58-111). Capture phase: Tab/Shift+Tab are
        // consumed here so GTK does not also run its focus navigation.
        {
            let keys = EventControllerKey::new();
            keys.set_propagation_phase(gtk4::PropagationPhase::Capture);
            let key_state = Rc::clone(&state);
            keys.connect_key_pressed(move |_, keyval, _, modifiers| {
                if keyval == gdk::Key::Tab {
                    key_state.keyboard_navigation_active.set(false);
                    key_state.focused_index.set(-1);
                    if modifiers.contains(gdk::ModifierType::SHIFT_MASK) {
                        (key_state.on_shift_tab)();
                    } else {
                        (key_state.on_tab)();
                    }
                    return glib::Propagation::Stop;
                }
                if !key_state.keyboard_navigation_active.get() {
                    return glib::Propagation::Proceed;
                }
                let count = theme_common::state_index(key_state.chips.borrow().len());
                match keyval {
                    gdk::Key::Left => {
                        let focused = key_state.focused_index.get();
                        if focused > 0 {
                            key_state.focused_index.set(focused - 1);
                            ensure_visible(&key_state, theme_common::list_index(focused - 1));
                            refresh_all_chips(&key_state);
                        }
                        glib::Propagation::Stop
                    }
                    gdk::Key::Right => {
                        let focused = key_state.focused_index.get();
                        if focused < count - 1 {
                            key_state.focused_index.set(focused + 1);
                            ensure_visible(&key_state, theme_common::list_index(focused + 1));
                            refresh_all_chips(&key_state);
                        }
                        glib::Propagation::Stop
                    }
                    gdk::Key::Return | gdk::Key::KP_Enter | gdk::Key::space => {
                        let focused = key_state.focused_index.get();
                        if focused >= 0 && focused < count {
                            let ftype = key_state.chips.borrow()[theme_common::list_index(focused)]
                                .ftype
                                .clone();
                            toggle_filter(&key_state, &ftype);
                        }
                        glib::Propagation::Stop
                    }
                    gdk::Key::Escape => {
                        key_state.keyboard_navigation_active.set(false);
                        key_state.focused_index.set(-1);
                        (key_state.on_escape)();
                        glib::Propagation::Stop
                    }
                    _ => glib::Propagation::Proceed,
                }
            });
            root.add_controller(keys);
        }

        // `onActiveFocusChanged` (lines 47-56): on focus loss, remember the
        // focused index and reset the navigation state.
        {
            let focus_state = Rc::clone(&state);
            let focus_root = root.downgrade();
            root.connect_notify_local(Some("has-focus"), move |_, _| {
                let Some(root) = focus_root.upgrade() else {
                    return;
                };
                if root.has_focus() {
                    return;
                }
                let focused = focus_state.focused_index.get();
                if focused >= 0 {
                    focus_state.last_focused_index.set(focused);
                }
                focus_state.keyboard_navigation_active.set(false);
                focus_state.focused_index.set(-1);
            });
        }

        // `Component.onCompleted: updateFilters()` (line 206) — initial async
        // subfolder scan (reactive `Connections` replacement).
        refresh_subfolders(&state);

        Self { root, state }
    }

    /// restore the last focused chip (or the first), scroll it into view and
    /// grab focus.
    pub fn focus_filters(&self) {
        let state = &self.state;
        state.keyboard_navigation_active.set(true);
        let count = theme_common::state_index(state.chips.borrow().len());
        let last = state.last_focused_index.get();
        let index = if last >= 0 && last < count { last } else { 0 };
        state.focused_index.set(index);
        ensure_visible(state, theme_common::list_index(index));
        refresh_all_chips(state);
        self.root.grab_focus();
    }
}

#[cfg(test)]
#[path = "../../../test/surfaces/filter_bar/tests.rs"]
mod tests;
