//! Secciones de layout del panel: workspaces, overview y dock.

use super::*;

pub(super) fn build_workspaces(ui: &Rc<Ui>, content: &Box) {
    let column = Box::new(Orientation::Vertical, 8);
    column.set_hexpand(true);
    column.append(&section_header(&crate::shell::i18n::t(
        "settings.shell.workspaces",
    )));
    column.append(&shell_number(
        ui,
        "shell.workspaces.shown",
        "workspaces",
        "shown",
        10,
        1,
        20,
        "",
    ));
    column.append(&shell_toggle(
        ui,
        "shell.workspaces.show_app_icons",
        "workspaces",
        "showAppIcons",
        true,
        false,
    ));
    column.append(&shell_toggle(
        ui,
        "shell.workspaces.always_show_numbers",
        "workspaces",
        "alwaysShowNumbers",
        false,
        false,
    ));
    column.append(&shell_toggle(
        ui,
        "shell.workspaces.show_numbers",
        "workspaces",
        "showNumbers",
        false,
        false,
    ));
    // Niri only has dynamic workspaces: the effective state is forced on and
    // the switch is inert (`AxctlService.compositorName === "niri"`).
    let compositor = crate::shell::global_states::GlobalStatesCoordinator::shared()
        .state()
        .borrow()
        .compositor_name
        .clone();
    let is_niri = compositor == "niri";
    let dynamic_checked = shell_bool("workspaces", "dynamic", false) || is_niri;
    column.append(&toggle_row(
        "shell.workspaces.dynamic",
        dynamic_checked,
        !is_niri,
        {
            let ui = Rc::clone(ui);
            Rc::new(move |value| {
                write_shell(&ui, "workspaces", "dynamic", Value::Bool(value), false);
            })
        },
    ));
    content.append(&column);
}

pub(super) fn build_overview(ui: &Rc<Ui>, content: &Box) {
    let column = Box::new(Orientation::Vertical, 8);
    column.set_hexpand(true);
    column.append(&section_header(&crate::shell::i18n::t(
        "settings.shell.overview",
    )));
    column.append(&shell_number(
        ui,
        "shell.overview.rows",
        "overview",
        "rows",
        2,
        1,
        5,
        "",
    ));
    column.append(&shell_number(
        ui,
        "shell.overview.columns",
        "overview",
        "columns",
        5,
        1,
        10,
        "",
    ));

    // fillWidth slider (step 0.05 → 0.01 scale steps, snap always, tooltip
    // `(value * 0.2).toFixed(2)`) + w40 right-aligned `{:.2}` value label.
    let row = Box::new(Orientation::Horizontal, 8);
    row.set_hexpand(true);
    let label = text_label(
        &crate::shell::i18n::t("shell.overview.scale"),
        &ui_font(),
        font_size(0),
        None,
        &theme_common::resolve_color("overBackground"),
    );
    label.set_halign(gtk4::Align::Start);
    label.set_size_request(100, -1);
    row.append(&label);

    let scale = shell_f64("overview", "scale", 0.15);
    let slider = StyledSlider::new(StyledSliderConfig {
        value: (scale / 0.2).clamp(0.0, 1.0),
        step_size: 0.05,
        snap_mode: StyledSliderSnapMode::Always,
        tooltip_formatter: Some(Rc::new(|v| format!("{:.2}", v * 0.2))),
        ..Default::default()
    });
    slider.area.set_size_request(-1, 20);
    slider.area.set_hexpand(true);
    row.append(&slider.area);

    let value_label = text_label(
        &format!("{scale:.2}"),
        &ui_font(),
        font_size(0),
        None,
        &theme_common::resolve_color("overBackground"),
    );
    value_label.set_size_request(40, -1);
    value_label.set_halign(gtk4::Align::End);
    row.append(&value_label);
    {
        let ui_write = Rc::clone(ui);
        let value_label = value_label.clone();
        let family = ui_font();
        let color = theme_common::resolve_color("overBackground");
        let px = font_size(0);
        slider.on_value_changed(move |v| {
            let new_scale = scale_from_slider(v);
            if (new_scale - shell_f64("overview", "scale", 0.15)).abs() > 0.001 {
                write_shell(
                    &ui_write,
                    "overview",
                    "scale",
                    Value::from(new_scale),
                    false,
                );
                value_label.set_markup(&markup(
                    &format!("{new_scale:.2}"),
                    &family,
                    px,
                    None,
                    &color,
                ));
            }
        });
    }
    column.append(&row);

    column.append(&shell_number(
        ui,
        "shell.overview.workspace_spacing",
        "overview",
        "workspaceSpacing",
        4,
        0,
        20,
        "px",
    ));
    content.append(&column);
}

