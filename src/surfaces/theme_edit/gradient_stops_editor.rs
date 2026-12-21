//! `GradientStopsEditor` 1:1 —
//! lines): the gradient stop bar (add/reset buttons, linear-gradient
//! preview, draggable stop handles, double-click-to-add) plus the selected
//! stop editor (colour `ColorButton` + position input + delete button).
//!
//! one 40 px `DrawingArea` that paints the bar (h32, v-centred), the
//! connector lines and the stop circles; gestures hit-test the handles by
//! (`selectedStopIndex`, `draggingIndex`, `dragPosition`) lives above the
//! whole editor through `updateStops`.

use super::color_button;
use crate::components::StyledRect;
use crate::shell::icons;
use crate::surfaces::theme_common;
use gtk4::gdk;
use gtk4::glib;
use gtk4::prelude::*;
use gtk4::{Box, DrawingArea, Entry, Label, Orientation};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

pub struct GradientStopsEditorArgs<'a> {
    /// `variantId` — defaults-key lookup for the reset button.
    pub variant_id: &'a str,
    /// `stops` — `[color, position]` pairs from the variant config.
    pub stops: theme_common::StopList,
    /// `updateStops(newStops)` signal.
    pub on_update_stops: Rc<dyn Fn(theme_common::StopList)>,
    /// `openColorPickerRequested(colorNames, currentColor, dialogTitle,
    /// callback)` — the Rust callback captures the selected stop index, as
    pub on_open_picker: theme_common::PickerOpener,
}

// as a live root property across edits; in Rust every stop commit goes
// `on_update_stops` → parent `on_structural_change` → full rebuild → a fresh
// `GsState`, which would reset the selection to 0. Persisting per variant
// restores the selection across rebuilds (and across panel re-opens).
thread_local! {
    static SELECTED_STOP: RefCell<HashMap<String, i32>> =
        RefCell::new(HashMap::new());
}

#[derive(Default)]
struct GsState {
    selected_stop_index: Cell<i32>,
    dragging_index: Cell<i32>,
    drag_position: Cell<f64>,
    variant_id: String,
}

/// Fills `state.selected_stop_index` and persists it for the variant so the
/// parent rebuild (`on_structural_change`) restores the same selection.
fn set_selected_stop(state: &GsState, index: i32) {
    state.selected_stop_index.set(index);
    SELECTED_STOP.with(|m| m.borrow_mut().insert(state.variant_id.clone(), index));
}

