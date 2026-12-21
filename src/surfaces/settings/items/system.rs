use super::*;

// entradas de System bajo un mismo prefijo traducido.
#[allow(clippy::too_many_arguments)]
pub(super) fn push_system(
    items: &mut Vec<IndexItem>,
    system: &str,
    system_prefixes: &str,
    system_weather: &str,
    system_language: &str,
    system_performance: &str,
    system_resources: &str,
    system_idle: &str,
) {
    // --- System (6) ---
    items.push(item(
        &i18n::t("settings.system"),
        "hardware info resources cpu ram",
        6,
        "",
        system,
        icons::CIRCUITRY,
        true,
    ));
    // System > Prefixes
    items.push(item(
        &i18n::t("settings.system.prefixes"),
        "shortcuts launcher quick actions",
        6,
        "prefixes",
        system_prefixes,
        icons::KEYBOARD,
        true,
    ));
    items.push(item(
        &i18n::t("settings.system.clipboard_prefix"),
        "cc copy paste launcher",
        6,
        "prefixes",
        system_prefixes,
        icons::KEYBOARD,
        true,
    ));
    items.push(item(
        &i18n::t("settings.system.emoji_prefix"),
        "ee picker launcher",
        6,
        "prefixes",
        system_prefixes,
        icons::KEYBOARD,
        true,
    ));
    items.push(item(
        &i18n::t("settings.system.tmux_prefix"),
        "tt terminal launcher",
        6,
        "prefixes",
        system_prefixes,
        icons::KEYBOARD,
        true,
    ));
    items.push(item(
        &i18n::t("settings.system.wallpapers_prefix"),
        "ww background launcher",
        6,
        "prefixes",
        system_prefixes,
        icons::KEYBOARD,
        true,
    ));
    items.push(item(
        &i18n::t("settings.system.notes_prefix"),
        "nn note launcher",
        6,
        "prefixes",
        system_prefixes,
        icons::KEYBOARD,
        true,
    ));
    // System > Weather / Language
    items.push(item(
        &i18n::t("settings.system.weather_location"),
        "city country place gps",
        6,
        "weather",
        system_weather,
        icons::MAP_PIN,
        true,
    ));
    items.push(item(
        &i18n::t("settings.system.temperature_unit"),
        "celsius fahrenheit scale",
        6,
        "weather",
        system_weather,
        icons::THERMOMETER,
        true,
    ));
    items.push(item(
        &i18n::t("settings.system.language"),
        "locale translation i18n localization lang",
        6,
        "language",
        system_language,
        icons::GLOBE,
        true,
    ));
    // System > Performance
    items.push(item(
        &i18n::t("settings.system.blur_transition"),
        "animation speed performance effect",
        6,
        "performance",
        system_performance,
        icons::LIGHTNING,
        true,
    ));
    items.push(item(
        &i18n::t("settings.system.window_preview"),
        "thumbnail overview alt-tab",
        6,
        "performance",
        system_performance,
        icons::WINDOWS_LOGO,
        true,
    ));
    items.push(item(
        &i18n::t("settings.system.wavy_line"),
        "animated wave effect performance",
        6,
        "performance",
        system_performance,
        icons::LIGHTNING,
        true,
    ));
    // System > Resources
    items.push(item(
        &i18n::t("settings.system.system_resources"),
        "cpu ram memory usage monitor",
        6,
        "resources",
        system_resources,
        icons::CIRCUITRY,
        true,
    ));
    // System > Idle
    items.push(item(
        &i18n::t("settings.system.idle_settings"),
        "screen lock timeout sleep suspend",
        6,
        "idle",
        system_idle,
        icons::MOON,
        true,
    ));
    items.push(item(
        &i18n::t("settings.system.lock_command"),
        "wiredos lock screen idle",
        6,
        "idle",
        system_idle,
        icons::MOON,
        true,
    ));
    items.push(item(
        &i18n::t("settings.system.before_sleep"),
        "loginctl lock-session idle",
        6,
        "idle",
        system_idle,
        icons::MOON,
        true,
    ));
    items.push(item(
        &i18n::t("settings.system.after_sleep"),
        "screen on resume idle",
        6,
        "idle",
        system_idle,
        icons::MOON,
        true,
    ));
    items.push(item(
        &i18n::t("settings.system.idle_listener"),
        "timeout brightness screen off suspend",
        6,
        "idle",
        system_idle,
        icons::MOON,
        true,
    ));
}
