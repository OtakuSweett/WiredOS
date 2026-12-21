use super::{
    ShmFormat, apply_corner_radius, checked_region, crop_global_region, force_opaque_rgba,
    map_logical_to_physical, physical_crop_rect, release_frames, shm_to_opaque_rgba,
    to_opaque_rgb8,
};
use image::{DynamicImage, GenericImageView, Rgba, RgbaImage};

#[test]
fn physical_crop_maps_fractional_scale_and_clamps_to_buffer() {
    // 1920x1080 logical at 1.5x = 2880x1620 physical buffer.
    assert_eq!(
        physical_crop_rect((150, 300, 300, 150), (0, 0, 1920, 1080), (2880, 1620)),
        Some((225, 450, 450, 225))
    );
    // Region hanging off the right/bottom edge clamps to the buffer.
    assert_eq!(
        physical_crop_rect((1800, 900, 400, 400), (0, 0, 1920, 1080), (2880, 1620)),
        Some((2700, 1350, 180, 270))
    );
}

#[test]
fn physical_crop_handles_negative_monitor_origins_and_non_intersection() {
    // Portrait secondary monitor at (1920, 0): region fully inside it.
    assert_eq!(
        physical_crop_rect((2020, 100, 100, 50), (1920, 0, 1080, 1920), (1080, 1920)),
        Some((100, 100, 100, 50))
    );
    // No intersection -> None (caller skips this monitor).
    assert_eq!(
        physical_crop_rect((0, 0, 100, 100), (1920, 0, 1080, 1920), (1080, 1920)),
        None
    );
    // Degenerate geometry -> None.
    assert_eq!(
        physical_crop_rect((0, 0, 0, 10), (0, 0, 100, 100), (100, 100)),
        None
    );
}

#[test]
fn corner_radius_clears_corners_and_keeps_center_opaque() {
    let mut img = RgbaImage::from_pixel(8, 8, Rgba([255, 255, 255, 255]));
    apply_corner_radius(&mut img, 4);
    // Extreme corner fully transparent.
    assert_eq!(img.get_pixel(0, 0)[3], 0);
    // Center untouched.
    assert_eq!(img.get_pixel(4, 4)[3], 255);
    // Feather band between corner and center is partially transparent.
    let band = img.get_pixel(1, 1)[3];
    assert!(band < 255, "feather band must attenuate, got {band}");
}

#[test]
fn corner_radius_larger_than_half_is_clamped() {
    let mut img = RgbaImage::from_pixel(4, 4, Rgba([1, 2, 3, 255]));
    apply_corner_radius(&mut img, 100); // clamps to 2
    assert_eq!(img.get_pixel(2, 2)[3], 255);
}

#[test]
fn maps_logical_coordinates_to_physical_pixels_under_fractional_scaling() {
    // 1920x1080 logical at 1.5x scale = 2880x1620 physical.
    assert_eq!(
        map_logical_to_physical(100.0, 200.0, 1920, 1080, 2880, 1620),
        (150, 300)
    );
    // Clamp right/bottom boundary cleanly.
    assert_eq!(
        map_logical_to_physical(1920.0, 1080.0, 1920, 1080, 2880, 1620),
        (2879, 1619)
    );
}

#[test]
fn crops_global_coordinates_relative_to_negative_output_origin() {
    let mut pixels = RgbaImage::new(8, 6);
    for y in 0..6 {
        for x in 0..8 {
            pixels.put_pixel(x, y, Rgba([x as u8, y as u8, 0, 255]));
        }
    }
    let canvas = DynamicImage::ImageRgba8(pixels);

    let crop = crop_global_region(&canvas, -2, 1, 0, 2, 3, 2);

    assert_eq!(crop.dimensions(), (3, 2));
    assert_eq!(crop.get_pixel(0, 0), Rgba([2, 1, 0, 255]));
    assert_eq!(crop.get_pixel(2, 1), Rgba([4, 2, 0, 255]));
}

#[test]
fn rejects_capture_geometry_outside_supported_integer_ranges() {
    assert_eq!(checked_region(i64::MAX, 0, 10, 10), None);
    assert_eq!(checked_region(0, 0, i64::MAX, 10), None);
}