pub fn build_gradient_stops_editor(args: &GradientStopsEditorArgs<'_>) -> Box {
    let stops = args.stops.clone();
    // Restore the selection from the per-variant map (default 0) so a parent
    // rebuild does not reset it — see `SELECTED_STOP`.
    let initial_selected =
        SELECTED_STOP.with(|m| m.borrow().get(args.variant_id).copied().unwrap_or(0));
    let state = Rc::new(GsState {
        selected_stop_index: Cell::new(initial_selected),
        variant_id: args.variant_id.to_string(),
        ..GsState::default()
    });

    let column = Box::new(Orientation::Vertical, 8);
    column.set_hexpand(true);

    let title_row = Box::new(Orientation::Horizontal, 8);
    let title = Label::new(Some(&format!(
        "{} ({})",
        crate::shell::i18n::t("theme.gradient_stops"),
        stops.len()
    )));
    title.add_css_class("tp-title");
    title.set_halign(gtk4::Align::Start);
    title_row.append(&title);
    let sep = Box::new(Orientation::Horizontal, 0);
    sep.add_css_class("tp-sep");
    sep.set_hexpand(true);
    sep.set_size_request(-1, 1);
    title_row.append(&sep);
    let stop_label = Label::new(Some(
        &crate::shell::i18n::t("theme.stop_n").replace("%1", "1"),
    ));
    stop_label.add_css_class("tp-accent");
    stop_label.set_halign(gtk4::Align::Start);
    title_row.append(&stop_label);
    column.append(&title_row);

    let bar_row = Box::new(Orientation::Horizontal, 16);
    bar_row.set_size_request(-1, 40);

    // Add button (lines 133-173): primary 32×32 radius(-4); opacity
    // enabled ? (hover ? 0.8 : 1.0) : 0.5; push `[lastColor, 1.0]`.
    let add_enabled = stops.len() < 8;
    let add = icon_button("primary", icons::PLUS, 16.0, add_enabled);
    add.overlay
        .set_tooltip_text(Some(&crate::shell::i18n::t("theme.add_stop")));
    {
        let stops = stops.clone();
        let on_update_stops = Rc::clone(&args.on_update_stops);
        let state = Rc::clone(&state);
        let gesture = gtk4::GestureClick::new();
        gesture.connect_released(move |g, _, _, _| {
            if g.current_button() != gdk::BUTTON_PRIMARY || stops.len() >= 8 {
                return;
            }
            let mut new_stops = stops.clone();
            let last_color = new_stops
                .last()
                .map_or_else(|| "surface".to_string(), |(c, _)| c.clone());
            new_stops.push((last_color, 1.0));
            set_selected_stop(&state, theme_common::state_index(new_stops.len() - 1));
            on_update_stops(new_stops);
        });
        add.overlay.add_controller(gesture);
    }
    bar_row.append(&add.overlay);

    // Gradient container (lines 176-375).
    let bar = gradient_bar(&stops, &state, args);
    bar_row.append(&bar);

    // Reset button (lines 377-409): `error` variant 32×32 radius(-4), broom
    // icon 16px in the item colour, hover opacity 0.8; click restores the
    // variant default gradient (`ThemeDefaults`) and resets the selection
    // to stop 0.
    {
        let reset = icon_button("error", icons::BROOM, 16.0, true);
        reset
            .overlay
            .set_tooltip_text(Some(&crate::shell::i18n::t("theme.reset_gradient")));
        reset.overlay.set_valign(gtk4::Align::Center);
        {
            let state = Rc::clone(&state);
            let on_update_stops = Rc::clone(&args.on_update_stops);
            let variant_id = args.variant_id.to_string();
            let gesture = gtk4::GestureClick::new();
            gesture.connect_released(move |g, _, _, _| {
                if g.current_button() == gdk::BUTTON_PRIMARY {
                    on_update_stops(theme_common::default_gradient(&variant_id));
                    set_selected_stop(&state, 0);
                }
            });
            reset.overlay.add_controller(gesture);
        }
        bar_row.append(&reset.overlay);
    }
    column.append(&bar_row);

    column.append(&build_stop_editor(&stops, &state, args));

    column
}

