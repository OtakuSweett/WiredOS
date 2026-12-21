use super::{MirrorRect, apply_resize};

#[test]
fn resizes_from_all_four_corners_respecting_min_150_and_aspect() {
    let start = MirrorRect {
        x: 500.0,
        y: 300.0,
        w: 300.0,
        h: 300.0,
    };
    assert_eq!(
        apply_resize(0, start, 60.0, 20.0, true),
        MirrorRect {
            x: 500.0,
            y: 300.0,
            w: 360.0,
            h: 360.0,
        }
    );
    assert_eq!(
        apply_resize(3, start, -40.0, 0.0, true),
        MirrorRect {
            x: 460.0,
            y: 260.0,
            w: 340.0,
            h: 340.0,
        }
    );
    // Clamp minimum width 150
    assert_eq!(apply_resize(0, start, -250.0, 0.0, true).w, 150.0);
    // Wide mode aspect preservation (480x300 = 1.6)
    let wide = MirrorRect {
        x: 100.0,
        y: 100.0,
        w: 480.0,
        h: 300.0,
    };
    assert_eq!(
        apply_resize(0, wide, -160.0, 0.0, false),
        MirrorRect {
            x: 100.0,
            y: 100.0,
            w: 320.0,
            h: 200.0,
        }
    );
}
