//! de `handle_client` (`daemon_main.rs`) agrupados por dominio funcional
//! pertenece a su dominio; `dispatch` los encadena y conserva el brazo
//! default original (`_ =>` responde `{"id": id, "result": "ok"}`).

use std::io::Write;
use std::os::unix::net::UnixStream;

use crate::ClientContext;

/// Resultado de un brazo emparejado; refleja el control de flujo original
/// del bucle de lectura de `handle_client`.
pub enum ArmOutcome {
    /// Brazo completado con normalidad; el bucle continúa hasta el
    /// `line.clear()` final.
    Done,
    /// Brazo escribió respuesta y ejecutó `continue` (sin limpiar `line`).
    Continue,
    /// Brazo ejecutó `line.clear()` + `continue` (salida anticipada de
    /// `preset.load`).
    ClearedContinue,
}

mod audio;
mod capture;
mod clipboard;
mod compositor;
mod config;
mod content;
mod idle_sleep;
mod misc;
mod modes;
mod mods;
mod net_bt;
mod secure;
mod system_info;

/// Despacha una petición IPC. Cada método lo gestiona exactamente un
/// dominio; si ninguno lo gestiona, el brazo default responde `"ok"`
/// (1:1 con el `_ =>` original de `handle_client`).
pub fn dispatch(
    stream: &mut UnixStream,
    id: i64,
    method: &str,
    params: &serde_json::Value,
    context: &ClientContext,
) -> ArmOutcome {
    if let Some(outcome) = audio::dispatch(stream, id, method, params, context) {
        return outcome;
    }
    if let Some(outcome) = capture::dispatch(stream, id, method, params, context) {
        return outcome;
    }
    if let Some(outcome) = clipboard::dispatch(stream, id, method, params, context) {
        return outcome;
    }
    if let Some(outcome) = compositor::dispatch(stream, id, method, params, context) {
        return outcome;
    }
    if let Some(outcome) = config::dispatch(stream, id, method, params, context) {
        return outcome;
    }
    if let Some(outcome) = content::dispatch(stream, id, method, params, context) {
        return outcome;
    }
    if let Some(outcome) = idle_sleep::dispatch(stream, id, method, params, context) {
        return outcome;
    }
    if let Some(outcome) = misc::dispatch(stream, id, method, params, context) {
        return outcome;
    }
    if let Some(outcome) = modes::dispatch(stream, id, method, params, context) {
        return outcome;
    }
    if let Some(outcome) = mods::dispatch(stream, id, method, params, context) {
        return outcome;
    }
    if let Some(outcome) = net_bt::dispatch(stream, id, method, params, context) {
        return outcome;
    }
    if let Some(outcome) = secure::dispatch(stream, id, method, params, context) {
        return outcome;
    }
    if let Some(outcome) = system_info::dispatch(stream, id, method, params, context) {
        return outcome;
    }
    let resp = serde_json::json!({ "id": id, "result": "ok" });
    let _ = stream.write_all(format!("{}\n", resp).as_bytes());
    ArmOutcome::Done
}
