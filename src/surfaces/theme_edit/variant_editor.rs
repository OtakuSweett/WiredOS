//! `VariantEditor` 1:1 —
//! the embedded editor for one `sr*` theme variant — gradient type selector
//! (linear/radial/halftone), item colour, opacity + border circular
//! controls, gradient stops editor, and the per-type settings (linear angle,
//! radial centre, halftone colours/angle/dot size/range).
//!
//! Every write goes through `theme_common::write_variant_prop` (snapshot +
//! theme.json), mirroring `GlobalStates.markThemeChanged()` +
//! `variantConfig[prop] = value`. Slider drags write live and update their
//! sibling labels in place (no rebuild — the drag gesture must survive);
//! structural changes (type, colour picks, stop edits) request a parent
//! re-render via `on_structural_change`.

use super::{color_button, gradient_stops_editor};
use crate::components::{CircularControl, CircularControlConfig, StyledSlider, StyledSliderConfig};
use crate::shell::icons;
use crate::surfaces::theme_common;
use gtk4::gdk;
use gtk4::glib;
use gtk4::prelude::*;
use gtk4::{Box, DrawingArea, Label, Orientation};
use serde_json::{Map, Value};
use std::cell::Cell;
use std::rc::Rc;

const GRADIENT_TYPES: [&str; 3] = ["linear", "radial", "halftone"];

/// `serde_json::Number` has no `Default`; slider values are always finite so
/// `from_f64` cannot fail — `Value::Null` is the unreachable fallback.
fn json_number(value: f64) -> Value {
    serde_json::Number::from_f64(value).map_or(Value::Null, Value::Number)
}

pub struct VariantEditorArgs<'a> {
    /// `variantId` — e.g. `bg`, `primaryfocus`.
    pub variant_id: &'a str,
    /// `openColorPickerRequested(colorNames, currentColor, dialogTitle,
    /// callback)` — the Rust form omits the palette (the parent owns it) and
    /// captures the write target in the callback.
    pub on_open_picker: theme_common::PickerOpener,
    /// Structural re-render request (type switch, colour pick, stop edit).
    pub on_structural_change: Rc<dyn Fn()>,
}

pub fn build_variant_editor(args: &VariantEditorArgs<'_>) -> Box {
    let cfg = theme_common::read_variant_config(args.variant_id);
    let column = Box::new(Orientation::Vertical, 8);
    column.set_hexpand(true);
    // `enabled: root.variantConfig !== null` (line 60).
    column.set_sensitive(cfg.is_some());

    let gradient_type = cfg
        .as_ref()
        .and_then(|c| c.get("gradientType"))
        .and_then(Value::as_str)
        .unwrap_or("linear")
        .to_string();

    column.append(&build_type_selector(&gradient_type, args));
    column.append(&build_main_row(cfg.as_ref(), args));

    if gradient_type != "halftone" {
        column.append(&build_stops(cfg.as_ref(), &gradient_type, args));
    }
    match gradient_type.as_str() {
        "linear" => column.append(&build_linear_settings(cfg.as_ref(), args)),
        "radial" => column.append(&build_radial_settings(cfg.as_ref(), args)),
        "halftone" => column.append(&build_halftone_settings(cfg.as_ref(), args)),
        _ => {}
    }
    column
}