/// canvas: h32 gradient bar (radius(-4), 2 px `outline` border, 2 px inset
/// linear gradient), connector lines and stop circles with inner highlight.
// Paints the 40 px stop canvas (bar, connectors, handles) as one DrawingArea
// — gtk4-rs `Fixed` has no put/move bindings, so delegates are hit-tested.
#[allow(clippy::too_many_lines)]
fn gradient_bar(
    stops: &[(String, f64)],
    state: &Rc<GsState>,
    args: &GradientStopsEditorArgs<'_>,
) -> DrawingArea {
    let area = DrawingArea::new();
    area.set_hexpand(true);
    area.set_size_request(-1, 40);
    let stops = stops.to_vec();
    let state = Rc::clone(state);
    // The draw closure below takes ownership (`move`); the gesture blocks
    // afterwards need their own copies.
    let stops_draw = stops.clone();
    let state_draw = Rc::clone(&state);

    area.set_draw_func(move |_, cr, w, h| {
        let wf = f64::from(w);
        let hf = f64::from(h);
        let radius = crate::theme::styling_radius(-4);
        let bar_y = ((hf - 32.0) / 2.0).max(0.0);

        // Bar background + gradient fill (2 px inset canvas, lines 193-214).
        crate::surfaces::network::wifi::rounded_rect(cr, 0.0, bar_y, wf, 32.0, radius);
        let _ = cr.save();
        cr.clip();
        if !stops_draw.is_empty() {
            let inset = 2.0;
            let iw = (wf - inset * 2.0).max(0.0);
            let gradient = cairo::LinearGradient::new(inset, 0.0, inset + iw, 0.0);
            for (color, position) in &stops_draw {
                let (r, g, b) = crate::theme::parse_hex_rgb(&theme_common::resolve_color(color));
                gradient.add_color_stop_rgb(position.clamp(0.0, 1.0), r, g, b);
            }
            let _ = cr.set_source(&gradient);
            let _ = cr.fill();
        }
        let _ = cr.restore();

        // Bar border: 2 px `outline` (lines 189-190).
        let (br, bg, bb) = crate::theme::parse_hex_rgb(&theme_common::resolve_color("outline"));
        crate::surfaces::network::wifi::rounded_rect(cr, 1.0, bar_y + 1.0, wf - 2.0, 30.0, radius);
        cr.set_source_rgb(br, bg, bb);
        cr.set_line_width(2.0);
        let _ = cr.stroke();

        // Stop handles (lines 239-350): connector 2×6 top/bottom + 16 px
        // circle with 6 px highlight @ 0.6.
        let selected_index = state_draw.selected_stop_index.get();
        let dragging_index = state_draw.dragging_index.get();
        for (index, (color, position)) in stops_draw.iter().enumerate() {
            let index = theme_common::state_index(index);
            let pos = if dragging_index == index {
                state_draw.drag_position.get()
            } else {
                *position
            };
            let cx = (pos * wf).clamp(10.0, wf - 10.0);
            let selected = selected_index == index;

            // Connector lines.
            let (lr, lg, lb) =
                crate::theme::parse_hex_rgb(&theme_common::resolve_color(if selected {
                    "overprimary"
                } else {
                    "outline"
                }));
            cr.set_source_rgb(lr, lg, lb);
            cr.rectangle(cx - 1.0, 0.0, 2.0, 6.0);
            let _ = cr.fill();
            cr.rectangle(cx - 1.0, hf - 6.0, 2.0, 6.0);
            let _ = cr.fill();

            // Circle: colour fill + border (2 px selected / 1 px).
            let (fr, fg, fb) = crate::theme::parse_hex_rgb(&theme_common::resolve_color(color));
            let cy = hf / 2.0;
            cr.arc(cx, cy, 8.0, 0.0, std::f64::consts::TAU);
            cr.set_source_rgb(fr, fg, fb);
            let _ = cr.fill_preserve();
            let (bor_r, bor_g, bor_b) =
                crate::theme::parse_hex_rgb(&theme_common::resolve_color(if selected {
                    "overprimary"
                } else {
                    "outline"
                }));
            cr.set_source_rgb(bor_r, bor_g, bor_b);
            cr.set_line_width(if selected { 2.0 } else { 1.0 });
            let _ = cr.stroke();

            // Inner highlight: 6×6 radius 3, `Qt.lighter(color, 1.4)` @ 0.6.
            let (hr, hg, hb) = lighter(fr, fg, fb, 1.4);
            crate::surfaces::network::wifi::rounded_rect(cr, cx - 3.0, cy - 3.0, 6.0, 6.0, 3.0);
            cr.set_source_rgba(hr, hg, hb, 0.6);
            let _ = cr.fill();
        }
    });

    // Press: left → select + start drag; right/middle → delete (lines
    // 313-327). Release commits the drag (lines 338-348).
    {
        let stops = stops.clone();
        let state = Rc::clone(&state);
        let on_update_stops = Rc::clone(&args.on_update_stops);
        // The `pressed` closure takes ownership; `released` gets copies.
        let stops_rel = stops.clone();
        let state_rel = Rc::clone(&state);
        let on_update_stops_rel = Rc::clone(&on_update_stops);
        let gesture = gtk4::GestureClick::new();
        gesture.set_button(0);
        gesture.connect_pressed(move |g, _, x, _| {
            let area_width = g.widget().map_or(1.0, |w| f64::from(w.width())).max(1.0);
            let hit = hit_test_stop(&stops, x, area_width);
            let button = g.current_button();
            if button == gdk::BUTTON_PRIMARY {
                if let Some(index) = hit {
                    set_selected_stop(&state, index);
                    state.dragging_index.set(index);
                    state.drag_position.set(
                        stops
                            .get(theme_common::list_index(index))
                            .map_or(0.0, |(_, pos)| *pos),
                    );
                }
            } else if (button == gdk::BUTTON_SECONDARY || button == gdk::BUTTON_MIDDLE)
                && stops.len() > 1
                && let Some(index) = hit
            {
                let mut new_stops = stops.clone();
                new_stops.remove(theme_common::list_index(index));
                if state.selected_stop_index.get() >= theme_common::state_index(new_stops.len()) {
                    set_selected_stop(&state, theme_common::state_index(new_stops.len() - 1));
                }
                state.dragging_index.set(-1);
                on_update_stops(new_stops);
            }
        });
        gesture.connect_released(move |g, _, _, _| {
            if g.current_button() != gdk::BUTTON_PRIMARY {
                return;
            }
            let dragging = state_rel.dragging_index.get();
            if dragging < 0 {
                return;
            }
            let mut new_stops = stops_rel.clone();
            if let Some(stop) = new_stops.get_mut(theme_common::list_index(dragging)) {
                stop.1 = state_rel.drag_position.get();
            }
            state_rel.dragging_index.set(-1);
            on_update_stops_rel(new_stops);
        });
        area.add_controller(gesture);
    }

    // Drag motion (lines 329-336): position relative to the bar, rounded to
    // 1e-3; repaint moves only the handle (the canvas preview repaints on
    {
        let state = Rc::clone(&state);
        let motion = gtk4::EventControllerMotion::new();
        motion.connect_motion(move |m, x, _| {
            let dragging = state.dragging_index.get();
            if dragging < 0 {
                return;
            }
            let area_width = m.widget().map_or(1.0, |w| f64::from(w.width())).max(1.0);
            let pos = (x / area_width).clamp(0.0, 1.0);
            state.drag_position.set((pos * 1000.0).round() / 1000.0);
            if let Some(widget) = m.widget() {
                widget.queue_draw();
            }
        });
        area.add_controller(motion);
    }

    // Double-click adds the nearest-coloured stop (lines 354-374).
    {
        let stops = stops.clone();
        let on_update_stops = Rc::clone(&args.on_update_stops);
        let double = gtk4::GestureClick::new();
        double.set_button(gdk::BUTTON_PRIMARY);
        // gtk4-rs exposes no `set_n_presses`; the click count arrives as the
        double.connect_released(move |g, n_press, x, _| {
            if n_press < 2 {
                return;
            }
            if stops.len() >= 8 {
                return;
            }
            let area_width = g.widget().map_or(1.0, |w| f64::from(w.width())).max(1.0);
            let position = ((x / area_width) * 1000.0).round() / 1000.0;
            let mut nearest_color = stops
                .first()
                .map_or_else(|| "surface".to_string(), |(c, _)| c.clone());
            let mut min_dist = 1.0;
            for (color, pos) in &stops {
                let dist = (pos - position).abs();
                if dist < min_dist {
                    min_dist = dist;
                    nearest_color.clone_from(color);
                }
            }
            let mut new_stops = stops.clone();
            new_stops.push((nearest_color, position));
            new_stops.sort_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal));
            on_update_stops(new_stops);
        });
        area.add_controller(double);
    }

    area
}

