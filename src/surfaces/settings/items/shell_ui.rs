use super::*;

pub(super) fn push_shell_ui(
    items: &mut Vec<IndexItem>,
    shell_bar: &str,
    shell_notch: &str,
    shell_workspaces: &str,
    shell_overview: &str,
) {
    // --- WiredOS / Shell (8) ---
    items.push(item(
        &i18n::t("settings.wiredos"),
        "about info credits version shell",
        8,
        "",
        "",
        "",
        false,
    ));
    // WiredOS > Bar
    items.push(item(
        &i18n::t("settings.shell.bar_entry"),
        "panel taskbar top bottom",
        8,
        "bar",
        shell_bar,
        icons::LAYOUT,
        true,
    ));
    items.push(item(
        &i18n::t("settings.shell.bar_position"),
        "top bottom left right edge",
        8,
        "bar",
        shell_bar,
        icons::LAYOUT,
        true,
    ));
    items.push(item(
        &i18n::t("settings.shell.launcher_icon"),
        "logo symbol path",
        8,
        "bar",
        shell_bar,
        icons::LAYOUT,
        true,
    ));
    items.push(item(
        &i18n::t("settings.shell.launcher_icon_tint"),
        "color theme",
        8,
        "bar",
        shell_bar,
        icons::PALETTE,
        true,
    ));
    items.push(item(
        &i18n::t("settings.shell.launcher_icon_full_tint"),
        "monochrome color",
        8,
        "bar",
        shell_bar,
        icons::PALETTE,
        true,
    ));
    items.push(item(
        &i18n::t("settings.shell.launcher_icon_size"),
        "width height pixels",
        8,
        "bar",
        shell_bar,
        icons::LAYOUT,
        true,
    ));
    items.push(item(
        &i18n::t("settings.shell.pill_style"),
        "squished roundness radius bar",
        8,
        "bar",
        shell_bar,
        icons::LAYOUT,
        true,
    ));
    items.push(item(
        &i18n::t("settings.shell.firefox_player"),
        "browser media music",
        8,
        "bar",
        shell_bar,
        icons::LAYOUT,
        true,
    ));
    items.push(item(
        &i18n::t("settings.shell.bar_autohide"),
        "autohide hide show reveal",
        8,
        "bar",
        shell_bar,
        icons::LAYOUT,
        true,
    ));
    items.push(item(
        &i18n::t("settings.shell.pinned_on_startup"),
        "show visible default",
        8,
        "bar",
        shell_bar,
        icons::LAYOUT,
        true,
    ));
    items.push(item(
        &i18n::t("settings.shell.hover_to_reveal"),
        "mouse show hide edge",
        8,
        "bar",
        shell_bar,
        icons::LAYOUT,
        true,
    ));
    items.push(item(
        &i18n::t("settings.shell.hover_region_height"),
        "pixels trigger area",
        8,
        "bar",
        shell_bar,
        icons::LAYOUT,
        true,
    ));
    items.push(item(
        &i18n::t("settings.shell.show_pin_button"),
        "toggle pin unpin",
        8,
        "bar",
        shell_bar,
        icons::LAYOUT,
        true,
    ));
    items.push(item(
        &i18n::t("settings.shell.available_on_fullscreen"),
        "overlay game video",
        8,
        "bar",
        shell_bar,
        icons::LAYOUT,
        true,
    ));
    items.push(item(
        &i18n::t("settings.shell.show_running_indicators"),
        "dots active apps",
        8,
        "bar",
        shell_bar,
        icons::LAYOUT,
        true,
    ));
    items.push(item(
        &i18n::t("settings.shell.show_overview_button"),
        "workspace switcher",
        8,
        "bar",
        shell_bar,
        icons::LAYOUT,
        true,
    ));
    items.push(item(
        &i18n::t("settings.shell.bar_screens"),
        "monitor display eDP",
        8,
        "bar",
        shell_bar,
        icons::LAYOUT,
        true,
    ));
    // WiredOS > Notch
    items.push(item(
        &i18n::t("settings.shell.notch_entry"),
        "island dynamic island center",
        8,
        "notch",
        shell_notch,
        icons::LAYOUT,
        true,
    ));
    // WiredOS > Workspaces
    items.push(item(
        &i18n::t("settings.shell.workspaces_entry"),
        "virtual desktop spaces",
        8,
        "workspaces",
        shell_workspaces,
        icons::SQUARES_FOUR,
        true,
    ));
    items.push(item(
        &i18n::t("settings.shell.workspaces_shown"),
        "number count visible",
        8,
        "workspaces",
        shell_workspaces,
        icons::SQUARES_FOUR,
        true,
    ));
    items.push(item(
        &i18n::t("settings.shell.show_app_icons"),
        "application thumbnail workspace",
        8,
        "workspaces",
        shell_workspaces,
        icons::SQUARES_FOUR,
        true,
    ));
    items.push(item(
        &i18n::t("settings.shell.always_show_numbers"),
        "workspace label index",
        8,
        "workspaces",
        shell_workspaces,
        icons::SQUARES_FOUR,
        true,
    ));
    items.push(item(
        &i18n::t("settings.shell.show_numbers"),
        "workspace label index",
        8,
        "workspaces",
        shell_workspaces,
        icons::SQUARES_FOUR,
        true,
    ));
    items.push(item(
        &i18n::t("settings.shell.dynamic_workspaces"),
        "auto add remove flexible",
        8,
        "workspaces",
        shell_workspaces,
        icons::SQUARES_FOUR,
        true,
    ));
    // WiredOS > Overview
    items.push(item(
        &i18n::t("settings.shell.overview_entry"),
        "expose mission control windows",
        8,
        "overview",
        shell_overview,
        icons::SQUARES_FOUR,
        true,
    ));
    items.push(item(
        &i18n::t("settings.shell.overview_rows"),
        "grid layout vertical",
        8,
        "overview",
        shell_overview,
        icons::SQUARES_FOUR,
        true,
    ));
    items.push(item(
        &i18n::t("settings.shell.overview_columns"),
        "grid layout horizontal",
        8,
        "overview",
        shell_overview,
        icons::SQUARES_FOUR,
        true,
    ));
    items.push(item(
        &i18n::t("settings.shell.overview_scale"),
        "zoom size preview",
        8,
        "overview",
        shell_overview,
        icons::SQUARES_FOUR,
        true,
    ));
    items.push(item(
        &i18n::t("settings.shell.overview_workspace_spacing"),
        "gap margin distance",
        8,
        "overview",
        shell_overview,
        icons::SQUARES_FOUR,
        true,
    ));
}