/// `radius(0)/2` selected, icon + capitalised label).
fn build_type_selector(current: &str, args: &VariantEditorArgs<'_>) -> Box {
    let row = Box::new(Orientation::Horizontal, 4);
    row.set_homogeneous(true);
    row.set_hexpand(true);
    for type_name in GRADIENT_TYPES {
        let selected = type_name == current;
        let rect = crate::components::StyledRect::new(if selected { "primary" } else { "common" });
        rect.set_radius(if selected {
            crate::theme::styling_radius(0) / 2.0
        } else {
            crate::theme::styling_radius(0)
        });
        rect.set_enable_shadow(true);
        rect.overlay.set_size_request(-1, 36);
        rect.overlay.set_cursor_from_name(Some("pointer"));

        let item = rect.item_color();
        let content = Box::new(Orientation::Horizontal, 0);

        // Icon (lines 92-112): 14 px, left margin 12, v-centred.
        let icon_glyph = match type_name {
            "linear" => icons::ARROW_FAT_LINES_DOWN,
            "radial" => icons::ARROWS_OUT_CARDINAL,
            _ => icons::DOTS_NINE,
        };
        let icon = Label::new(None);
        icon.add_css_class("phosphor-icon");
        icon.add_css_class("tp-type-icon");
        icon.set_margin_start(12);
        icon.set_valign(gtk4::Align::Center);
        icon.set_markup(&format!("<span foreground=\"{item}\">{icon_glyph}</span>"));
        content.append(&icon);

        // Capitalised label, centred, bold (lines 114-121).
        let label = Label::new(None);
        label.add_css_class("tp-body");
        label.set_halign(gtk4::Align::Center);
        label.set_hexpand(true);
        let capitalised: String = {
            let mut chars = type_name.chars();
            let mut out = String::new();
            if let Some(first) = chars.next() {
                out.extend(first.to_uppercase());
            }
            out.push_str(chars.as_str());
            out
        };
        label.set_markup(&format!(
            "<span foreground=\"{item}\" font_weight=\"700\">{capitalised}</span>"
        ));
        content.append(&label);

        rect.set_child(&content);

        // Hover → focus variant (lines 123-132).
        if !selected {
            let motion = gtk4::EventControllerMotion::new();
            let rect2 = rect.clone();
            motion.connect_enter(move |_, _, _| rect2.set_variant("focus"));
            let rect3 = rect.clone();
            motion.connect_leave(move |_| rect3.set_variant("common"));
            rect.overlay.add_controller(motion);
        }

        // Click → `updateProp("gradientType", …)` + structural re-render.
        {
            let type_name = type_name.to_string();
            let variant_id = args.variant_id.to_string();
            let on_structural_change = Rc::clone(&args.on_structural_change);
            let gesture = gtk4::GestureClick::new();
            gesture.connect_released(move |g, _, _, _| {
                if g.current_button() != gdk::BUTTON_PRIMARY {
                    return;
                }
                theme_common::write_variant_prop(
                    &variant_id,
                    "gradientType",
                    Value::String(type_name.clone()),
                );
                on_structural_change();
            });
            rect.overlay.add_controller(gesture);
        }
        row.append(&rect.overlay);
    }
    row
}

