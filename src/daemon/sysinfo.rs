//! Info estática del sistema y muestreo de métricas: Bluetooth JSON, adaptadores gráficos, discos, hwmon, NVML y `MetricsSampler`.
//!
//! comportamiento); la raíz del binario conserva `main()`, el CLI, el
//! bucle IPC y el supervisor.

use crate::*;

// Lightweight System Metrics Sampler (/proc parser in microseconds)

pub const LINUX_LOGOS_JSON: &str = include_str!("../../resources/assets/linux-logos.json");

pub fn bluetooth_device_json(dev: &bluetooth::BtDevice) -> serde_json::Value {
    serde_json::json!({
        "address": dev.mac,
        "name": dev.name,
        "icon": dev.icon,
        "paired": dev.paired,
        "connected": dev.connected,
        "trusted": dev.trusted,
        "battery": dev.battery,
        "batteryAvailable": dev.battery_available,
    })
}

pub fn get_bluetooth_status() -> serde_json::Value {
    let service_available = bluetooth::is_service_available();
    let powered = if service_available {
        bluetooth::is_powered()
    } else {
        false
    };
    let discovering = service_available && powered && bluetooth::is_discovering();
    let mut devices = Vec::new();
    let mut connected_count = 0usize;
    if service_available && powered {
        for dev in bluetooth::list_devices() {
            if dev.connected {
                connected_count += 1;
            }
            devices.push(bluetooth_device_json(&dev));
        }
    }
    let error = if !service_available {
        Some("BlueZ daemon (org.bluez / bluetooth.service) is not running")
    } else {
        None
    };

    serde_json::json!({
        "service_available": service_available,
        "enabled": powered,
        "discovering": discovering,
        "connected": connected_count > 0,
        "connected_devices": connected_count,
        "devices": devices,
        "error": error
    })
}

pub struct GraphicsAdapter {
    pub path: PathBuf,
    pub name: String,
    pub vendor: &'static str,
}

pub fn graphics_adapters() -> Vec<GraphicsAdapter> {
    let Ok(entries) = fs::read_dir("/sys/class/drm") else {
        return Vec::new();
    };
    let mut adapters = Vec::new();
    for entry in entries.flatten() {
        let name = entry.file_name();
        let valid_card = name
            .to_str()
            .and_then(|name| name.strip_prefix("card"))
            .is_some_and(|index| {
                !index.is_empty() && index.bytes().all(|byte| byte.is_ascii_digit())
            });
        if !valid_card {
            continue;
        }
        let path = entry.path().join("device");
        let Ok(vendor_id) = fs::read_to_string(path.join("vendor")) else {
            continue;
        };
        let vendor_id = vendor_id.trim();
        let vendor = match vendor_id {
            "0x10de" => "NVIDIA",
            "0x8086" => "Intel",
            "0x1002" | "0x1022" => "AMD",
            _ => "Unknown",
        };
        let device_id = fs::read_to_string(path.join("device"))
            .unwrap_or_default()
            .trim()
            .to_owned();
        let pci_slot = fs::read_to_string(path.join("uevent")).ok().and_then(|u| {
            u.lines()
                .find_map(|l| l.strip_prefix("PCI_SLOT_NAME="))
                .map(str::to_owned)
        });
        let name = if vendor == "NVIDIA" {
            pci_slot
                .as_deref()
                .and_then(|slot| {
                    fs::read_to_string(format!("/proc/driver/nvidia/gpus/{slot}/information")).ok()
                })
                .or_else(|| {
                    fs::read_dir("/proc/driver/nvidia/gpus")
                        .ok()?
                        .flatten()
                        .find_map(|gpu| fs::read_to_string(gpu.path().join("information")).ok())
                })
                .and_then(|information| {
                    information
                        .lines()
                        .find_map(|line| line.strip_prefix("Model: "))
                        .map(str::to_owned)
                })
                .unwrap_or_else(|| format!("{vendor} GPU ({vendor_id}:{device_id})"))
        } else {
            format!("{vendor} GPU ({vendor_id}:{device_id})")
        };
        adapters.push(GraphicsAdapter { path, name, vendor });
    }
    adapters
}

