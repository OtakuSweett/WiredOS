//! used by the panel (title, unsaved-changes status, back/discard/apply
//! divider.
//!
//! - `currentSection` (`""`, `"general"`, `"shadow"`, `"colors"`) drives
//!   which section is visible and whether the back action appears;
//! - `selectedVariant` (default `"bg"`) drives the colors-section tags and
//!   the embedded `VariantEditor`;
//! - the color picker is a persistent overlay (`colorPickerActive`): while
//!   open it covers the whole panel (titlebar included) and the main content
//!   is hidden; a selection runs the captured callback and updates the
//!
//! Every config write goes through `theme_common` (snapshot + theme.json),
//! mirroring `GlobalStates.markThemeChanged()` + `Config.theme.* = value`.
//! Sliders write live during a drag and update their sibling label in place
//! (no rebuild — the drag gesture must survive); structural changes
//! (section/variant/expand/discard/apply/color pick) rebuild the content.
//!
//! Documented deviations (GTK4/cairo cannot reproduce 1:1):
//! - picker slide/fade animations (`animDuration/2` `OutQuart`) → instant
//!   show/hide (same convention as the `WidgetsTab` animations);
//!   scrollbar styled via `.tp-hscroll`;
//!   loss);
//! - entry font styling is process-init CSS (`.tp-input`) like every other
//!   panel input, while Labels re-read `Config.theme.font`/`fontSize` on
//!   every rebuild.

use super::{color_picker::ColorPickerView, variant_editor};
use crate::components::{StyledRect, StyledSlider, StyledSliderConfig, StyledSliderSnapMode};
use crate::shell::icons;
use crate::surfaces::network::wifi::{ActionButton, ToggleSwitch};
use crate::surfaces::theme_common;
use gtk4::gdk;
use gtk4::prelude::*;
use gtk4::{Box, DrawingArea, Entry, Label, Orientation, ScrolledWindow};
use serde_json::Value;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

// ── Config-backed text helpers (`Config.theme.font` / `Styling.fontSize`) ──

fn ui_font() -> String {
    sanitize_family(&crate::shell::config::WiredConfig::qml_theme_string(
        "font",
        "Roboto Condensed",
    ))
}

fn mono_font() -> String {
    sanitize_family(&crate::shell::config::WiredConfig::qml_theme_string(
        "monoFont",
        "Iosevka Nerd Font Mono",
    ))
}

fn sanitize_family(family: &str) -> String {
    let clean: String = family
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == ' ' || *c == '-')
        .collect();
    let clean = clean.trim();
    if clean.is_empty() {
        "Roboto Condensed".to_string()
    } else {
        clean.to_string()
    }
}

// fuente sanitizada queda local (`ui_font`/`mono_font` arriba).
use crate::surfaces::text_common::{font_size, markup, mono_font_size, text_label};

/// Row label (`Layout.preferredWidth: 80`, `fontSize(0)`, overBackground).
fn row_label(text: &str, width: i32) -> Label {
    let label = text_label(
        text,
        &ui_font(),
        font_size(0),
        None,
        &theme_common::resolve_color("overBackground"),
    );
    label.set_size_request(width, -1);
    label.set_halign(gtk4::Align::Start);
    label
}

/// Section header (`fontSize(-1)`, Medium, overSurfaceVariant, -4 bottom) —
/// con la familia sanitizada local.
fn section_header(text: &str) -> Label {
    crate::surfaces::text_common::section_header_with(text, &ui_font())
}

fn separator() -> DrawingArea {
    let sep = DrawingArea::new();
    sep.set_size_request(-1, 2);
    sep.set_hexpand(true);
    sep.set_draw_func(|_, cr, w, h| {
        let pal = crate::theme::ThemePalette::load();
        let (r, g, b) = crate::theme::parse_hex_rgb(&pal.over_background);
        crate::surfaces::network::wifi::rounded_rect(
            cr,
            0.0,
            0.0,
            f64::from(w),
            f64::from(h),
            crate::theme::styling_radius(0),
        );
        cr.set_source_rgba(r, g, b, 0.1);
        let _ = cr.fill();
    });
    sep
}

/// Themed slider row widget: h20, expand, scroll, snap-always, overprimary
fn theme_slider(
    value: f64,
    step: f64,
    tooltip_formatter: Rc<dyn Fn(f64) -> String>,
) -> StyledSlider {
    let slider = StyledSlider::new(StyledSliderConfig {
        value,
        step_size: step,
        snap_mode: StyledSliderSnapMode::Always,
        tooltip_formatter: Some(tooltip_formatter),
        ..Default::default()
    });
    slider.area.set_size_request(-1, 20);
    slider.area.set_hexpand(true);
    slider
}

struct Ui {
    max_width: i32,
    current_section: RefCell<String>,
    selected_variant: RefCell<String>,
    variant_expanded: Cell<bool>,
    title_label: Label,
    status_label: Label,
    back: Rc<ActionButton>,
    discard: Rc<ActionButton>,
    apply: Rc<ActionButton>,
    content: RefCell<Box>,
    main_box: RefCell<Box>,
    picker_box: RefCell<Option<Box>>,
    picker_view: RefCell<Option<Rc<ColorPickerView>>>,
    picker_callback: RefCell<Option<theme_common::ColorSelected>>,
}

