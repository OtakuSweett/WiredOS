//! Native Material You / Matugen palette generator (`ui/assets/matugen/colors.json` + `config.toml`).
//! Extracts dominant source color with QuantizerCelebi + Score and builds all 99 keys
//! across the 8 supported Material 3 scheme variants without spawning `matugen`.

use image::DynamicImage;
use material_colors::color::Argb;
use material_colors::hct::Hct;
use material_colors::quantize::{Quantizer, QuantizerCelebi};
use material_colors::scheme::Scheme;
use material_colors::scheme::variant::{
    SchemeContent, SchemeExpressive, SchemeFidelity, SchemeFruitSalad, SchemeMonochrome,
    SchemeNeutral, SchemeRainbow, SchemeTonalSpot,
};
use material_colors::score::Score;
use material_colors::theme::{CustomColor, ThemeBuilder};
use serde_json::{Map, Value};
use std::path::Path;

fn argb_hex(c: Argb) -> String {
    format!("#{:02x}{:02x}{:02x}", c.red, c.green, c.blue)
}

fn adjust_tone(c: Argb, delta: f64) -> Argb {
    let hct: Hct = c.into();
    Hct::from(
        hct.get_hue(),
        hct.get_chroma(),
        (hct.get_tone() + delta).clamp(0.0, 100.0),
    )
    .into()
}

pub fn build_scheme(source: Argb, scheme_name: &str, light_mode: bool) -> Scheme {
    let hct: Hct = source.into();
    let is_dark = !light_mode;
    let dyn_scheme = match scheme_name {
        "scheme-content" => SchemeContent::new(hct, is_dark, None).scheme,
        "scheme-expressive" => SchemeExpressive::new(hct, is_dark, None).scheme,
        "scheme-fidelity" => SchemeFidelity::new(hct, is_dark, None).scheme,
        "scheme-fruit-salad" => SchemeFruitSalad::new(hct, is_dark, None).scheme,
        "scheme-monochrome" => SchemeMonochrome::new(hct, is_dark, None).scheme,
        "scheme-neutral" => SchemeNeutral::new(hct, is_dark, None).scheme,
        "scheme-rainbow" => SchemeRainbow::new(hct, is_dark, None).scheme,
        _ => SchemeTonalSpot::new(hct, is_dark, None).scheme,
    };
    Scheme::from(dyn_scheme)
}