#[allow(clippy::too_many_lines)]
fn build_main_row(cfg: Option<&Map<String, Value>>, args: &VariantEditorArgs<'_>) -> Box {
    let row = Box::new(Orientation::Horizontal, 8);
    row.set_hexpand(true);

    // Item colour (lines 143-156).
    let item_color = cfg
        .and_then(|c| c.get("itemColor"))
        .and_then(Value::as_str)
        .unwrap_or("surface")
        .to_string();
    let variant_id = args.variant_id.to_string();
    let on_structural_change = Rc::clone(&args.on_structural_change);
    let on_open_picker = Rc::clone(&args.on_open_picker);
    let item_color_for_btn = item_color.clone();
    let color_btn = color_button::build_color_button(&color_button::ColorButtonArgs {
        current_color: &item_color,
        label: &crate::shell::i18n::t("theme.item_color"),
        circle_preview: false,
        compact: false,
        dialog_title: "Select Item Color",
        on_open: Rc::new(move |_names, _title| {
            let variant_id = variant_id.clone();
            let on_structural_change = Rc::clone(&on_structural_change);
            let on_open_picker = Rc::clone(&on_open_picker);
            let current = item_color_for_btn.clone();
            on_open_picker(
                current,
                "Select Item Color".to_string(),
                Rc::new(move |color| {
                    theme_common::write_variant_prop(
                        &variant_id,
                        "itemColor",
                        Value::String(color),
                    );
                    on_structural_change();
                }),
            );
        }),
    });
    color_btn.overlay.set_hexpand(true);
    row.append(&color_btn.overlay);

    // Opacity + border container (lines 159-300).
    let controls = Box::new(Orientation::Horizontal, 8);
    controls.set_hexpand(true);

    // Opacity control (lines 165-214).
    let opacity = cfg
        .and_then(|c| c.get("opacity"))
        .and_then(Value::as_f64)
        .unwrap_or(1.0);
    let opacity_panel = crate::components::StyledRect::new("pane");
    opacity_panel.set_radius(crate::theme::styling_radius(-1));
    opacity_panel.overlay.set_size_request(-1, 56);
    opacity_panel.overlay.set_hexpand(true);
    let opacity_row = Box::new(Orientation::Horizontal, 8);
    opacity_row.set_margin_start(4);
    opacity_row.set_margin_end(12);
    let opacity_control = CircularControl::new(CircularControlConfig {
        icon: icons::CIRCLE_HALF.to_string(),
        value: opacity,
        accent_color: theme_common::sr_item("overprimary"),
        is_toggleable: false,
        show_background: false,
        ..Default::default()
    });
    opacity_row.append(&opacity_control.container);
    let opacity_column = Box::new(Orientation::Vertical, 2);
    opacity_column.set_hexpand(true);
    opacity_column.set_valign(gtk4::Align::Center);
    let item = opacity_panel.item_color();
    let opacity_label = Label::new(None);
    opacity_label.add_css_class("tp-caption");
    opacity_label.set_halign(gtk4::Align::Start);
    opacity_label.set_opacity(0.6);
    opacity_label.set_markup(&format!(
        "<span foreground=\"{item}\" font_weight=\"700\">{}</span>",
        glib::markup_escape_text(&crate::shell::i18n::t("theme.opacity"))
    ));
    opacity_column.append(&opacity_label);
    let opacity_value = Label::new(None);
    opacity_value.add_css_class("tp-value-lg");
    opacity_value.set_halign(gtk4::Align::Start);
    opacity_value.set_markup(&format!(
        "<span foreground=\"{item}\" font_weight=\"700\">{}%</span>",
        theme_common::round_i64(opacity * 100.0)
    ));
    opacity_column.append(&opacity_value);
    opacity_row.append(&opacity_column);
    opacity_panel.set_child(&opacity_row);
    {
        let variant_id = args.variant_id.to_string();
        let opacity_value = opacity_value.clone();
        let item = item.clone();
        opacity_control.on_value_changed(move |new_value| {
            theme_common::write_variant_prop(&variant_id, "opacity", json_number(new_value));
            opacity_value.set_markup(&format!(
                "<span foreground=\"{item}\" font_weight=\"700\">{}%</span>",
                theme_common::round_i64(new_value * 100.0)
            ));
        });
    }
    controls.append(&opacity_panel.overlay);

    // Border control (lines 217-299).
    let border: (String, f64) = cfg
        .and_then(|c| c.get("border"))
        .and_then(Value::as_array)
        .and_then(|arr| {
            Some((
                arr.first().and_then(Value::as_str)?.to_string(),
                arr.get(1).and_then(Value::as_f64).unwrap_or(0.0),
            ))
        })
        .unwrap_or_else(|| ("outline".to_string(), 0.0));
    let border_panel = crate::components::StyledRect::new("pane");
    border_panel.set_radius(crate::theme::styling_radius(-1));
    border_panel.overlay.set_size_request(-1, 56);
    border_panel.overlay.set_hexpand(true);
    let border_row = Box::new(Orientation::Horizontal, 8);
    border_row.set_margin_start(4);
    border_row.set_margin_end(12);

    // 48×48 stack: centre colour dot behind the circular control
    // (lines 231-272).
    let stack = gtk4::Overlay::new();
    stack.set_size_request(48, 48);
    let dot = theme_common::color_swatch(20.0, 10.0, &border.0, 2.0, "overBackground");
    let dot_holder = Box::new(Orientation::Horizontal, 0);
    dot_holder.set_halign(gtk4::Align::Center);
    dot_holder.set_valign(gtk4::Align::Center);
    dot_holder.append(&dot);
    stack.set_child(Some(&dot_holder));
    let border_control = CircularControl::new(CircularControlConfig {
        icon: String::new(),
        value: (border.1 / 16.0).clamp(0.0, 1.0),
        accent_color: theme_common::resolve_color(&border.0),
        is_toggleable: true,
        show_background: false,
        ..Default::default()
    });
    stack.add_overlay(&border_control.container);
    border_row.append(&stack);

    let border_column = Box::new(Orientation::Vertical, 2);
    border_column.set_hexpand(true);
    border_column.set_valign(gtk4::Align::Center);
    let item = border_panel.item_color();
    let border_label = Label::new(None);
    border_label.add_css_class("tp-caption");
    border_label.set_halign(gtk4::Align::Start);
    border_label.set_opacity(0.6);
    border_label.set_markup(&format!(
        "<span foreground=\"{item}\" font_weight=\"700\">{}</span>",
        glib::markup_escape_text(&crate::shell::i18n::t("theme.border"))
    ));
    border_column.append(&border_label);
    let border_value = Label::new(None);
    border_value.add_css_class("tp-value-lg");
    border_value.set_halign(gtk4::Align::Start);
    border_value.set_markup(&format!(
        "<span foreground=\"{item}\" font_weight=\"700\">{}px</span>",
        theme_common::round_i64(border.1)
    ));
    border_column.append(&border_value);
    border_row.append(&border_column);
    border_panel.set_child(&border_row);

    {
        let variant_id = args.variant_id.to_string();
        let border_color = border.0.clone();
        let border_value = border_value.clone();
        let item = item.clone();
        border_control.on_value_changed(move |new_value| {
            let new_width = (new_value * 16.0).round();
            theme_common::write_variant_prop(
                &variant_id,
                "border",
                Value::Array(vec![
                    Value::String(border_color.clone()),
                    json_number(new_width),
                ]),
            );
            border_value.set_markup(&format!(
                "<span foreground=\"{item}\" font_weight=\"700\">{}px</span>",
                theme_common::round_i64(new_width)
            ));
        });
    }
    {
        // Toggle → border colour picker (lines 264-270).
        let variant_id = args.variant_id.to_string();
        let border_width = border.1;
        let on_open_picker = Rc::clone(&args.on_open_picker);
        border_control.on_toggled(move || {
            let variant_id = variant_id.clone();
            let on_open_picker = Rc::clone(&on_open_picker);
            on_open_picker(
                border_color_for_toggle(&variant_id),
                "Select Border Color".to_string(),
                Rc::new(move |color| {
                    theme_common::write_variant_prop(
                        &variant_id,
                        "border",
                        Value::Array(vec![Value::String(color), json_number(border_width)]),
                    );
                }),
            );
        });
    }
    controls.append(&border_panel.overlay);
    row.append(&controls);
    row
}

