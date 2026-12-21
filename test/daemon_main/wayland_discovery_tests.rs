use crate::discover_wayland_display;
use std::fs;
use std::time::{Duration, SystemTime};

fn set_mtime(path: &std::path::Path, secs: u64) {
    let file = fs::File::options().write(true).open(path).unwrap();
    let times =
        fs::FileTimes::new().set_modified(SystemTime::UNIX_EPOCH + Duration::from_secs(secs));
    file.set_times(times).unwrap();
}

#[test]
fn picks_newest_wayland_socket_ignoring_locks_and_unrelated_files() {
    let base = std::env::temp_dir().join(format!(
        "wiredos-wayland-disc-{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::create_dir_all(&base).unwrap();

    fs::write(base.join("wayland-1"), b"").unwrap();
    set_mtime(&base.join("wayland-1"), 1);
    // Companion lock más "nuevo": debe ignorarse.
    fs::write(base.join("wayland-1.lock"), b"").unwrap();
    set_mtime(&base.join("wayland-1.lock"), 500);
    fs::write(base.join("wayland-2"), b"").unwrap();
    set_mtime(&base.join("wayland-2"), 100);
    // Archivo ajeno más nuevo: debe ignorarse.
    fs::write(base.join("something-else"), b"").unwrap();
    set_mtime(&base.join("something-else"), 900);

    assert_eq!(
        discover_wayland_display(&base).as_deref(),
        Some("wayland-2")
    );
    fs::remove_dir_all(&base).unwrap();
}

#[test]
fn returns_none_without_wayland_sockets() {
    let base = std::env::temp_dir().join(format!(
        "wiredos-wayland-empty-{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::create_dir_all(&base).unwrap();
    fs::write(base.join("wayland-1.lock"), b"").unwrap();
    assert_eq!(discover_wayland_display(&base), None);
    fs::remove_dir_all(&base).unwrap();
}
