use super::{
    CornerKind, FrameOptions, FrameSide, RoundCornerConfig, compute_frame_geometry,
    compute_screen_corner_size, draw_corner_cutouts, draw_round_corner, ease_out_cubic,
};

fn sample_options() -> FrameOptions {
    FrameOptions {
        radius: 20.0,
        show_corners: true,
        frame_enabled: true,
        frame_thickness: 6.0,
        contain_bar: true,
        bar_side: FrameSide::Top,
        dock_side: FrameSide::Bottom,
        notch_side: FrameSide::Top,
        bar_size: 46.0,
    }
}

#[test]
fn out_cubic_matches_qml_easing_and_clamps_progress() {
    assert_eq!(ease_out_cubic(0.0), 0.0);
    assert_eq!(ease_out_cubic(1.0), 1.0);
    assert!((ease_out_cubic(0.5) - 0.875).abs() < f64::EPSILON);
    assert_eq!(ease_out_cubic(-1.0), 0.0);
    assert_eq!(ease_out_cubic(2.0), 1.0);
}

#[test]
fn frame_geometry_restores_configured_bar_dock_notch_sides_and_contain_bar_1_to_1() {
    let mut opts = sample_options();
    let normal = compute_frame_geometry(opts, false, [0.0; 3]);
    assert_eq!(normal.top, 58.0); // base(6) + round(bar_size(46) + base(6))
    assert_eq!(normal.bottom, 6.0);
    assert_eq!(normal.left, 6.0);
    assert_eq!(normal.right, 6.0);
    assert_eq!(normal.inner_radius, 20.0);

    // Fullscreen with dock on Left Edge + hovered dock -> only Left edge restores
    opts.dock_side = FrameSide::Left;
    let fs_dock = compute_frame_geometry(opts, true, [0.0, 0.5, 0.0]);
    assert_eq!(fs_dock.top, 0.0);
    assert_eq!(fs_dock.bottom, 0.0);
    assert_eq!(fs_dock.left, 3.0);
    assert_eq!(fs_dock.right, 0.0);
    assert_eq!(fs_dock.inner_radius, 10.0);

    // Fullscreen with bar hovered & containBar -> expands top bar container smoothly
    let fs_bar = compute_frame_geometry(opts, true, [1.0, 0.0, 0.0]);
    assert_eq!(fs_bar.top, 58.0);
    assert_eq!(fs_bar.bottom, 0.0);
    assert_eq!(fs_bar.inner_radius, 20.0);
}

#[test]
fn screen_corner_size_adds_clamped_frame_thickness_when_enabled() {
    assert_eq!(compute_screen_corner_size(20.0, false, 6.0), 20.0);
    assert_eq!(compute_screen_corner_size(20.0, true, 6.0), 26.0);
    assert_eq!(compute_screen_corner_size(20.0, true, 0.0), 21.0);
    assert_eq!(compute_screen_corner_size(20.0, true, 99.0), 60.0);
    assert_eq!(compute_screen_corner_size(0.0, false, 6.0), 0.0);
}

#[test]
fn round_corner_defaults_colors_and_cairo_geometry_match_qml_1_to_1() {
    let def = RoundCornerConfig::default();
    assert_eq!(def.corner, CornerKind::TopLeft);
    assert_eq!(def.size, 25);
    assert_eq!(def.color, "#000000");
    assert_eq!(def.dimensions(), (25, 25));

    let pal = crate::theme::ThemePalette::default();
    assert_eq!(def.resolve_rgb(&pal), (0.0, 0.0, 0.0));
    let themed = RoundCornerConfig {
        corner: CornerKind::BottomRight,
        size: 20,
        color: "primary".to_owned(),
    };
    assert_eq!(
        themed.resolve_rgb(&pal),
        crate::theme::parse_hex_rgb(&pal.primary)
    );

    let mut surf = gtk4::cairo::ImageSurface::create(gtk4::cairo::Format::ARgb32, 40, 40).unwrap();
    {
        let cr = gtk4::cairo::Context::new(&surf).unwrap();
        let red_corner = RoundCornerConfig {
            corner: CornerKind::TopLeft,
            size: 20,
            color: "#ff0000".to_owned(),
        };
        draw_round_corner(&cr, 0.0, 0.0, &red_corner, &pal);
        drop(cr);
    }
    let stride = surf.stride() as usize;
    let data = surf.data().unwrap();
    // Outer vertex `(0, 0)` is inside the spandrel (opaque red in ARGB little-endian BGRA)
    assert_eq!(data[3], 255);
    assert_eq!(data[2], 255);
    // Inner diagonal pixel `(18, 18)` is past the quarter-circle boundary -> transparent
    let inner_off = 18 * stride + 18 * 4;
    assert_eq!(data[inner_off + 3], 0);
    drop(data);

    // Verify all 4 corners rendered via `draw_corner_cutouts`
    let mut full = gtk4::cairo::ImageSurface::create(gtk4::cairo::Format::ARgb32, 60, 60).unwrap();
    {
        let cr = gtk4::cairo::Context::new(&full).unwrap();
        cr.set_source_rgba(0.0, 0.0, 0.0, 1.0);
        draw_corner_cutouts(&cr, 60.0, 60.0, 20.0);
        drop(cr);
    }
    let fstride = full.stride() as usize;
    let fdata = full.data().unwrap();
    assert_eq!(fdata[3], 255); // TopLeft (0,0)
    assert_eq!(fdata[59 * 4 + 3], 255); // TopRight (59,0)
    assert_eq!(fdata[59 * fstride + 3], 255); // BottomLeft (0,59)
    assert_eq!(fdata[59 * fstride + 59 * 4 + 3], 255); // BottomRight (59,59)
    assert_eq!(fdata[30 * fstride + 30 * 4 + 3], 0); // Center (30,30) untouched
}
