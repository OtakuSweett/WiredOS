//! Secciones «shell» del panel: menú principal, barra, marco y notch

use super::*;

pub(super) fn build_menu(ui: &Rc<Ui>, content: &Box) {
    let column = Box::new(Orientation::Vertical, 8);
    column.set_hexpand(true);
    for (label_key, section) in [
        ("settings.shell.bar", "bar"),
        ("settings.shell.frame", "frame"),
        ("settings.shell.notch", "notch"),
        ("settings.shell.workspaces", "workspaces"),
        ("settings.shell.overview", "overview"),
        ("settings.shell.dock", "dock"),
        ("settings.shell.lockscreen", "lockscreen"),
        ("settings.shell.desktop", "desktop"),
        ("settings.shell.system", "system"),
    ] {
        column.append(&section_button(ui, &crate::shell::i18n::t(label_key), section).overlay);
    }
    content.append(&column);
}

pub(super) fn build_bar(ui: &Rc<Ui>, content: &Box) {
    let column = Box::new(Orientation::Vertical, 8);
    column.set_hexpand(true);
    column.append(&section_header(&crate::shell::i18n::t(
        "settings.shell.bar",
    )));
    column.append(&selector_row(
        ui,
        "",
        "bar",
        "position",
        "top",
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
    column.append(&shell_text(
        ui,
        "shell.launcher_icon",
        "bar",
        "launcherIcon",
        "",
        &crate::shell::i18n::t("theme.symbol_or_icon"),
    ));
    column.append(&shell_toggle(
        ui,
        "shell.launcher_icon_tint",
        "bar",
        "launcherIconTint",
        true,
        false,
    ));
    column.append(&shell_toggle(
        ui,
        "shell.launcher_icon_full_tint",
        "bar",
        "launcherIconFullTint",
        true,
        false,
    ));
    column.append(&shell_number(
        ui,
        "shell.launcher_icon_size",
        "bar",
        "launcherIconSize",
        24,
        12,
        64,
        "px",
    ));
    column.append(&selector_row(
        ui,
        "shell.pill_style",
        "bar",
        "pillStyle",
        "default",
        &[
            SelectorOption {
                label_key: "common.default",
                value: "default",
                icon: None,
            },
            SelectorOption {
                label_key: "shell.squished",
                value: "squished",
                icon: None,
            },
        ],
        false,
    ));
    column.append(&shell_toggle(
        ui,
        "shell.use_12h_format",
        "bar",
        "use12hFormat",
        false,
        false,
    ));
    column.append(&shell_toggle(
        ui,
        "shell.enable_firefox_player",
        "bar",
        "enableFirefoxPlayer",
        false,
        false,
    ));
    column.append(&separator());
    column.append(&section_header(&crate::shell::i18n::t("shell.autohide")));
    column.append(&shell_toggle(
        ui,
        "shell.pinned_on_startup",
        "bar",
        "pinnedOnStartup",
        true,
        false,
    ));
    column.append(&shell_toggle(
        ui,
        "shell.hover_to_reveal",
        "bar",
        "hoverToReveal",
        true,
        false,
    ));
    column.append(&shell_number(
        ui,
        "shell.hover_region_height",
        "bar",
        "hoverRegionHeight",
        8,
        0,
        32,
        "px",
    ));
    column.append(&shell_toggle(
        ui,
        "shell.show_pin_button",
        "bar",
        "showPinButton",
        true,
        false,
    ));
    column.append(&shell_toggle(
        ui,
        "shell.available_on_fullscreen",
        "bar",
        "availableOnFullscreen",
        false,
        false,
    ));
    column.append(&shell_toggle(
        ui,
        "shell.cover_on_fullscreen",
        "bar",
        "coverOnFullscreen",
        true,
        false,
    ));
    column.append(&screen_list_row(ui, "shell.screens", "bar", "screenList"));
    content.append(&column);
}

pub(super) fn build_frame(ui: &Rc<Ui>, content: &Box) {
    let column = Box::new(Orientation::Vertical, 8);
    column.set_hexpand(true);
    column.append(&section_header(&crate::shell::i18n::t(
        "settings.shell.frame",
    )));
    column.append(&shell_toggle(
        ui,
        "shell.frame.enabled",
        "bar",
        "frameEnabled",
        false,
        false,
    ));
    column.append(&shell_number(
        ui,
        "shell.frame.thickness",
        "bar",
        "frameThickness",
        6,
        0,
        40,
        "px",
    ));
    // `containBar` gates the two rows below (`visible:` bindings), so its
    // write rebuilds the section.
    let contain_bar = shell_bool("bar", "containBar", false);
    column.append(&shell_toggle(
        ui,
        "shell.frame.contain_bar",
        "bar",
        "containBar",
        false,
        true,
    ));
    if contain_bar {
        column.append(&shell_toggle(
            ui,
            "shell.frame.keep_bar_shadow",
            "bar",
            "keepBarShadow",
            false,
            false,
        ));
        column.append(&shell_toggle(
            ui,
            "shell.frame.keep_bar_border",
            "bar",
            "keepBarBorder",
            false,
            false,
        ));
    }
    content.append(&column);
}

pub(super) fn build_notch(ui: &Rc<Ui>, content: &Box) {
    let column = Box::new(Orientation::Vertical, 8);
    column.set_hexpand(true);
    column.append(&section_header(&crate::shell::i18n::t(
        "settings.shell.notch",
    )));
    column.append(&selector_row(
        ui,
        "",
        "notch",
        "position",
        "top",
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
        ],
        false,
    ));
    column.append(&selector_row(
        ui,
        "",
        "notch",
        "theme",
        "default",
        &[
            SelectorOption {
                label_key: "common.default",
                value: "default",
                icon: None,
            },
            SelectorOption {
                label_key: "shell.dock.island",
                value: "island",
                icon: None,
            },
        ],
        false,
    ));
    column.append(&shell_number(
        ui,
        "shell.hover_region_height",
        "notch",
        "hoverRegionHeight",
        8,
        0,
        32,
        "px",
    ));
    column.append(&shell_toggle(
        ui,
        "shell.notch.keep_hidden",
        "notch",
        "keepHidden",
        false,
        false,
    ));
    column.append(&shell_toggle(
        ui,
        "shell.notch.disable_hover_expansion",
        "notch",
        "disableHoverExpansion",
        true,
        false,
    ));
    column.append(&separator());
    column.append(&section_header(&crate::shell::i18n::t(
        "shell.no_media_display",
    )));
    // `noMediaDisplay === "custom"` gates the text row below.
    let no_media = shell_string("notch", "noMediaDisplay", "userHost");
    column.append(&selector_row(
        ui,
        "",
        "notch",
        "noMediaDisplay",
        "userHost",
        &[
            SelectorOption {
                label_key: "shell.notch.user_host",
                value: "userHost",
                icon: Some(icons::USER),
            },
            SelectorOption {
                label_key: "shell.notch.compositor",
                value: "compositor",
                icon: Some(icons::COMPOSITOR),
            },
            SelectorOption {
                label_key: "theme.custom",
                value: "custom",
                icon: Some(icons::TEXT_T),
            },
        ],
        true,
    ));
    if no_media == "custom" {
        column.append(&shell_text(
            ui,
            "shell.notch.custom_text",
            "notch",
            "customText",
            "WiredOS",
            &crate::shell::i18n::t("shell.notch.enter_text"),
        ));
    }
    content.append(&column);
}
