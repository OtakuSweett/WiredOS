use super::DesktopManager;
use gtk4::gio::prelude::*;

#[test]
fn converts_paths_with_spaces_and_quotes_to_escaped_file_uris() {
    let path = "/tmp/a quote's file.txt";
    let uri = crate::shared::app_launch::file_uri(path);
    assert!(uri.starts_with("file:///tmp/"));
    assert!(uri.contains("%20"));
    assert_eq!(
        gtk4::gio::File::for_uri(&uri)
            .path()
            .unwrap()
            .to_string_lossy(),
        path
    );
}

#[test]
fn trash_rejects_a_missing_file() {
    assert!(DesktopManager::trash_file("/tmp/wiredos-test-missing-trash-target-0a19d5").is_err());
}

#[test]
fn desktop_grid_slots_insert_placeholders_and_move_persistently() {
    let base =
        std::env::temp_dir().join(format!("wiredos-desktop-grid-test-{}", std::process::id()));
    let dir = base.join("desktop");
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("alpha.txt"), b"a").unwrap();
    std::fs::write(dir.join("beta.txt"), b"b").unwrap();
    let pos_file = base.join("positions.json");

    let mut mgr = DesktopManager::from_paths(dir.clone(), pos_file.clone());
    let initial = mgr.build_grid_slots(3, 2);
    assert_eq!(initial.len(), 6);
    assert_eq!(initial[0].name, "alpha.txt");
    assert!(!initial[0].is_placeholder);
    assert_eq!(initial[1].name, "beta.txt");
    assert!(!initial[1].is_placeholder);
    assert!(initial[2].is_placeholder);

    // Move alpha (index 0) onto empty slot 4 (`col = 1, row = 1`).
    assert!(mgr.move_grid_item(0, 4, 3, 2));
    let moved = mgr.build_grid_slots(3, 2);
    assert!(moved[0].is_placeholder);
    assert_eq!(moved[1].name, "beta.txt");
    assert_eq!(moved[4].name, "alpha.txt");
    assert_eq!((moved[4].grid_x, moved[4].grid_y), (1, 1));

    // Reload from disk, then `ListModel.move` semantics (`moveItem:220-232`):
    // beta (1) dropped onto occupied slot 4 → the items between shift one
    // cell toward the source (alpha 4→3) and beta lands on 4.
    let mut reloaded = DesktopManager::from_paths(dir, pos_file);
    assert!(reloaded.move_grid_item(1, 4, 3, 2));
    let moved_list = reloaded.build_grid_slots(3, 2);
    assert!(moved_list[1].is_placeholder);
    assert_eq!(moved_list[3].name, "alpha.txt");
    assert_eq!((moved_list[3].grid_x, moved_list[3].grid_y), (1, 0));
    assert_eq!(moved_list[4].name, "beta.txt");
    assert_eq!((moved_list[4].grid_x, moved_list[4].grid_y), (1, 1));

    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn generates_image_thumbnails_skips_fresh_entries_and_prunes_orphans() {
    let base =
        std::env::temp_dir().join(format!("wiredos-desktop-thumb-test-{}", std::process::id()));
    let dir = base.join("desktop");
    let cache = base.join("cache");
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::create_dir_all(&cache).unwrap();

    // Valid 2x2 PNG via GdkPixbuf
    let raw = gtk4::glib::Bytes::from_static(&[255, 0, 0, 0, 255, 0, 0, 0, 255, 255, 255, 0]);
    let pb = gtk4::gdk_pixbuf::Pixbuf::from_bytes(
        &raw,
        gtk4::gdk_pixbuf::Colorspace::Rgb,
        false,
        8,
        2,
        2,
        6,
    );
    pb.savev(dir.join("sample.png"), "png", &[]).unwrap();
    std::fs::write(cache.join("orphan.png.jpg"), b"old").unwrap();

    let created = DesktopManager::generate_thumbnails_in(&dir, &cache);
    assert_eq!(created, 1);
    assert!(cache.join("sample.png.jpg").is_file());
    assert!(!cache.join("orphan.png.jpg").exists());

    // Second pass skips up-to-date thumbnail
    assert_eq!(DesktopManager::generate_thumbnails_in(&dir, &cache), 0);
    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn desktop_entry_parser_reads_main_section_before_actions() {
    let base =
        std::env::temp_dir().join(format!("wiredos-desktop-entry-test-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&base);
    let entry = base.join("app.desktop");
    std::fs::write(
        &entry,
        "[Desktop Action Extra]\nName=Wrong\n[Desktop Entry]\nName=Right\nIcon=app-icon\n",
    )
    .unwrap();
    let (name, icon) = DesktopManager::parse_desktop_entry(&entry);
    assert_eq!(name.as_deref(), Some("Right"));
    assert_eq!(icon.as_deref(), Some("app-icon"));
    let _ = std::fs::remove_dir_all(&base);
}
