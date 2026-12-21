//! Tests puros del instalador de escritorio: perfil PCI, linking y const.

use super::*;
use std::path::Path;

// ---- hw.rs ----

fn fake_pci(root: &Path, entries: &[(&str, &str, &str)]) {
    for (name, class, vendor) in entries {
        let dir = root.join("bus/pci/devices").join(name);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("class"), format!("{class}\n")).unwrap();
        std::fs::write(dir.join("vendor"), format!("{vendor}\n")).unwrap();
    }
}

#[test]
fn profile_laptop_with_intel_and_nvidia() {
    let root = std::env::temp_dir().join("wiredos-install-hw1");
    let _ = std::fs::remove_dir_all(&root);
    fake_pci(
        &root,
        &[
            ("0000:00:02.0", "0x030000", "0x8086"),
            ("0000:01:00.0", "0x030200", "0x10de"),
        ],
    );
    assert_eq!(hw::profile(None, &root), "laptop");
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn profile_desktop_nvidia_only() {
    let root = std::env::temp_dir().join("wiredos-install-hw2");
    let _ = std::fs::remove_dir_all(&root);
    fake_pci(&root, &[("0000:01:00.0", "0x030000", "0x10de")]);
    assert_eq!(hw::profile(None, &root), "desktop");
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn profile_explicit_wins() {
    let root = std::env::temp_dir().join("wiredos-install-hw3");
    let _ = std::fs::remove_dir_all(&root);
    assert_eq!(hw::profile(Some("laptop"), &root), "laptop");
    assert_eq!(hw::profile(Some("desktop"), &root), "desktop");
}

#[test]
fn scan_ignores_non_display_classes() {
    let root = std::env::temp_dir().join("wiredos-install-hw4");
    let _ = std::fs::remove_dir_all(&root);
    // Vendor Intel pero clase USB (0x0c03) → no cuenta.
    fake_pci(&root, &[("0000:00:14.0", "0x0c0330", "0x8086")]);
    let (intel, nvidia) = hw::scan(&root);
    assert!(!intel && !nvidia);
    let _ = std::fs::remove_dir_all(&root);
}

// ---- config.rs ----

#[test]
fn link_action_matrix() {
    assert_eq!(config::link_action(None), config::LinkAction::Link);
}

#[test]
fn resolved_conf_matches_bash_heredoc() {
    assert!(config::RESOLVED_CONF.contains("DNS=9.9.9.9#dns.quad9.net"));
    assert!(config::RESOLVED_CONF.contains("DNSOverTLS=yes"));
    assert!(config::RESOLVED_CONF.contains("DNSSEC=yes"));
    assert!(config::RESOLVED_CONF.contains("LLMNR=no"));
    assert!(config::RESOLVED_CONF.contains("MulticastDNS=no"));
    assert!(config::RESOLVED_CONF.contains("Cache=yes"));
}

#[test]
fn config_pairs_count() {
    let pairs = config::config_pairs(Path::new("/repo"), Path::new("/home/u"));
    assert_eq!(pairs.len(), 3);
    assert!(
        pairs
            .iter()
            .any(|(s, d)| s.ends_with("examples/hyprland-wiredos.conf")
                && d.ends_with(".config/hypr/wiredos.conf"))
    );
}

// ---- main.rs consts ----

#[test]
fn core_pkgs_have_no_duplicates() {
    let mut sorted = CORE_PKGS.to_vec();
    sorted.sort_unstable();
    let before = sorted.len();
    sorted.dedup();
    assert_eq!(sorted.len(), before);
    assert!(CORE_PKGS.contains(&"hyprland"));
    assert!(CORE_PKGS.contains(&"nftables"));
}

#[test]
fn installed_bins_exclude_take_screenshot() {
    // Redundancia eliminada: el daemon ya trae `screenshot`.
    assert!(!INSTALLED_BINS.contains(&"take-screenshot"));
    assert!(INSTALLED_BINS.contains(&"wiredos-boot"));
}