pub fn generate_colors_map(
    source: Argb,
    scheme_name: &str,
    light_mode: bool,
) -> Map<String, Value> {
    let s = build_scheme(source, scheme_name, light_mode);
    let mut out = Map::new();
    let mut put = |k: &str, c: Argb| {
        out.insert(k.to_owned(), Value::String(argb_hex(c)));
    };

    put("background", adjust_tone(s.background, -2.5));
    put("error", s.error);
    put("errorContainer", s.error_container);
    put("inverseOnSurface", s.inverse_on_surface);
    put("inversePrimary", s.inverse_primary);
    put("inverseSurface", s.inverse_surface);
    put("overBackground", s.on_background);
    put("overError", s.on_error);
    put("overErrorContainer", s.on_error_container);
    put("overPrimary", s.on_primary);
    put("overPrimaryContainer", s.on_primary_container);
    put("overPrimaryFixed", s.on_primary_fixed);
    put("overPrimaryFixedVariant", s.on_primary_fixed_variant);
    put("overSecondary", s.on_secondary);
    put("overSecondaryContainer", s.on_secondary_container);
    put("overSecondaryFixed", s.on_secondary_fixed);
    put("overSecondaryFixedVariant", s.on_secondary_fixed_variant);
    put("overSurface", s.on_surface);
    put("overSurfaceVariant", s.on_surface_variant);
    put("overTertiary", s.on_tertiary);
    put("overTertiaryContainer", s.on_tertiary_container);
    put("overTertiaryFixed", s.on_tertiary_fixed);
    put("overTertiaryFixedVariant", s.on_tertiary_fixed_variant);
    put("outline", s.outline);
    put("outlineVariant", s.outline_variant);
    put("primary", s.primary);
    put("primaryContainer", s.primary_container);
    put("primaryFixed", s.primary_fixed);
    put("primaryFixedDim", s.primary_fixed_dim);
    put("scrim", s.scrim);
    put("secondary", s.secondary);
    put("secondaryContainer", s.secondary_container);
    put("secondaryFixed", s.secondary_fixed);
    put("secondaryFixedDim", s.secondary_fixed_dim);
    put("shadow", s.shadow);
    put("surface", s.surface);
    put("surfaceBright", s.surface_bright);
    put("surfaceContainer", s.surface_container);
    put("surfaceContainerHigh", s.surface_container_high);
    put("surfaceContainerHighest", s.surface_container_highest);
    put("surfaceContainerLow", s.surface_container_low);
    put("surfaceContainerLowest", s.surface_container_lowest);
    put("surfaceDim", s.surface_dim);
    put("surfaceTint", s.surface_tint);
    put("surfaceVariant", s.surface_variant);
    put("tertiary", s.tertiary);
    put("tertiaryContainer", s.tertiary_container);
    put("tertiaryFixed", s.tertiary_fixed);
    put("tertiaryFixedDim", s.tertiary_fixed_dim);

    let custom_defs: [(&str, &str, Argb, bool); 7] = [
        ("red", "Red", Argb::new(255, 255, 0, 0), true),
        ("green", "Green", Argb::new(255, 0, 255, 0), true),
        ("yellow", "Yellow", Argb::new(255, 255, 255, 0), true),
        ("blue", "Blue", Argb::new(255, 0, 0, 255), true),
        ("magenta", "Magenta", Argb::new(255, 255, 0, 255), true),
        ("cyan", "Cyan", Argb::new(255, 0, 255, 255), true),
        ("white", "White", Argb::new(255, 255, 255, 255), false),
    ];
    let custom_inputs = custom_defs
        .iter()
        .map(|(name, _, val, _)| CustomColor {
            value: *val,
            name: (*name).to_owned(),
            blend: true,
        })
        .collect();
    let theme = ThemeBuilder::with_source(source)
        .custom_colors(custom_inputs)
        .build();
    for ((lower, upper, _, has_light), group_pair) in
        custom_defs.iter().zip(theme.custom_colors.iter())
    {
        let role = if light_mode {
            &group_pair.light
        } else {
            &group_pair.dark
        };
        put(lower, role.color);
        put(&format!("{lower}Container"), role.color_container);
        put(&format!("over{upper}"), role.on_color);
        put(&format!("over{upper}Container"), role.on_color_container);
        put(&format!("{lower}Source"), group_pair.color.value);
        put(&format!("{lower}Value"), group_pair.value);
        if *has_light {
            put(&format!("light{upper}"), adjust_tone(role.color, 5.0));
        }
    }

    put("sourceColor", source);
    out
}

pub fn extract_source_color(img: &DynamicImage) -> Argb {
    let thumb = img.resize(128, 128, image::imageops::FilterType::Triangle);
    let rgba = thumb.to_rgba8();
    let pixels: Vec<Argb> = rgba
        .pixels()
        .filter(|p| p[3] >= 128)
        .map(|p| Argb::new(p[3], p[0], p[1], p[2]))
        .collect();
    if pixels.is_empty() {
        Argb::new(255, 0x45, 0x2f, 0x59)
    } else {
        let result = QuantizerCelebi::quantize(&pixels, 128);
        let ranked = Score::score(&result.color_to_count, None, None, None);
        ranked[0]
    }
}

pub fn generate_colors_to_cache(
    image_path: &Path,
    scheme_name: &str,
    light_mode: bool,
    cache_path: &Path,
) -> Result<(), String> {
    let img = image::open(image_path).map_err(|e| e.to_string())?;
    let source = extract_source_color(&img);
    let map = generate_colors_map(source, scheme_name, light_mode);
    if let Some(parent) = cache_path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let tmp = cache_path.with_extension("json.tmp");
    let bytes = serde_json::to_vec_pretty(&map).map_err(|e| e.to_string())?;
    std::fs::write(&tmp, bytes).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, cache_path).map_err(|e| e.to_string())?;
    Ok(())
}

#[cfg(test)]
#[path = "../../test/theme_gen/tests.rs"]
mod tests;