pub fn build_theme_panel(max_content_width: i32) -> Box {
    let root = Box::new(Orientation::Vertical, 0);
    root.set_hexpand(true);
    root.set_vexpand(true);

    let title_label = Label::new(None);
    let status_label = Label::new(None);
    status_label.set_visible(false);

    // The ActionButtons are created before `Ui` exists; their callbacks go
    // through this dispatcher cell, filled right after construction.
    let dispatcher: Rc<RefCell<Option<Rc<Ui>>>> = Rc::new(RefCell::new(None));

    let back = {
        let d = Rc::clone(&dispatcher);
        ActionButton::new(
            icons::ARROW_LEFT,
            "common.back",
            Rc::new(move || {
                if let Some(ui) = d.borrow().as_ref() {
                    set_section(ui, "");
                }
            }),
        )
    };
    let discard = {
        let d = Rc::clone(&dispatcher);
        ActionButton::new(
            icons::ARROW_COUNTER_CLOCKWISE,
            "common.discard_changes",
            Rc::new(move || {
                if let Some(ui) = d.borrow().as_ref() {
                    theme_common::discard_theme_changes();
                    rebuild(ui);
                }
            }),
        )
    };
    let apply = {
        let d = Rc::clone(&dispatcher);
        ActionButton::new(
            icons::DISK,
            "common.apply_changes",
            Rc::new(move || {
                if let Some(ui) = d.borrow().as_ref() {
                    theme_common::apply_theme_changes();
                    rebuild(ui);
                }
            }),
        )
    };

    let titlebar = Box::new(Orientation::Horizontal, 8);
    // Fills `contentWidth` (capped by scroller); not a fixed 480 min (which
    // would force the settings Stack wide and clip right-edge controls).
    titlebar.set_size_request(-1, 36);
    titlebar.set_hexpand(true);
    titlebar.append(&title_label);
    titlebar.append(&status_label);
    let spacer = Box::new(Orientation::Horizontal, 0);
    spacer.set_hexpand(true);
    titlebar.append(&spacer);
    titlebar.append(&back.rect.overlay);
    titlebar.append(&discard.rect.overlay);
    titlebar.append(&apply.rect.overlay);

    let outer = Box::new(Orientation::Vertical, 8);
    outer.set_hexpand(true);
    outer.append(&titlebar);

    let content = Box::new(Orientation::Vertical, 12);
    content.set_hexpand(true);
    content.set_size_request(-1, -1);
    outer.append(&content);

    let scroller = ScrolledWindow::new();
    scroller.set_policy(gtk4::PolicyType::Never, gtk4::PolicyType::Automatic);
    scroller.set_hexpand(true);
    scroller.set_vexpand(true);
    // and centers; the same cap the sibling panels apply. No-op at the default
    // 664-wide dashboard (settings area ≈ 450 < 480), correct when larger.
    scroller.set_max_content_width(max_content_width);
    scroller.set_child(Some(&outer));

    let main_box = Box::new(Orientation::Vertical, 0);
    main_box.set_hexpand(true);
    main_box.set_vexpand(true);
    main_box.append(&scroller);
    root.append(&main_box);

    let picker_box = Box::new(Orientation::Vertical, 0);
    picker_box.set_hexpand(true);
    picker_box.set_vexpand(true);
    picker_box.set_visible(false);
    root.append(&picker_box);

    let ui = Rc::new(Ui {
        max_width: max_content_width,
        current_section: RefCell::new(String::new()),
        selected_variant: RefCell::new("bg".to_string()),
        variant_expanded: Cell::new(false),
        title_label,
        status_label,
        back,
        discard,
        apply,
        content: RefCell::new(content),
        main_box: RefCell::new(main_box),
        picker_box: RefCell::new(Some(picker_box)),
        picker_view: RefCell::new(None),
        picker_callback: RefCell::new(None),
    });
    *dispatcher.borrow_mut() = Some(Rc::clone(&ui));

    rebuild(&ui);
    root
}

// ── Rebuild / navigation ──

fn set_section(ui: &Rc<Ui>, section: &str) {
    *ui.current_section.borrow_mut() = section.to_string();
    rebuild(ui);
}

fn select_variant(ui: &Rc<Ui>, variant_id: &str) {
    *ui.selected_variant.borrow_mut() = variant_id.to_string();
    rebuild(ui);
}

fn rebuild(ui: &Rc<Ui>) {
    let section = ui.current_section.borrow().clone();

    let title_key = if section.is_empty() {
        "settings.theme".to_string()
    } else {
        format!("settings.theme.{section}")
    };
    ui.title_label.set_markup(&markup(
        &crate::shell::i18n::t(&title_key),
        &ui_font(),
        font_size(0),
        Some(500),
        &theme_common::resolve_color("overBackground"),
    ));
    let has_changes = theme_common::theme_has_changes();
    if has_changes {
        ui.status_label.set_markup(&markup(
            &crate::shell::i18n::t("common.unsaved_changes"),
            &ui_font(),
            font_size(-2),
            None,
            &theme_common::resolve_color("error"),
        ));
        ui.status_label.set_visible(true);
    } else {
        ui.status_label.set_visible(false);
    }
    ui.back.rect.overlay.set_visible(!section.is_empty());
    ui.discard.enabled.set(has_changes);
    ui.discard.sync();
    ui.apply.enabled.set(has_changes);
    ui.apply.sync();

    // re-sync from config on rebuild, matching `onConfigValueChanged`).
    let content = ui.content.borrow().clone();
    while let Some(child) = content.first_child() {
        content.remove(&child);
    }
    match section.as_str() {
        "" => build_menu(ui, &content),
        "general" => build_general(ui, &content),
        "shadow" => build_shadow(ui, &content),
        _ => {
            build_colors(ui, &content);
            build_editor(ui, &content);
        }
    }
}

