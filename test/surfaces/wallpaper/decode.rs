use super::*;
use std::fs;

fn fixture(name: &str, w: u32, h: u32) -> std::path::PathBuf {
    let path = std::env::temp_dir().join(format!(
        "wiredos-decode-test-{name}-{}.png",
        std::process::id()
    ));
    let buf = vec![128u8; (w * h * 4) as usize];
    if image::save_buffer(&path, &buf, w, h, image::ColorType::Rgba8).is_err() {
        panic!("sin permisos de escritura para el fixture");
    }
    path
}

#[test]
fn decode_cover_downscales_with_cover_factor() {
    let path = fixture("cover", 100, 50);
    // factor = max(10/100, 10/50) = 0.2 → 20×10.
    let (bytes, w, h, has_alpha) = decode_cover(&path, Some((10, 10))).expect("debe decodificar");
    assert_eq!((w, h), (20, 10));
    assert!(has_alpha, "PNG Rgba8 conserva alpha");
    assert_eq!(bytes.len(), 20 * 10 * 4);
    let _ = fs::remove_file(&path);
}

#[test]
fn decode_cover_upscale_keeps_native_size() {
    let path = fixture("upscale", 8, 4);
    let (bytes, w, h, _) = decode_cover(&path, Some((100, 100))).expect("debe decodificar");
    assert_eq!((w, h), (8, 4), "factor ≥ 1 no escala");
    assert_eq!(bytes.len(), 8 * 4 * 4);
    let _ = fs::remove_file(&path);
}

#[test]
fn decode_cover_no_target_keeps_native_size() {
    let path = fixture("no-target", 8, 4);
    let (bytes, w, h, _) = decode_cover(&path, None).expect("debe decodificar");
    assert_eq!((w, h), (8, 4), "target None conserva nativo");
    assert_eq!(bytes.len(), 8 * 4 * 4);
    let _ = fs::remove_file(&path);
}

#[test]
fn decode_cover_missing_file_is_none() {
    assert!(decode_cover(Path::new("/nonexistent/wiredos-test.jpg"), Some((10, 10))).is_none());
}

#[test]
fn decode_thumbnail_scales_long_side_and_caches_alpha() {
    let path = fixture("thumb", 100, 50);
    let pb = decode_thumbnail(&path, 10).expect("debe decodificar");
    assert_eq!(pb.width(), 10, "lado largo escalado a max_dim");
    assert_eq!(pb.height(), 5, "proporción mantenida");
    assert!(pb.has_alpha(), "miniaturas siempre RGBA");
    let _ = fs::remove_file(&path);
}

#[test]
fn decode_thumbnail_undersized_keeps_native() {
    let path = fixture("thumb-small", 8, 4);
    let pb = decode_thumbnail(&path, 100).expect("debe decodificar");
    assert_eq!((pb.width(), pb.height()), (8, 4));
    let _ = fs::remove_file(&path);
}