#[test]
fn releases_only_frame_files_owned_by_the_daemon_process() {
    let test_dir = std::env::temp_dir().join(format!(
        "wiredos-frame-test-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir(&test_dir).unwrap();
    std::fs::write(test_dir.join("wiredos_frame_123_output.png"), b"frame").unwrap();
    std::fs::write(test_dir.join("wiredos_frame_456_output.png"), b"other").unwrap();
    std::fs::write(test_dir.join("other.png"), b"unrelated").unwrap();

    assert_eq!(release_frames(&test_dir, 123), 1);
    assert!(!test_dir.join("wiredos_frame_123_output.png").exists());
    assert!(test_dir.join("wiredos_frame_456_output.png").exists());
    assert!(test_dir.join("other.png").exists());
    std::fs::remove_dir_all(test_dir).unwrap();
}

#[test]
fn shm_xrgb8888_and_xbgr8888_force_opaque_alpha_and_preserve_rgb_order() {
    // Little-endian XRGB8888 memory layout is [B, G, R, X] with X = 0x00.
    let xrgb_raw = [0x11, 0x22, 0x33, 0x00, 0xAA, 0xBB, 0xCC, 0x00];
    let xrgb = shm_to_opaque_rgba(ShmFormat::Xrgb8888, &xrgb_raw, 2, 1).unwrap();
    assert_eq!(xrgb.get_pixel(0, 0), &Rgba([0x33, 0x22, 0x11, 0xFF]));
    assert_eq!(xrgb.get_pixel(1, 0), &Rgba([0xCC, 0xBB, 0xAA, 0xFF]));

    // Little-endian XBGR8888 memory layout is [R, G, B, X] with X = 0x00.
    let xbgr_raw = [0x11, 0x22, 0x33, 0x00, 0xAA, 0xBB, 0xCC, 0x00];
    let xbgr = shm_to_opaque_rgba(ShmFormat::Xbgr8888, &xbgr_raw, 2, 1).unwrap();
    assert_eq!(xbgr.get_pixel(0, 0), &Rgba([0x11, 0x22, 0x33, 0xFF]));
    assert_eq!(xbgr.get_pixel(1, 0), &Rgba([0xAA, 0xBB, 0xCC, 0xFF]));

    // XRGB2101010 / XBGR2101010 also force alpha = 0xFF.
    let raw10 = (0x3FFu32 << 20).to_le_bytes();
    let xrgb10 = shm_to_opaque_rgba(ShmFormat::Xrgb2101010, &raw10, 1, 1).unwrap();
    assert_eq!(xrgb10.get_pixel(0, 0), &Rgba([0xFF, 0x00, 0x00, 0xFF]));
    let xbgr10 = shm_to_opaque_rgba(ShmFormat::Xbgr2101010, &raw10, 1, 1).unwrap();
    assert_eq!(xbgr10.get_pixel(0, 0), &Rgba([0x00, 0x00, 0xFF, 0xFF]));

    // force_opaque_rgba & to_opaque_rgb8 keep RGB even when source A == 0.
    let transparent = DynamicImage::ImageRgba8(RgbaImage::from_pixel(2, 2, Rgba([12, 34, 56, 0])));
    let opaque = force_opaque_rgba(transparent.clone()).into_rgba8();
    assert_eq!(opaque.get_pixel(0, 0), &Rgba([12, 34, 56, 255]));
    let rgb = to_opaque_rgb8(&transparent);
    assert_eq!(rgb.get_pixel(0, 0), &image::Rgb([12, 34, 56]));
}

#[test]
fn secondary_monitor_crop_with_offset_and_fractional_scale_returns_real_pixels() {
    // Secondary monitor at global (1920, 0), logical 1920x1080, scale 1.5x -> 2880x1620.
    let mon = (1920, 0, 1920, 1080);
    let buf_w = 2880u32;
    let buf_h = 1620u32;
    let mut raw = RgbaImage::from_fn(buf_w, buf_h, |x, y| {
        Rgba([(x % 251) as u8, (y % 251) as u8, 128, 0])
    });
    // Simulate force_opaque_rgba before cropping.
    raw = force_opaque_rgba(DynamicImage::ImageRgba8(raw)).into_rgba8();

    // Global region inside the secondary monitor.
    let (cx, cy, cw, ch) = physical_crop_rect((2020, 100, 100, 50), mon, (buf_w, buf_h)).unwrap();
    assert_eq!((cx, cy, cw, ch), (150, 150, 150, 75));

    let cropped = DynamicImage::ImageRgba8(raw).crop_imm(cx, cy, cw, ch);
    assert_eq!(cropped.dimensions(), (150, 75));
    let px = cropped.get_pixel(0, 0);
    assert_eq!(px, Rgba([150, 150, 128, 255]));
    assert!(cropped.to_rgba8().pixels().all(|p| p[3] == 255));
}