fn build_menu(ui: &Rc<Ui>, content: &Box) {
    let column = Box::new(Orientation::Vertical, 8);
    column.set_hexpand(true);
    for (label_key, section) in [
        ("settings.theme.general", "general"),
        ("settings.theme.shadow", "shadow"),
        ("settings.theme.colors", "colors"),
    ] {
        column.append(&section_button(ui, &crate::shell::i18n::t(label_key), section).overlay);
    }
    content.append(&column);
}

fn section_button(ui: &Rc<Ui>, text: &str, section: &str) -> StyledRect {
    let rect = StyledRect::new("pane");
    rect.set_radius(crate::theme::styling_radius(0));
    rect.overlay.set_size_request(-1, 56);
    rect.overlay.set_hexpand(true);
    rect.overlay.set_cursor_from_name(Some("pointer"));

    let row = Box::new(Orientation::Horizontal, 16);
    row.set_margin_start(16);
    row.set_margin_end(16);
    row.set_margin_top(16);
    row.set_margin_bottom(16);

    let label = text_label(
        text,
        &ui_font(),
        font_size(0),
        Some(700),
        &theme_common::resolve_color("overBackground"),
    );
    label.set_halign(gtk4::Align::Start);
    label.set_hexpand(true);
    row.append(&label);

    // `Icons.caretRight` 20px overSurfaceVariant.
    let caret = Label::new(None);
    caret.set_markup(&markup(
        icons::CARET_RIGHT,
        "Phosphor-Bold",
        20,
        None,
        &theme_common::resolve_color("overSurfaceVariant"),
    ));
    caret.set_valign(gtk4::Align::Center);
    row.append(&caret);

    rect.set_child(&row);

    {
        let motion = gtk4::EventControllerMotion::new();
        let rect2 = rect.clone();
        motion.connect_enter(move |_, _, _| rect2.set_variant("focus"));
        let rect3 = rect.clone();
        motion.connect_leave(move |_| rect3.set_variant("pane"));
        rect.overlay.add_controller(motion);
    }
    {
        let section = section.to_string();
        let ui = Rc::clone(ui);
        let gesture = gtk4::GestureClick::new();
        gesture.connect_released(move |g, _, _, _| {
            if g.current_button() == gdk::BUTTON_PRIMARY {
                set_section(&ui, &section);
            }
        });
        rect.overlay.add_controller(gesture);
    }
    rect
}

