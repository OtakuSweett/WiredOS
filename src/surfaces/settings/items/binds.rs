use super::*;

pub(super) fn push_binds(items: &mut Vec<IndexItem>, binds_wiredos: &str) {
    // --- Binds (5) ---
    items.push(item(
        &i18n::t("settings.binds.key_bindings"),
        "shortcuts keyboard hotkeys",
        5,
        "",
        "",
        icons::KEYBOARD,
        true,
    ));
    items.push(item(
        &i18n::t("settings.binds.launcher"),
        "app launcher menu shortcut",
        5,
        "",
        binds_wiredos,
        "",
        true,
    ));
    items.push(item(
        &i18n::t("settings.binds.dashboard"),
        "widgets dashboard shortcut",
        5,
        "",
        binds_wiredos,
        icons::SQUARES_FOUR,
        true,
    ));
    items.push(item(
        &i18n::t("settings.binds.clipboard"),
        "copy paste shortcut super v",
        5,
        "",
        binds_wiredos,
        icons::CLIPBOARD,
        true,
    ));
    items.push(item(
        &i18n::t("settings.binds.emoji"),
        "picker shortcut super period",
        5,
        "",
        binds_wiredos,
        icons::KEYBOARD,
        true,
    ));
    items.push(item(
        &i18n::t("settings.binds.tmux"),
        "terminal shortcut",
        5,
        "",
        binds_wiredos,
        icons::KEYBOARD,
        true,
    ));
    items.push(item(
        &i18n::t("settings.binds.wallpapers"),
        "background shortcut super comma",
        5,
        "",
        binds_wiredos,
        icons::KEYBOARD,
        true,
    ));
    items.push(item(
        &i18n::t("settings.binds.notes"),
        "note shortcut super n",
        5,
        "",
        binds_wiredos,
        icons::KEYBOARD,
        true,
    ));
    items.push(item(
        &i18n::t("settings.binds.overview"),
        "workspace shortcut super tab",
        5,
        "",
        binds_wiredos,
        icons::KEYBOARD,
        true,
    ));
    items.push(item(
        &i18n::t("settings.binds.powermenu"),
        "logout shutdown shortcut super escape",
        5,
        "",
        binds_wiredos,
        icons::POWER,
        true,
    ));
    items.push(item(
        &i18n::t("settings.binds.settings"),
        "config preferences shortcut",
        5,
        "",
        binds_wiredos,
        icons::GEAR,
        true,
    ));
    items.push(item(
        &i18n::t("settings.binds.lockscreen"),
        "lock security shortcut",
        5,
        "",
        binds_wiredos,
        icons::LOCK,
        true,
    ));
    items.push(item(
        &i18n::t("settings.binds.tools"),
        "utilities tools shortcut",
        5,
        "",
        binds_wiredos,
        "",
        true,
    ));
    items.push(item(
        &i18n::t("settings.binds.screenshot"),
        "capture screen shortcut print",
        5,
        "",
        binds_wiredos,
        icons::CAMERA,
        true,
    ));
    items.push(item(
        &i18n::t("settings.binds.screenrecord"),
        "record video shortcut",
        5,
        "",
        binds_wiredos,
        "",
        true,
    ));
    items.push(item(
        &i18n::t("settings.binds.lens"),
        "magnifier zoom shortcut",
        5,
        "",
        binds_wiredos,
        "",
        true,
    ));
    items.push(item(
        &i18n::t("settings.binds.reload"),
        "refresh restart shortcut",
        5,
        "",
        binds_wiredos,
        icons::ARROW_COUNTER_CLOCKWISE,
        true,
    ));
    items.push(item(
        &i18n::t("settings.binds.quit"),
        "exit close shortcut",
        5,
        "",
        binds_wiredos,
        "",
        true,
    ));
}
