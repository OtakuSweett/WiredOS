use super::{shell_ipc_message, surface_toggle_blocked_while_locked, user_cycle_next};

#[test]
fn locked_state_blocks_shell_surface_toggles() {
    // Interactive surfaces must be blocked while locked.
    for cmd in [
        "launcher",
        "toggle launcher",
        "ui.toggle launcher",
        "dashboard",
        "toggle dashboard",
        "user cycle",
        "ui.user cycle",
        "overview",
        "powermenu",
        "tools",
        "clipboard",
        "notes",
        "presets",
        "notifications",
        "notch-media",
        "emoji",
        "screenrecord",
        "mirror",
        "region screenshot",
        "region ocr",
        "bar",
        "toggle bar",
        "pin bar",
        "dock",
        "toggle dock",
        "notifications clear",
        "corners on",
        "corners off",
    ] {
        assert!(
            surface_toggle_blocked_while_locked(cmd),
            "'{cmd}' must be blocked while locked"
        );
    }
    // Non-surface commands stay allowed (lock itself, reload, OSD, config).
    for cmd in [
        "lock",
        "toggle lockscreen",
        "reload",
        "volume up",
        "brightness up",
    ] {
        assert!(
            !surface_toggle_blocked_while_locked(cmd),
            "'{cmd}' must stay available while locked"
        );
    }
}

#[test]
fn user_cycle_routes_to_the_shell_and_maps_modules() {
    assert_eq!(
        shell_ipc_message("user cycle").as_deref(),
        Some("user cycle")
    );
    assert_eq!(user_cycle_next("dashboard"), "overview");
    assert_eq!(user_cycle_next("overview"), "launcher");
    assert_eq!(user_cycle_next("launcher"), "");
    assert_eq!(user_cycle_next(""), "dashboard");
    assert_eq!(user_cycle_next("tools"), "dashboard");
}

#[test]
fn reload_reaches_the_live_shell_ipc_without_becoming_a_toggle() {
    assert_eq!(shell_ipc_message("reload").as_deref(), Some("reload"));
    assert_eq!(shell_ipc_message("run reload").as_deref(), Some("reload"));
    assert_eq!(
        shell_ipc_message("run dashboard").as_deref(),
        Some("toggle dashboard")
    );
    assert_eq!(shell_ipc_message("system status"), None);
}

#[test]
fn routes_interactive_capture_tools_to_the_native_shell_selector() {
    assert_eq!(
        shell_ipc_message("screenshot").as_deref(),
        Some("region screenshot")
    );
    assert_eq!(shell_ipc_message("run ocr").as_deref(), Some("region ocr"));
    assert_eq!(shell_ipc_message("qr").as_deref(), Some("region qr"));
    assert_eq!(
        shell_ipc_message("screenrecord").as_deref(),
        Some("screenrecord")
    );
    assert_eq!(
        shell_ipc_message("run screenrecord").as_deref(),
        Some("screenrecord")
    );
    assert_eq!(shell_ipc_message("mirror").as_deref(), Some("mirror"));
    assert_eq!(shell_ipc_message("run mirror").as_deref(), Some("mirror"));
    assert_eq!(
        shell_ipc_message("toggle mirror").as_deref(),
        Some("toggle mirror")
    );
    assert_eq!(shell_ipc_message("lens /tmp/input.png"), None);
    assert_eq!(
        shell_ipc_message("pomodoro check").as_deref(),
        Some("pomodoro check")
    );
    assert_eq!(
        shell_ipc_message("run pomodoro stop").as_deref(),
        Some("pomodoro stop")
    );
    assert_eq!(
        shell_ipc_message("suspend prepare").as_deref(),
        Some("suspend prepare")
    );
    assert_eq!(
        shell_ipc_message("run suspend wake").as_deref(),
        Some("suspend wake")
    );
}
