use super::*;

#[test]
fn parse_toplevel_handle_extracts_low_32_bits() {
    assert_eq!(parse_toplevel_handle("0x55fa16774170"), Some(0x1677_4170));
    assert_eq!(parse_toplevel_handle("0x0"), Some(0));
    assert_eq!(parse_toplevel_handle(""), None);
}

#[test]
fn convert_and_downscale_handles_argb_and_y_invert() {
    // 2x2 ARGB8888 (little-endian B, G, R, A): top row red, bottom row blue
    let raw = vec![
        0, 0, 255, 255, 0, 0, 255, 255, // row 0: red
        255, 0, 0, 255, 255, 0, 0, 255, // row 1: blue
    ];
    let (rgba, w, h) =
        convert_and_downscale(&raw, 2, 2, 8, WL_SHM_FORMAT_ARGB8888, true, 2, 2).unwrap();
    assert_eq!((w, h), (2, 2));
    // Inverted: row 0 becomes blue (RGBA: 0, 0, 255, 255)
    assert_eq!(&rgba[0..4], &[0, 0, 255, 255]);
    // Row 1 becomes red (RGBA: 255, 0, 0, 255)
    assert_eq!(&rgba[8..12], &[255, 0, 0, 255]);
}
