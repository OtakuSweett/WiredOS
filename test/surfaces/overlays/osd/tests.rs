use super::{
    OSD_HIDE_TIMEOUT_MS, OsdAccentRole, OsdIndicator, OsdRoute, OsdStateMachine, icons,
    osd_accent_role, osd_effective_colors, osd_icon, osd_label, resolve_osd_route,
};
use crate::theme::ThemePalette;

#[test]
fn maps_osd_icons_and_labels_1_to_1_with_osd_qml_and_audio_qml() {
    assert_eq!(osd_label(OsdIndicator::Volume), "AUDIO");
    assert_eq!(osd_label(OsdIndicator::Mic), "MIC");
    assert_eq!(osd_label(OsdIndicator::Brightness), "BRIGHTNESS");

    assert_eq!(osd_icon(OsdIndicator::Volume, 80, true), icons::SPEAKER_X);
    assert_eq!(
        osd_icon(OsdIndicator::Volume, 0, false),
        icons::SPEAKER_NONE
    );
    assert_eq!(
        osd_icon(OsdIndicator::Volume, 25, false),
        icons::SPEAKER_LOW
    );
    assert_eq!(
        osd_icon(OsdIndicator::Volume, 60, false),
        icons::SPEAKER_HIGH
    );

    assert_eq!(osd_icon(OsdIndicator::Mic, 50, true), icons::MIC_SLASH);
    assert_eq!(osd_icon(OsdIndicator::Mic, 50, false), icons::MIC);
    assert_eq!(osd_icon(OsdIndicator::Brightness, 40, false), icons::SUN);
}

#[test]
fn osd_state_machine_show_update_autohide_and_zero_hz_rest() {
    let mut sm = OsdStateMachine::default();
    assert!(!sm.is_visible());
    assert!(!sm.is_animating());

    // Show in Notch at t=1000ms
    sm.show(OsdIndicator::Volume, 40, false, OsdRoute::Notch, 1000);
    assert!(sm.active);
    assert!(sm.is_visible());
    assert!(sm.is_animating());
    assert_eq!(sm.route, OsdRoute::Notch);
    assert_eq!(sm.hide_deadline_ms, 1000 + OSD_HIDE_TIMEOUT_MS);

    // Rapid update extends deadline and smoothly targets new value
    sm.show(OsdIndicator::Volume, 80, false, OsdRoute::Notch, 1400);
    assert_eq!(sm.percentage, 80);
    assert!((sm.target_progress - 0.8).abs() < 1e-6);
    assert_eq!(sm.hide_deadline_ms, 1400 + OSD_HIDE_TIMEOUT_MS);

    // Advance until settled -> must reach 0 Hz (step returns false)
    let mut steps = 0;
    while sm.step(1.0 / 60.0) && steps < 240 {
        steps += 1;
    }
    assert!(!sm.is_animating());
    assert!((sm.displayed_progress - 0.8).abs() < 1e-3);
    assert!((sm.morph_progress - 1.0).abs() < 1e-3);

    // Auto-hide before deadline is no-op
    assert!(!sm.tick_hide(1400 + OSD_HIDE_TIMEOUT_MS - 1));
    assert!(sm.active);

    // Auto-hide at deadline dismisses and morphs back to 0 Hz hidden
    assert!(sm.tick_hide(1400 + OSD_HIDE_TIMEOUT_MS));
    assert!(!sm.active);
    let mut hide_steps = 0;
    while sm.step(1.0 / 60.0) && hide_steps < 240 {
        hide_steps += 1;
    }
    assert!(!sm.is_visible());
    assert!(!sm.is_animating());
}

#[test]
fn osd_routes_to_fallback_without_notch_and_flags_boost_and_mute() {
    assert_eq!(resolve_osd_route(true), OsdRoute::Notch);
    assert_eq!(resolve_osd_route(false), OsdRoute::FloatingFallback);

    assert_eq!(
        osd_accent_role(OsdIndicator::Volume, 120, false),
        OsdAccentRole::Boost
    );
    assert_eq!(
        osd_accent_role(OsdIndicator::Volume, 120, true),
        OsdAccentRole::Muted
    );
    assert_eq!(
        osd_accent_role(OsdIndicator::Brightness, 100, false),
        OsdAccentRole::Normal
    );

    let pal = ThemePalette::load();
    let colors = osd_effective_colors(&pal, OsdIndicator::Volume, 50, false);
    assert_ne!(colors.bg, colors.fg);
    let boost = osd_effective_colors(&pal, OsdIndicator::Volume, 130, false);
    assert_ne!(boost.fill, colors.fill);
}
