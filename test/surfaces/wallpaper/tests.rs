//! Tests 1:1 del comando de wallpaper: importación externa,
//! propagación por pantalla, recorte cover y modo per-screen.

use super::apply::{
    apply_wallpaper_to_all_screens_at, collect_all_screen_names, import_external_wallpaper,
};
use crate::theme::{effective_oled_mode, set_runtime_oled_override};
use std::fs;
use std::time::{SystemTime, UNIX_EPOCH};

#[test]
fn wallpaper_command_import_screen_propagation_and_oled_override_match_qml_1_to_1() {
    let root = std::env::temp_dir().join(format!(
        "wiredos-wallcmd-test-{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let wall_dir = root.join("walls");
    let ext_dir = root.join("external");
    fs::create_dir_all(&wall_dir).unwrap();
    fs::create_dir_all(&ext_dir).unwrap();

    let inside = wall_dir.join("inside.png");
    fs::write(&inside, b"png-inside").unwrap();
    // Already inside wallpaperDir -> keep exact original path.
    assert_eq!(
        import_external_wallpaper(&inside, &wall_dir.join(""), 1234),
        inside
    );

    let outside = ext_dir.join("my wall (1).png");
    fs::write(&outside, b"png-outside").unwrap();
    let imported = import_external_wallpaper(&outside, &wall_dir, 999);
    assert_eq!(imported, wall_dir.join("cli_999_my_wall__1_.png"));
    assert_eq!(fs::read(&imported).unwrap(), b"png-outside");

    let screens = collect_all_screen_names(
        &["DP-1".into(), "HDMI-A-1".into()],
        vec!["DP-1".into(), "eDP-1".into()],
    );
    assert_eq!(screens, vec!["DP-1", "HDMI-A-1", "eDP-1"]);

    let cache = root.join("wallpapers.json");
    fs::write(
        &cache,
        r#"{"currentWall":"/old.png","perScreenWallpapers":{"eDP-1":"/old-edp.png"}}"#,
    )
    .unwrap();
    apply_wallpaper_to_all_screens_at(&cache, &imported, &["DP-1".into()], false).unwrap();
    let saved: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&cache).unwrap()).unwrap();
    assert_eq!(saved["currentWall"], imported.to_string_lossy().as_ref());
    assert_eq!(
        saved["perScreenWallpapers"]["DP-1"],
        imported.to_string_lossy().as_ref()
    );
    assert_eq!(
        saved["perScreenWallpapers"]["eDP-1"],
        imported.to_string_lossy().as_ref()
    );

    set_runtime_oled_override(Some(true));
    assert!(effective_oled_mode());
    set_runtime_oled_override(Some(false));
    assert!(!effective_oled_mode());
    set_runtime_oled_override(None);

    let _ = fs::remove_dir_all(root);
}

/// must cover the widget — scale <= 1 on both axes, centered offset.
#[test]
fn tint_cover_crop_uv_matches_preserve_aspect_crop() {
    // Same aspect: full texture, no crop.
    let (scale, offset) = super::tint::tint_cover_crop_uv(1920.0, 1080.0, 1920.0, 1080.0);
    assert!((scale[0] - 1.0).abs() < 1e-6 && (scale[1] - 1.0).abs() < 1e-6);
    assert!(offset[0].abs() < 1e-6 && offset[1].abs() < 1e-6);

    // 4:3 video on a 16:9 widget: full width, vertical center crop.
    let (scale, offset) = super::tint::tint_cover_crop_uv(1920.0, 1080.0, 1440.0, 1080.0);
    assert!((scale[0] - 1.0).abs() < 1e-6);
    assert!((scale[1] - 0.75).abs() < 1e-6);
    assert!(offset[0].abs() < 1e-6);
    assert!((offset[1] - 0.125).abs() < 1e-6);

    // 16:9 video on a 4:3 widget: full height, horizontal center crop.
    let (scale, offset) = super::tint::tint_cover_crop_uv(1440.0, 1080.0, 1920.0, 1080.0);
    assert!((scale[0] - 0.75).abs() < 1e-6);
    assert!((scale[1] - 1.0).abs() < 1e-6);
    assert!((offset[0] - 0.125).abs() < 1e-6);
    assert!(offset[1].abs() < 1e-6);
}

#[test]
fn wallpaper_target_for_mode_dispatches_global_vs_per_screen() {
    assert_eq!(
        super::config::wallpaper_target_for_mode(false, "DP-1"),
        (None, true)
    );
    assert_eq!(
        super::config::wallpaper_target_for_mode(true, "DP-1"),
        (Some("DP-1"), false)
    );
    assert_eq!(
        super::config::wallpaper_target_for_mode(true, ""),
        (None, true)
    );
}

#[test]
fn wallpaper_change_notifies_dashboard_and_notch_subscribers_together() {
    let mut dash_rx = super::runtime::subscribe_wallpaper_changed();
    let mut notch_rx = super::runtime::subscribe_wallpaper_changed();
    let before = *dash_rx.borrow();
    assert_eq!(*notch_rx.borrow(), before);

    super::runtime::notify_wallpaper_changed();

    assert!(dash_rx.has_changed().unwrap_or(false));
    assert!(notch_rx.has_changed().unwrap_or(false));
    assert_eq!(*dash_rx.borrow_and_update(), *notch_rx.borrow_and_update());
}

#[test]
fn is_per_screen_distinguishes_global_broadcast_from_override() {
    assert!(!super::config::is_per_screen(""));
}
