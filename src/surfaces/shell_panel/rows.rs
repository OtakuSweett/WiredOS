//! Filas reutilizables del panel: botón de acción, toggle switch, entrada
//! numérica con slider y entrada de texto (port de los componentes inline

use super::*;

/// 56h pane/focus row: optional leading icon (20px overSurfaceVariant),
/// bold `fontSize(0)` label (fillWidth), trailing `arrowSquareOut` (18px).
pub(super) fn panel_action_button(
    text: &str,
    icon_glyph: Option<&str>,
    on_click: Rc<dyn Fn()>,
) -> StyledRect {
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

    if let Some(glyph) = icon_glyph {
        let icon = text_label(
            glyph,
            PHOSPHOR_FAMILY,
            20,
            None,
            &theme_common::resolve_color("overSurfaceVariant"),
        );
        icon.set_valign(gtk4::Align::Center);
        row.append(&icon);
    }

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

    let trailing = text_label(
        icons::ARROW_SQUARE_OUT,
        PHOSPHOR_FAMILY,
        18,
        None,
        &theme_common::resolve_color("overSurfaceVariant"),
    );
    trailing.set_valign(gtk4::Align::Center);
    row.append(&trailing);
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

pub(super) type BoolWriter = Rc<dyn Fn(bool)>;

/// Label (`fontSize(0)` overBackground, opacity `enabled ? 1 : 0.45`) +
/// 40×20 `ToggleSwitch` (same animation contract as `PanelTitlebar`'s).
pub(super) fn toggle_row(label_key: &str, checked: bool, enabled: bool, writer: BoolWriter) -> Box {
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
    if !enabled {
        label.set_opacity(0.45);
    }
    row.append(&label);

    let toggle = ToggleSwitch::new();
    toggle.set_checked(checked, false);
    if !enabled {
        toggle.area.set_opacity(0.45);
        toggle.area.set_sensitive(false);
    }
    *toggle.on_change.borrow_mut() = Some(writer);
    toggle.area.set_valign(gtk4::Align::Center);
    row.append(&toggle.area);
    row
}

/// only fires when the value actually changes — `ToggleSwitch` already only
/// emits on user interaction). `affects_visibility` rebuilds the panel when
/// the written key drives a `visible:` binding (`bar.containBar`).
pub(super) fn shell_toggle(
    ui: &Rc<Ui>,
    label_key: &str,
    module: &'static str,
    key: &'static str,
    default: bool,
    affects_visibility: bool,
) -> Box {
    let checked = shell_bool(module, key, default);
    let ui = Rc::clone(ui);
    let module = module.to_string();
    let key = key.to_string();
    toggle_row(
        label_key,
        checked,
        true,
        Rc::new(move |value| {
            write_shell(&ui, &module, &key, Value::Bool(value), affects_visibility);
        }),
    )
}

/// Label (fillWidth) + 60×32 `common` rect with a centered integer entry +
/// optional suffix. `IntValidator` clamps to `[min, max]` on commit.
fn number_row(
    label_key: &str,
    value: i32,
    min: i32,
    max: i32,
    suffix: &str,
    writer: Rc<dyn Fn(i32)>,
) -> Box {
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

    let rect = StyledRect::new("common");
    rect.set_radius(crate::theme::styling_radius(-2));
    rect.overlay.set_size_request(60, 32);
    let entry = Entry::new();
    entry.add_css_class("tp-input");
    entry.set_has_frame(false);
    entry.set_text(&value.to_string());
    entry.set_margin_start(8);
    entry.set_margin_end(8);
    entry.set_margin_top(8);
    entry.set_margin_bottom(8);
    gtk4::prelude::EditableExt::set_alignment(&entry, 0.5);
    {
        entry.connect_activate(move |entry| {
            let parsed = entry.text().trim().parse::<i32>().ok();
            if let Some(parsed) = parsed {
                writer(parsed.clamp(min, max));
            }
        });
    }
    rect.set_child(&entry);
    row.append(&rect.overlay);

    if !suffix.is_empty() {
        let suffix_label = text_label(
            suffix,
            &ui_font(),
            font_size(0),
            None,
            &theme_common::resolve_color("overSurfaceVariant"),
        );
        suffix_label.set_valign(gtk4::Align::Center);
        row.append(&suffix_label);
    }
    row
}

/// Number row bound to `Config.<module>.<key>` (`value` is the `??` default);
/// no shell key drives a `visible:` binding, so writes never rebuild.
#[allow(clippy::too_many_arguments)]
pub(super) fn shell_number(
    ui: &Rc<Ui>,
    label_key: &str,
    module: &'static str,
    key: &'static str,
    value: i32,
    min: i32,
    max: i32,
    suffix: &str,
) -> Box {
    let ui = Rc::clone(ui);
    let module = module.to_string();
    let key = key.to_string();
    let current = shell_int(&module, &key, value);
    number_row(
        label_key,
        current,
        min,
        max,
        suffix,
        Rc::new(move |v| {
            write_shell(&ui, &module, &key, Value::Number(v.into()), false);
        }),
    )
}

/// Label (100px) + fillWidth `common` rect (h32) with the text entry and
/// placeholder; commits on Enter (`onEditingFinished`).
fn text_row(label_key: &str, value: &str, placeholder: &str, writer: Rc<dyn Fn(String)>) -> Box {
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
    label.set_size_request(100, -1);
    row.append(&label);

    let rect = StyledRect::new("common");
    rect.set_radius(crate::theme::styling_radius(-2));
    rect.overlay.set_size_request(-1, 32);
    rect.overlay.set_hexpand(true);
    let entry = Entry::new();
    entry.add_css_class("tp-input");
    entry.set_has_frame(false);
    entry.set_text(value);
    entry.set_placeholder_text(Some(placeholder));
    entry.set_margin_start(8);
    entry.set_margin_end(8);
    entry.set_margin_top(8);
    entry.set_margin_bottom(8);
    {
        entry.connect_activate(move |entry| {
            writer(entry.text().to_string());
        });
    }
    rect.set_child(&entry);
    row.append(&rect.overlay);
    row
}

/// Text row bound to `Config.<module>.<key>` (commits on Enter); no shell
/// key drives a `visible:` binding, so writes never rebuild.
pub(super) fn shell_text(
    ui: &Rc<Ui>,
    label_key: &str,
    module: &'static str,
    key: &'static str,
    value: &str,
    placeholder: &str,
) -> Box {
    let ui = Rc::clone(ui);
    let module = module.to_string();
    let key = key.to_string();
    let current = value.to_string();
    text_row(
        label_key,
        value,
        placeholder,
        Rc::new(move |new_value| {
            if new_value != current {
                write_shell(&ui, &module, &key, Value::String(new_value), false);
            }
        }),
    )
}
