use super::*;

pub(super) fn push_shell_system(
    items: &mut Vec<IndexItem>,
    shell_dock: &str,
    shell_lockscreen: &str,
    shell_desktop: &str,
    shell_system: &str,
) {
    // WiredOS > Dock
    items.push(item(
        &i18n::t("settings.shell.dock_entry"),
        "taskbar launcher apps favorites",
        8,
        "dock",
        shell_dock,
        icons::LAYOUT,
        true,
    ));
    items.push(item(
        &i18n::t("settings.shell.dock_enabled"),
        "show hide toggle",
        8,
        "dock",
        shell_dock,
        icons::LAYOUT,
        true,
    ));
    items.push(item(
        &i18n::t("settings.shell.dock_mode"),
        "default floating integrated style",
        8,
        "dock",
        shell_dock,
        icons::LAYOUT,
        true,
    ));
    items.push(item(
        &i18n::t("settings.shell.dock_position"),
        "left bottom right edge",
        8,
        "dock",
        shell_dock,
        icons::LAYOUT,
        true,
    ));
    items.push(item(
        &i18n::t("settings.shell.dock_height"),
        "size thickness pixels",
        8,
        "dock",
        shell_dock,
        icons::LAYOUT,
        true,
    ));
    items.push(item(
        &i18n::t("settings.shell.dock_icon_size"),
        "width height pixels apps",
        8,
        "dock",
        shell_dock,
        icons::LAYOUT,
        true,
    ));
    items.push(item(
        &i18n::t("settings.shell.dock_spacing"),
        "gap between icons",
        8,
        "dock",
        shell_dock,
        icons::LAYOUT,
        true,
    ));
    items.push(item(
        &i18n::t("settings.shell.dock_margin"),
        "edge distance offset",
        8,
        "dock",
        shell_dock,
        icons::LAYOUT,
        true,
    ));
    items.push(item(
        &i18n::t("settings.shell.dock_hover_region_height"),
        "trigger area pixels",
        8,
        "dock",
        shell_dock,
        icons::LAYOUT,
        true,
    ));
    items.push(item(
        &i18n::t("settings.shell.dock_pinned_on_startup"),
        "show visible default",
        8,
        "dock",
        shell_dock,
        icons::LAYOUT,
        true,
    ));
    // WiredOS > Lockscreen
    items.push(item(
        &i18n::t("settings.shell.lockscreen_entry"),
        "lock screen password login",
        8,
        "lockscreen",
        shell_lockscreen,
        icons::LOCK,
        true,
    ));
    // WiredOS > Desktop
    items.push(item(
        &i18n::t("settings.shell.desktop_entry"),
        "icons wallpaper home",
        8,
        "desktop",
        shell_desktop,
        icons::LAYOUT,
        true,
    ));
    items.push(item(
        &i18n::t("settings.shell.desktop_enabled"),
        "show hide icons toggle",
        8,
        "desktop",
        shell_desktop,
        icons::LAYOUT,
        true,
    ));
    items.push(item(
        &i18n::t("settings.shell.desktop_icon_size"),
        "width height pixels",
        8,
        "desktop",
        shell_desktop,
        icons::LAYOUT,
        true,
    ));
    items.push(item(
        &i18n::t("settings.shell.desktop_vertical_spacing"),
        "gap margin",
        8,
        "desktop",
        shell_desktop,
        icons::LAYOUT,
        true,
    ));
    items.push(item(
        &i18n::t("settings.shell.desktop_text_color"),
        "label font",
        8,
        "desktop",
        shell_desktop,
        icons::PALETTE,
        true,
    ));
    // WiredOS > System
    items.push(item(
        &i18n::t("settings.shell.system_entry"),
        "config settings wiredos",
        8,
        "system",
        shell_system,
        icons::CIRCUITRY,
        true,
    ));
}
