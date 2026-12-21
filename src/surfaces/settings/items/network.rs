use super::*;

pub(super) fn push_network(items: &mut Vec<IndexItem>) {
    // --- Network (0) ---
    items.push(item(
        &i18n::t("settings.network"),
        "internet wifi connection ethernet ip",
        0,
        "",
        "",
        icons::WIFI_HIGH,
        true,
    ));
}
