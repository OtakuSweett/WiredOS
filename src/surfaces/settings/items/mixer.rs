use super::*;

pub(super) fn push_mixer(items: &mut Vec<IndexItem>) {
    // --- Mixer (2) ---
    items.push(item(
        &i18n::t("settings.audio_mixer"),
        "sound volume output input mic speaker",
        2,
        "",
        "",
        icons::FADERS,
        true,
    ));
}