/// hit if the press x is within ±10 px.
fn hit_test_stop(stops: &[(String, f64)], x: f64, width: f64) -> Option<i32> {
    stops.iter().enumerate().find_map(|(index, (_, pos))| {
        let cx = pos * width;
        if (x - cx).abs() <= 10.0 {
            Some(theme_common::state_index(index))
        } else {
            None
        }
    })
}

fn lighter(r: f64, g: f64, b: f64, factor: f64) -> (f64, f64, f64) {
    (
        (r * factor).min(1.0),
        (g * factor).min(1.0),
        (b * factor).min(1.0),
    )
}

/// hover 0.8).
fn icon_button(variant: &str, icon: &str, icon_size: f64, enabled: bool) -> StyledRect {
    let rect = StyledRect::new(variant);
    rect.set_radius(crate::theme::styling_radius(-4));
    rect.overlay.set_size_request(32, 32);
    rect.set_background_opacity(if enabled { 1.0 } else { 0.5 });
    let label = Label::new(None);
    label.add_css_class("phosphor-icon");
    label.set_markup(&format!(
        "<span foreground=\"{}\" font_size=\"{}\">{}</span>",
        rect.item_color(),
        icon_size,
        icon
    ));
    label.set_halign(gtk4::Align::Center);
    label.set_valign(gtk4::Align::Center);
    rect.set_child(&label);
    if enabled {
        let motion = gtk4::EventControllerMotion::new();
        let rect2 = rect.clone();
        motion.connect_enter(move |_, _, _| rect2.set_background_opacity(0.8));
        let rect3 = rect.clone();
        motion.connect_leave(move |_| rect3.set_background_opacity(1.0));
        rect.overlay.add_controller(motion);
    }
    rect
}

