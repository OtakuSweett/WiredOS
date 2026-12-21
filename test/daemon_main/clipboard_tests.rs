use crate::{clipboard_matches_hash, image_extension, select_clipboard_mime, simple_bytes_hash};

#[test]
fn selects_preferred_wayland_clipboard_mimes() {
    let offered = vec![
        "text/plain".to_owned(),
        "image/jpeg".to_owned(),
        "text/plain;charset=utf-8".to_owned(),
        "image/png".to_owned(),
    ];
    assert_eq!(
        select_clipboard_mime(&offered, true),
        Some("text/plain;charset=utf-8")
    );
    assert_eq!(select_clipboard_mime(&offered, false), Some("image/png"));
    assert_eq!(select_clipboard_mime(&[], true), None);
    assert_eq!(image_extension("image/jpeg"), Some("jpg"));
    assert_eq!(image_extension("image/svg+xml"), None);
}

#[test]
fn clipboard_clear_hash_only_matches_the_current_contents() {
    let current = b"clipboard contents";
    let hash = simple_bytes_hash(current);
    assert!(clipboard_matches_hash(current, &hash));
    assert!(!clipboard_matches_hash(b"newer clipboard contents", &hash));
    assert!(!clipboard_matches_hash(current, ""));
}
