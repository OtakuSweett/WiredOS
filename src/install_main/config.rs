//! Lógica pura de linking de configuración y DNS cifrado (espejo nativo de
//! `link_config` y del heredoc `resolved.conf` de `install.sh`).

use std::path::{Path, PathBuf};

/// Decisión de linking según el estado del destino.
#[derive(Debug, PartialEq, Eq)]
pub enum LinkAction {
    /// Destino inexistente: linkear directo.
    Link,
    /// Destino es symlink (roto o no): reemplazar.
    ReplaceSymlink,
    /// Destino es fichero/dir real: respaldar a la backup dir y linkear.
    BackupThenLink,
}

/// Decide la acción según el metadata del destino (`None` = no existe).
pub fn link_action(dst_meta: Option<std::fs::Metadata>) -> LinkAction {
    match dst_meta {
        None => LinkAction::Link,
        Some(m) if m.file_type().is_symlink() => LinkAction::ReplaceSymlink,
        Some(_) => LinkAction::BackupThenLink,
    }
}

/// Contenido de `/etc/systemd/resolved.conf` (DoT + DNSSEC, espejo 1:1 bash).
pub const RESOLVED_CONF: &str = r##"[Resolve]
DNS=9.9.9.9#dns.quad9.net 1.1.1.1#cloudflare-dns.com
FallbackDNS=149.112.112.112#dns.quad9.net
DNSOverTLS=yes
DNSSEC=yes
LLMNR=no
MulticastDNS=no
Cache=yes
"##;

/// Busca `bin` ejecutable en el PATH (espejo nativo de `command -v`).
pub fn find_in_path(bin: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path)
        .map(|dir| dir.join(bin))
        .find(|p| p.is_file())
}

/// Config template (src, dst) pairs shipped in `examples/`.
pub fn config_pairs(repo: &Path, home: &Path) -> Vec<(PathBuf, PathBuf)> {
    let cfg = home.join(".config");
    vec![
        (
            repo.join("examples/hyprland-wiredos.conf"),
            cfg.join("hypr/wiredos.conf"),
        ),
        (
            repo.join("examples/sway-wiredos.conf"),
            cfg.join("sway/config.d/wiredos.conf"),
        ),
        (
            repo.join("examples/niri-wiredos.kdl"),
            cfg.join("niri/wiredos.kdl"),
        ),
    ]
}
