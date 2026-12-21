use gtk4::gdk;
use gtk4::gdk::prelude::GdkCairoContextExt;
use gtk4::gdk_pixbuf::Pixbuf;
use gtk4::glib;
use gtk4::prelude::*;
use gtk4::{
    Align, Application, ApplicationWindow, Box, Button, DrawingArea, EventControllerKey,
    GestureDrag, Label, Orientation, Overlay,
};
use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Tool {
    Brush,
    Rect,
    Circle,
    Line,
    Arrow,
    Crop,
}

#[derive(Clone, Debug)]
struct Stroke {
    tool: Tool,
    color: String,
    width: f64,
    filled: bool,
    start: (f64, f64),
    end: (f64, f64),
    points: Vec<(f64, f64)>,
}

struct State {
    path: PathBuf,
    image: Pixbuf,
    tool: Tool,
    color: String,
    filled: bool,
    zoom: f64,
    canvas: (f64, f64),
    strokes: Vec<Stroke>,
    redo: Vec<Stroke>,
    current: Option<Stroke>,
}

const COLORS: [&str; 5] = ["#ceb0ff", "#ff0055", "#00ffcc", "#ffff00", "#ffffff"];
type ToolButtonRefs = Rc<RefCell<Vec<(Tool, glib::WeakRef<Button>)>>>;

pub fn open(app: &Application, path: PathBuf, on_close: Rc<dyn Fn()>) {
    let Some(image) = crate::surfaces::dashboard::load_pixbuf_any_format(&path) else {
        return;
    };
    let state = Rc::new(RefCell::new(State {
        path,
        image,
        tool: Tool::Brush,
        color: COLORS[0].to_owned(),
        filled: false,
        zoom: 1.0,
        canvas: (1.0, 1.0),
        strokes: Vec::new(),
        redo: Vec::new(),
        current: None,
    }));

    let window = ApplicationWindow::new(app);
    window.set_title(Some("WiredOS // Screenshot Editor"));
    window.set_default_size(1100, 760);
    window.set_size_request(640, 480);

    let overlay = Overlay::new();
    overlay.add_css_class("screenshot-editor-window");
    let canvas = DrawingArea::new();
    canvas.set_hexpand(true);
    canvas.set_vexpand(true);
    canvas.set_cursor_from_name(Some("crosshair"));
    canvas.set_draw_func({
        let state = Rc::clone(&state);
        let window = window.downgrade();
        move |_, cr, width, height| {
            if let Some(window) = window.upgrade() {
                draw_editor(&state, &window, cr, width, height);
            }
        }
    });
    overlay.set_child(Some(&canvas));

    let toolbar = build_toolbar(&state, &canvas, &window);
    toolbar.set_halign(Align::Center);
    toolbar.set_valign(Align::Start);
    toolbar.set_margin_top(20);
    overlay.add_overlay(&toolbar);

    let footer = build_footer(&state, &canvas, &window, Rc::clone(&on_close));
    footer.set_halign(Align::Center);
    footer.set_valign(Align::End);
    footer.set_margin_bottom(24);
    overlay.add_overlay(&footer);

    install_canvas_input(&state, &canvas, &window);
    install_shortcuts(&state, &canvas, &window, Rc::clone(&on_close));
    let close_callback = Rc::clone(&on_close);
    window.connect_close_request(move |_| {
        close_callback();
        glib::Propagation::Proceed
    });
    window.set_child(Some(&overlay));
    window.present();
}