/// panel (input + delete).
// each control is a named block below.
#[allow(clippy::too_many_lines)]
fn build_stop_editor(
    stops: &[(String, f64)],
    state: &Rc<GsState>,
    args: &GradientStopsEditorArgs<'_>,
) -> Box {
    let row = Box::new(Orientation::Horizontal, 8);
    row.set_hexpand(true);

    let selected = state.selected_stop_index.get();
    let has_stop = selected >= 0 && theme_common::list_index(selected) < stops.len();
    let current_stop = has_stop.then(|| &stops[theme_common::list_index(selected)]);

    // Colour selector (lines 424-447): the callback captures the stop index
    let current_color = current_stop.map_or_else(|| "surface".to_string(), |(c, _)| c.clone());
    let color_btn = color_button::build_color_button(&color_button::ColorButtonArgs {
        current_color: &current_color,
        label: &crate::shell::i18n::t("theme.color"),
        circle_preview: false,
        compact: false,
        dialog_title: "Select Stop Color",
        on_open: {
            let selected = theme_common::list_index(selected);
            let stops = stops.to_vec();
            let on_update_stops = Rc::clone(&args.on_update_stops);
            let on_open_picker = Rc::clone(&args.on_open_picker);
            Rc::new(move |_names, _title| {
                let current = stops
                    .get(selected)
                    .map_or_else(|| "surface".to_string(), |(c, _)| c.clone());
                let stops_for_cb = stops.clone();
                let on_update_stops = Rc::clone(&on_update_stops);
                on_open_picker(
                    current,
                    "Select Stop Color".to_string(),
                    Rc::new(move |color| {
                        if selected < stops_for_cb.len() {
                            let mut new_stops = stops_for_cb.clone();
                            new_stops[selected] = (color, new_stops[selected].1);
                            on_update_stops(new_stops);
                        }
                    }),
                );
            })
        },
    });
    color_btn.overlay.set_hexpand(true);
    row.append(&color_btn.overlay);

    // Position + delete panel (lines 450-562): pane 100×56 radius(-1).
    let panel = StyledRect::new("pane");
    panel.set_radius(crate::theme::styling_radius(-1));
    panel.overlay.set_size_request(100, 56);
    let panel_column = Box::new(Orientation::Vertical, 4);
    panel_column.set_margin_start(6);
    panel_column.set_margin_end(6);
    panel_column.set_margin_top(6);
    panel_column.set_margin_bottom(6);

    let position_label = Label::new(None);
    position_label.add_css_class("tp-caption");
    position_label.set_halign(gtk4::Align::Center);
    position_label.set_opacity(0.6);
    position_label.set_markup(&format!(
        "<span foreground=\"{}\" font_weight=\"700\">{}</span>",
        panel.item_color(),
        glib::markup_escape_text(&crate::shell::i18n::t("theme.position"))
    ));
    panel_column.append(&position_label);

    let input_row = Box::new(Orientation::Horizontal, 4);
    input_row.set_hexpand(true);

    // Position input (lines 479-518): internalbg 24 px radius(-3),
    // monospace `fontSize(-1)`, centred; commit clamps 0..1, rounds 1e-3.
    let input_rect = StyledRect::new("internalbg");
    input_rect.set_radius(crate::theme::styling_radius(-3));
    input_rect.overlay.set_hexpand(true);
    input_rect.overlay.set_size_request(-1, 24);
    let entry = Entry::new();
    entry.add_css_class("tp-mono");
    entry.add_css_class("tp-position-input");
    entry.set_has_frame(false);
    entry.set_hexpand(true);
    gtk4::prelude::EditableExt::set_alignment(&entry, 0.5);
    let display_position = current_stop.map_or(0.0, |(_, pos)| *pos);
    entry.set_text(&format!("{display_position:.3}"));
    {
        let stops = stops.to_vec();
        let selected = theme_common::list_index(selected);
        let on_update_stops = Rc::clone(&args.on_update_stops);
        entry.connect_activate(move |entry| {
            if selected >= stops.len() {
                return;
            }
            let Ok(val) = entry.text().trim().parse::<f64>() else {
                return;
            };
            let val = (val.clamp(0.0, 1.0) * 1000.0).round() / 1000.0;
            let mut new_stops = stops.clone();
            new_stops[selected] = (new_stops[selected].0.clone(), val);
            on_update_stops(new_stops);
        });
    }
    input_rect.set_child(&entry);
    input_row.append(&input_rect.overlay);

    // Delete button (lines 521-559): 24×24 radius(-3), enabled when > 1
    // stop (opacity 1.0/0.3, focus variant on hover), trash 12 px.
    let enabled = stops.len() > 1;
    let delete = StyledRect::new("common");
    delete.set_radius(crate::theme::styling_radius(-3));
    delete.overlay.set_size_request(24, 24);
    delete.set_background_opacity(if enabled { 1.0 } else { 0.3 });
    let trash = Label::new(None);
    trash.add_css_class("phosphor-icon");
    trash.add_css_class("tp-trash-icon");
    trash.set_markup(&format!(
        "<span foreground=\"{}\">{}</span>",
        delete.item_color(),
        icons::TRASH
    ));
    trash.set_halign(gtk4::Align::Center);
    trash.set_valign(gtk4::Align::Center);
    delete.set_child(&trash);
    if enabled {
        let motion = gtk4::EventControllerMotion::new();
        let delete2 = delete.clone();
        motion.connect_enter(move |_, _, _| delete2.set_variant("focus"));
        let delete3 = delete.clone();
        motion.connect_leave(move |_| delete3.set_variant("common"));
        delete.overlay.add_controller(motion);
    }
    {
        let stops = stops.to_vec();
        let selected = theme_common::list_index(selected);
        let state = Rc::clone(state);
        let on_update_stops = Rc::clone(&args.on_update_stops);
        let gesture = gtk4::GestureClick::new();
        gesture.connect_released(move |g, _, _, _| {
            if g.current_button() != gdk::BUTTON_PRIMARY || !enabled || stops.len() <= 1 {
                return;
            }
            let mut new_stops = stops.clone();
            new_stops.remove(selected);
            // pre-splice length — equals `new_len - 1`.
            set_selected_stop(
                &state,
                theme_common::state_index(selected.min(new_stops.len().saturating_sub(1))),
            );
            on_update_stops(new_stops);
        });
        delete.overlay.add_controller(gesture);
    }
    input_row.append(&delete.overlay);

    panel_column.append(&input_row);
    panel.set_child(&panel_column);
    row.append(&panel.overlay);
    row
}

#[cfg(test)]
#[path = "../../../test/surfaces/theme_edit/gradient_stops_editor/tests.rs"]
mod tests;