// helper (`config_toggle_row`, `font_row`, `theme_slider`).
#[allow(clippy::too_many_lines)]
fn build_general(_ui: &Rc<Ui>, content: &Box) {
    let column = Box::new(Orientation::Vertical, 8);
    column.set_hexpand(true);
    column.append(&section_header(&crate::shell::i18n::t(
        "settings.theme.general",
    )));

    // Wallpaper Path row (lines 296-347).
    {
        let row = Box::new(Orientation::Horizontal, 8);
        row.set_hexpand(true);
        row.append(&row_label(
            &crate::shell::i18n::t("settings.theme.wallpapers"),
            80,
        ));

        let rect = StyledRect::new("common");
        rect.set_radius(crate::theme::styling_radius(-2));
        rect.overlay.set_size_request(-1, 32);
        rect.overlay.set_hexpand(true);
        let entry = Entry::new();
        entry.add_css_class("tp-input");
        entry.set_has_frame(false);
        entry.set_placeholder_text(Some(&crate::shell::i18n::t("common.default")));
        entry.set_text(&crate::surfaces::wallpaper::wallpaper_cache_string(
            "wallPath",
        ));
        entry.set_hexpand(true);
        gtk4::prelude::EditableExt::set_alignment(&entry, 0.5);
        {
            entry.connect_activate(move |entry| {
                let expanded = theme_common::expand_tilde(entry.text().trim());
                if crate::surfaces::wallpaper::wallpaper_cache_string("wallPath") != expanded {
                    let _ = crate::surfaces::wallpaper::set_wallpaper_cache_value(
                        "wallPath",
                        Value::String(expanded),
                    );
                }
            });
        }
        rect.set_child(&entry);
        row.append(&rect.overlay);
        column.append(&row);
    }

    // Tint Icons / Enable Corners toggle rows (lines 349-485).
    column.append(&config_toggle_row(
        "settings.theme.tint_icons",
        "tintIcons",
        false,
    ));
    column.append(&config_toggle_row(
        "settings.theme.enable_corners",
        "enableCorners",
        true,
    ));

    // Animation Duration slider row (lines 487-537).
    {
        let row = Box::new(Orientation::Horizontal, 8);
        row.set_hexpand(true);
        row.append(&row_label(
            &crate::shell::i18n::t("settings.theme.animation"),
            80,
        ));

        let current = crate::shell::config::WiredConfig::qml_theme_integer("animDuration", 300);
        let slider = theme_slider(
            (f64::from(current) / 1000.0).clamp(0.0, 1.0),
            0.01,
            Rc::new(|v| format!("{}ms", theme_common::round_i64(v * 1000.0))),
        );
        let value_label = text_label(
            &format!("{current}ms"),
            &ui_font(),
            font_size(0),
            None,
            &theme_common::resolve_color("overBackground"),
        );
        value_label.set_size_request(50, -1);
        value_label.set_halign(gtk4::Align::End);
        row.append(&slider.area);
        row.append(&value_label);
        {
            let value_label = value_label.clone();
            let family = ui_font();
            let color = theme_common::resolve_color("overBackground");
            slider.on_value_changed(move |value| {
                let new_duration = theme_common::round_i64(value * 1000.0);
                if new_duration
                    != i64::from(crate::shell::config::WiredConfig::qml_theme_integer(
                        "animDuration",
                        300,
                    ))
                {
                    theme_common::write_simple_prop("animDuration", Value::from(new_duration));
                }
                value_label.set_markup(&markup(
                    &format!("{new_duration}ms"),
                    &family,
                    font_size(0),
                    None,
                    &color,
                ));
            });
        }
        column.append(&row);
    }

    column.append(&separator());
    column.append(&section_header(&crate::shell::i18n::t(
        "settings.theme.fonts",
    )));

    // UI Font row (lines 552-649).
    column.append(&font_row(
        &crate::shell::i18n::t("settings.theme.ui_font"),
        "font",
        "fontSize",
        &ui_font(),
        font_size(0),
    ));
    // Mono Font row (lines 651-748).
    column.append(&font_row(
        &crate::shell::i18n::t("settings.theme.mono_font"),
        "monoFont",
        "monoFontSize",
        &mono_font(),
        mono_font_size(0),
    ));

    column.append(&separator());
    column.append(&section_header(&crate::shell::i18n::t(
        "settings.theme.roundness",
    )));

    // Roundness slider row (lines 763-806).
    {
        let row = Box::new(Orientation::Horizontal, 8);
        row.set_hexpand(true);
        let current = crate::shell::config::WiredConfig::qml_theme_integer("roundness", 16);
        let slider = theme_slider(
            (f64::from(current) / 20.0).clamp(0.0, 1.0),
            0.05,
            Rc::new(|v| format!("{}", theme_common::round_i64(v * 20.0))),
        );
        let value_label = text_label(
            &format!("{current}"),
            &ui_font(),
            font_size(0),
            None,
            &theme_common::resolve_color("overBackground"),
        );
        value_label.set_size_request(24, -1);
        value_label.set_halign(gtk4::Align::End);
        row.append(&slider.area);
        row.append(&value_label);
        {
            let value_label = value_label.clone();
            let family = ui_font();
            let color = theme_common::resolve_color("overBackground");
            slider.on_value_changed(move |value| {
                let new_roundness = theme_common::round_i64(value * 20.0);
                if new_roundness
                    != i64::from(crate::shell::config::WiredConfig::qml_theme_integer(
                        "roundness",
                        16,
                    ))
                {
                    theme_common::write_simple_prop("roundness", Value::from(new_roundness));
                }
                value_label.set_markup(&markup(
                    &format!("{new_roundness}"),
                    &family,
                    font_size(0),
                    None,
                    &color,
                ));
            });
        }
        column.append(&row);
    }

    content.append(&column);
}

/// Toggle row: label + `ToggleSwitch` writing `key` on change
fn config_toggle_row(label_key: &str, config_key: &str, default: bool) -> Box {
    let row = Box::new(Orientation::Horizontal, 8);
    row.set_hexpand(true);
    let label = text_label(
        &crate::shell::i18n::t(label_key),
        &ui_font(),
        font_size(0),
        None,
        &theme_common::resolve_color("overBackground"),
    );
    label.set_halign(gtk4::Align::Start);
    label.set_hexpand(true);
    row.append(&label);

    let toggle = ToggleSwitch::new();
    let checked = crate::shell::config::WiredConfig::qml_theme_bool(config_key, default);
    toggle.set_checked(checked, false);
    let config_key = config_key.to_string();
    let default = Cell::new(default);
    let cb: Rc<dyn Fn(bool)> = Rc::new(move |new_checked| {
        if new_checked
            != crate::shell::config::WiredConfig::qml_theme_bool(&config_key, default.get())
        {
            theme_common::write_simple_prop(&config_key, Value::Bool(new_checked));
        }
    });
    *toggle.on_change.borrow_mut() = Some(cb);
    toggle.area.set_valign(gtk4::Align::Center);
    row.append(&toggle.area);
    row
}