fn build_toolbar(
    state: &Rc<RefCell<State>>,
    canvas: &DrawingArea,
    window: &ApplicationWindow,
) -> Box {
    let toolbar = Box::new(Orientation::Horizontal, 12);
    toolbar.add_css_class("screenshot-editor-toolbar");
    let tools = [
        (
            Tool::Brush,
            crate::shell::icons::EDIT,
            "Lápiz / Pincel libre",
        ),
        (Tool::Rect, "", "Rectángulo"),
        (
            Tool::Circle,
            crate::shell::icons::CIRCLE,
            "Círculo / Elipse",
        ),
        (Tool::Line, crate::shell::icons::MINUS, "Línea"),
        (Tool::Arrow, crate::shell::icons::ARROW_RIGHT, "Flecha"),
    ];
    // border 2px), not a font glyph; it must repaint when the active tool or
    // the fill toggle changes.
    let rect_icon_slot: Rc<RefCell<Option<glib::WeakRef<DrawingArea>>>> =
        Rc::new(RefCell::new(None));
    let tool_buttons: ToolButtonRefs = Rc::new(RefCell::new(Vec::with_capacity(tools.len() + 1)));
    for (tool, icon, tooltip) in tools {
        let button = if tool == Tool::Rect {
            let (btn, icon_area) = rect_tool_button(state, tooltip);
            *rect_icon_slot.borrow_mut() = Some(icon_area.downgrade());
            btn
        } else {
            tool_button(icon, tooltip, tool == Tool::Brush)
        };
        let set_state = Rc::clone(state);
        let redraw = canvas.clone();
        let rect_slot = Rc::clone(&rect_icon_slot);
        button.connect_clicked({
            let buttons = Rc::clone(&tool_buttons);
            move |selected| {
                set_state.borrow_mut().tool = tool;
                for (candidate, widget) in buttons.borrow().iter() {
                    if let Some(widget) = widget.upgrade() {
                        set_selected(&widget, *candidate == tool);
                    }
                }
                set_selected(selected, true);
                redraw.queue_draw();
                if let Some(icon) = rect_slot.borrow().as_ref().and_then(|w| w.upgrade()) {
                    icon.queue_draw();
                }
            }
        });
        tool_buttons.borrow_mut().push((tool, button.downgrade()));
        toolbar.append(&button);
    }

    let fill = tool_button(crate::shell::icons::CIRCLE_HALF, "Relleno: Contorno", false);
    {
        let state = Rc::clone(state);
        let canvas = canvas.clone();
        let rect_slot = Rc::clone(&rect_icon_slot);
        fill.connect_clicked(move |button| {
            let filled = {
                let mut state = state.borrow_mut();
                state.filled = !state.filled;
                state.filled
            };
            // "Relleno: Contorno".
            button.set_tooltip_text(Some(if filled {
                "Relleno: Sólido"
            } else {
                "Relleno: Contorno"
            }));
            set_selected(button, filled);
            canvas.queue_draw();
            if let Some(icon) = rect_slot.borrow().as_ref().and_then(|w| w.upgrade()) {
                icon.queue_draw();
            }
        });
    }
    toolbar.append(&fill);
    toolbar.append(&separator());

    let crop = tool_button(crate::shell::icons::CROP, "Recortar imagen", false);
    tool_buttons
        .borrow_mut()
        .push((Tool::Crop, crop.downgrade()));
    let crop_state = Rc::clone(state);
    let crop_canvas = canvas.clone();
    let crop_rect_slot = Rc::clone(&rect_icon_slot);
    crop.connect_clicked({
        let buttons = Rc::clone(&tool_buttons);
        move |button| {
            crop_state.borrow_mut().tool = Tool::Crop;
            for (tool, widget) in buttons.borrow().iter() {
                if let Some(widget) = widget.upgrade() {
                    set_selected(&widget, *tool == Tool::Crop);
                }
            }
            set_selected(button, true);
            crop_canvas.queue_draw();
            if let Some(icon) = crop_rect_slot.borrow().as_ref().and_then(|w| w.upgrade()) {
                icon.queue_draw();
            }
        }
    });
    toolbar.append(&crop);
    toolbar.append(&separator());

    let swatches = Box::new(Orientation::Horizontal, 8);
    for color in COLORS {
        swatches.append(&color_swatch(color, state, canvas, &swatches));
    }
    let custom = Button::with_label("+");
    custom.set_tooltip_text(Some("Selector RGB / HEX avanzado"));
    custom.add_css_class("screenshot-editor-color-add");
    {
        let state_weak = Rc::downgrade(state);
        let canvas_weak = canvas.downgrade();
        let custom_weak = custom.downgrade();
        custom.connect_clicked(move |_| {
            let (Some(state), Some(canvas), Some(anchor)) = (
                state_weak.upgrade(),
                canvas_weak.upgrade(),
                custom_weak.upgrade(),
            ) else {
                return;
            };
            let _ = window;
            open_color_picker_popup(&anchor, &state, &canvas);
        });
    }
    swatches.append(&custom);
    toolbar.append(&swatches);
    toolbar.append(&separator());

    let undo = tool_button(
        crate::shell::icons::ARROW_COUNTER_CLOCKWISE,
        "Deshacer",
        false,
    );
    {
        let state = Rc::clone(state);
        let canvas = canvas.clone();
        undo.connect_clicked(move |_| {
            let mut state = state.borrow_mut();
            if let Some(stroke) = state.strokes.pop() {
                state.redo.push(stroke);
                canvas.queue_draw();
            }
        });
    }
    toolbar.append(&undo);
    let redo = tool_button(crate::shell::icons::SYNC, "Rehacer", false);
    {
        let state = Rc::clone(state);
        let canvas = canvas.clone();
        redo.connect_clicked(move |_| {
            let mut state = state.borrow_mut();
            if let Some(stroke) = state.redo.pop() {
                state.strokes.push(stroke);
                canvas.queue_draw();
            }
        });
    }
    toolbar.append(&redo);
    toolbar
}

