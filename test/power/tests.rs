use super::*;

#[test]
fn power_profile_helpers_normalize_low_power_and_reject_unknown_profiles() {
    assert_eq!(normalize_profile_name("low-power"), "power-saver");
    assert_eq!(normalize_profile_name(" performance "), "performance");
    assert_eq!(normalize_profile_name(""), "balanced");
    assert_eq!(
        parse_acpi_profile_choices("low-power balanced performance"),
        vec!["power-saver", "balanced", "performance"]
    );
    assert!(PowerManager::set_power_profile("turbo-invalid").is_err());
}

#[test]
fn resolve_logout_action_prefers_uwsm_then_compositor_then_logind() {
    assert_eq!(
        resolve_logout_action_from_env(
            Some("DISPLAY WAYLAND_DISPLAY"),
            false,
            Some("sig"),
            None,
            None
        ),
        LogoutAction::UwsmStop
    );
    assert_eq!(
        resolve_logout_action_from_env(None, true, Some("sig"), Some("/tmp/s"), Some("/tmp/n")),
        LogoutAction::UwsmStop
    );
    assert_eq!(
        resolve_logout_action_from_env(None, false, Some("sig123"), None, None),
        LogoutAction::HyprlandExit
    );
    assert_eq!(
        resolve_logout_action_from_env(None, false, None, Some("/run/sway.sock"), None),
        LogoutAction::SwayExit
    );
    assert_eq!(
        resolve_logout_action_from_env(None, false, None, None, Some("/run/niri.sock")),
        LogoutAction::NiriQuit
    );
    assert_eq!(
        resolve_logout_action_from_env(None, false, None, None, None),
        LogoutAction::LogindTerminate
    );
}