fn border_color_for_toggle(variant_id: &str) -> String {
    theme_common::read_variant_config(variant_id)
        .and_then(|c| {
            c.get("border")
                .and_then(Value::as_array)
                .and_then(|arr| arr.first().and_then(Value::as_str).map(str::to_string))
        })
        .unwrap_or_else(|| "outline".to_string())
}

fn build_stops(
    cfg: Option<&Map<String, Value>>,
    gradient_type: &str,
    args: &VariantEditorArgs<'_>,
) -> Box {
    let stops: Vec<(String, f64)> = cfg
        .and_then(|c| c.get("gradient"))
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(|stop| {
                    let arr = stop.as_array()?;
                    Some((
                        arr.first().and_then(Value::as_str)?.to_string(),
                        arr.get(1).and_then(Value::as_f64).unwrap_or(0.0),
                    ))
                })
                .collect()
        })
        .unwrap_or_default();

    let variant_id = args.variant_id.to_string();
    let on_structural_change = Rc::clone(&args.on_structural_change);
    let on_open_picker = Rc::clone(&args.on_open_picker);
    let _ = gradient_type;
    gradient_stops_editor::build_gradient_stops_editor(
        &gradient_stops_editor::GradientStopsEditorArgs {
            variant_id: args.variant_id,
            stops,
            on_update_stops: Rc::new(move |new_stops| {
                let value: Vec<Value> = new_stops
                    .into_iter()
                    .map(|(color, pos)| Value::Array(vec![Value::String(color), json_number(pos)]))
                    .collect();
                theme_common::write_variant_prop(&variant_id, "gradient", Value::Array(value));
                on_structural_change();
            }),
            on_open_picker: Rc::new(move |current, title, callback| {
                on_open_picker(current, title, callback);
            }),
        },
    )
}