fn build_footer(
    state: &Rc<RefCell<State>>,
    canvas: &DrawingArea,
    window: &ApplicationWindow,
    on_close: Rc<dyn Fn()>,
) -> Box {
    let footer = Box::new(Orientation::Horizontal, 12);
    footer.add_css_class("screenshot-editor-toolbar");

    let zoom_out = tool_button(crate::shell::icons::MINUS, "Alejar zoom", false);
    {
        let state = Rc::clone(state);
        let canvas = canvas.clone();
        zoom_out.connect_clicked(move |_| {
            let mut state = state.borrow_mut();
            state.zoom = (state.zoom - 0.25).max(0.25);
            canvas.queue_draw();
        });
    }
    footer.append(&zoom_out);

    let zoom_in = tool_button(crate::shell::icons::PLUS, "Acercar zoom", false);
    {
        let state = Rc::clone(state);
        let canvas = canvas.clone();
        zoom_in.connect_clicked(move |_| {
            let mut state = state.borrow_mut();
            state.zoom = (state.zoom + 0.25).min(3.0);
            canvas.queue_draw();
        });
    }
    footer.append(&zoom_in);

    let rotate = tool_button(crate::shell::icons::FLIP_X, "Rotar 90°", false);
    {
        let path = state.borrow().path.to_string_lossy().into_owned();
        let state = Rc::clone(state);
        let canvas = canvas.clone();
        rotate.connect_clicked(move |_| {
            let path = path.clone();
            let state = Rc::clone(&state);
            let canvas = canvas.clone();
            crate::shell::backend::async_call(
                "screenshot.rotate",
                serde_json::json!({"path": path}),
                move |response| {
                    if response.is_ok_and(|value| value["success"].as_bool() == Some(true)) {
                        refresh_image(&state, &canvas);
                    }
                },
            );
        });
    }
    footer.append(&rotate);

    let copy = tool_button(
        crate::shell::icons::COPY,
        &crate::shell::i18n::t("common.copy"),
        false,
    );
    {
        let path = state.borrow().path.to_string_lossy().into_owned();
        copy.connect_clicked(move |_| {
            crate::shell::backend::async_call(
                "clipboard.setImagePath",
                serde_json::json!({"path": path, "mime": "image/png"}),
                |_| {},
            );
        });
    }
    footer.append(&copy);

    let save = tool_button(
        crate::shell::icons::DISK,
        &crate::shell::i18n::t("common.save_close"),
        true,
    );
    {
        let state = Rc::clone(state);
        let window = window.downgrade();
        let on_close = Rc::clone(&on_close);
        save.connect_clicked(move |_| save_and_close(&state, &window, &on_close));
    }
    footer.append(&save);

    let clear = tool_button(crate::shell::icons::BROOM, "Limpiar anotaciones", false);
    {
        let state = Rc::clone(state);
        let canvas = canvas.clone();
        clear.connect_clicked(move |_| {
            let mut state = state.borrow_mut();
            state.strokes.clear();
            state.redo.clear();
            state.current = None;
            canvas.queue_draw();
        });
    }
    footer.append(&clear);

    let trash = tool_button(
        crate::shell::icons::TRASH,
        &crate::shell::i18n::t("common.delete"),
        false,
    );
    trash.add_css_class("trash");
    {
        let path = state.borrow().path.to_string_lossy().into_owned();
        let window = window.downgrade();
        let on_close = Rc::clone(&on_close);
        trash.connect_clicked(move |_| {
            crate::shell::backend::async_call(
                "screenshot.delete",
                serde_json::json!({"path": path}),
                |_| {},
            );
            finish_editor(&window, &on_close);
        });
    }
    footer.append(&trash);

    let close = tool_button(crate::shell::icons::CANCEL, "Cerrar", false);
    {
        let window = window.downgrade();
        close.connect_clicked(move |_| {
            if let Some(window) = window.upgrade() {
                window.close();
            }
        });
    }
    footer.append(&close);
    footer
}

fn tool_button(icon: &str, tooltip: &str, selected: bool) -> Button {
    let button = Button::new();
    button.set_size_request(36, 36);
    button.set_tooltip_text(Some(tooltip));
    button.add_css_class("screenshot-editor-tool-btn");
    if selected {
        button.add_css_class("selected");
    }
    let label = Label::new(Some(icon));
    label.add_css_class("qml-action-icon");
    button.set_child(Some(&label));
    button
}

/// Fill: `fillShape ? (activeTool === "rect" ? surface : overBackground) :
/// transparent`; border: `activeTool === "rect" ? surface : overBackground`.
/// Stroke is centred on the path, so the 2px border is drawn inset 1px with
fn rect_tool_button(state: &Rc<RefCell<State>>, tooltip: &str) -> (Button, DrawingArea) {
    let button = Button::new();
    button.set_size_request(36, 36);
    button.set_tooltip_text(Some(tooltip));
    button.add_css_class("screenshot-editor-tool-btn");
    let icon = DrawingArea::new();
    icon.set_content_width(13);
    icon.set_content_height(13);
    let state = Rc::clone(state);
    icon.set_draw_func(move |_, cr, _w, _h| {
        let st = state.borrow();
        let active = st.tool == Tool::Rect;
        let palette = crate::theme::ThemePalette::load();
        let (sr, sg, sb) = crate::theme::parse_hex_rgb(&palette.surface);
        let (br, bg, bb) = crate::theme::parse_hex_rgb(&palette.over_background);
        let rect_path = |cr: &cairo::Context| {
            let pi2 = std::f64::consts::FRAC_PI_2;
            cr.new_sub_path();
            cr.arc(11.0, 2.0, 1.0, -pi2, 0.0);
            cr.arc(11.0, 11.0, 1.0, 0.0, pi2);
            cr.arc(2.0, 11.0, 1.0, pi2, 2.0 * pi2);
            cr.arc(2.0, 2.0, 1.0, 2.0 * pi2, 3.0 * pi2);
            cr.close_path();
        };
        if st.filled {
            let (fr, fg, fb) = if active { (sr, sg, sb) } else { (br, bg, bb) };
            cr.set_source_rgb(fr, fg, fb);
            rect_path(cr);
            let _ = cr.fill_preserve();
        }
        let (lr, lg, lb) = if active { (sr, sg, sb) } else { (br, bg, bb) };
        cr.set_source_rgb(lr, lg, lb);
        cr.set_line_width(2.0);
        rect_path(cr);
        let _ = cr.stroke();
    });
    button.set_child(Some(&icon));
    (button, icon)
}

fn set_selected(button: &Button, selected: bool) {
    if selected {
        button.add_css_class("selected");
    } else {
        button.remove_css_class("selected");
    }
}

fn separator() -> gtk4::Separator {
    let separator = gtk4::Separator::new(Orientation::Vertical);
    separator.set_size_request(1, 24);
    separator.add_css_class("screenshot-editor-sep");
    separator
}