/// Font row: label + name entry + size entry (`IntValidator` 8-32) + "px"
fn font_row(label_text: &str, font_key: &str, size_key: &str, family: &str, size_px: i32) -> Box {
    let row = Box::new(Orientation::Horizontal, 8);
    row.set_hexpand(true);
    row.append(&row_label(label_text, 80));

    // Name entry.
    let name_rect = StyledRect::new("common");
    name_rect.set_radius(crate::theme::styling_radius(-2));
    name_rect.overlay.set_size_request(-1, 32);
    name_rect.overlay.set_hexpand(true);
    let name_entry = Entry::new();
    name_entry.add_css_class("tp-input");
    if font_key == "monoFont" {
        name_entry.add_css_class("tp-input-mono");
    }
    name_entry.set_has_frame(false);
    name_entry.set_hexpand(true);
    gtk4::prelude::EditableExt::set_alignment(&name_entry, 0.5);
    name_entry.set_text(&crate::shell::config::WiredConfig::qml_theme_string(
        font_key, "",
    ));
    {
        let font_key = font_key.to_string();
        name_entry.connect_activate(move |entry| {
            let text = entry.text().trim().to_string();
            if !text.is_empty()
                && text != crate::shell::config::WiredConfig::qml_theme_string(&font_key, "")
            {
                theme_common::write_simple_prop(&font_key, Value::String(text));
            }
        });
    }
    name_rect.set_child(&name_entry);
    row.append(&name_rect.overlay);

    // Size entry (centred, 8-32).
    let size_rect = StyledRect::new("common");
    size_rect.set_radius(crate::theme::styling_radius(-2));
    size_rect.overlay.set_size_request(60, 32);
    let size_entry = Entry::new();
    size_entry.add_css_class("tp-input");
    if font_key == "monoFont" {
        size_entry.add_css_class("tp-input-mono");
    }
    size_entry.set_has_frame(false);
    size_entry.set_max_length(2);
    gtk4::prelude::EditableExt::set_alignment(&size_entry, 0.5);
    size_entry
        .set_text(&crate::shell::config::WiredConfig::qml_theme_integer(size_key, 14).to_string());
    {
        let size_key = size_key.to_string();
        size_entry.connect_activate(move |entry| {
            let Ok(new_size) = entry.text().trim().parse::<i32>() else {
                return;
            };
            if (8..=32).contains(&new_size)
                && new_size != crate::shell::config::WiredConfig::qml_theme_integer(&size_key, 14)
            {
                theme_common::write_simple_prop(&size_key, Value::from(new_size));
            }
        });
    }
    size_rect.set_child(&size_entry);
    row.append(&size_rect.overlay);

    // "px" suffix (overSurfaceVariant).
    let px_label = text_label(
        "px",
        &ui_font(),
        size_px,
        None,
        &theme_common::resolve_color("overSurfaceVariant"),
    );
    row.append(&px_label);
    let _ = family;
    row
}

