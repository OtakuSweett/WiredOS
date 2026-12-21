use super::*;

pub(super) fn push_bluetooth(items: &mut Vec<IndexItem>) {
    // --- Bluetooth (1) ---
    items.push(item(
        &i18n::t("settings.bluetooth"),
        "devices pairing connect",
        1,
        "",
        "",
        icons::BLUETOOTH,
        true,
    ));
}
