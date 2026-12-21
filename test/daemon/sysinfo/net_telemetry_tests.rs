use super::{NetIfaceSample, net_rate_bytes, read_net_samples, sample_net_rates};
use std::collections::HashMap;
use std::fs;
use std::time::{SystemTime, UNIX_EPOCH};

fn temp_net_root(tag: &str) -> std::path::PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!("wiredos-net-{tag}-{nanos}"));
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn write_iface(root: &std::path::Path, name: &str, rx: u64, tx: u64, carrier: u64) {
    let stat_dir = root.join(name).join("statistics");
    fs::create_dir_all(&stat_dir).unwrap();
    fs::write(stat_dir.join("rx_bytes"), format!("{rx}\n")).unwrap();
    fs::write(stat_dir.join("tx_bytes"), format!("{tx}\n")).unwrap();
    fs::write(root.join(name).join("carrier"), format!("{carrier}\n")).unwrap();
}

#[test]
fn read_net_samples_parses_sysfs_layout_and_sorts() {
    let root = temp_net_root("parse");
    write_iface(&root, "wlp6s0", 100, 200, 1);
    write_iface(&root, "enp7s0", 300, 400, 1);
    // Sin statistics → se ignora.
    fs::create_dir_all(root.join("lo")).unwrap();
    // carrier 0 → se lee pero carrier=false.
    write_iface(&root, "wlan-down", 1, 2, 0);

    let samples = read_net_samples(&root);
    let names: Vec<&str> = samples.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(names, ["enp7s0", "wlan-down", "wlp6s0"]);
    assert!(samples.iter().all(|s| s.name != "lo"));
    let enp = samples.iter().find(|s| s.name == "enp7s0").unwrap();
    assert_eq!((enp.rx_bytes, enp.tx_bytes, enp.carrier), (300, 400, true));
    let wlan = samples.iter().find(|s| s.name == "wlan-down").unwrap();
    assert!(!wlan.carrier);
    let _ = fs::remove_dir_all(root);
}

#[test]
fn net_rate_bytes_handles_zero_elapsed_and_counter_reset() {
    // Rate normal: 1000 bytes en 1000 ms → 1000 B/s.
    assert_eq!(net_rate_bytes((0, 0), (1000, 500), 1000), (1000, 500));
    // elapsed 0 → sin división, tasas 0.
    assert_eq!(net_rate_bytes((0, 0), (999, 999), 0), (0, 0));
    // Reset de contador (nuevo < viejo) → saturating → 0.
    assert_eq!(net_rate_bytes((5000, 5000), (10, 10), 1000), (0, 0));
    // Medio segundo → duplica la tasa.
    assert_eq!(net_rate_bytes((0, 0), (500, 250), 500), (1000, 500));
}

#[test]
fn sample_net_rates_picks_busiest_carrier_iface_deterministically() {
    let samples = vec![
        NetIfaceSample {
            name: "enp7s0".into(),
            rx_bytes: 0,
            tx_bytes: 0,
            carrier: true,
        },
        NetIfaceSample {
            name: "lo".into(),
            rx_bytes: 0,
            tx_bytes: 0,
            carrier: true,
        },
        NetIfaceSample {
            name: "tailscale0".into(),
            rx_bytes: 0,
            tx_bytes: 0,
            carrier: true,
        },
        NetIfaceSample {
            name: "wlp6s0".into(),
            rx_bytes: 0,
            tx_bytes: 0,
            carrier: false,
        },
    ];
    // Sin histórico: todos a 0 → gana la primera en orden léxico (enp7s0),
    // nunca `lo` ni interfaces sin portadora.
    let empty: HashMap<String, (u64, u64)> = HashMap::new();
    assert_eq!(
        sample_net_rates(&empty, 2000, &samples),
        Some(("enp7s0".to_string(), 0, 0))
    );

    // Con histórico: wlp6s0 (sin portadora) sigue excluida; enp7s0 con más
    // active traffic wins over tailscale0.
    let mut prev = HashMap::new();
    prev.insert("enp7s0".to_string(), (0, 0));
    prev.insert("tailscale0".to_string(), (0, 0));
    prev.insert("wlp6s0".to_string(), (0, 0));
    let moved = vec![
        NetIfaceSample {
            name: "enp7s0".into(),
            rx_bytes: 20_000,
            tx_bytes: 0,
            carrier: true,
        },
        NetIfaceSample {
            name: "lo".into(),
            rx_bytes: 0,
            tx_bytes: 0,
            carrier: true,
        },
        NetIfaceSample {
            name: "tailscale0".into(),
            rx_bytes: 2_000,
            tx_bytes: 0,
            carrier: true,
        },
        NetIfaceSample {
            name: "wlp6s0".into(),
            rx_bytes: 999_999,
            tx_bytes: 0,
            carrier: false,
        },
    ];
    assert_eq!(
        sample_net_rates(&prev, 1000, &moved),
        Some(("enp7s0".to_string(), 20_000, 0))
    );

    // Sin candidatas (todo sin portadora) → None.
    let dead = vec![NetIfaceSample {
        name: "wlp6s0".into(),
        rx_bytes: 0,
        tx_bytes: 0,
        carrier: false,
    }];
    assert_eq!(sample_net_rates(&empty, 1000, &dead), None);
}
