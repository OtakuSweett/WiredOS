//! Utilidades de proceso vía `/proc`: equivalentes nativos de `pgrep`/`kill -0`
//! sin herramientas externas (directriz cero-sh/cero-terceros).

use std::path::Path;

/// PIDs cuyo `/proc/<pid>/comm` coincide con `name`, excluyendo este proceso.
///
/// Espejo de `pgrep -x <name>`; los errores de lectura (procesos que muere en
/// mitad del scan) se ignoran individualmente.
pub fn pids_by_name(name: &str) -> Vec<u32> {
    let Ok(entries) = std::fs::read_dir("/proc") else {
        return Vec::new();
    };
    let me = std::process::id();
    let mut pids = Vec::new();
    for entry in entries.flatten() {
        let Ok(pid) = entry.file_name().to_string_lossy().parse::<u32>() else {
            continue;
        };
        if pid == me {
            continue;
        }
        let Ok(comm) = std::fs::read_to_string(entry.path().join("comm")) else {
            continue;
        };
        if comm.trim() == name {
            pids.push(pid);
        }
    }
    pids
}

/// Alive-check equivalente a `kill -0`: el directorio `/proc/<pid>` existe.
pub fn pid_alive(pid: u32) -> bool {
    Path::new(&format!("/proc/{pid}")).exists()
}
