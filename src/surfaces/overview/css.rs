//! CSS runtime del overview + helpers de dibujo cairo
//! (`rr_path`, `aspect_fill_pixbuf`) y el proveedor thread-local regenerable
//! al cambiar el tema (patrón lockscreen).

use super::*;

// ── CSS ────────────────────────────────────────────────────────────────────

thread_local! {
    static OV_CSS_PROVIDER: RefCell<Option<gtk4::CssProvider>> = const { RefCell::new(None) };
}

/// Genera el CSS del overview desde la paleta actual del tema.
fn build_ov_css() -> String {
    let font = crate::shell::config::WiredConfig::qml_theme_string("font", "Roboto Condensed");
    let font_size = crate::shell::config::WiredConfig::qml_theme_integer("fontSize", 14).max(8);
    let counter_size = (font_size - 2).max(8);
    let pal = crate::theme::ThemePalette::load();
    format!(
        ".ov-search-entry {{\n\
         \x20   background: transparent; border: none; box-shadow: none; outline: none;\n\
         \x20   color: {over_background};\n\
         \x20   caret-color: {primary};\n\
         \x20   font-family: '{font}', sans-serif; font-size: {font_size}px;\n\
         \x20   padding: 0; min-height: 48px;\n\
         \x20 }}\n\
         .ov-search-entry:focus {{ outline: none; box-shadow: none; }}\n\
         .ov-match-counter {{\n\
         \x20   font-family: '{font}', sans-serif; font-size: {counter_size}px;\n\
         \x20   opacity: 0.8; color: {over_primary};\n\
         \x20 }}\n\
         .ov-match-counter-none {{\n\
         \x20   font-family: '{font}', sans-serif; font-size: {counter_size}px;\n\
         \x20   opacity: 0.8; color: {error};\n\
         \x20 }}\n",
        over_background = pal.over_background,
        primary = pal.primary,
        over_primary = pal.over_primary,
        error = pal.error,
    )
}

/// Aplica el CSS del overview la primera vez (idempotente: registra el provider
/// en la pantalla una sola vez).
pub(super) fn ensure_ov_css() {
    OV_CSS_PROVIDER.with(|slot| {
        let mut borrow = slot.borrow_mut();
        let provider = borrow.get_or_insert_with(|| {
            let p = gtk4::CssProvider::new();
            crate::theme::add_css_provider(&p, gtk4::STYLE_PROVIDER_PRIORITY_APPLICATION);
            p
        });
        provider.load_from_data(&build_ov_css());
    });
}

/// Refresca el CSS del overview con la paleta actual (cambio de tema).
/// Si el overview aún no se ha creado, no hay provider que actualizar.
pub fn refresh_ov_css() {
    OV_CSS_PROVIDER.with(|slot| {
        let mut borrow = slot.borrow_mut();
        if let Some(provider) = borrow.as_mut() {
            provider.load_from_data(&build_ov_css());
        }
    });
}

// ── Drawing helpers ────────────────────────────────────────────────────────

pub(super) fn rr_path(cr: &gtk4::cairo::Context, x: f64, y: f64, w: f64, h: f64, r: f64) {
    let r = r.min(w / 2.0).min(h / 2.0).max(0.0);
    cr.new_sub_path();
    cr.arc(x + w - r, y + r, r, -std::f64::consts::FRAC_PI_2, 0.0);
    cr.arc(x + w - r, y + h - r, r, 0.0, std::f64::consts::FRAC_PI_2);
    cr.arc(
        x + r,
        y + h - r,
        r,
        std::f64::consts::FRAC_PI_2,
        std::f64::consts::PI,
    );
    cr.arc(
        x + r,
        y + r,
        r,
        std::f64::consts::PI,
        3.0 * std::f64::consts::FRAC_PI_2,
    );
    cr.close_path();
}

/// `TintedWallpaper` renders its source aspect-fill inside the (clipped,
/// rounded) cell.
pub(super) fn aspect_fill_pixbuf(
    cr: &gtk4::cairo::Context,
    pb: &Pixbuf,
    x: f64,
    y: f64,
    w: f64,
    h: f64,
) {
    let pw = pb.width() as f64;
    let ph = pb.height() as f64;
    if pw <= 0.0 || ph <= 0.0 || w <= 0.0 || h <= 0.0 {
        return;
    }
    let s = (w / pw).max(h / ph);
    let dw = pw * s;
    let dh = ph * s;
    let _ = cr.save();
    cr.translate(x + (w - dw) / 2.0, y + (h - dh) / 2.0);
    cr.scale(s, s);
    cr.set_source_pixbuf(pb, 0.0, 0.0);
    let _ = cr.paint();
    let _ = cr.restore();
}
