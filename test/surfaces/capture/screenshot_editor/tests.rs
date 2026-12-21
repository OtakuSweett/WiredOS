use super::{
    Stroke, Tool, contrast_text_hex, crop_request, format_rgb_hex, normalized_rect, parse_rgb_hex,
    render_overlay_png,
};

#[test]
fn crop_normalizes_reverse_drags_and_maps_to_source_pixels() {
    let mut state = super::State {
        path: "capture.png".into(),
        image: gtk4::gdk_pixbuf::Pixbuf::new(
            gtk4::gdk_pixbuf::Colorspace::Rgb,
            true,
            8,
            1920,
            1080,
        )
        .unwrap(),
        tool: Tool::Crop,
        color: "#ceb0ff".into(),
        filled: false,
        zoom: 1.0,
        canvas: (960.0, 540.0),
        strokes: Vec::new(),
        redo: Vec::new(),
        current: None,
    };
    let stroke = Stroke {
        tool: Tool::Crop,
        color: "#ceb0ff".into(),
        width: 2.0,
        filled: false,
        start: (120.0, 210.0),
        end: (20.0, 10.0),
        points: Vec::new(),
    };
    assert_eq!(
        normalized_rect(stroke.start, stroke.end),
        (20.0, 10.0, 100.0, 200.0)
    );
    assert_eq!(crop_request(&state, &stroke), Some((40, 20, 200, 400)));
    state.canvas = (0.0, 540.0);
    assert_eq!(crop_request(&state, &stroke), None);
}

#[test]
fn color_picker_popup_parses_formats_and_picks_contrast_text() {
    assert_eq!(parse_rgb_hex("#ceb0ff"), Some((206, 176, 255)));
    assert_eq!(parse_rgb_hex("000000"), Some((0, 0, 0)));
    assert_eq!(parse_rgb_hex("#fff"), None);
    assert_eq!(parse_rgb_hex("#ééé"), None);
    assert_eq!(format_rgb_hex(206, 176, 255), "#ceb0ff");
    assert_eq!(contrast_text_hex(255, 255, 255), "#000000");
    assert_eq!(contrast_text_hex(0, 0, 0), "#ffffff");
    assert_eq!(contrast_text_hex(206, 176, 255), "#000000");
}

#[test]
fn annotated_png_is_transparent_and_has_requested_canvas_dimensions() {
    let stroke = Stroke {
        tool: Tool::Line,
        color: "#ceb0ff".into(),
        width: 4.0,
        filled: false,
        start: (2.0, 2.0),
        end: (16.0, 14.0),
        points: Vec::new(),
    };
    let png = render_overlay_png(20, 18, &[stroke]).unwrap();
    let image = image::load_from_memory(&png).unwrap().to_rgba8();
    assert_eq!(image.dimensions(), (20, 18));
    assert_eq!(image.get_pixel(19, 17)[3], 0);
    assert!(image.pixels().any(|pixel| pixel[3] > 0));
}
