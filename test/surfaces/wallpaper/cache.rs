use super::*;

#[test]
fn texture_key_rejects_missing_files() {
    assert!(texture_key(Path::new("/nonexistent/wiredos-test.jpg"), false, 10, 10).is_none());
}

#[test]
fn thumbnail_missing_file_is_none() {
    assert!(cached_thumbnail(Path::new("/nonexistent/wiredos-test.jpg"), 64).is_none());
    assert!(cached_thumbnail(Path::new("/nonexistent/wiredos-test.jpg"), 0).is_none());
}

#[test]
fn thumbnail_scales_long_side_and_caches() {
    // Fixture PNG 100×50 en /tmp; se elimina al final.
    let path = std::env::temp_dir().join(format!("wiredos-thumb-test-{}.png", std::process::id()));
    let buf = vec![128u8; 100 * 50 * 4];
    if image::save_buffer(&path, &buf, 100, 50, image::ColorType::Rgba8).is_err() {
        return; // sin permisos de escritura: omitir el fixture
    }
    let thumb = cached_thumbnail(&path, 10);
    let t = match thumb {
        Some(p) => p,
        None => {
            let _ = fs::remove_file(&path);
            panic!("debe decodificar el fixture");
        }
    };
    assert_eq!(t.width(), 10, "lado largo escalado a max_dim");
    assert_eq!(t.height(), 5, "proporción mantenida");
    // Segunda llamada: misma clave → caché (mismo resultado).
    assert!(cached_thumbnail(&path, 10).is_some());
    let _ = fs::remove_file(&path);
}

#[test]
fn store_and_cached_roundtrip() {
    const BYTES: [u8; 8 * 8 * 4] = [0u8; 8 * 8 * 4];
    let tex = gdk::MemoryTexture::new(
        8,
        8,
        gdk::MemoryFormat::R8g8b8a8,
        &glib::Bytes::from_static(&BYTES),
        8 * 4,
    );
    let key = (PathBuf::from("/wiredos-test.png"), 1u64, true, 8, 8);
    assert!(cached_texture(&key).is_none());
    store_texture(key.clone(), tex.clone());
    assert!(cached_texture(&key).is_some());
    // Acotación: al llenar MAX_ENTRIES el siguiente store vacía la caché.
    for i in 0..MAX_ENTRIES {
        let k = (
            PathBuf::from(format!("/wiredos-evict-{i}.png")),
            1u64,
            false,
            8,
            8,
        );
        store_texture(k, tex.clone());
    }
    assert!(cached_texture(&key).is_none());
}
