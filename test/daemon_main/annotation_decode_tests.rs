use crate::{MAX_ANNOTATION_B64_BYTES, decode_annotation_png};
use base64::Engine;
use image::{DynamicImage, GrayImage, ImageFormat, Luma};
use std::io::Cursor;

#[test]
fn accepts_a_valid_png_data_url() {
    let image = DynamicImage::ImageLuma8(GrayImage::from_pixel(4, 3, Luma([255])));
    let mut bytes = Cursor::new(Vec::new());
    image.write_to(&mut bytes, ImageFormat::Png).unwrap();
    let data_url = format!(
        "data:image/png;base64,{}",
        base64::engine::general_purpose::STANDARD.encode(bytes.get_ref())
    );
    assert!(decode_annotation_png(&data_url).is_some());
}

#[test]
fn rejects_invalid_mime_base64_and_oversized_payloads() {
    assert!(decode_annotation_png("data:image/jpeg;base64,AAAA").is_none());
    assert!(decode_annotation_png("data:image/png;base64,not base64!").is_none());
    assert!(decode_annotation_png(&"A".repeat(MAX_ANNOTATION_B64_BYTES + 1)).is_none());
}

#[test]
fn rejects_png_dimensions_that_exceed_the_pixel_budget() {
    let mut header = [0u8; 24];
    header[..8].copy_from_slice(b"\x89PNG\r\n\x1a\n");
    header[16..20].copy_from_slice(&100_000u32.to_be_bytes());
    header[20..24].copy_from_slice(&100_000u32.to_be_bytes());
    let encoded = base64::engine::general_purpose::STANDARD.encode(header);
    assert!(decode_annotation_png(&encoded).is_none());
}