#[allow(clippy::too_many_lines)]
fn build_shadow(ui: &Rc<Ui>, content: &Box) {
    let column = Box::new(Orientation::Vertical, 8);
    column.set_hexpand(true);
    column.append(&section_header(&crate::shell::i18n::t(
        "settings.theme.shadow",
    )));

    let over_background = theme_common::resolve_color("overBackground");
    let family = ui_font();

    // Opacity row (lines 832-881).
    {
        let row = Box::new(Orientation::Horizontal, 8);
        row.set_hexpand(true);
        row.append(&row_label(
            &crate::shell::i18n::t("theme.shadow.opacity"),
            80,
        ));
        let current = crate::shell::config::WiredConfig::qml_theme_value("shadowOpacity")
            .and_then(|v| v.as_f64())
            .unwrap_or(0.5);
        let slider = theme_slider(
            current.clamp(0.0, 1.0),
            0.01,
            Rc::new(|v| format!("{}%", theme_common::round_i64(v * 100.0))),
        );
        let value_label = text_label(
            &format!("{}%", theme_common::round_i64(current * 100.0)),
            &family,
            font_size(0),
            None,
            &over_background,
        );
        value_label.set_size_request(40, -1);
        value_label.set_halign(gtk4::Align::End);
        row.append(&slider.area);
        row.append(&value_label);
        {
            let value_label = value_label.clone();
            let family = family.clone();
            let over_background = over_background.clone();
            slider.on_value_changed(move |value| {
                if (value
                    - crate::shell::config::WiredConfig::qml_theme_value("shadowOpacity")
                        .and_then(|v| v.as_f64())
                        .unwrap_or(0.5))
                .abs()
                    > 0.001
                    && let Some(number) = serde_json::Number::from_f64(value)
                {
                    theme_common::write_simple_prop("shadowOpacity", Value::Number(number));
                }
                value_label.set_markup(&markup(
                    &format!("{}%", theme_common::round_i64(value * 100.0)),
                    &family,
                    font_size(0),
                    None,
                    &over_background,
                ));
            });
        }
        column.append(&row);
    }

    // Blur row (lines 883-933).
    {
        let row = Box::new(Orientation::Horizontal, 8);
        row.set_hexpand(true);
        row.append(&row_label(&crate::shell::i18n::t("theme.shadow.blur"), 80));
        let current = crate::shell::config::WiredConfig::qml_theme_value("shadowBlur")
            .and_then(|v| v.as_f64())
            .unwrap_or(1.0);
        let slider = theme_slider(
            (current / 4.0).clamp(0.0, 1.0),
            0.01,
            Rc::new(|v| format!("{:.1}", v * 4.0)),
        );
        let value_label = text_label(
            &format!("{current:.1}"),
            &family,
            font_size(0),
            None,
            &over_background,
        );
        value_label.set_size_request(40, -1);
        value_label.set_halign(gtk4::Align::End);
        row.append(&slider.area);
        row.append(&value_label);
        {
            let value_label = value_label.clone();
            let family = family.clone();
            let over_background = over_background.clone();
            slider.on_value_changed(move |value| {
                let new_blur = value * 4.0;
                if (new_blur
                    - crate::shell::config::WiredConfig::qml_theme_value("shadowBlur")
                        .and_then(|v| v.as_f64())
                        .unwrap_or(1.0))
                .abs()
                    > 0.01
                    && let Some(number) = serde_json::Number::from_f64(new_blur)
                {
                    theme_common::write_simple_prop("shadowBlur", Value::Number(number));
                }
                value_label.set_markup(&markup(
                    &format!("{new_blur:.1}"),
                    &family,
                    font_size(0),
                    None,
                    &over_background,
                ));
            });
        }
        column.append(&row);
    }

    // Offset X / Y rows (lines 935-1036).
    for (label_key, config_key, default) in [
        ("theme.shadow.offset_x", "shadowXOffset", 0i64),
        ("theme.shadow.offset_y", "shadowYOffset", 0),
    ] {
        let row = Box::new(Orientation::Horizontal, 8);
        row.set_hexpand(true);
        row.append(&row_label(&crate::shell::i18n::t(label_key), 80));
        let current = crate::shell::config::WiredConfig::qml_theme_value(config_key)
            .and_then(|v| v.as_i64())
            .unwrap_or(default);
        let slider = theme_slider(
            ((theme_common::f64_from_i64(current) + 20.0) / 40.0).clamp(0.0, 1.0),
            0.025,
            Rc::new(|v| format!("{}", theme_common::round_i64((v - 0.5) * 40.0))),
        );
        let value_label = text_label(
            &format!("{current}"),
            &family,
            font_size(0),
            None,
            &over_background,
        );
        value_label.set_size_request(40, -1);
        value_label.set_halign(gtk4::Align::End);
        row.append(&slider.area);
        row.append(&value_label);
        {
            let config_key = config_key.to_string();
            let value_label = value_label.clone();
            let family = family.clone();
            let over_background = over_background.clone();
            slider.on_value_changed(move |value| {
                let new_offset = theme_common::round_i64((value - 0.5) * 40.0);
                if new_offset
                    != crate::shell::config::WiredConfig::qml_theme_value(&config_key)
                        .and_then(|v| v.as_i64())
                        .unwrap_or(0)
                {
                    theme_common::write_simple_prop(&config_key, Value::from(new_offset));
                }
                value_label.set_markup(&markup(
                    &format!("{new_offset}"),
                    &family,
                    font_size(0),
                    None,
                    &over_background,
                ));
            });
        }
        column.append(&row);
    }

    // Color row (lines 1038-1115).
    {
        let row = Box::new(Orientation::Horizontal, 8);
        row.set_hexpand(true);
        row.append(&row_label(&crate::shell::i18n::t("theme.shadow.color"), 80));

        let shadow_color =
            crate::shell::config::WiredConfig::qml_theme_string("shadowColor", "shadow");
        let rect = StyledRect::new("common");
        rect.set_radius(crate::theme::styling_radius(-2));
        rect.overlay.set_size_request(-1, 32);
        rect.overlay.set_hexpand(true);
        rect.overlay.set_cursor_from_name(Some("pointer"));
        let item = rect.item_color();

        let inner = Box::new(Orientation::Horizontal, 8);
        inner.set_margin_start(8);
        inner.set_margin_end(8);
        inner.set_margin_top(8);
        inner.set_margin_bottom(8);
        let swatch = theme_common::color_swatch(16.0, 4.0, &shadow_color, 1.0, "outline");
        swatch.set_valign(gtk4::Align::Center);
        inner.append(&swatch);
        let token_label = text_label(&shadow_color, &family, font_size(0), None, &item);
        token_label.set_halign(gtk4::Align::Start);
        token_label.set_ellipsize(gtk4::pango::EllipsizeMode::End);
        token_label.set_hexpand(true);
        inner.append(&token_label);
        rect.set_child(&inner);

        // Hover overlay: overprimary @ 0.15 (lines 1085-1097).
        let hovered = Rc::new(Cell::new(false));
        let overlay_area = hover_overlay(Rc::clone(&hovered), 4.0);
        rect.overlay.add_overlay(&overlay_area);

        {
            let motion = gtk4::EventControllerMotion::new();
            let h2 = Rc::clone(&hovered);
            let o2 = overlay_area.clone();
            motion.connect_enter(move |_, _, _| {
                h2.set(true);
                o2.queue_draw();
            });
            let h3 = Rc::clone(&hovered);
            let o3 = overlay_area.clone();
            motion.connect_leave(move |_| {
                h3.set(false);
                o3.queue_draw();
            });
            rect.overlay.add_controller(motion);
        }
        {
            let ui = Rc::clone(ui);
            let current = shadow_color.clone();
            let gesture = gtk4::GestureClick::new();
            gesture.connect_released(move |g, _, _, _| {
                if g.current_button() != gdk::BUTTON_PRIMARY {
                    return;
                }
                let current = current.clone();
                open_picker(
                    &ui,
                    &current,
                    "Select Shadow Color",
                    Rc::new(|color| {
                        theme_common::mark_theme_changed();
                        let _ = crate::shell::config::WiredConfig::set_qml_theme_value(
                            "shadowColor",
                            Value::String(color),
                        );
                    }),
                );
            });
            rect.overlay.add_controller(gesture);
        }
        row.append(&rect.overlay);
        column.append(&row);
    }

    content.append(&column);
}