fn build_linear_settings(
    cfg: Option<&Map<String, Value>>,
    args: &VariantEditorArgs<'_>,
) -> gtk4::Overlay {
    let angle = cfg
        .and_then(|c| c.get("gradientAngle"))
        .and_then(Value::as_f64)
        .unwrap_or(0.0);

    let rect = crate::components::StyledRect::new("common");
    rect.set_radius(crate::theme::styling_radius(-2));
    rect.overlay.set_size_request(-1, 56);
    let row = Box::new(Orientation::Horizontal, 16);
    row.set_margin_start(12);
    row.set_margin_end(12);
    row.set_margin_top(12);
    row.set_margin_bottom(12);

    // Rotated arrow icon (lines 329-343).
    let angle_cell = Rc::new(Cell::new(angle));
    let icon_area = angle_icon(Rc::clone(&angle_cell), 20.0);
    row.append(&icon_area);

    let column = Box::new(Orientation::Vertical, 2);
    column.set_valign(gtk4::Align::Center);
    let label = Label::new(None);
    label.add_css_class("tp-caption");
    label.set_halign(gtk4::Align::Start);
    label.set_opacity(0.6);
    label.set_markup(&format!(
        "<span foreground=\"{}\" font_weight=\"700\">{}</span>",
        theme_common::resolve_color("overBackground"),
        glib::markup_escape_text(&crate::shell::i18n::t("theme.angle"))
    ));
    column.append(&label);
    let value = Label::new(None);
    value.add_css_class("tp-value-lg");
    value.set_halign(gtk4::Align::Start);
    value.set_markup(&format!(
        "<span foreground=\"{}\" font_weight=\"700\">{angle}°</span>",
        theme_common::resolve_color("overBackground")
    ));
    column.append(&value);
    row.append(&column);

    // Angle slider (lines 366-388): 0..360°, live write + label/icon sync.
    let slider = StyledSlider::new(StyledSliderConfig {
        value: (angle / 360.0).clamp(0.0, 1.0),
        scroll: false,
        resize_parent: false,
        icon_clickable: false,
        tooltip_formatter: Some(Rc::new(|v: f64| format!("{}°", (v * 360.0).round() as i32))),
        ..Default::default()
    });
    slider.area.set_size_request(-1, 24);
    slider.area.set_hexpand(true);
    {
        let variant_id = args.variant_id.to_string();
        let value_label = value.clone();
        let over_background = theme_common::resolve_color("overBackground");
        slider.on_value_changed(move |new_value| {
            let new_angle = theme_common::round_i64(new_value * 360.0);
            theme_common::write_variant_prop(
                &variant_id,
                "gradientAngle",
                Value::Number(serde_json::Number::from(new_angle)),
            );
            value_label.set_markup(&format!(
                "<span foreground=\"{over_background}\" font_weight=\"700\">{new_angle}°</span>"
            ));
            angle_cell.set(theme_common::f64_from_i64(new_angle));
            icon_area.queue_draw();
        });
    }
    row.append(&slider.area);

    rect.set_child(&row);
    rect.overlay
}

fn build_radial_settings(
    cfg: Option<&Map<String, Value>>,
    args: &VariantEditorArgs<'_>,
) -> gtk4::Overlay {
    let rect = crate::components::StyledRect::new("common");
    rect.set_radius(crate::theme::styling_radius(-2));
    rect.overlay.set_size_request(-1, 100);
    let column = Box::new(Orientation::Vertical, 12);
    column.set_margin_start(12);
    column.set_margin_end(12);
    column.set_margin_top(12);
    column.set_margin_bottom(12);

    for (axis, key, fallback) in [
        ("X", "gradientCenterX", 0.5f64),
        ("Y", "gradientCenterY", 0.5),
    ] {
        let value = cfg
            .and_then(|c| c.get(key))
            .and_then(Value::as_f64)
            .unwrap_or(fallback);
        let row = Box::new(Orientation::Horizontal, 12);
        let axis_label = Label::new(Some(axis));
        // (`.tp-value-accent` is exactly 0/700/overprimary).
        axis_label.add_css_class("tp-value-accent");
        axis_label.set_size_request(20, -1);
        axis_label.set_valign(gtk4::Align::Center);
        row.append(&axis_label);

        let slider = StyledSlider::new(StyledSliderConfig {
            value: value.clamp(0.0, 1.0),
            scroll: false,
            resize_parent: false,
            icon_clickable: false,
            ..Default::default()
        });
        slider.area.set_size_request(-1, 20);
        slider.area.set_hexpand(true);
        let value_label = Label::new(None);
        value_label.add_css_class("tp-value");
        value_label.set_size_request(40, -1);
        value_label.set_halign(gtk4::Align::End);
        value_label.set_valign(gtk4::Align::Center);
        value_label.set_markup(&format!(
            "<span foreground=\"{}\" font_weight=\"700\">{}%</span>",
            theme_common::resolve_color("overBackground"),
            theme_common::round_i64(value * 100.0)
        ));
        row.append(&value_label);
        {
            let variant_id = args.variant_id.to_string();
            let key = key.to_string();
            let value_label = value_label.clone();
            let over_background = theme_common::resolve_color("overBackground");
            slider.on_value_changed(move |new_value| {
                theme_common::write_variant_prop(&variant_id, &key, json_number(new_value));
                value_label.set_markup(&format!(
                    "<span foreground=\"{over_background}\" font_weight=\"700\">{}%</span>",
                    theme_common::round_i64(new_value * 100.0)
                ));
            });
        }
        row.append(&slider.area);
        column.append(&row);
    }

    rect.set_child(&column);
    rect.overlay
}

