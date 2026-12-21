use super::*;

pub(super) fn push_effects(items: &mut Vec<IndexItem>) {
    // --- Effects (3) ---
    items.push(item(
        &i18n::t("settings.audio_effects"),
        "equalizer bass treble easyeffects",
        3,
        "",
        "",
        icons::WAVEFORM,
        true,
    ));
}
