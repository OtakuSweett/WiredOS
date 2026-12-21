use crate::{
    parse_hypr_workspace_event_id, resolve_compositor_dispatch, resolve_shell_binary_from,
};
use std::fs;
use std::time::{SystemTime, UNIX_EPOCH};

#[test]
fn prefers_sibling_wiredos_shell_next_to_daemon_executable() {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!("wiredos-sup-{nanos}"));
    fs::create_dir_all(&dir).unwrap();
    let daemon = dir.join("wiredos-daemon");
    let shell = dir.join("wiredos-shell");
    fs::write(&daemon, b"").unwrap();
    fs::write(&shell, b"").unwrap();

    assert_eq!(resolve_shell_binary_from(Some(&daemon)), Some(shell));
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn compositor_dispatch_and_hypr_event_workspace_parsing_match_axctl_service_qml_1_to_1() {
    let s = |vals: &[&str]| vals.iter().map(|v| (*v).to_string()).collect::<Vec<_>>();
    assert_eq!(
        resolve_compositor_dispatch(&s(&["workspace", "switch", "3"])).as_deref(),
        Some("workspace 3")
    );
    assert_eq!(
        resolve_compositor_dispatch(&s(&["window", "close", "0x123"])).as_deref(),
        Some("closewindow address:0x123")
    );
    assert_eq!(
        resolve_compositor_dispatch(&s(&["window", "focus", "0xabc"])).as_deref(),
        Some("focuswindow address:0xabc")
    );
    assert_eq!(
        resolve_compositor_dispatch(&s(&["window", "move-to-workspace-silent", "4", "0xdead"]))
            .as_deref(),
        Some("movetoworkspacesilent 4,address:0xdead")
    );
    assert_eq!(
        resolve_compositor_dispatch(&s(&["monitor", "focus", "DP-1"])).as_deref(),
        Some("focusmonitor DP-1")
    );
    assert_eq!(
        resolve_compositor_dispatch(&s(&["workspace", "toggle-special", "magic"])).as_deref(),
        Some("togglespecialworkspace magic")
    );
    assert_eq!(
        resolve_compositor_dispatch(&s(&["workspace", "toggle-special"])).as_deref(),
        Some("togglespecialworkspace")
    );
    assert_eq!(
        resolve_compositor_dispatch(&s(&["system", "execute", "fullscreen 0"])).as_deref(),
        Some("fullscreen 0")
    );

    assert_eq!(parse_hypr_workspace_event_id("workspace>>5"), Some(5));
    assert_eq!(
        parse_hypr_workspace_event_id("workspacev2>>12,main"),
        Some(12)
    );
    assert_eq!(parse_hypr_workspace_event_id("focusedmon>>DP-1,7"), Some(7));
    assert_eq!(parse_hypr_workspace_event_id("workspace>>-1"), None);
}

#[test]
fn wallpaper_cli_parser_extracts_path_scheme_oled_tint_and_monitor_flags() {
    let s = |vals: &[&str]| vals.iter().map(|v| (*v).to_string()).collect::<Vec<_>>();
    let parsed = crate::parse_wallpaper_cli_params(&s(&[
        "/tmp/bg.png",
        "-scheme",
        "scheme-tonal-spot",
        "-oled",
        "-tint",
        "-monitor",
        "DP-1",
    ]));
    assert_eq!(parsed["path"], "/tmp/bg.png");
    assert_eq!(parsed["scheme"], "scheme-tonal-spot");
    assert_eq!(parsed["oled"], true);
    assert_eq!(parsed["tint"], true);
    assert_eq!(parsed["monitor"], "DP-1");
}