fn color_swatch(
    color: &'static str,
    state: &Rc<RefCell<State>>,
    canvas: &DrawingArea,
    swatches: &Box,
) -> DrawingArea {
    let swatch = DrawingArea::new();
    swatch.set_content_width(22);
    swatch.set_content_height(22);
    swatch.set_cursor_from_name(Some("pointer"));
    swatch.set_draw_func({
        let state = Rc::clone(state);
        move |_, cr, width, height| {
            let selected = state.borrow().color == color;
            let (red, green, blue) = crate::theme::parse_hex_rgb(color);
            // selected → centred stroke centreline r = 11-1 = 10; border 1px
            // otherwise → centreline r = 11-0.5 = 10.5. Both keep the outer
            // edge at exactly 11px.
            cr.arc(
                width as f64 / 2.0,
                height as f64 / 2.0,
                if selected { 10.0 } else { 10.5 },
                0.0,
                std::f64::consts::TAU,
            );
            cr.set_source_rgb(red, green, blue);
            let _ = cr.fill_preserve();
            if selected {
                cr.set_source_rgb(1.0, 1.0, 1.0);
                cr.set_line_width(2.0);
            } else {
                cr.set_source_rgba(0.0, 0.0, 0.0, 0.4);
                cr.set_line_width(1.0);
            }
            let _ = cr.stroke();
        }
    });
    let click = gtk4::GestureClick::new();
    click.connect_released({
        let state = Rc::clone(state);
        let canvas = canvas.clone();
        let swatches = swatches.downgrade();
        move |_, _, _, _| {
            state.borrow_mut().color = color.to_owned();
            canvas.queue_draw();
            if let Some(swatches) = swatches.upgrade() {
                swatches.queue_draw();
            }
        }
    });
    swatch.add_controller(click);
    swatch
}

fn parse_rgb_hex(hex: &str) -> Option<(u8, u8, u8)> {
    let clean = hex.trim().trim_start_matches('#');
    let bytes = clean.as_bytes();
    if bytes.len() != 6 {
        return None;
    }
    let r = u8::from_str_radix(std::str::from_utf8(&bytes[0..2]).ok()?, 16).ok()?;
    let g = u8::from_str_radix(std::str::from_utf8(&bytes[2..4]).ok()?, 16).ok()?;
    let b = u8::from_str_radix(std::str::from_utf8(&bytes[4..6]).ok()?, 16).ok()?;
    Some((r, g, b))
}

fn format_rgb_hex(r: u8, g: u8, b: u8) -> String {
    format!("#{r:02x}{g:02x}{b:02x}")
}

fn contrast_text_hex(r: u8, g: u8, b: u8) -> &'static str {
    let lum = (f64::from(r) * 0.299 + f64::from(g) * 0.587 + f64::from(b) * 0.114) / 255.0;
    if lum > 0.5 { "#000000" } else { "#ffffff" }
}