/// `Rectangle` pattern).
fn hover_overlay(hovered: Rc<Cell<bool>>, radius: f64) -> DrawingArea {
    let area = DrawingArea::new();
    area.set_can_target(false);
    area.set_hexpand(true);
    area.set_vexpand(true);
    let color = theme_common::resolve_color("overprimary");
    area.set_draw_func(move |_, cr, w, h| {
        if !hovered.get() {
            return;
        }
        let (r, g, b) = crate::theme::parse_hex_rgb(&color);
        crate::surfaces::network::wifi::rounded_rect(
            cr,
            0.0,
            0.0,
            f64::from(w),
            f64::from(h),
            radius,
        );
        cr.set_source_rgba(r, g, b, 0.15);
        let _ = cr.fill();
    });
    area
}

fn build_colors(ui: &Rc<Ui>, content: &Box) {
    let column = Box::new(Orientation::Vertical, 8);
    column.set_hexpand(true);
    column.append(&section_header(&crate::shell::i18n::t(
        "settings.theme.variant",
    )));

    let variants = theme_common::all_variants();
    let expanded = ui.variant_expanded.get();

    let row = Box::new(Orientation::Horizontal, 8);
    row.set_hexpand(true);
    row.set_valign(gtk4::Align::Start);

    if expanded {
        // Expanded mode: wrapping Flow (lines 1326-1445).
        let flow = gtk4::FlowBox::new();
        flow.set_selection_mode(gtk4::SelectionMode::None);
        flow.set_row_spacing(4);
        flow.set_column_spacing(4);
        flow.set_hexpand(true);
        flow.set_max_children_per_line(100);
        for (id, label) in &variants {
            flow.insert(&variant_tag(ui, id, label).overlay, -1);
        }
        row.append(&flow);
    } else {
        // Collapsed mode: horizontal scroll row + scrollbar (lines 1158-1324).
        let collapsed = Box::new(Orientation::Vertical, 4);
        collapsed.set_hexpand(true);
        let scroller = ScrolledWindow::new();
        scroller.set_policy(gtk4::PolicyType::Automatic, gtk4::PolicyType::Never);
        scroller.set_size_request(-1, 32);
        scroller.add_css_class("tp-hscroll");
        let tag_row = Box::new(Orientation::Horizontal, 4);
        for (id, label) in &variants {
            tag_row.append(&variant_tag(ui, id, label).overlay);
        }
        scroller.set_child(Some(&tag_row));
        collapsed.append(&scroller);
        row.append(&collapsed);
    }

    // Expand/collapse toggle (lines 1447-1477): 32×32 radius(-2), caret
    // 16px item colour, AlignTop.
    let toggle = StyledRect::new("common");
    toggle.set_radius(crate::theme::styling_radius(-2));
    toggle.set_enable_shadow(true);
    toggle.overlay.set_size_request(32, 32);
    toggle.overlay.set_valign(gtk4::Align::Start);
    toggle.overlay.set_cursor_from_name(Some("pointer"));
    let glyph = if expanded {
        icons::CARET_UP
    } else {
        icons::CARET_DOWN
    };
    let icon = Label::new(None);
    icon.set_markup(&markup(
        glyph,
        "Phosphor-Bold",
        16,
        None,
        &toggle.item_color(),
    ));
    icon.set_halign(gtk4::Align::Center);
    icon.set_valign(gtk4::Align::Center);
    toggle.set_child(&icon);
    {
        let motion = gtk4::EventControllerMotion::new();
        let t2 = toggle.clone();
        motion.connect_enter(move |_, _, _| t2.set_variant("focus"));
        let t3 = toggle.clone();
        motion.connect_leave(move |_| t3.set_variant("common"));
        toggle.overlay.add_controller(motion);
    }
    {
        let ui = Rc::clone(ui);
        let gesture = gtk4::GestureClick::new();
        gesture.connect_released(move |g, _, _, _| {
            if g.current_button() == gdk::BUTTON_PRIMARY {
                let next = !ui.variant_expanded.get();
                ui.variant_expanded.set(next);
                rebuild(&ui);
            }
        });
        toggle.overlay.add_controller(gesture);
    }
    row.append(&toggle.overlay);

    column.append(&row);
    content.append(&column);
}

