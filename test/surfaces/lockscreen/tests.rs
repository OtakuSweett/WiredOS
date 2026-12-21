//! Tests 1:1 del lockscreen (port de `pam_tests`): PAM conversation, directorio
//! de config, radios/reloj/shake y helpers del reproductor.

use super::css::lockscreen_capsule_radius;
use super::logic::{
    lock_player_icon, lock_player_mode_dim, lock_player_mode_icon, lock_player_slider_ratio,
    lock_player_title, lockscreen_clock_parts, wrong_password_shake_offset,
};
use super::pam::{
    PAM_PROMPT_ECHO_OFF, PAM_SUCCESS, PamCredentials, PamMessage, PamResponse, free_pam_responses,
    pam_config_dir, pam_conversation,
};
use crate::shell::icons;
use std::ffi::{CStr, CString};

#[test]
fn uses_the_same_password_service_directory_as_the_qml_lockscreen() {
    let directory = pam_config_dir().expect("lockscreen PAM config should be installed");
    assert!(directory.join("password.conf").is_file());
}

#[test]
fn answers_hidden_password_prompts_from_the_auth_context() {
    let mut credentials = PamCredentials {
        user: CString::new("test-user").unwrap(),
        password: b"secret\0".to_vec(),
    };
    let message = PamMessage {
        style: PAM_PROMPT_ECHO_OFF,
        message: std::ptr::null(),
    };
    let mut messages = [&message as *const PamMessage];
    let mut responses: *mut PamResponse = std::ptr::null_mut();
    let status = unsafe {
        pam_conversation(
            1,
            messages.as_mut_ptr(),
            &mut responses,
            (&mut credentials as *mut PamCredentials).cast(),
        )
    };
    assert_eq!(status, PAM_SUCCESS);
    assert_eq!(
        unsafe { CStr::from_ptr((*responses).response) }.to_bytes(),
        b"secret"
    );
    unsafe { free_pam_responses(responses, 1) };
}

#[test]
fn lockscreen_radii_clock_formats_and_shake_follow_qml_1_to_1() {
    assert_eq!(lockscreen_capsule_radius(96.0, 16), 48.0);
    assert_eq!(lockscreen_capsule_radius(64.0, 16), 32.0);
    assert_eq!(lockscreen_capsule_radius(48.0, 8), 12.0);
    assert_eq!(lockscreen_capsule_radius(96.0, 0), 0.0);

    assert_eq!(
        lockscreen_clock_parts(0, 5, true),
        ("12".into(), "05".into(), "am".into())
    );
    assert_eq!(
        lockscreen_clock_parts(15, 42, true),
        ("3".into(), "42".into(), "pm".into())
    );
    assert_eq!(
        lockscreen_clock_parts(5, 9, false),
        ("05".into(), "09".into(), String::new())
    );

    assert_eq!(wrong_password_shake_offset(0.0), 0.0);
    assert!((wrong_password_shake_offset(50.0) - 10.0).abs() < 1e-9);
    assert!((wrong_password_shake_offset(150.0) - (-10.0)).abs() < 1e-9);
    assert!((wrong_password_shake_offset(250.0) - 10.0).abs() < 1e-9);
    assert_eq!(wrong_password_shake_offset(300.0), 0.0);
}

#[test]
fn lock_player_icons_modes_title_and_slider_ratio_match_lock_player_qml() {
    assert_eq!(lock_player_title(""), "No hay reproducción activa");
    assert_eq!(lock_player_title("Track"), "Track");

    assert_eq!(lock_player_mode_icon(true, "None"), icons::SHUFFLE);
    assert_eq!(lock_player_mode_icon(false, "Track"), icons::REPEAT_ONCE);
    assert_eq!(lock_player_mode_icon(false, "Playlist"), icons::REPEAT);
    assert!(lock_player_mode_dim(false, true, true, "None"));
    assert!(!lock_player_mode_dim(true, true, false, "None"));
    assert!(!lock_player_mode_dim(false, false, true, "Track"));

    assert_eq!(
        lock_player_icon("org.mpris.MediaPlayer2.spotify", "", "", false),
        icons::SPOTIFY
    );
    assert_eq!(
        lock_player_icon("org.mpris.MediaPlayer2.zen", "", "Zen Browser", true),
        icons::GLOBE
    );
    assert_eq!(
        lock_player_icon("org.mpris.MediaPlayer2.firefox.instance1", "", "", false),
        icons::FIREFOX
    );

    assert_eq!(lock_player_slider_ratio(false, 0.2, 50, 200), 0.25);
    assert_eq!(lock_player_slider_ratio(true, 0.85, 50, 200), 0.85);
    assert_eq!(lock_player_slider_ratio(false, 0.5, 10, 0), 0.0);
}

#[test]
fn lockscreen_css_tracks_styled_rect_palette_for_dark_and_light_modes() {
    use super::css::lockscreen_css_for_palette;
    use crate::theme::ThemePalette;

    let mut dark = ThemePalette::load();
    dark.background = "#14141b".into();
    dark.over_background = "#e6e6f0".into();
    dark.surface = "#1e1e29".into();
    dark.primary = "#b4befe".into();
    dark.over_primary = "#11111b".into();

    let dark_css = lockscreen_css_for_palette(&dark, 16);
    assert!(dark_css.contains(".lock-capsule"));
    assert!(dark_css.contains("background: transparent;"));
    assert!(dark_css.contains(".lock-media-btn:hover"));
    assert!(dark_css.contains(".lock-media-btn:active"));
    assert!(dark_css.contains("border-radius: 48px;"));
    assert!(dark_css.contains("border-radius: 24px;"));
    assert!(dark_css.contains(&dark.styled_rect_config("pane").item_color));
    assert!(dark_css.contains(&dark.styled_rect_config("bg").item_color));

    let mut light = dark.clone();
    light.background = "#f5f5fa".into();
    light.over_background = "#11111b".into();
    light.surface = "#ffffff".into();
    light.primary = "#1e66f5".into();
    light.over_primary = "#ffffff".into();

    let light_css = lockscreen_css_for_palette(&light, 0);
    assert!(light_css.contains("border-radius: 0px;"));
    assert!(light_css.contains(&light.styled_rect_config("pane").item_color));
    assert!(light_css.contains(&light.styled_rect_config("bg").item_color));
    assert_ne!(dark_css, light_css);
}

#[test]
fn lockscreen_stagger_curve_and_ring_state_machine() {
    use super::{LockRingState, lockscreen_ring_state, lockscreen_stagger_progress};
    // Ring state transitions: Idle -> Authenticating -> Error
    assert_eq!(lockscreen_ring_state(false, false), LockRingState::Idle);
    assert_eq!(
        lockscreen_ring_state(true, false),
        LockRingState::Authenticating
    );
    assert_eq!(lockscreen_ring_state(true, true), LockRingState::Error);
    assert_eq!(lockscreen_ring_state(false, true), LockRingState::Error);

    // Staggered progress: before delay is 0.0, after delay+span is 1.0 (0 Hz rest)
    assert_eq!(lockscreen_stagger_progress(0.0, 0.22, 0.78), 0.0);
    assert_eq!(lockscreen_stagger_progress(0.20, 0.22, 0.78), 0.0);
    let mid = lockscreen_stagger_progress(0.55, 0.22, 0.78);
    assert!(mid > 0.0 && mid < 1.0);
    assert_eq!(lockscreen_stagger_progress(1.0, 0.22, 0.78), 1.0);
}