pub fn disk_type_for_mount(mount: &str) -> &'static str {
    let Ok(mounts) = fs::read_to_string("/proc/mounts") else {
        return "Unknown";
    };
    let Some(source) = mounts.lines().find_map(|line| {
        let mut fields = line.split_whitespace();
        let source = fields.next()?;
        (fields.next()? == mount).then_some(source)
    }) else {
        return "Unknown";
    };
    let Some(device) = source.strip_prefix("/dev/") else {
        return "Unknown";
    };
    let disk = device
        .trim_end_matches(|character: char| character.is_ascii_digit())
        .trim_end_matches('p');
    if disk.is_empty()
        || !disk
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-'))
    {
        return "Unknown";
    }
    if disk.starts_with("nvme") {
        return "NVMe";
    }
    match fs::read_to_string(format!("/sys/class/block/{disk}/queue/rotational")) {
        Ok(value) if value.trim() == "1" => "HDD",
        Ok(value) if value.trim() == "0" => "SSD",
        _ => "Unknown",
    }
}

pub fn read_cpu_hwmon_temp() -> Option<i32> {
    let entries = fs::read_dir("/sys/class/hwmon").ok()?;
    for entry in entries.flatten() {
        let name = fs::read_to_string(entry.path().join("name"))
            .unwrap_or_default()
            .trim()
            .to_lowercase();
        if !matches!(
            name.as_str(),
            "k10temp" | "coretemp" | "zenpower" | "cpu_thermal"
        ) {
            continue;
        }
        if let Ok(raw) = fs::read_to_string(entry.path().join("temp1_input"))
            && let Ok(millic) = raw.trim().parse::<i32>()
            && (1..150_000).contains(&millic)
        {
            return Some(millic / 1000);
        }
    }
    None
}

/// Reads `(gpu_usage_pct, gpu_temp_c)` for all NVIDIA GPUs by invoking the
/// ephemeral workspace helper `wiredos-helper nvml-stats`, so `libcuda.so` /
/// `libnvidia-ml.so.1` never stay mapped in `wiredos-daemon`.
/// Returns empty if the helper or NVML is unavailable.
pub fn read_nvml_gpu_metrics() -> Vec<(f64, i32)> {
    let Ok(output) = std::process::Command::new(super::ocr::helper_binary_path())
        .arg("nvml-stats")
        .output()
    else {
        return Vec::new();
    };
    if !output.status.success() {
        return Vec::new();
    }
    serde_json::from_slice(&output.stdout).unwrap_or_default()
}

pub fn get_static_system_info(disks: &[String]) -> serde_json::Value {
    let mut cpu_model = "Processor".to_string();
    if let Ok(cpuinfo) = fs::read_to_string("/proc/cpuinfo") {
        for line in cpuinfo.lines() {
            let Some((key, value)) = line.split_once(':') else {
                continue;
            };
            if matches!(key.trim(), "model name" | "Hardware") && !value.trim().is_empty() {
                cpu_model = value.trim().to_string();
                if key.trim() == "model name" {
                    break;
                }
            }
        }
    }

    let hostname = fs::read_to_string("/etc/hostname")
        .unwrap_or_else(|_| "Linux host".to_string())
        .trim()
        .to_string();

    let mut os_name = "Linux".to_string();
    if let Ok(os_rel) = fs::read_to_string("/etc/os-release") {
        for line in os_rel.lines() {
            if line.starts_with("PRETTY_NAME=") {
                os_name = line
                    .trim_start_matches("PRETTY_NAME=")
                    .trim_matches('"')
                    .to_string();
                break;
            }
        }
    }

    let logos: serde_json::Value =
        serde_json::from_str(LINUX_LOGOS_JSON).unwrap_or(serde_json::json!({}));
    let adapters = graphics_adapters();
    let gpu_names: Vec<&str> = adapters.iter().map(|gpu| gpu.name.as_str()).collect();
    let gpu_vendors: Vec<&str> = adapters.iter().map(|gpu| gpu.vendor).collect();
    let mut disk_types = serde_json::Map::new();
    for disk in disks {
        disk_types.insert(
            disk.clone(),
            serde_json::Value::String(disk_type_for_mount(disk).to_string()),
        );
    }

    serde_json::json!({
        "cpu_model": cpu_model,
        "gpu_names": gpu_names,
        "gpu_vendors": gpu_vendors,
        "gpu_count": adapters.len(),
        "disk_types": disk_types,
        "hostname": hostname,
        "os_name": os_name,
        "linux_logos": logos
    })
}

