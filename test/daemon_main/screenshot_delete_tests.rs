use crate::delete_screenshot_under;
use std::fs;

#[test]
fn only_removes_files_inside_the_screenshot_directory() {
    let base = std::env::temp_dir().join(format!(
        "wiredos-preview-delete-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let root = base.join("Pictures/Screenshots");
    let outside = base.join("important.txt");
    fs::create_dir_all(&root).unwrap();
    fs::write(root.join("capture.png"), b"capture").unwrap();
    fs::write(&outside, b"keep").unwrap();

    assert!(delete_screenshot_under(&root, &root.join("capture.png")));
    assert!(!root.join("capture.png").exists());
    assert!(!delete_screenshot_under(&root, &outside));
    assert_eq!(fs::read(&outside).unwrap(), b"keep");
    fs::remove_dir_all(base).unwrap();
}
