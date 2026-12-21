use crate::{ToolAction, parse_tool_action, request_shell_region_selection};

#[test]
fn only_known_interactive_tools_are_routable_over_rpc() {
    assert_eq!(parse_tool_action("ocr"), Some(ToolAction::Ocr));
    assert_eq!(parse_tool_action("qr"), Some(ToolAction::Barcode));
    assert_eq!(parse_tool_action("lens"), Some(ToolAction::Lens));
    assert_eq!(parse_tool_action("vault"), None);
    assert_eq!(parse_tool_action("ocr; rm -rf /"), None);
}

/// Needs a live Wayland session: `cargo test -- --ignored`.
#[test]
#[ignore]
fn color_pick_reads_a_live_pixel_as_hex() {
    let hex = crate::pick_color(10, 10).expect("pixel");
    assert_eq!(hex.len(), 7);
    assert!(hex.starts_with('#') && hex[1..].chars().all(|c| c.is_ascii_hexdigit()));
}

#[test]
fn region_selection_ipc_accepts_only_known_actions() {
    assert!(request_shell_region_selection("invalid").is_err());
}
