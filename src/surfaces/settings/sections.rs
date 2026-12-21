//! Network, Bluetooth, Mixer, Effects, Theme, Binds, System, Compositor,
//! Mods, WiredOS.

use super::model::SectionMeta;
use super::*;

/// Effects, Theme, Binds, System, Compositor, Mods (section 9), WiredOS
/// (section 8). WiredOS icon = `Config.theme.wiredosIcon` or the bundled SVG.
pub fn section_model() -> Vec<SectionMeta> {
    let wiredos_icon = {
        let configured = crate::shell::config::WiredConfig::qml_theme_string("wiredosIcon", "");
        if configured.trim().is_empty() {
            crate::theme::resolve_ui_asset("assets/wiredos/wiredos-icon.svg")
                .to_string_lossy()
                .into_owned()
        } else {
            configured
        }
    };
    vec![
        SectionMeta {
            label: i18n::t("settings.network"),
            icon: icons::WIFI_HIGH.to_owned(),
            is_icon: true,
            section: 0,
        },
        SectionMeta {
            label: "Firewall".to_owned(),
            icon: icons::SHIELD.to_owned(),
            is_icon: true,
            section: 10,
        },
        SectionMeta {
            label: i18n::t("settings.bluetooth"),
            icon: icons::BLUETOOTH.to_owned(),
            is_icon: true,
            section: 1,
        },
        SectionMeta {
            label: i18n::t("settings.mixer"),
            icon: icons::FADERS.to_owned(),
            is_icon: true,
            section: 2,
        },
        SectionMeta {
            label: i18n::t("settings.effects"),
            icon: icons::WAVEFORM.to_owned(),
            is_icon: true,
            section: 3,
        },
        SectionMeta {
            label: i18n::t("settings.theme"),
            icon: icons::PAINT_BRUSH.to_owned(),
            is_icon: true,
            section: 4,
        },
        SectionMeta {
            label: i18n::t("settings.binds"),
            icon: icons::KEYBOARD.to_owned(),
            is_icon: true,
            section: 5,
        },
        SectionMeta {
            label: i18n::t("settings.system"),
            icon: icons::CIRCUITRY.to_owned(),
            is_icon: true,
            section: 6,
        },
        SectionMeta {
            label: i18n::t("settings.compositor"),
            icon: icons::COMPOSITOR.to_owned(),
            is_icon: true,
            section: 7,
        },
        SectionMeta {
            label: "Mods".to_owned(),
            icon: icons::PUZZLE_PIECE.to_owned(),
            is_icon: true,
            section: 9,
        },
        SectionMeta {
            label: i18n::t("settings.wiredos"),
            icon: wiredos_icon,
            is_icon: false,
            section: 8,
        },
    ]
}
