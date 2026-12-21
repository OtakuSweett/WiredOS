//! Local firewalld D-Bus status query.
//! no tenerlo instalado. El módulo degrada con elegancia: si el servicio no
//! está en el bus del sistema, `firewall_status()` responde
//! `{"available": false, …}` en vez de fallar. Sin `Command::new` externo
//! (regla 1): todo por zbus sobre el system bus.
//!
//! Las consultas son raras (las dispara la UI), así que cada una monta un
//! runtime `current_thread` efímero y lo libera al terminar: 0 Hz en reposo
//! garantizado por construcción, sin hilos residentes extra.

use serde_json::{Value, json};

const FIREWALLD_DEST: &str = "org.fedoraproject.FirewallD1";
const FIREWALLD_PATH: &str = "/org/fedoraproject/FirewallD1";
const FIREWALLD_IFACE: &str = "org.fedoraproject.FirewallD1";

/// Estado "firewalld no disponible" (no instalado, inactivo o bus caído).
fn unavailable() -> Value {
    json!({
        "available": false,
        "default_zone": Value::Null,
        "active_zones": [],
        "version": "",
    })
}

async fn query_firewalld() -> Option<Value> {
    let conn = crate::shared::dbus::system_connection().await.ok()?;
    let proxy = zbus::Proxy::new(&conn, FIREWALLD_DEST, FIREWALLD_PATH, FIREWALLD_IFACE)
        .await
        .ok()?;
    // `getDefaultZone` es el único paso imprescindible: si firewalld no es
    // dueño del nombre en el bus, la llamada falla y degradamos.
    let default_zone: String = proxy.call("getDefaultZone", &()).await.ok()?;
    let active_zones: Vec<String> = proxy.call("getActiveZones", &()).await.unwrap_or_default();
    let version: String = proxy.get_property("version").await.unwrap_or_default();
    Some(json!({
        "available": true,
        "default_zone": default_zone,
        "active_zones": active_zones,
        "version": version,
    }))
}

/// Estado de firewalld para el panel/IPC `firewall.status`. Nunca paniquea
/// ni ejecuta comandos externos: ante cualquier fallo responde el shape
/// "no disponible".
pub fn firewall_status() -> Value {
    let Some(runtime) = crate::shared::dbus::shared_runtime() else {
        return unavailable();
    };
    runtime
        .block_on(query_firewalld())
        .unwrap_or_else(unavailable)
}

#[cfg(test)]
#[path = "../../test/daemon/firewall/tests.rs"]
mod tests;
