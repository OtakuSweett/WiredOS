use super::*;

#[test]
fn desktop_margins_grid_math_drop_mapping_and_context_menu_match_qml_1_to_1() {
    let m_top_bg = desktop_container_margins("top", true);
    assert_eq!(
        (m_top_bg.top, m_top_bg.bottom, m_top_bg.left, m_top_bg.right),
        (60, 16, 16, 16)
    );
    let m_left_nobg = desktop_container_margins("left", false);
    assert_eq!(
        (
            m_left_nobg.top,
            m_left_nobg.bottom,
            m_left_nobg.left,
            m_left_nobg.right
        ),
        (16, 16, 56, 16)
    );
    let m_fallback = desktop_container_margins("invalid", true);
    assert_eq!(m_fallback, m_top_bg);

    // `cellHeight = iconSize(40) + 40 + spacingVertical(16) = 96`
    let gm = DesktopGridMetrics::compute(1920, 1004, 40, 16);
    assert_eq!(gm.cell_size, 96);
    assert_eq!(gm.max_rows, 10);
    assert_eq!(gm.max_cols, 20);

    assert_eq!(
        desktop_slot_coords(0, gm.max_rows, gm.cell_size),
        (0.0, 0.0)
    );
    assert_eq!(
        desktop_slot_coords(9, gm.max_rows, gm.cell_size),
        (0.0, 864.0)
    );
    assert_eq!(
        desktop_slot_coords(10, gm.max_rows, gm.cell_size),
        (96.0, 0.0)
    );

    assert_eq!(
        desktop_drop_target_index(120.0, 210.0, 1920.0, 1004.0, 96, 10, 20),
        Some(12)
    );
    assert_eq!(
        desktop_drop_target_index(-5.0, 10.0, 1920.0, 1004.0, 96, 10, 20),
        None
    );

    let menu = build_desktop_context_menu_items("/tmp/test.desktop", true, Rc::new(|| {}));
    assert_eq!(menu.len(), 3);
    assert_eq!(menu[0].icon, icons::LAUNCH);
    assert!(!menu[0].is_separator);
    assert!(menu[1].is_separator);
    assert_eq!(menu[2].icon, icons::TRASH);
    assert_eq!(menu[2].text_color.as_deref(), Some("overError"));
    assert_eq!(menu[2].highlight_color.as_deref(), Some("error"));
}

#[test]
fn desktop_icon_thumbnails_dimensions_and_fallback_glyph_match_qml_1_to_1() {
    assert_eq!(desktop_icon_dimensions(40), (60, 80));
    assert_eq!(desktop_icon_dimensions(48), (72, 88));

    let home = Path::new("/home/testuser");
    assert_eq!(
        desktop_thumbnail_path("/home/testuser/Desktop/Photo.PNG", "image", false, home),
        Some(PathBuf::from(
            "/home/testuser/.cache/wiredos/desktop_thumbnails/Photo.PNG.jpg"
        ))
    );
    assert_eq!(
        desktop_thumbnail_path("/home/testuser/Desktop/clip.mp4", "media", false, home),
        Some(PathBuf::from(
            "/home/testuser/.cache/wiredos/desktop_thumbnails/clip.mp4.jpg"
        ))
    );
    assert_eq!(
        desktop_thumbnail_path("/home/testuser/Desktop/Docs", "folder", false, home),
        None
    );
    assert_eq!(
        desktop_thumbnail_path("/home/testuser/Desktop/app.desktop", "desktop", true, home),
        None
    );
    assert_eq!(
        desktop_thumbnail_path("/home/testuser/Desktop/notes.txt", "text", false, home),
        None
    );

    assert_eq!(desktop_fallback_glyph("folder"), "📁");
    assert_eq!(desktop_fallback_glyph("file"), "📄");
}
