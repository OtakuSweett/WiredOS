use super::*;

#[test]
fn generates_all_98_matugen_keys_for_dark_and_light_modes() {
    let template: Map<String, Value> =
        serde_json::from_str(include_str!("../../resources/assets/matugen/colors.json")).unwrap();
    let source = Argb::new(255, 0x7f, 0x24, 0x24);
    let dark = generate_colors_map(source, "scheme-tonal-spot", false);
    let light = generate_colors_map(source, "scheme-expressive", true);
    assert_eq!(dark.len(), template.len());
    assert_eq!(light.len(), template.len());
    for key in template.keys() {
        assert!(dark.contains_key(key), "missing key in dark: {key}");
        assert!(light.contains_key(key), "missing key in light: {key}");
    }
    assert_eq!(dark["sourceColor"], Value::String("#7f2424".into()));
    assert_ne!(dark["background"], light["background"]);
}

#[test]
fn extracts_dominant_color_from_image_and_writes_cache_atomically() {
    let mut img = image::RgbaImage::new(32, 32);
    for p in img.pixels_mut() {
        *p = image::Rgba([40, 120, 220, 255]);
    }
    let dyn_img = DynamicImage::ImageRgba8(img);
    let src = extract_source_color(&dyn_img);
    assert_eq!(src, Argb::new(255, 40, 120, 220));

    let dir = std::env::temp_dir().join(format!("wiredos_matugen_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let img_path = dir.join("wall.png");
    let cache_path = dir.join("colors.json");
    dyn_img.save(&img_path).unwrap();
    generate_colors_to_cache(&img_path, "scheme-tonal-spot", false, &cache_path).unwrap();
    let parsed: Map<String, Value> =
        serde_json::from_str(&std::fs::read_to_string(&cache_path).unwrap()).unwrap();
    assert_eq!(parsed.len(), 98);
    std::fs::remove_dir_all(&dir).unwrap();
}