fn open_color_picker_popup(anchor: &Button, state: &Rc<RefCell<State>>, canvas: &DrawingArea) {
    let initial = parse_rgb_hex(&state.borrow().color).unwrap_or((206, 176, 255));
    let picked = Rc::new(std::cell::Cell::new(initial));
    let syncing = Rc::new(std::cell::Cell::new(false));

    let popover = gtk4::Popover::new();
    popover.set_parent(anchor);
    popover.set_has_arrow(false);
    popover.set_autohide(true);
    popover.set_size_request(260, 310);
    popover.add_css_class("color-picker-popup");

    let root = Box::new(Orientation::Vertical, 10);

    let title = Label::new(Some("SELECT COLOR // RGB & HEX"));
    title.set_halign(Align::Start);
    title.add_css_class("color-picker-title");
    root.append(&title);

    // Preview Box (height 32, radius Styling.radius(2), 1px outlineVariant)
    let roundness = crate::shell::config::WiredConfig::qml_theme_integer("roundness", 16);
    let preview_radius = if roundness > 0 {
        (roundness + 2).max(0) as f64
    } else {
        0.0
    };
    let outline_rgb =
        crate::theme::parse_hex_rgb(&crate::theme::ThemePalette::load().outline_variant);
    let preview_area = DrawingArea::new();
    preview_area.set_hexpand(true);
    preview_area.set_size_request(-1, 32);
    let picked_draw = Rc::downgrade(&picked);
    preview_area.set_draw_func(move |_, cr, w, h| {
        let Some(p) = picked_draw.upgrade() else {
            return;
        };
        let (r, g, b) = p.get();
        let (wf, hf) = (f64::from(w), f64::from(h));
        let rad = preview_radius.min(wf / 2.0).min(hf / 2.0);
        let pi2 = std::f64::consts::FRAC_PI_2;
        cr.new_sub_path();
        cr.arc(wf - rad, rad, rad, -pi2, 0.0);
        cr.arc(wf - rad, hf - rad, rad, 0.0, pi2);
        cr.arc(rad, hf - rad, rad, pi2, 2.0 * pi2);
        cr.arc(rad, rad, rad, 2.0 * pi2, 3.0 * pi2);
        cr.close_path();
        cr.set_source_rgb(
            f64::from(r) / 255.0,
            f64::from(g) / 255.0,
            f64::from(b) / 255.0,
        );
        let _ = cr.fill_preserve();
        cr.set_source_rgb(outline_rgb.0, outline_rgb.1, outline_rgb.2);
        cr.set_line_width(1.0);
        let _ = cr.stroke();
    });

    let preview_label = Label::new(Some(&format_rgb_hex(initial.0, initial.1, initial.2)));
    preview_label.add_css_class("color-picker-preview-text");
    preview_label.set_halign(Align::Center);
    preview_label.set_valign(Align::Center);
    let preview_overlay = Overlay::new();
    preview_overlay.set_child(Some(&preview_area));
    preview_overlay.add_overlay(&preview_label);
    root.append(&preview_overlay);

    let make_channel = |name: &str, css: &str, init_val: u8| {
        let row = Box::new(Orientation::Horizontal, 8);
        let ch = Label::new(Some(name));
        ch.set_width_request(16);
        ch.add_css_class(css);
        let scale = gtk4::Scale::with_range(Orientation::Horizontal, 0.0, 255.0, 1.0);
        scale.set_hexpand(true);
        scale.set_draw_value(false);
        scale.set_value(f64::from(init_val));
        let val = Label::new(Some(&init_val.to_string()));
        val.set_width_request(28);
        val.set_xalign(1.0);
        val.add_css_class("color-picker-val");
        row.append(&ch);
        row.append(&scale);
        row.append(&val);
        (row, scale, val)
    };

    let (row_r, scale_r, val_r) = make_channel("R", "color-picker-ch-r", initial.0);
    let (row_g, scale_g, val_g) = make_channel("G", "color-picker-ch-g", initial.1);
    let (row_b, scale_b, val_b) = make_channel("B", "color-picker-ch-b", initial.2);
    root.append(&row_r);
    root.append(&row_g);
    root.append(&row_b);

    let hex_row = Box::new(Orientation::Horizontal, 8);
    let hex_lbl = Label::new(Some("HEX:"));
    hex_lbl.add_css_class("color-picker-hex-lbl");
    let hex_entry = gtk4::Entry::new();
    hex_entry.set_hexpand(true);
    hex_entry.set_text(&format_rgb_hex(initial.0, initial.1, initial.2));
    hex_entry.add_css_class("color-picker-hex-entry");
    hex_row.append(&hex_lbl);
    hex_row.append(&hex_entry);
    root.append(&hex_row);

    let apply_btn = Button::with_label("APPLY COLOR");
    apply_btn.set_hexpand(true);
    apply_btn.add_css_class("color-picker-apply");
    root.append(&apply_btn);

    let sync_ui = {
        let picked = Rc::downgrade(&picked);
        let syncing = Rc::downgrade(&syncing);
        let preview_area = preview_area.downgrade();
        let preview_label = preview_label.downgrade();
        let scale_r = scale_r.downgrade();
        let scale_g = scale_g.downgrade();
        let scale_b = scale_b.downgrade();
        let val_r = val_r.downgrade();
        let val_g = val_g.downgrade();
        let val_b = val_b.downgrade();
        let hex_entry = hex_entry.downgrade();
        Rc::new(
            move |(r, g, b): (u8, u8, u8), update_sliders: bool, update_entry: bool| {
                let (Some(picked), Some(syncing)) = (picked.upgrade(), syncing.upgrade()) else {
                    return;
                };
                picked.set((r, g, b));
                syncing.set(true);
                let hex = format_rgb_hex(r, g, b);
                if let Some(pl) = preview_label.upgrade() {
                    let text_col = contrast_text_hex(r, g, b);
                    pl.set_markup(&format!("<span foreground=\"{text_col}\">{hex}</span>"));
                }
                if let Some(pa) = preview_area.upgrade() {
                    pa.queue_draw();
                }
                if update_sliders {
                    if let Some(s) = scale_r.upgrade() {
                        s.set_value(f64::from(r));
                    }
                    if let Some(s) = scale_g.upgrade() {
                        s.set_value(f64::from(g));
                    }
                    if let Some(s) = scale_b.upgrade() {
                        s.set_value(f64::from(b));
                    }
                }
                if let Some(v) = val_r.upgrade() {
                    v.set_text(&r.to_string());
                }
                if let Some(v) = val_g.upgrade() {
                    v.set_text(&g.to_string());
                }
                if let Some(v) = val_b.upgrade() {
                    v.set_text(&b.to_string());
                }
                if update_entry && let Some(e) = hex_entry.upgrade() {
                    e.set_text(&hex);
                }
                syncing.set(false);
            },
        )
    };
    sync_ui(initial, false, false);

    let wire_slider = |scale: &gtk4::Scale, channel: usize| {
        let picked_w = Rc::downgrade(&picked);
        let syncing_w = Rc::downgrade(&syncing);
        let sync_w = Rc::downgrade(&sync_ui);
        scale.connect_value_changed(move |s| {
            let (Some(picked), Some(syncing), Some(sync)) =
                (picked_w.upgrade(), syncing_w.upgrade(), sync_w.upgrade())
            else {
                return;
            };
            if syncing.get() {
                return;
            }
            let v = s.value().round().clamp(0.0, 255.0) as u8;
            let mut rgb = picked.get();
            match channel {
                0 => rgb.0 = v,
                1 => rgb.1 = v,
                _ => rgb.2 = v,
            }
            sync(rgb, false, true);
        });
    };
    wire_slider(&scale_r, 0);
    wire_slider(&scale_g, 1);
    wire_slider(&scale_b, 2);

    {
        let sync_w = Rc::downgrade(&sync_ui);
        hex_entry.connect_activate(move |entry| {
            if let (Some(rgb), Some(sync)) = (parse_rgb_hex(&entry.text()), sync_w.upgrade()) {
                sync(rgb, true, true);
            }
        });
    }

    {
        let state_w = Rc::downgrade(state);
        let canvas_w = canvas.downgrade();
        let picked_w = Rc::downgrade(&picked);
        let pop_w = popover.downgrade();
        apply_btn.connect_clicked(move |_| {
            if let (Some(st), Some(cv), Some(p), Some(pop)) = (
                state_w.upgrade(),
                canvas_w.upgrade(),
                picked_w.upgrade(),
                pop_w.upgrade(),
            ) {
                let (r, g, b) = p.get();
                st.borrow_mut().color = format_rgb_hex(r, g, b);
                cv.queue_draw();
                pop.popdown();
            }
        });
    }

    // Keep the callback alive for the popup lifetime; signal handlers only hold Weak refs.
    let _sync_ui_lifetime = Rc::clone(&sync_ui);
    let pop_close = popover.downgrade();
    popover.connect_closed(move |_| {
        let _keep_sync_alive = &_sync_ui_lifetime;
        if let Some(pop) = pop_close.upgrade() {
            pop.unparent();
        }
    });

    popover.set_child(Some(&root));
    popover.popup();
}