#[allow(clippy::too_many_lines)]
fn build_halftone_settings(cfg: Option<&Map<String, Value>>, args: &VariantEditorArgs<'_>) -> Box {
    let column = Box::new(Orientation::Vertical, 8);
    column.set_hexpand(true);

    // Colour row (lines 506-540): dot + background.
    let colors_row = Box::new(Orientation::Horizontal, 8);
    let dot_color = cfg
        .and_then(|c| c.get("halftoneDotColor"))
        .and_then(Value::as_str)
        .unwrap_or("surface")
        .to_string();
    let bg_color = cfg
        .and_then(|c| c.get("halftoneBackgroundColor"))
        .and_then(Value::as_str)
        .unwrap_or("surface")
        .to_string();
    for (current, prop, label_key, title, circle) in [
        (
            dot_color.clone(),
            "halftoneDotColor",
            "theme.dot_color",
            "Select Dot Color",
            true,
        ),
        (
            bg_color.clone(),
            "halftoneBackgroundColor",
            "theme.background",
            "Select Background Color",
            false,
        ),
    ] {
        let current_for_btn = current.clone();
        let btn = color_button::build_color_button(&color_button::ColorButtonArgs {
            current_color: &current,
            label: &crate::shell::i18n::t(label_key),
            circle_preview: circle,
            compact: false,
            dialog_title: title,
            on_open: {
                let variant_id = args.variant_id.to_string();
                let prop = prop.to_string();
                let title = title.to_string();
                let on_structural_change = Rc::clone(&args.on_structural_change);
                let on_open_picker = Rc::clone(&args.on_open_picker);
                Rc::new(move |_names, _btn_title| {
                    let variant_id = variant_id.clone();
                    let prop = prop.clone();
                    let title = title.clone();
                    let on_structural_change = Rc::clone(&on_structural_change);
                    let on_open_picker = Rc::clone(&on_open_picker);
                    on_open_picker(
                        current_for_btn.clone(),
                        title,
                        Rc::new(move |color| {
                            theme_common::write_variant_prop(
                                &variant_id,
                                &prop,
                                Value::String(color),
                            );
                            on_structural_change();
                        }),
                    );
                })
            },
        });
        btn.overlay.set_hexpand(true);
        colors_row.append(&btn.overlay);
    }
    column.append(&colors_row);

    // Controls rect (lines 543-803): angle / dot size range / gradient range.
    let rect = crate::components::StyledRect::new("common");
    rect.set_radius(crate::theme::styling_radius(-2));
    rect.overlay.set_size_request(-1, 160);
    let controls = Box::new(Orientation::Vertical, 12);
    controls.set_margin_start(12);
    controls.set_margin_end(12);
    controls.set_margin_top(12);
    controls.set_margin_bottom(12);

    let angle = cfg
        .and_then(|c| c.get("gradientAngle"))
        .and_then(Value::as_f64)
        .unwrap_or(0.0);
    let dot_min = cfg
        .and_then(|c| c.get("halftoneDotMin"))
        .and_then(Value::as_f64)
        .unwrap_or(0.0);
    let dot_max = cfg
        .and_then(|c| c.get("halftoneDotMax"))
        .and_then(Value::as_f64)
        .unwrap_or(2.0);
    let start = cfg
        .and_then(|c| c.get("halftoneStart"))
        .and_then(Value::as_f64)
        .unwrap_or(0.0);
    let end = cfg
        .and_then(|c| c.get("halftoneEnd"))
        .and_then(Value::as_f64)
        .unwrap_or(1.0);

    // Angle row (lines 554-622).
    let angle_row = Box::new(Orientation::Horizontal, 12);
    let angle_cell = Rc::new(Cell::new(angle));
    let angle_icon_area = angle_icon(Rc::clone(&angle_cell), 18.0);
    angle_icon_area.set_size_request(24, 24);
    angle_icon_area.set_valign(gtk4::Align::Center);
    angle_row.append(&angle_icon_area);
    let angle_label = row_text(&crate::shell::i18n::t("theme.angle"), 60, true);
    angle_row.append(&angle_label);
    let angle_value = Label::new(None);
    angle_value.add_css_class("tp-value-accent");
    angle_value.set_size_request(40, -1);
    angle_value.set_halign(gtk4::Align::End);
    angle_value.set_valign(gtk4::Align::Center);
    angle_value.set_markup(&format!(
        "<span foreground=\"{}\">{angle}°</span>",
        theme_common::sr_item("overprimary")
    ));
    angle_row.append(&angle_value);
    {
        let variant_id = args.variant_id.to_string();
        let angle_value = angle_value.clone();
        let overprimary = theme_common::sr_item("overprimary");
        let slider = halftone_slider(angle / 360.0);
        slider.on_value_changed(move |new_value| {
            let new_angle = theme_common::round_i64(new_value * 360.0);
            theme_common::write_variant_prop(
                &variant_id,
                "gradientAngle",
                Value::Number(serde_json::Number::from(new_angle)),
            );
            angle_value.set_markup(&format!(
                "<span foreground=\"{overprimary}\">{new_angle}°</span>"
            ));
            angle_cell.set(theme_common::f64_from_i64(new_angle));
            angle_icon_area.queue_draw();
        });
        angle_row.append(&slider.area);
    }
    controls.append(&angle_row);

    // Dot size range (lines 624-715).
    let size_row = Box::new(Orientation::Horizontal, 12);
    let circle_icon = icon_label(icons::CIRCLE, 18.0, "overprimary");
    circle_icon.set_size_request(24, -1);
    size_row.append(&circle_icon);
    let size_label = row_text(&crate::shell::i18n::t("theme.size"), 60, true);
    size_row.append(&size_label);
    let dot_min_value = Label::new(None);
    dot_min_value.add_css_class("tp-faint");
    dot_min_value.set_opacity(0.7);
    dot_min_value.set_markup(&format!(
        "<span foreground=\"{}\">{dot_min:.1}</span>",
        theme_common::resolve_color("overBackground")
    ));
    size_row.append(&dot_min_value);
    let min_slider = halftone_slider(dot_min / 20.0);
    min_slider.area.set_hexpand(true);
    {
        let variant_id = args.variant_id.to_string();
        let dot_min_value = dot_min_value.clone();
        let over_background = theme_common::resolve_color("overBackground");
        min_slider.on_value_changed(move |new_value| {
            let new_val = new_value * 20.0;
            theme_common::write_variant_prop(&variant_id, "halftoneDotMin", json_number(new_val));
            dot_min_value.set_markup(&format!(
                "<span foreground=\"{over_background}\">{new_val:.1}</span>"
            ));
        });
    }
    size_row.append(&min_slider.area);
    let dash = faint_text("-");
    size_row.append(&dash);
    let dot_max_display = Label::new(None);
    dot_max_display.add_css_class("tp-faint");
    dot_max_display.set_opacity(0.7);
    dot_max_display.set_markup(&format!(
        "<span foreground=\"{}\">{dot_max:.1}</span>",
        theme_common::resolve_color("overBackground")
    ));
    let max_slider = halftone_slider(dot_max / 20.0);
    max_slider.area.set_hexpand(true);
    {
        let variant_id = args.variant_id.to_string();
        let dot_max_display = dot_max_display.clone();
        let over_background = theme_common::resolve_color("overBackground");
        max_slider.on_value_changed(move |new_value| {
            let new_val = new_value * 20.0;
            theme_common::write_variant_prop(&variant_id, "halftoneDotMax", json_number(new_val));
            dot_max_display.set_markup(&format!(
                "<span foreground=\"{over_background}\">{new_val:.1}</span>"
            ));
        });
    }
    size_row.append(&max_slider.area);
    size_row.append(&dot_max_display);
    controls.append(&size_row);

    // Gradient range (lines 717-802).
    let range_row = Box::new(Orientation::Horizontal, 12);
    let range_icon = icon_label(icons::RANGE, 18.0, "overprimary");
    range_icon.set_size_request(24, -1);
    range_row.append(&range_icon);
    let range_label = row_text(&crate::shell::i18n::t("theme.range"), 60, true);
    range_row.append(&range_label);
    let start_value = Label::new(None);
    start_value.add_css_class("tp-faint");
    start_value.set_opacity(0.7);
    start_value.set_markup(&format!(
        "<span foreground=\"{}\">{}%</span>",
        theme_common::resolve_color("overBackground"),
        theme_common::round_i64(start * 100.0)
    ));
    range_row.append(&start_value);
    let start_slider = halftone_slider(start);
    start_slider.area.set_hexpand(true);
    {
        let variant_id = args.variant_id.to_string();
        let start_value = start_value.clone();
        let over_background = theme_common::resolve_color("overBackground");
        start_slider.on_value_changed(move |new_value| {
            theme_common::write_variant_prop(&variant_id, "halftoneStart", json_number(new_value));
            start_value.set_markup(&format!(
                "<span foreground=\"{over_background}\">{}%</span>",
                theme_common::round_i64(new_value * 100.0)
            ));
        });
    }
    range_row.append(&start_slider.area);
    range_row.append(&faint_text("-"));
    let end_slider = halftone_slider(end);
    end_slider.area.set_hexpand(true);
    let end_value = Label::new(None);
    end_value.add_css_class("tp-faint");
    end_value.set_opacity(0.7);
    {
        let variant_id = args.variant_id.to_string();
        let over_background = theme_common::resolve_color("overBackground");
        end_value.set_markup(&format!(
            "<span foreground=\"{over_background}\">{}%</span>",
            theme_common::round_i64(end * 100.0)
        ));
        let end_value_for_cb = end_value.clone();
        end_slider.on_value_changed(move |new_value| {
            theme_common::write_variant_prop(&variant_id, "halftoneEnd", json_number(new_value));
            end_value_for_cb.set_markup(&format!(
                "<span foreground=\"{over_background}\">{}%</span>",
                theme_common::round_i64(new_value * 100.0)
            ));
        });
    }
    // label (was reversed — it broke the dot-size row's value/slider symmetry).
    range_row.append(&end_slider.area);
    range_row.append(&end_value);
    controls.append(&range_row);

    rect.set_child(&controls);
    column.append(&rect.overlay);
    column
}

