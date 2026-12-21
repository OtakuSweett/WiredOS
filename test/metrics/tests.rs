use super::{MAX_HISTORY_POINTS, SystemResourcesState, validate_disks};

#[test]
fn system_resources_validates_disks_and_tracks_50_point_histories_1_to_1() {
    assert_eq!(validate_disks(&["", "   "]), vec!["/".to_string()]);
    assert_eq!(
        validate_disks(&[" / ", "/home", ""]),
        vec!["/".to_string(), "/home".to_string()]
    );

    let mut sr = SystemResourcesState::default();
    assert_eq!(sr.update_interval_ms, 2000);
    assert_eq!(sr.max_history_points, MAX_HISTORY_POINTS);
    assert_eq!(sr.gpu_vendor(), "unknown");
    assert_eq!(sr.gpu_temp(), -1);

    let static_ev = serde_json::json!({
        "cpu_model": "Ryzen 9",
        "gpu_names": ["RX 7900", "iGPU"],
        "gpu_vendors": ["amd", "amd"],
        "gpu_count": 2,
        "disk_types": { "/": "NVMe", "/home": "SSD" }
    });
    assert!(sr.handle_event("systemmonitor.static", &static_ev, false));
    assert_eq!(sr.cpu_model, "Ryzen 9");
    assert!(sr.gpu_detected);
    assert_eq!(sr.gpu_count, 2);
    assert_eq!(sr.gpu_vendor(), "amd");

    let dyn_ev = serde_json::json!({
        "cpu": { "usage": 42.5, "temp": 61 },
        "ram": { "usage": 50.0, "total": 1000.0, "used": 500.0, "available": 500.0 },
        "disk": { "usage": { "/": 71.2, "/home": 33.4 } },
        "gpu": { "usages": [80.0, 10.0], "temps": [65, 44] }
    });

    // Must ignore dynamic events while Metrics tab is closed (monitoringActive == false).
    assert!(!sr.handle_event("systemmonitor", &dyn_ev, false));
    assert_eq!(sr.total_data_points, 0);

    for _ in 0..55 {
        assert!(sr.handle_event("systemmonitor", &dyn_ev, true));
    }
    assert_eq!(sr.total_data_points, 55);
    assert_eq!(sr.cpu_history.len(), 50);
    assert_eq!(sr.ram_history.len(), 50);
    assert_eq!(sr.cpu_temp_history.len(), 50);
    assert_eq!(sr.gpu_histories[0].len(), 50);
    assert_eq!(sr.gpu_temp_histories[1].len(), 50);
    assert!((sr.cpu_history[49] - 0.425).abs() < 1e-9);
    assert_eq!(sr.gpu_usage(), 80.0);
    assert_eq!(sr.gpu_temp(), 65);
    assert_eq!(sr.disk_usage.get("/home").copied(), Some(33.4));
}

#[test]
fn chart_zoom_step_clamps_to_valid_range() {
    assert!((super::clamp_chart_zoom(1.0 - 0.2) - 0.8).abs() < 1e-9);
    assert!((super::clamp_chart_zoom(1.0 + 0.2) - 1.2).abs() < 1e-9);
    assert!((super::clamp_chart_zoom(0.2 - 0.2) - 0.2).abs() < 1e-9);
    assert!((super::clamp_chart_zoom(3.0 + 0.2) - 3.0).abs() < 1e-9);
}

#[test]
fn net_telemetry_formats_rates_and_scales_bar() {
    // Formateo legible de tasas.
    assert_eq!(super::format_net_rate(0), "0 B/s");
    assert_eq!(super::format_net_rate(999), "999 B/s");
    assert_eq!(super::format_net_rate(1024), "1.0 KB/s");
    assert_eq!(super::format_net_rate(1536), "1.5 KB/s");
    assert_eq!(super::format_net_rate(5 * 1024 * 1024), "5.0 MB/s");
    assert_eq!(super::format_net_rate(3 * 1024 * 1024 * 1024), "3.00 GB/s");

    // Barra auto-escalada al pico.
    assert_eq!(super::net_bar_fill(0, 0, 0.0), 0.0);
    assert_eq!(super::net_bar_fill(500, 0, 1000.0), 0.5);
    assert_eq!(super::net_bar_fill(0, 2000, 1000.0), 1.0); // clamp
    assert_eq!(super::net_bar_fill(100, 200, 400.0), 0.5);
}

#[test]
fn system_resources_parses_network_payload_with_peak_decay() {
    let mut sr = SystemResourcesState::default();
    assert_eq!(sr.net_iface, "");
    assert_eq!(sr.net_peak_bps, 0.0);

    let ev = serde_json::json!({
        "cpu": { "usage": 1.0, "temp": -1 },
        "ram": { "usage": 1.0, "total": 1.0, "used": 1.0, "available": 1.0 },
        "disk": { "usage": {} },
        "gpu": { "usages": [], "temps": [] },
        "network": { "iface": "enp7s0", "rx_bps": 800, "tx_bps": 200 }
    });
    assert!(sr.handle_event("systemmonitor", &ev, true));
    assert_eq!(sr.net_iface, "enp7s0");
    assert_eq!(sr.net_rx_bps, 800);
    assert_eq!(sr.net_tx_bps, 200);
    // Pico = max(rx, tx) = 800 en el primer evento.
    assert!((sr.net_peak_bps - 800.0).abs() < 1e-9);
    assert!(
        (super::net_bar_fill(sr.net_rx_bps, sr.net_tx_bps, sr.net_peak_bps) - 1.0).abs() < 1e-9
    );

    // Evento posterior menor: el pico decae, la barra sigue escalada.
    let ev2 = serde_json::json!({
        "cpu": { "usage": 1.0, "temp": -1 },
        "ram": { "usage": 1.0, "total": 1.0, "used": 1.0, "available": 1.0 },
        "disk": { "usage": {} },
        "gpu": { "usages": [], "temps": [] },
        "network": { "iface": "enp7s0", "rx_bps": 400, "tx_bps": 100 }
    });
    assert!(sr.handle_event("systemmonitor", &ev2, true));
    assert!((sr.net_peak_bps - 800.0 * super::NET_PEAK_DECAY).abs() < 1e-9);

    // Payload sin `network` (o null): no pisa el estado previo.
    let ev3 = serde_json::json!({
        "cpu": { "usage": 1.0, "temp": -1 },
        "network": null
    });
    assert!(sr.handle_event("systemmonitor", &ev3, true));
    assert_eq!(sr.net_iface, "enp7s0");
    assert_eq!(sr.net_rx_bps, 400);
}