fn install_canvas_input(
    state: &Rc<RefCell<State>>,
    canvas: &DrawingArea,
    window: &ApplicationWindow,
) {
    let drag = GestureDrag::new();
    drag.connect_drag_begin({
        let state = Rc::clone(state);
        let canvas = canvas.downgrade();
        let window = window.downgrade();
        move |_, x, y| {
            let (Some(canvas), Some(window)) = (canvas.upgrade(), window.upgrade()) else {
                return;
            };
            let mut state = state.borrow_mut();
            state.redo.clear();
            let point = canvas_point(&state, &window, &canvas, x, y);
            state.current = Some(Stroke {
                tool: state.tool,
                color: state.color.clone(),
                width: if state.tool == Tool::Crop { 2.0 } else { 4.0 },
                filled: state.filled,
                start: point,
                end: point,
                points: vec![point],
            });
            canvas.queue_draw();
        }
    });
    drag.connect_drag_update({
        let state = Rc::clone(state);
        let canvas = canvas.downgrade();
        let window = window.downgrade();
        move |_, dx, dy| {
            let (Some(canvas), Some(window)) = (canvas.upgrade(), window.upgrade()) else {
                return;
            };
            let mut state = state.borrow_mut();
            let Some(start) = state.current.as_ref().map(|stroke| stroke.start) else {
                return;
            };
            let start_widget = canvas_widget_point(&state, &window, &canvas, start);
            let point = canvas_point(
                &state,
                &window,
                &canvas,
                start_widget.0 + dx,
                start_widget.1 + dy,
            );
            if let Some(stroke) = state.current.as_mut() {
                stroke.end = point;
                if stroke.tool == Tool::Brush {
                    stroke.points.push(point);
                }
            }
            canvas.queue_draw();
        }
    });
    drag.connect_drag_end({
        let state = Rc::clone(state);
        let canvas = canvas.downgrade();
        let window = window.downgrade();
        move |_, dx, dy| {
            let (Some(canvas), Some(window)) = (canvas.upgrade(), window.upgrade()) else {
                return;
            };
            let mut state_mut = state.borrow_mut();
            let Some(mut stroke) = state_mut.current.take() else {
                return;
            };
            let start_widget = canvas_widget_point(&state_mut, &window, &canvas, stroke.start);
            stroke.end = canvas_point(
                &state_mut,
                &window,
                &canvas,
                start_widget.0 + dx,
                start_widget.1 + dy,
            );
            if stroke.tool == Tool::Brush {
                stroke.points.push(stroke.end);
            }
            if stroke.tool == Tool::Crop {
                let crop = crop_request(&state_mut, &stroke);
                let path = state_mut.path.to_string_lossy().into_owned();
                drop(state_mut);
                canvas.queue_draw();
                if let Some((x, y, width, height)) = crop {
                    let state = Rc::clone(&state);
                    let canvas = canvas.clone();
                    crate::shell::backend::async_call(
                        "screenshot.crop",
                        serde_json::json!({"path": path, "x": x, "y": y, "width": width, "height": height}),
                        move |result| {
                            if result.is_ok_and(|value| value["success"].as_bool() == Some(true)) {
                                state.borrow_mut().strokes.clear();
                                state.borrow_mut().redo.clear();
                                refresh_image(&state, &canvas);
                            }
                        },
                    );
                }
                return;
            }
            state_mut.strokes.push(stroke);
            drop(state_mut);
            canvas.queue_draw();
        }
    });
    canvas.add_controller(drag);
}

fn canvas_point(
    state: &State,
    window: &ApplicationWindow,
    canvas: &DrawingArea,
    x: f64,
    y: f64,
) -> (f64, f64) {
    let allocation = (canvas.width() as f64, canvas.height() as f64);
    let (canvas_width, canvas_height) = canvas_dimensions(state, window);
    let zoom = state.zoom;
    (
        (x - (allocation.0 - canvas_width * zoom) / 2.0) / zoom,
        (y - (allocation.1 - canvas_height * zoom) / 2.0) / zoom,
    )
}