// B4.1 — Telemetría de red RX/TX (muestreo gateado: este sampler solo corre
// mientras el dashboard tiene `systemmonitor` activo → 0 Hz en reposo)

/// Muestra de una interfaz leída de `/sys/class/net` (B4.1).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NetIfaceSample {
    pub name: String,
    pub rx_bytes: u64,
    pub tx_bytes: u64,
    pub carrier: bool,
}

/// Lee todas las interfaces bajo `root` que exponen `statistics/rx_bytes` y
/// `statistics/tx_bytes`, ordenadas por nombre para una selección determinista.
/// Pura: las pruebas pasan un directorio temporal con el mismo layout sysfs.
pub fn read_net_samples(root: &std::path::Path) -> Vec<NetIfaceSample> {
    let mut out = Vec::new();
    let Ok(dirs) = fs::read_dir(root) else {
        return out;
    };
    for entry in dirs.flatten() {
        let path = entry.path();
        let Some(name) = entry.file_name().to_str().map(str::to_owned) else {
            continue;
        };
        let read_stat = |file: &str| -> Option<u64> {
            fs::read_to_string(path.join(file))
                .ok()?
                .trim()
                .parse::<u64>()
                .ok()
        };
        let (Some(rx_bytes), Some(tx_bytes)) = (
            read_stat("statistics/rx_bytes"),
            read_stat("statistics/tx_bytes"),
        ) else {
            continue;
        };
        let carrier = read_stat("carrier").is_some_and(|c| c > 0);
        out.push(NetIfaceSample {
            name,
            rx_bytes,
            tx_bytes,
            carrier,
        });
    }
    out.sort_by(|a, b| a.name.cmp(&b.name));
    out
}

/// Tasas por segundo entre dos instantáneas de contadores, tolerando resets de
/// contador (nuevo < viejo → 0) y tiempo transcurrido cero.
pub fn net_rate_bytes(prev: (u64, u64), cur: (u64, u64), elapsed_ms: u64) -> (u64, u64) {
    if elapsed_ms == 0 {
        return (0, 0);
    }
    let rx = cur.0.saturating_sub(prev.0);
    let tx = cur.1.saturating_sub(prev.1);
    let secs = elapsed_ms as f64 / 1000.0;
    ((rx as f64 / secs) as u64, (tx as f64 / secs) as u64)
}

/// Tasas de la interfaz más relevante: con portadora, sin loopback, con más
/// tráfico; los empates se resuelven lexicográficamente (entrada ordenada por
/// nombre). Devuelve `(iface, rx_bps, tx_bps)` o `None` si no hay candidatas.
pub fn sample_net_rates(
    prev: &std::collections::HashMap<String, (u64, u64)>,
    elapsed_ms: u64,
    samples: &[NetIfaceSample],
) -> Option<(String, u64, u64)> {
    let mut best: Option<((u64, u64), &NetIfaceSample)> = None;
    for s in samples {
        if s.name == "lo" || !s.carrier {
            continue;
        }
        let (rx_bps, tx_bps) = match prev.get(&s.name) {
            Some(&(p_rx, p_tx)) => {
                net_rate_bytes((p_rx, p_tx), (s.rx_bytes, s.tx_bytes), elapsed_ms)
            }
            None => (0, 0),
        };
        let key = (rx_bps, tx_bps);
        let better = match best {
            None => true,
            Some((b, _)) => key > b,
        };
        if better {
            best = Some((key, s));
        }
    }
    best.map(|((rx, tx), s)| (s.name.clone(), rx, tx))
}

