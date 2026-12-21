//! Dos `WallpaperSurface` que muestran el mismo fichero al mismo tamaño
//! destino reutilizan un único `MemoryTexture` en vez de decodificar
//! nativamente por superficie (medido: ~16 MiB de decodificación nativa +
//! copia de textura por monitor). La clave incluye el mtime del fichero,
//! así que una edición in situ vuelve a decodificar; el tamaño está acotado
//! para que los cambios de wallpaper no acumulen entradas.
//!
//! Solo se usa desde el hilo principal (GTK), por eso `thread_local`.

use super::*;
use std::collections::HashMap;

/// (ruta, mtime en segundos, tint activo, ancho destino, alto destino).
type CacheKey = (PathBuf, u64, bool, i32, i32);

thread_local! {
    static TEXTURE_CACHE: RefCell<HashMap<CacheKey, gdk::MemoryTexture>> =
        RefCell::new(HashMap::new());
}

/// Máximo de texturas retenidas (2 monitores); al superarlo se vacía la caché.
const MAX_ENTRIES: usize = 2;

fn file_mtime_secs(path: &Path) -> u64 {
    fs::metadata(path)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(SystemTime::UNIX_EPOCH).ok())
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Clave de caché para `(path, tint, target)`; `None` si el fichero no
/// existe o no se puede leer (el llamador decodifica sin caché).
pub(super) fn texture_key(path: &Path, tint_enabled: bool, tw: i32, th: i32) -> Option<CacheKey> {
    if !path.is_file() {
        return None;
    }
    Some((
        path.to_path_buf(),
        file_mtime_secs(path),
        tint_enabled,
        tw,
        th,
    ))
}

/// Textura cacheada para la clave dada, si existe.
pub(super) fn cached_texture(key: &CacheKey) -> Option<gdk::MemoryTexture> {
    TEXTURE_CACHE.with(|c| c.borrow().get(key).cloned())
}

/// Retiene la textura recién decodificada bajo `key`.
pub(super) fn store_texture(key: CacheKey, tex: gdk::MemoryTexture) {
    TEXTURE_CACHE.with(|c| {
        let mut cache = c.borrow_mut();
        if cache.len() >= MAX_ENTRIES {
            cache.clear();
        }
        cache.insert(key, tex);
    });
}

/// (ruta, mtime en segundos, dimensión máxima del lado largo).
type ThumbKey = (PathBuf, u64, i32);

thread_local! {
    static THUMB_CACHE: RefCell<HashMap<ThumbKey, gtk4::gdk_pixbuf::Pixbuf>> =
        RefCell::new(HashMap::new());
}

/// pintan una miniatura (p. ej. el fondo de la píldora del notch, ~384 px
/// de ancho). Decodificar el fichero nativo (medido: 2548×1596 ≈ 16 MiB +
/// frame glycin ≈ 12 MiB por consumidor) para un fondo a alpha 0.5 era el
/// mayor desperdicio de memoria del shell tras la caché de texturas.
///
/// Devuelve el pixbuf nativo si ya mide ≤ `max_dim` en su lado largo; si
/// no, lo escala con `FilterType::Triangle` manteniendo la proporción.
/// `None` si el fichero no existe o no se puede decodificar.
///
/// La decodificación pasa por el crate `image` (`decode::decode_thumbnail`):
/// no genera frames glycin nativos (~12 MiB residentes por decodificación);
/// los formatos no soportados (tif/gif) devuelven `None`.
pub(super) fn cached_thumbnail(path: &Path, max_dim: i32) -> Option<gtk4::gdk_pixbuf::Pixbuf> {
    if !path.is_file() || max_dim <= 0 {
        return None;
    }
    let key = (path.to_path_buf(), file_mtime_secs(path), max_dim);
    if let Some(pb) = THUMB_CACHE.with(|c| c.borrow().get(&key).cloned()) {
        return Some(pb);
    }
    let thumb = super::decode::decode_thumbnail(path, max_dim)?;
    THUMB_CACHE.with(|c| {
        let mut cache = c.borrow_mut();
        if cache.len() >= MAX_ENTRIES {
            cache.clear();
        }
        cache.insert(key, thumb.clone());
    });
    Some(thumb)
}

#[cfg(test)]
#[path = "../../../test/surfaces/wallpaper/cache.rs"]
mod tests;
