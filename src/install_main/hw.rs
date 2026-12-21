//! Detección de perfil de hardware vía sysfs PCI (espejo nativo del scan bash
//! de `install.sh`): Intel iGPU + NVIDIA dGPU → `laptop` (PRIME hybrid),
//! cualquier otra combinación → `desktop`.

use std::path::Path;

/// Escanea `/sys/bus/pci/devices` bajo `sys` y devuelve (intel, nvidia).
/// Puro respecto al FS: la raíz es inyectable para tests.
pub fn scan(sys: &Path) -> (bool, bool) {
    let devices = sys.join("bus/pci/devices");
    let Ok(entries) = std::fs::read_dir(devices) else {
        return (false, false);
    };
    let mut intel = false;
    let mut nvidia = false;
    for entry in entries.flatten() {
        let class = std::fs::read_to_string(entry.path().join("class")).unwrap_or_default();
        // 0x0300* VGA compatible, 0x0302* 3D controller (espejo del case bash).
        if !(class.starts_with("0x0300") || class.starts_with("0x0302")) {
            continue;
        }
        let vendor = std::fs::read_to_string(entry.path().join("vendor")).unwrap_or_default();
        match vendor.trim() {
            "0x8086" => intel = true,
            "0x10de" => nvidia = true,
            _ => {}
        }
    }
    (intel, nvidia)
}

/// Perfil efectivo: `laptop` sólo con Intel+NVIDIA; si el usuario fijó uno,
/// se respeeta (espejo de `--profile`).
pub fn profile(explicit: Option<&str>, sys: &Path) -> &'static str {
    match explicit {
        Some("desktop") => "desktop",
        Some("laptop") => "laptop",
        _ => {
            let (intel, nvidia) = scan(sys);
            if intel && nvidia { "laptop" } else { "desktop" }
        }
    }
}
