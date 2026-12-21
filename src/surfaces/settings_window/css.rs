//! todo el CSS viva en su fichero `css.rs` (convención de dashboard/,
//! overview/ y lockscreen/).
//!
//! Proveedor thread-local regenerable al cambiar el tema (patrón lockscreen):
//! `build_settings_css` genera el CSS desde la paleta actual,
//! `ensure_settings_css` lo aplica la primera vez y `refresh_settings_css`
//! reemplaza el contenido del provider en vivo.

use crate::theme::ThemePalette;
use std::cell::RefCell;

thread_local! {
    static SETTINGS_CSS_PROVIDER: RefCell<Option<gtk4::CssProvider>> = const { RefCell::new(None) };
}

/// single-stop srBg gradient = solid `{background}`, border width 0, square.
fn build_settings_css() -> String {
    let palette = ThemePalette::load();
    format!(
        ".wiredos-settings-window {{\n    background-color: {};\n}}\n",
        palette.background
    )
}

/// Aplica el CSS de settings la primera vez (idempotente: registra el provider
/// en la pantalla una sola vez).
pub(super) fn ensure_settings_css() {
    SETTINGS_CSS_PROVIDER.with(|slot| {
        let mut borrow = slot.borrow_mut();
        let provider = borrow.get_or_insert_with(|| {
            let p = gtk4::CssProvider::new();
            crate::theme::add_css_provider(&p, gtk4::STYLE_PROVIDER_PRIORITY_APPLICATION);
            p
        });
        provider.load_from_data(&build_settings_css());
    });
}

/// Refresca el CSS de settings con la paleta actual (cambio de tema).
/// Si la ventana aún no se ha creado, no hay provider que actualizar.
pub fn refresh_settings_css() {
    SETTINGS_CSS_PROVIDER.with(|slot| {
        let mut borrow = slot.borrow_mut();
        if let Some(provider) = borrow.as_mut() {
            provider.load_from_data(&build_settings_css());
        }
    });
}