pub struct MetricsSampler {
    pub prev_total: u64,
    pub prev_idle: u64,
    prev_net: std::collections::HashMap<String, (u64, u64)>,
    prev_net_ts: Option<std::time::Instant>,
}

impl MetricsSampler {
    pub fn new() -> Self {
        Self {
            prev_total: 0,
            prev_idle: 0,
            prev_net: std::collections::HashMap::new(),
            prev_net_ts: None,
        }
    }

    pub fn sample(&mut self, disks: &[String]) -> serde_json::Value {
        // 1. CPU Usage
        let mut cpu_usage = 0.0;
        if let Ok(stat) = fs::read_to_string("/proc/stat")
            && let Some(line) = stat.lines().next()
        {
            let parts: Vec<&str> = line.split_whitespace().skip(1).collect();
            if parts.len() >= 4 {
                let user: u64 = parts[0].parse().unwrap_or(0);
                let nice: u64 = parts[1].parse().unwrap_or(0);
                let system: u64 = parts[2].parse().unwrap_or(0);
                let idle: u64 = parts[3].parse().unwrap_or(0);
                let iowait: u64 = parts.get(4).and_then(|p| p.parse().ok()).unwrap_or(0);
                let irq: u64 = parts.get(5).and_then(|p| p.parse().ok()).unwrap_or(0);
                let softirq: u64 = parts.get(6).and_then(|p| p.parse().ok()).unwrap_or(0);

                let total = user + nice + system + idle + iowait + irq + softirq;
                let idle_total = idle + iowait;

                if self.prev_total > 0 && total > self.prev_total {
                    let total_diff = total - self.prev_total;
                    let idle_diff = idle_total.saturating_sub(self.prev_idle);
                    cpu_usage =
                        ((total_diff.saturating_sub(idle_diff)) as f64 / total_diff as f64) * 100.0;
                }
                self.prev_total = total;
                self.prev_idle = idle_total;
            }
        }

        // 2. RAM Usage
        let mut total_kb: i64 = 0;
        let mut avail_kb: i64 = 0;
        if let Ok(mem) = fs::read_to_string("/proc/meminfo") {
            for line in mem.lines() {
                if line.starts_with("MemTotal:") {
                    total_kb = line
                        .split_whitespace()
                        .nth(1)
                        .and_then(|s| s.parse().ok())
                        .unwrap_or(0);
                } else if line.starts_with("MemAvailable:") {
                    avail_kb = line
                        .split_whitespace()
                        .nth(1)
                        .and_then(|s| s.parse().ok())
                        .unwrap_or(0);
                }
            }
        }

        let used_kb = total_kb.saturating_sub(avail_kb);
        let ram_usage = if total_kb > 0 {
            (used_kb as f64 / total_kb as f64) * 100.0
        } else {
            0.0
        };

        // 3. Thermal (hwmon k10temp/coretemp/zenpower first, then thermal_zone fallback)
        let mut cpu_temp = read_cpu_hwmon_temp().unwrap_or(-1);
        if cpu_temp < 0
            && let Ok(zones) = fs::read_dir("/sys/class/thermal")
        {
            for zone in zones.flatten() {
                let Ok(temp) = fs::read_to_string(zone.path().join("temp")) else {
                    continue;
                };
                if let Ok(raw) = temp.trim().parse::<i32>()
                    && (1..150_000).contains(&raw)
                {
                    cpu_temp = raw / 1000;
                    break;
                }
            }
        }

        // 4. Accurate configured disk usage via libc statvfs
        let mut disk_usage_map = serde_json::Map::new();
        for mount in disks {
            let mut disk_usage_pct = -1.0;
            if let Ok(c_mount) = std::ffi::CString::new(mount.as_str()) {
                unsafe {
                    let mut vfs: libc::statvfs = std::mem::zeroed();
                    if libc::statvfs(c_mount.as_ptr(), &mut vfs) == 0 {
                        let total = vfs.f_blocks;
                        let free = vfs.f_bavail;
                        if total > 0 {
                            disk_usage_pct = (((total.saturating_sub(free)) as f64 / total as f64)
                                * 100.0
                                * 10.0)
                                .round()
                                / 10.0;
                        }
                    }
                }
            }
            disk_usage_map.insert(mount.clone(), serde_json::json!(disk_usage_pct));
        }

        let adapters = graphics_adapters();
        let nvml_samples = read_nvml_gpu_metrics();
        let mut nvml_idx = 0usize;
        let mut gpu_usages = Vec::with_capacity(adapters.len());
        let mut gpu_temps = Vec::with_capacity(adapters.len());
        for adapter in &adapters {
            let (usage, temp) = if adapter.vendor == "NVIDIA" {
                let sample = nvml_samples.get(nvml_idx).copied().unwrap_or((-1.0, -1));
                nvml_idx += 1;
                sample
            } else {
                let usage = fs::read_to_string(adapter.path.join("gpu_busy_percent"))
                    .ok()
                    .and_then(|value| value.trim().parse::<f64>().ok())
                    .map(|value| value.clamp(0.0, 100.0))
                    .unwrap_or(-1.0);
                let temp = fs::read_dir(adapter.path.join("hwmon"))
                    .ok()
                    .into_iter()
                    .flatten()
                    .flatten()
                    .find_map(|hwmon| {
                        fs::read_dir(hwmon.path())
                            .ok()?
                            .flatten()
                            .find_map(|entry| {
                                let filename = entry.file_name();
                                let filename = filename.to_str()?;
                                if !filename.starts_with("temp") || !filename.ends_with("_input") {
                                    return None;
                                }
                                let raw = fs::read_to_string(entry.path())
                                    .ok()?
                                    .trim()
                                    .parse::<i32>()
                                    .ok()?;
                                (1..150_000).contains(&raw).then_some(raw / 1000)
                            })
                    })
                    .unwrap_or(-1);
                (usage, temp)
            };
            gpu_usages.push(usage);
            gpu_temps.push(temp);
        }

        // B4.1: tasas RX/TX de la interfaz de red más activa (gateado: el
        // sampler solo corre con `systemmonitor` activo en el dashboard).
        let now = std::time::Instant::now();
        let net_elapsed_ms = self
            .prev_net_ts
            .map(|t| now.saturating_duration_since(t).as_millis() as u64)
            .unwrap_or(0);
        let net_samples = read_net_samples(std::path::Path::new("/sys/class/net"));
        let net = sample_net_rates(&self.prev_net, net_elapsed_ms, &net_samples);
        self.prev_net = net_samples
            .iter()
            .map(|s| (s.name.clone(), (s.rx_bytes, s.tx_bytes)))
            .collect();
        self.prev_net_ts = Some(now);

        serde_json::json!({
            "cpu": {
                "usage": (cpu_usage * 10.0).round() / 10.0,
                "temp": cpu_temp
            },
            "ram": {
                "usage": (ram_usage * 10.0).round() / 10.0,
                "total": total_kb * 1024,
                "used": used_kb * 1024,
                "available": avail_kb * 1024
            },
            "disk": {
                "usage": disk_usage_map
            },
            "gpu": {
                "detected": !adapters.is_empty(),
                "count": adapters.len(),
                "usages": gpu_usages,
                "temps": gpu_temps
            },
            "network": match &net {
                Some((name, rx, tx)) => serde_json::json!({
                    "iface": name,
                    "rx_bps": rx,
                    "tx_bps": tx
                }),
                None => serde_json::Value::Null
            }
        })
    }
}

#[cfg(test)]
#[path = "../../test/daemon/sysinfo/net_telemetry_tests.rs"]
mod net_telemetry_tests;