fn canvas_widget_point(
    state: &State,
    window: &ApplicationWindow,
    canvas: &DrawingArea,
    point: (f64, f64),
) -> (f64, f64) {
    let allocation = (canvas.width() as f64, canvas.height() as f64);
    let (canvas_width, canvas_height) = canvas_dimensions(state, window);
    (
        (allocation.0 - canvas_width * state.zoom) / 2.0 + point.0 * state.zoom,
        (allocation.1 - canvas_height * state.zoom) / 2.0 + point.1 * state.zoom,
    )
}

fn canvas_dimensions(state: &State, window: &ApplicationWindow) -> (f64, f64) {
    (
        (window.width().max(1) as f64 * 0.85).min(state.image.width() as f64),
        (window.height().max(1) as f64 * 0.75).min(state.image.height() as f64),
    )
}

fn draw_editor(
    state: &Rc<RefCell<State>>,
    window: &ApplicationWindow,
    cr: &cairo::Context,
    width: i32,
    height: i32,
) {
    let mut state = state.borrow_mut();
    let (canvas_width, canvas_height) = canvas_dimensions(&state, window);
    state.canvas = (canvas_width, canvas_height);
    let origin = (
        (width as f64 - canvas_width * state.zoom) / 2.0,
        (height as f64 - canvas_height * state.zoom) / 2.0,
    );
    let _ = cr.save();
    cr.translate(origin.0, origin.1);
    cr.scale(state.zoom, state.zoom);

    let image_width = state.image.width() as f64;
    let image_height = state.image.height() as f64;
    let fit = (canvas_width / image_width).min(canvas_height / image_height);
    let drawn_width = image_width * fit;
    let drawn_height = image_height * fit;
    let _ = cr.save();
    cr.translate(
        (canvas_width - drawn_width) / 2.0,
        (canvas_height - drawn_height) / 2.0,
    );
    cr.scale(fit, fit);
    cr.set_source_pixbuf(&state.image, 0.0, 0.0);
    let _ = cr.paint();
    let _ = cr.restore();

    for stroke in &state.strokes {
        draw_stroke(cr, stroke);
    }
    if let Some(stroke) = state.current.as_ref() {
        draw_stroke(cr, stroke);
    }
    let _ = cr.restore();
}

fn draw_stroke(cr: &cairo::Context, stroke: &Stroke) {
    let (red, green, blue) = crate::theme::parse_hex_rgb(&stroke.color);
    cr.set_source_rgb(red, green, blue);
    cr.set_line_width(stroke.width);
    cr.set_line_cap(cairo::LineCap::Round);
    cr.set_line_join(cairo::LineJoin::Round);
    let (x1, y1) = stroke.start;
    let (x2, y2) = stroke.end;
    match stroke.tool {
        Tool::Brush => {
            if let Some((x, y)) = stroke.points.first() {
                cr.move_to(*x, *y);
                for (x, y) in stroke.points.iter().skip(1) {
                    cr.line_to(*x, *y);
                }
                let _ = cr.stroke();
            }
        }
        Tool::Rect => {
            let (x, y, width, height) = normalized_rect((x1, y1), (x2, y2));
            cr.rectangle(x, y, width, height);
            if stroke.filled {
                let _ = cr.fill();
            } else {
                let _ = cr.stroke();
            }
        }
        Tool::Circle => {
            let rx = (x2 - x1).abs() / 2.0;
            let ry = (y2 - y1).abs() / 2.0;
            let _ = cr.save();
            cr.translate((x1 + x2) / 2.0, (y1 + y2) / 2.0);
            cr.scale(rx.max(0.001), ry.max(0.001));
            cr.arc(0.0, 0.0, 1.0, 0.0, std::f64::consts::TAU);
            let _ = cr.restore();
            if stroke.filled {
                let _ = cr.fill();
            } else {
                let _ = cr.stroke();
            }
        }
        Tool::Line => {
            cr.move_to(x1, y1);
            cr.line_to(x2, y2);
            let _ = cr.stroke();
        }
        Tool::Arrow => {
            cr.move_to(x1, y1);
            cr.line_to(x2, y2);
            let _ = cr.stroke();
            let angle = (y2 - y1).atan2(x2 - x1);
            let head = 14.0;
            cr.move_to(x2, y2);
            cr.line_to(
                x2 - head * (angle - std::f64::consts::FRAC_PI_6).cos(),
                y2 - head * (angle - std::f64::consts::FRAC_PI_6).sin(),
            );
            cr.line_to(
                x2 - head * (angle + std::f64::consts::FRAC_PI_6).cos(),
                y2 - head * (angle + std::f64::consts::FRAC_PI_6).sin(),
            );
            cr.close_path();
            let _ = cr.fill();
        }
        Tool::Crop => {
            let (x, y, width, height) = normalized_rect((x1, y1), (x2, y2));
            cr.set_source_rgba(206.0 / 255.0, 176.0 / 255.0, 1.0, 0.18);
            cr.rectangle(x, y, width, height);
            let _ = cr.fill_preserve();
            cr.set_source_rgb(206.0 / 255.0, 176.0 / 255.0, 1.0);
            cr.set_line_width(2.0);
            let _ = cr.stroke();
        }
    }
}

fn normalized_rect(a: (f64, f64), b: (f64, f64)) -> (f64, f64, f64, f64) {
    (
        a.0.min(b.0),
        a.1.min(b.1),
        (a.0 - b.0).abs(),
        (a.1 - b.1).abs(),
    )
}

