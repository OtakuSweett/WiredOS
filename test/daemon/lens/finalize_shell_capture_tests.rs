use super::finalize_shell_capture;
use std::fs;
use std::path::Path;

pub fn stamp() -> u128 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos()
}

#[test]
pub fn finalize_accepts_prefixed_temp_capture_and_moves_it() {
    let src = std::env::temp_dir().join(format!("wiredos_shot_test_{}.png", stamp()));
    fs::write(&src, b"placeholder bytes (finalize does not decode)").unwrap();
    let result = finalize_shell_capture(src.to_string_lossy().as_ref(), false).unwrap();
    let dest = result
        .get("path")
        .and_then(|v| v.as_str())
        .expect("finalize returns a path");
    assert!(
        dest.contains("Pictures/Screenshots"),
        "unexpected dest: {dest}"
    );
    assert!(Path::new(dest).is_file());
    assert!(!src.exists(), "temp source must be moved away");
    assert_eq!(
        result.get("clipboard_copied").and_then(|v| v.as_bool()),
        Some(false)
    );
    fs::remove_file(dest).ok();
}

#[test]
pub fn finalize_rejects_paths_outside_temp_and_wrong_prefix() {
    let err = finalize_shell_capture("/etc/hostname", false).unwrap_err();
    assert!(
        err.contains("outside the temp directory"),
        "unexpected error: {err}"
    );

    let bad = std::env::temp_dir().join(format!("wiredos_NOT_a_shot_{}.png", stamp()));
    fs::write(&bad, b"x").unwrap();
    let err = finalize_shell_capture(bad.to_string_lossy().as_ref(), false).unwrap_err();
    assert!(err.contains("wiredos_shot_"), "unexpected error: {err}");
    fs::remove_file(&bad).ok();

    let err = finalize_shell_capture("", false).unwrap_err();
    assert!(!err.is_empty());
}