/// with the variant's own style, optional check icon, bold label in the
/// variant item colour, hover overlay.
fn variant_tag(ui: &Rc<Ui>, id: &str, label: &str) -> StyledRect {
    let selected = ui.selected_variant.borrow().clone() == id;
    let radius = if selected {
        crate::theme::styling_radius(0) / 2.0
    } else {
        crate::theme::styling_radius(0)
    };
    let rect = StyledRect::new(id);
    rect.set_enable_shadow(true);
    rect.set_radius(radius);
    rect.overlay.set_size_request(-1, 32);
    rect.overlay.set_cursor_from_name(Some("pointer"));

    let item = rect.item_color();
    let row = Box::new(Orientation::Horizontal, if selected { 4 } else { 0 });
    row.set_margin_start(12);
    row.set_margin_end(12);
    row.set_halign(gtk4::Align::Center);
    row.set_valign(gtk4::Align::Center);
    if selected {
        let check = Label::new(None);
        check.set_markup(&markup(icons::ACCEPT, "Phosphor-Bold", 16, None, &item));
        row.append(&check);
    }
    let tag_label = text_label(label, &ui_font(), font_size(0), Some(700), &item);
    row.append(&tag_label);
    rect.set_child(&row);

    // Hover overlay (lines 1262-1274 / 1418-1431).
    let hovered = Rc::new(Cell::new(false));
    let overlay_area = hover_overlay(Rc::clone(&hovered), radius);
    rect.overlay.add_overlay(&overlay_area);
    {
        let motion = gtk4::EventControllerMotion::new();
        let h2 = Rc::clone(&hovered);
        let o2 = overlay_area.clone();
        motion.connect_enter(move |_, _, _| {
            h2.set(true);
            o2.queue_draw();
        });
        let h3 = Rc::clone(&hovered);
        let o3 = overlay_area.clone();
        motion.connect_leave(move |_| {
            h3.set(false);
            o3.queue_draw();
        });
        rect.overlay.add_controller(motion);
    }
    {
        let id = id.to_string();
        let ui = Rc::clone(ui);
        let gesture = gtk4::GestureClick::new();
        gesture.connect_released(move |g, _, _, _| {
            if g.current_button() == gdk::BUTTON_PRIMARY {
                select_variant(&ui, &id);
            }
        });
        rect.overlay.add_controller(gesture);
    }
    rect
}

fn build_editor(ui: &Rc<Ui>, content: &Box) {
    let column = Box::new(Orientation::Vertical, 8);
    column.set_hexpand(true);

    let selected = ui.selected_variant.borrow().clone();
    let variants = theme_common::all_variants();
    let label = theme_common::get_variant_label(&variants, &selected);
    column.append(&section_header(
        &crate::shell::i18n::t("theme.editor_label").replace("%1", &label),
    ));

    let ui_for_picker = Rc::clone(ui);
    let editor = variant_editor::build_variant_editor(&variant_editor::VariantEditorArgs {
        variant_id: &selected,
        on_open_picker: Rc::new(move |current, title, callback| {
            open_picker(&ui_for_picker, &current, &title, callback);
        }),
        on_structural_change: {
            let ui = Rc::clone(ui);
            Rc::new(move || rebuild(&ui))
        },
    });
    column.append(&editor);
    content.append(&column);
}

fn ensure_picker(ui: &Rc<Ui>) -> Rc<ColorPickerView> {
    if let Some(view) = ui.picker_view.borrow().as_ref() {
        return Rc::clone(view);
    }
    let ui2 = Rc::clone(ui);
    let ui3 = Rc::clone(ui);
    // Bind the typed `Rc`s first: the unsizing coercion to `dyn Fn` does not
    // propagate through `&Rc::new(..)` in argument position.
    let on_color_selected: Rc<dyn Fn(String)> = Rc::new(move |color: String| {
        // `handleColorSelected` (line 88-93): callback + current update.
        if let Some(cb) = ui2.picker_callback.borrow().as_ref() {
            cb(color.clone());
        }
        if let Some(view) = ui2.picker_view.borrow().as_ref() {
            view.set_current_color(&color);
        }
        rebuild(&ui2);
    });
    let on_closed: Rc<dyn Fn()> = Rc::new(move || {
        // `closeColorPicker` (line 83-86).
        *ui3.picker_callback.borrow_mut() = None;
        ui3.main_box.borrow().set_visible(true);
        if let Some(box_ref) = ui3.picker_box.borrow().as_ref() {
            box_ref.set_visible(false);
        }
    });
    let view = ColorPickerView::new("", &on_color_selected, &on_closed);
    let root = view.root.clone();
    root.set_halign(gtk4::Align::Center);
    root.set_size_request(ui.max_width, -1);
    if let Some(picker_box) = ui.picker_box.borrow().as_ref() {
        picker_box.append(&root);
    }
    *ui.picker_view.borrow_mut() = Some(Rc::clone(&view));
    view
}

fn open_picker(ui: &Rc<Ui>, current: &str, title: &str, callback: Rc<dyn Fn(String)>) {
    let view = ensure_picker(ui);
    *ui.picker_callback.borrow_mut() = Some(callback);
    view.set_dialog_title(title);
    view.set_current_color(current);
    ui.main_box.borrow().set_visible(false);
    if let Some(picker_box) = ui.picker_box.borrow().as_ref() {
        picker_box.set_visible(true);
    }
}

#[cfg(test)]
#[path = "../../../test/surfaces/theme_edit/theme_panel/tests.rs"]
mod tests;