fn crop_request(state: &State, stroke: &Stroke) -> Option<(u32, u32, u32, u32)> {
    let (x, y, width, height) = normalized_rect(stroke.start, stroke.end);
    if width <= 10.0 || height <= 10.0 || state.canvas.0 <= 0.0 || state.canvas.1 <= 0.0 {
        return None;
    }
    let scale_x = state.image.width() as f64 / state.canvas.0;
    let scale_y = state.image.height() as f64 / state.canvas.1;
    Some((
        (x * scale_x).round().max(0.0) as u32,
        (y * scale_y).round().max(0.0) as u32,
        (width * scale_x).round().max(1.0) as u32,
        (height * scale_y).round().max(1.0) as u32,
    ))
}

fn render_overlay_png(width: i32, height: i32, strokes: &[Stroke]) -> Option<Vec<u8>> {
    if width <= 0 || height <= 0 {
        return None;
    }
    let surface = cairo::ImageSurface::create(cairo::Format::ARgb32, width, height).ok()?;
    let cr = cairo::Context::new(&surface).ok()?;
    for stroke in strokes {
        draw_stroke(&cr, stroke);
    }
    surface.flush();
    let mut png = Vec::new();
    surface.write_to_png(&mut png).ok()?;
    Some(png)
}

fn save_and_close(
    state: &Rc<RefCell<State>>,
    window: &glib::WeakRef<ApplicationWindow>,
    on_close: &Rc<dyn Fn()>,
) {
    let (path, width, height, strokes) = {
        let state = state.borrow();
        (
            state.path.to_string_lossy().into_owned(),
            state.canvas.0.round() as i32,
            state.canvas.1.round() as i32,
            state.strokes.clone(),
        )
    };
    if strokes.is_empty() {
        crate::shell::backend::async_call(
            "clipboard.setImagePath",
            serde_json::json!({"path": path, "mime": "image/png"}),
            |_| {},
        );
        finish_editor(window, on_close);
        return;
    }
    let Some(png) = render_overlay_png(width, height, &strokes) else {
        return;
    };
    use base64::Engine;
    let data = format!(
        "data:image/png;base64,{}",
        base64::engine::general_purpose::STANDARD.encode(png)
    );
    let weak_window = window.clone();
    let on_close = Rc::clone(on_close);
    crate::shell::backend::async_call(
        "screenshot.save_annotated",
        serde_json::json!({"path": path, "data": data}),
        move |result| {
            if result.is_ok_and(|value| value["success"].as_bool() == Some(true)) {
                finish_editor(&weak_window, &on_close);
            }
        },
    );
}

fn finish_editor(window: &glib::WeakRef<ApplicationWindow>, on_close: &Rc<dyn Fn()>) {
    if let Some(window) = window.upgrade() {
        window.close();
    } else {
        on_close();
    }
}

fn refresh_image(state: &Rc<RefCell<State>>, canvas: &DrawingArea) {
    let path = state.borrow().path.clone();
    if let Some(image) = crate::surfaces::dashboard::load_pixbuf_any_format(&path) {
        let mut state = state.borrow_mut();
        state.image = image;
        state.strokes.clear();
        state.redo.clear();
        state.current = None;
        drop(state);
        canvas.queue_draw();
    }
}

fn install_shortcuts(
    state: &Rc<RefCell<State>>,
    canvas: &DrawingArea,
    window: &ApplicationWindow,
    on_close: Rc<dyn Fn()>,
) {
    let keys = EventControllerKey::new();
    let state = Rc::clone(state);
    let canvas = canvas.clone();
    let window_weak = window.downgrade();
    keys.connect_key_pressed(move |_, key, _, modifiers| {
        if key == gdk::Key::Escape {
            finish_editor(&window_weak, &on_close);
            return glib::Propagation::Stop;
        }
        if !modifiers.contains(gdk::ModifierType::CONTROL_MASK) {
            return glib::Propagation::Proceed;
        }
        match key.to_unicode().map(|ch| ch.to_ascii_lowercase()) {
            Some('z') if modifiers.contains(gdk::ModifierType::SHIFT_MASK) => {
                redo(&state, &canvas);
            }
            Some('z') => undo(&state, &canvas),
            Some('y') => redo(&state, &canvas),
            Some('c') => copy_image(&state),
            Some('s') => save_and_close(&state, &window_weak, &on_close),
            _ => return glib::Propagation::Proceed,
        }
        glib::Propagation::Stop
    });
    window.add_controller(keys);
}

fn undo(state: &Rc<RefCell<State>>, canvas: &DrawingArea) {
    let mut state = state.borrow_mut();
    if let Some(stroke) = state.strokes.pop() {
        state.redo.push(stroke);
        canvas.queue_draw();
    }
}

fn redo(state: &Rc<RefCell<State>>, canvas: &DrawingArea) {
    let mut state = state.borrow_mut();
    if let Some(stroke) = state.redo.pop() {
        state.strokes.push(stroke);
        canvas.queue_draw();
    }
}

fn copy_image(state: &Rc<RefCell<State>>) {
    let path = state.borrow().path.to_string_lossy().into_owned();
    crate::shell::backend::async_call(
        "clipboard.setImagePath",
        serde_json::json!({"path": path, "mime": "image/png"}),
        |_| {},
    );
}

#[cfg(test)]
#[path = "../../../test/surfaces/capture/screenshot_editor/tests.rs"]
mod tests;
