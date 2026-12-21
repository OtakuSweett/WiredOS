use super::{
    WindowRect, filter_active_windows, geometry_from_points, map_point_to_pixbuf, sample_pixbuf_rgb,
};
use gtk4::gdk_pixbuf::{Colorspace, Pixbuf};

#[test]
fn selection_geometry_supports_negative_origins_and_reverse_drag() {
    assert_eq!(
        geometry_from_points((12.2, 24.8), (-5.1, 3.0)),
        Some((-6, 3, 19, 22))
    );
}

#[test]
fn selection_geometry_rejects_empty_non_finite_and_overflow_ranges() {
    assert_eq!(geometry_from_points((1.0, 1.0), (1.0, 8.0)), None);
    assert_eq!(geometry_from_points((f64::NAN, 0.0), (4.0, 4.0)), None);
    assert_eq!(geometry_from_points((0.0, 0.0), (f64::MAX, 4.0)), None);
}

#[test]
fn filters_windows_to_active_workspaces_or_pinned_like_screenshot_qml() {
    let monitors = r#"[{"activeWorkspace":{"id":2}}]"#;
    let clients = r#"[
        {"at":[10,20],"size":[400,300],"workspace":{"id":2},"mapped":true,"hidden":false,"pinned":false},
        {"at":[50,50],"size":[200,200],"workspace":{"id":9},"mapped":true,"hidden":false,"pinned":true},
        {"at":[0,0],"size":[200,200],"workspace":{"id":5},"mapped":true,"hidden":false,"pinned":false},
        {"at":[0,0],"size":[200,200],"workspace":{"id":2},"mapped":true,"hidden":true,"pinned":false},
        {"at":[300,300],"size":[100,100],"workspace_id":2},
        {"at":[600,600],"size":[100,100],"workspace_id":7}
    ]"#;
    // are dropped.
    assert_eq!(
        filter_active_windows(monitors, clients),
        vec![
            WindowRect {
                x: 10,
                y: 20,
                w: 400,
                h: 300
            },
            WindowRect {
                x: 50,
                y: 50,
                w: 200,
                h: 200
            },
            WindowRect {
                x: 0,
                y: 0,
                w: 200,
                h: 200
            },
            WindowRect {
                x: 300,
                y: 300,
                w: 100,
                h: 100
            },
        ]
    );
}

#[test]
fn maps_fractional_scaling_and_samples_exact_pixbuf_rgb() {
    let pb = Pixbuf::new(Colorspace::Rgb, false, 8, 2880, 1620).unwrap();
    pb.put_pixel(150, 300, 0xce, 0xb0, 0xff, 0xff);
    let (px, py) = map_point_to_pixbuf(100.0, 200.0, 1920, 1080, &pb);
    assert_eq!((px, py), (150, 300));
    assert_eq!(sample_pixbuf_rgb(&pb, px, py), (0xce, 0xb0, 0xff));
}

#[test]
fn pixbuf_to_rgba_maps_rgb_and_rgba_channels() {
    use super::RegionSelector;
    let rgb = Pixbuf::new(Colorspace::Rgb, false, 8, 2, 1).unwrap();
    rgb.put_pixel(0, 0, 0x11, 0x22, 0x33, 255);
    rgb.put_pixel(1, 0, 0x44, 0x55, 0x66, 255);
    let img = RegionSelector::pixbuf_to_rgba(&rgb).unwrap();
    assert_eq!(img.dimensions(), (2, 1));
    assert_eq!(img.get_pixel(0, 0), &image::Rgba([0x11, 0x22, 0x33, 255]));
    assert_eq!(img.get_pixel(1, 0), &image::Rgba([0x44, 0x55, 0x66, 255]));

    let rgba = Pixbuf::new(Colorspace::Rgb, true, 8, 1, 1).unwrap();
    rgba.put_pixel(0, 0, 0xde, 0xad, 0xbe, 0xef);
    let img = RegionSelector::pixbuf_to_rgba(&rgba).unwrap();
    assert_eq!(img.get_pixel(0, 0), &image::Rgba([0xde, 0xad, 0xbe, 0xef]));
}
