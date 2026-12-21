//! Decodificación pura de wallpapers con el crate `image` (Rust).
//!
//! glycin —el loader por defecto de gdk-pixbuf— decodifica a resolución
//! nativa y retiene el frame en un memfd que queda residente en el proceso
//! (medido: 2 × ~12 MiB para un JPEG 2548×1596, uno por cada decodificación
//! nativa: superficie de wallpaper + thumbnail del notch). El crate `image`
//! decodifica a buffers propiedad de Rust que se liberan después de escalar,
//! así que nada queda residente.
//!
//! Cubre los features del crate (png/jpeg/webp); cualquier otro formato
//! (tif/gif/…) devuelve `None` y el llamador cae al loader stock glycin.

use gtk4::glib;
use std::path::Path;

/// Decodifica `path` y lo escala con el mismo factor cover que usa la ruta
/// pixbuf (`max(tw/w, th/h)`); si el factor es ≥ 1 no escala (el
/// `ContentFit::Cover` de la ventana recorta/escala al pintar). `target`
/// `None` conserva el tamaño nativo (despliegues con monitor desconocido).
/// Devuelve `(bytes, ancho, alto, has_alpha)` con canales sin
/// premultiplicar: RGB de 3 bytes/píxel si la fuente no tiene alpha, RGBA de
/// 4 si lo tiene.
pub(super) fn decode_cover(
    path: &Path,
    target: Option<(i32, i32)>,
) -> Option<(Vec<u8>, i32, i32, bool)> {
    let img = image::ImageReader::open(path).ok()?.decode().ok()?;
    let (nw, nh) = (img.width(), img.height());
    if nw == 0 || nh == 0 {
        return None;
    }
    // Alpha de la fuente ORIGINAL (no del buffer escalado): `imageops::resize`
    // siempre produce RGBA, y la ruta sin alpha debe seguir emitiendo 3
    // bytes/píxel.
    let has_alpha = img.color().has_alpha();
    let scaled = target.and_then(|(tw, th)| {
        let factor = (f64::from(tw) / f64::from(nw)).max(f64::from(th) / f64::from(nh));
        if factor < 1.0 {
            let sw = (f64::from(nw) * factor).round().max(1.0) as u32;
            let sh = (f64::from(nh) * factor).round().max(1.0) as u32;
            Some(image::DynamicImage::ImageRgba8(image::imageops::resize(
                &img,
                sw,
                sh,
                image::imageops::FilterType::Triangle,
            )))
        } else {
            None
        }
    });
    let img = scaled.unwrap_or(img);
    let (bytes, w, h) = if has_alpha {
        let rgba = img.to_rgba8();
        let (w, h) = (rgba.width() as i32, rgba.height() as i32);
        (rgba.into_raw(), w, h)
    } else {
        let rgb = img.to_rgb8();
        let (w, h) = (rgb.width() as i32, rgb.height() as i32);
        (rgb.into_raw(), w, h)
    };
    Some((bytes, w, h, has_alpha))
}

/// Versión para miniaturas: escala `max_dim` como lado largo (manteniendo la
/// proporción) y devuelve siempre RGBA8 como `Pixbuf` listo para pintar.
/// Usada por el fondo de la píldora del notch (`cache::cached_thumbnail`).
pub(super) fn decode_thumbnail(path: &Path, max_dim: i32) -> Option<gtk4::gdk_pixbuf::Pixbuf> {
    use gtk4::gdk_pixbuf::{Colorspace, Pixbuf};
    let img = image::ImageReader::open(path).ok()?.decode().ok()?;
    let long_side = img.width().max(img.height());
    if long_side == 0 || max_dim <= 0 {
        return None;
    }
    let (tw, th) = if i64::from(long_side) > i64::from(max_dim) {
        let scale = f64::from(max_dim) / f64::from(long_side);
        (
            (f64::from(img.width()) * scale).round().max(1.0) as u32,
            (f64::from(img.height()) * scale).round().max(1.0) as u32,
        )
    } else {
        (img.width(), img.height())
    };
    // `imageops::resize` siempre devuelve RGBA8; el pixbuf se marca con alpha
    // para que el fondo del notch lo componga correctamente.
    let rgba = image::imageops::resize(&img, tw, th, image::imageops::FilterType::Triangle);
    let (w, h) = (
        i32::try_from(rgba.width()).ok()?,
        i32::try_from(rgba.height()).ok()?,
    );
    Some(Pixbuf::from_bytes(
        &glib::Bytes::from_owned(rgba.into_raw()),
        Colorspace::Rgb,
        true,
        8,
        w,
        h,
        w * 4,
    ))
}

#[cfg(test)]
#[path = "../../../test/surfaces/wallpaper/decode.rs"]
mod tests;