pub(super) fn build_dock(ui: &Rc<Ui>, content: &Box) {
    let column = Box::new(Orientation::Vertical, 8);
    column.set_hexpand(true);
    column.append(&section_header(&crate::shell::i18n::t(
        "settings.shell.dock",
    )));
    column.append(&shell_toggle(
        ui,
        "shell.dock.enabled",
        "dock",
        "enabled",
        false,
        false,
    ));
    column.append(&selector_row(
        ui,
        "shell.position",
        "dock",
        "position",
        "bottom",
        &[
            SelectorOption {
                label_key: "common.top",
                value: "top",
                icon: Some(icons::ARROW_UP),
            },
            SelectorOption {
                label_key: "common.bottom",
                value: "bottom",
                icon: Some(icons::ARROW_DOWN),
            },
            SelectorOption {
                label_key: "common.left",
                value: "left",
                icon: Some(icons::ARROW_LEFT),
            },
            SelectorOption {
                label_key: "common.right",
                value: "right",
                icon: Some(icons::ARROW_RIGHT),
            },
        ],
        false,
    ));
    // `dock.theme` gates every row below (`visible: theme !== "integrated"`).
    let integrated = shell_string("dock", "theme", "default") == "integrated";
    column.append(&selector_row(
        ui,
        "shell.dock.theme",
        "dock",
        "theme",
        "default",
        &[
            SelectorOption {
                label_key: "common.default",
                value: "default",
                icon: None,
            },
            SelectorOption {
                label_key: "shell.dock.floating",
                value: "floating",
                icon: None,
            },
            SelectorOption {
                label_key: "shell.dock.integrated",
                value: "integrated",
                icon: None,
            },
        ],
        true,
    ));
    if !integrated {
        column.append(&shell_number(
            ui,
            "shell.dock.height",
            "dock",
            "height",
            48,
            32,
            128,
            "px",
        ));
        column.append(&shell_number(
            ui,
            "shell.dock.icon_size",
            "dock",
            "iconSize",
            40,
            24,
            96,
            "px",
        ));
        column.append(&shell_number(
            ui,
            "shell.dock.spacing",
            "dock",
            "spacing",
            10,
            0,
            32,
            "px",
        ));
        column.append(&shell_number(
            ui,
            "shell.dock.margin",
            "dock",
            "margin",
            8,
            0,
            32,
            "px",
        ));
        column.append(&shell_toggle(
            ui,
            "shell.hover_to_reveal",
            "dock",
            "hoverToReveal",
            true,
            false,
        ));
        column.append(&shell_number(
            ui,
            "shell.dock.hover_region",
            "dock",
            "hoverRegionHeight",
            8,
            0,
            32,
            "px",
        ));
        column.append(&shell_toggle(
            ui,
            "shell.pinned_on_startup",
            "dock",
            "pinnedOnStartup",
            true,
            false,
        ));
        column.append(&shell_toggle(
            ui,
            "shell.show_pin_button",
            "dock",
            "showPinButton",
            true,
            false,
        ));
        column.append(&shell_toggle(
            ui,
            "shell.available_on_fullscreen",
            "dock",
            "availableOnFullscreen",
            false,
            false,
        ));
        column.append(&shell_toggle(
            ui,
            "shell.dock.keep_hidden",
            "dock",
            "keepHidden",
            false,
            false,
        ));
        column.append(&shell_toggle(
            ui,
            "shell.show_running_indicators",
            "dock",
            "showRunningIndicators",
            true,
            false,
        ));
        column.append(&shell_toggle(
            ui,
            "shell.show_overview_button",
            "dock",
            "showOverviewButton",
            true,
            false,
        ));
        column.append(&screen_list_row(ui, "shell.screens", "dock", "screenList"));
    }
    content.append(&column);
}