/// Halftone sliders: no tooltip, no scroll, 20 px (lines 590-611 etc.).
fn halftone_slider(value: f64) -> StyledSlider {
    let slider = StyledSlider::new(StyledSliderConfig {
        value: value.clamp(0.0, 1.0),
        scroll: false,
        tooltip: false,
        resize_parent: false,
        icon_clickable: false,
        ..Default::default()
    });
    slider.area.set_size_request(-1, 20);
    slider
}

/// Rotated phosphor arrow used by the linear/halftone angle rows.
fn angle_icon(angle: Rc<Cell<f64>>, size_px: f64) -> DrawingArea {
    let area = DrawingArea::new();
    area.set_size_request(24, 24);
    let overprimary = theme_common::sr_item("overprimary");
    area.set_draw_func(move |_, cr, w, h| {
        let (r, g, b) = crate::theme::parse_hex_rgb(&overprimary);
        crate::components::draw_phosphor_icon(
            cr,
            f64::from(w) / 2.0,
            f64::from(h) / 2.0,
            icons::ARROW_DOWN,
            size_px,
            angle.get(),
            1.0,
            (r, g, b),
        );
    });
    area
}

fn icon_label(glyph: &str, size_px: f64, token: &str) -> Label {
    let label = Label::new(None);
    label.add_css_class("phosphor-icon");
    label.set_markup(&format!(
        "<span foreground=\"{}\" font_size=\"{}\">{glyph}</span>",
        theme_common::sr_item(token),
        size_px
    ));
    label.set_valign(gtk4::Align::Center);
    label
}

fn row_text(text: &str, width: i32, bold: bool) -> Label {
    let label = Label::new(None);
    label.add_css_class("tp-body");
    label.set_size_request(width, -1);
    label.set_halign(gtk4::Align::Start);
    label.set_valign(gtk4::Align::Center);
    let weight = if bold { "700" } else { "400" };
    label.set_markup(&format!(
        "<span foreground=\"{}\" font_weight=\"{weight}\">{}</span>",
        theme_common::resolve_color("overBackground"),
        glib::markup_escape_text(text)
    ));
    label
}

fn faint_text(text: &str) -> Label {
    let label = Label::new(Some(text));
    label.add_css_class("tp-body");
    label.set_opacity(0.5);
    label.set_valign(gtk4::Align::Center);
    label
}

#[cfg(test)]
#[path = "../../../test/surfaces/theme_edit/variant_editor/tests.rs"]
mod tests;
