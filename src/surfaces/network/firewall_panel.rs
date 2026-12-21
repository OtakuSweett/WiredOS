//! (ajustes 0 «Network» + columna central del dashboard, vía
//! `wifi::build_wifi_panel`).
//!
//! Estado de solo lectura desde el RPC del daemon `firewall.status`
//! (`daemon/firewall.rs`: D-Bus nativo `org.fedoraproject.FirewallD1`, sin
//! comandos externos). Degradación elegante: si firewalld no está en el bus
//! del sistema, el daemon responde `{"available": false, …}` y la tarjeta
//! muestra el mensaje «no disponible» en vez de fallar.
//!
//! Consulta única al construir el panel (sin suscripción ni polling: 0 Hz en
//! reposo por construcción).

use crate::shell::icons;
use crate::theme::styling_radius;
use gtk4::prelude::*;
use gtk4::{Box, Label, Orientation};
use serde_json::Value;

/// Mapeo puro de un payload `firewall.status`:
/// `Some((default_zone, active_zones, version))` cuando `available` es true
/// con el shape documentado; `None` en cualquier otro caso (shape de
/// degradación `{"available": false, …}`, payload malformado o error de
/// transporte).
pub fn firewall_summary(payload: &Value) -> Option<(String, Vec<String>, String)> {
    let available = payload.get("available").and_then(Value::as_bool)?;
    if !available {
        return None;
    }
    let zone = payload.get("default_zone")?.as_str()?.to_owned();
    let zones = payload
        .get("active_zones")?
        .as_array()?
        .iter()
        .filter_map(Value::as_str)
        .map(|s| (*s).to_owned())
        .collect();
    let version = payload
        .get("version")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned();
    Some((zone, zones, version))
}

/// Texto de detalle de la tarjeta cuando firewalld responde (puro, testeable):
/// `Zona: <zone>` más ` · Zonas activas: …` si hay zonas activas.
pub fn firewall_detail_text(summary: &(String, Vec<String>, String)) -> String {
    let (zone, zones, _) = summary;
    let mut text = format!("{}: {}", crate::shell::i18n::t("firewall.zone"), zone);
    if !zones.is_empty() {
        text.push_str(&format!(
            "  ·  {}: {}",
            crate::shell::i18n::t("firewall.active_zones"),
            zones.join(", ")
        ));
    }
    text
}

/// Construye la tarjeta de estado (icono escudo + título + versión; línea de
/// detalle debajo) y dispara la consulta única `firewall.status`, que
/// actualiza los labels en el hilo principal de GLib. Si el panel se destruye
/// antes de la respuesta, los `Weak` fallan y no hay efectos.
pub fn build_firewall_card() -> crate::components::StyledRect {
    let rect = crate::components::StyledRect::new("common");
    rect.set_radius(styling_radius(4));
    rect.overlay.set_hexpand(true);
    rect.overlay.set_margin_top(8);

    let col = Box::new(Orientation::Vertical, 2);
    col.set_margin_start(12);
    col.set_margin_end(12);
    col.set_margin_top(8);
    col.set_margin_bottom(8);

    // Fila de cabecera: escudo + título + spacer + versión.
    let head = Box::new(Orientation::Horizontal, 8);
    let icon = Label::new(Some(icons::SHIELD));
    icon.add_css_class("phosphor-icon");
    let title = Label::new(Some(&crate::shell::i18n::t("firewall.title")));
    title.add_css_class("dash-card-title");
    title.set_halign(gtk4::Align::Start);
    let spacer = Box::new(Orientation::Horizontal, 0);
    spacer.set_hexpand(true);
    let version = Label::new(Some(""));
    version.add_css_class("dash-card-sub");
    head.append(&icon);
    head.append(&title);
    head.append(&spacer);
    head.append(&version);

    let detail = Label::new(Some(&crate::shell::i18n::t("firewall.checking")));
    detail.add_css_class("dash-card-sub");
    detail.set_halign(gtk4::Align::Start);
    detail.set_ellipsize(gtk4::pango::EllipsizeMode::Middle);

    col.append(&head);
    col.append(&detail);
    rect.set_child(&col);

    // Consulta única (sin polling): el callback corre en el main loop GLib.
    let version_w = version.downgrade();
    let detail_w = detail.downgrade();
    crate::shell::backend::async_call("firewall.status", serde_json::json!({}), move |result| {
        let payload = result.unwrap_or_default();
        match firewall_summary(&payload) {
            Some(summary) => {
                if let Some(l) = version_w.upgrade() {
                    l.set_text(&summary.2);
                }
                if let Some(l) = detail_w.upgrade() {
                    l.set_text(&firewall_detail_text(&summary));
                }
            }
            None => {
                if let Some(l) = detail_w.upgrade() {
                    l.set_text(&crate::shell::i18n::t("firewall.unavailable"));
                }
            }
        }
    });

    rect
}

#[cfg(test)]
#[path = "../../../test/surfaces/network/firewall_panel/tests.rs"]
mod tests;
