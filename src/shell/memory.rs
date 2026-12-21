//! glibc retiene en el arena las páginas liberadas tras ráfagas de trabajo
//! (decodificación de wallpapers, capturas, thumbnails). El shell es de vida
//! larga y esas páginas acumuladas cuentan como PSS aunque estén libres.
//! `malloc_trim(0)` las devuelve al kernel; se invoca de forma dirigida a
//! eventos (cambios de wallpaper, post-arranque) con timers one-shot, nunca
//! periódicos, para respetar la regla de 0 Hz en reposo.

/// Devuelve las páginas libres del heap al sistema (`malloc_trim(0)` de
/// glibc). Idempotente y seguro desde el hilo principal.
pub fn trim_heap() {
    // SAFETY: `malloc_trim` es thread-safe (bloquea el arena internamente) y
    // su único parámetro es el nivel de trim; 0 es el uso documentado.
    unsafe {
        libc::malloc_trim(0);
    }
}

/// Programa un trim one-shot a `after` del bucle principal, para encolar la
/// devolución de memoria después de una ráfaga (p. ej. recarga de wallpaper).
/// `glib::timeout_add_once` dispara una única vez: no introduce Hz en reposo.
pub fn trim_heap_soon(after: std::time::Duration) {
    gtk4::glib::timeout_add_once(after, || {
        trim_heap();
    });
}
