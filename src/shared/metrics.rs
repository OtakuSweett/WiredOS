use std::collections::HashMap;

pub const MAX_HISTORY_POINTS: usize = 50;
pub const DEFAULT_UPDATE_INTERVAL_MS: u64 = 2000;
pub const MIN_UPDATE_INTERVAL_MS: u64 = 100;
/// B4.1: decaimiento del pico de red por evento (a 2 s/evento ≈ medio en 14 s).
pub const NET_PEAK_DECAY: f64 = 0.95;

/// B4.1: tasa de red legible: `999 B/s`, `1.5 KB/s`, `5.0 MB/s`, `1.20 GB/s`.
pub fn format_net_rate(bps: u64) -> String {
    const KIB: f64 = 1024.0;
    const MIB: f64 = KIB * 1024.0;
    const GIB: f64 = MIB * 1024.0;
    let v = bps as f64;
    if v < KIB {
        format!("{bps} B/s")
    } else if v < MIB {
        format!("{:.1} KB/s", v / KIB)
    } else if v < GIB {
        format!("{:.1} MB/s", v / MIB)
    } else {
        format!("{:.2} GB/s", v / GIB)
    }
}

/// B4.1: relleno 0..1 de la barra NET, auto-escalado al pico con decaimiento.
pub fn net_bar_fill(rx_bps: u64, tx_bps: u64, peak_bps: f64) -> f64 {
    if peak_bps <= 0.0 {
        return 0.0;
    }
    let current = rx_bps.max(tx_bps) as f64;
    (current / peak_bps).clamp(0.0, 1.0)
}

pub fn clamp_chart_zoom(zoom: f64) -> f64 {
    zoom.clamp(0.2, 3.0)
}

pub fn zoomed_max_points(chart_zoom: f64) -> usize {
    let z = clamp_chart_zoom(chart_zoom);
    ((50.0 / z).floor() as usize).max(10)
}

pub fn step_update_interval_ms(current_ms: u64, delta_ms: i64) -> u64 {
    (current_ms as i64 + delta_ms).max(MIN_UPDATE_INTERVAL_MS as i64) as u64
}

pub fn validate_disks<S: AsRef<str>>(configured: &[S]) -> Vec<String> {
    let mut valid: Vec<String> = configured
        .iter()
        .map(|s| s.as_ref().trim())
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .collect();
    if valid.is_empty() {
        valid.push("/".to_string());
    }
    valid
}

#[derive(Debug, Clone)]
pub struct SystemResourcesState {
    pub cpu_usage: f64,
    pub cpu_model: String,
    pub cpu_temp: i32,
    pub ram_usage: f64,
    pub ram_total: f64,
    pub ram_used: f64,
    pub ram_available: f64,
    pub gpu_usages: Vec<f64>,
    pub gpu_vendors: Vec<String>,
    pub gpu_names: Vec<String>,
    pub gpu_count: usize,
    pub gpu_detected: bool,
    pub gpu_temps: Vec<i32>,
    pub disk_usage: HashMap<String, f64>,
    pub disk_types: HashMap<String, String>,
    pub valid_disks: Vec<String>,
    pub cpu_history: Vec<f64>,
    pub ram_history: Vec<f64>,
    pub gpu_histories: Vec<Vec<f64>>,
    pub cpu_temp_history: Vec<i32>,
    pub gpu_temp_histories: Vec<Vec<i32>>,
    pub max_history_points: usize,
    pub total_data_points: usize,
    pub update_interval_ms: u64,
    /// B4.1: interfaz de red más activa reportada por el demonio.
    pub net_iface: String,
    /// B4.1: tasa RX actual en bytes/segundo.
    pub net_rx_bps: u64,
    /// B4.1: tasa TX actual en bytes/segundo.
    pub net_tx_bps: u64,
    /// B4.1: pico reciente de max(rx, tx) con decaimiento, escala la barra NET.
    pub net_peak_bps: f64,
}

impl Default for SystemResourcesState {
    fn default() -> Self {
        Self {
            cpu_usage: 0.0,
            cpu_model: String::new(),
            cpu_temp: -1,
            ram_usage: 0.0,
            ram_total: 0.0,
            ram_used: 0.0,
            ram_available: 0.0,
            gpu_usages: Vec::new(),
            gpu_vendors: Vec::new(),
            gpu_names: Vec::new(),
            gpu_count: 0,
            gpu_detected: false,
            gpu_temps: Vec::new(),
            disk_usage: HashMap::new(),
            disk_types: HashMap::new(),
            valid_disks: vec!["/".to_string()],
            cpu_history: Vec::new(),
            ram_history: Vec::new(),
            gpu_histories: Vec::new(),
            cpu_temp_history: Vec::new(),
            gpu_temp_histories: Vec::new(),
            max_history_points: MAX_HISTORY_POINTS,
            total_data_points: 0,
            update_interval_ms: DEFAULT_UPDATE_INTERVAL_MS,
            net_iface: String::new(),
            net_rx_bps: 0,
            net_tx_bps: 0,
            net_peak_bps: 0.0,
        }
    }
}

fn push_bounded<T>(vec: &mut Vec<T>, val: T, max_len: usize) {
    vec.push(val);
    if vec.len() > max_len {
        let excess = vec.len() - max_len;
        vec.drain(0..excess);
    }
}

impl SystemResourcesState {
    pub fn gpu_usage(&self) -> f64 {
        self.gpu_usages.first().copied().unwrap_or(0.0)
    }

    pub fn gpu_vendor(&self) -> &str {
        self.gpu_vendors
            .first()
            .map(String::as_str)
            .unwrap_or("unknown")
    }

    pub fn gpu_temp(&self) -> i32 {
        self.gpu_temps.first().copied().unwrap_or(-1)
    }

    pub fn configure_payload(&self, enabled: bool) -> serde_json::Value {
        serde_json::json!({
            "enabled": enabled,
            "interval_ms": self.update_interval_ms.max(MIN_UPDATE_INTERVAL_MS),
            "disks": if self.valid_disks.is_empty() {
                vec!["/".to_string()]
            } else {
                self.valid_disks.clone()
            },
        })
    }

    pub fn handle_event(
        &mut self,
        service: &str,
        data: &serde_json::Value,
        monitoring_active: bool,
    ) -> bool {
        if service != "systemmonitor" && service != "systemmonitor.static" {
            return false;
        }
        if service == "systemmonitor" && !monitoring_active {
            return false;
        }
        if service == "systemmonitor.static" {
            if let Some(model) = data.get("cpu_model").and_then(serde_json::Value::as_str)
                && !model.is_empty()
            {
                self.cpu_model = model.to_owned();
            }
            self.gpu_names = data
                .get("gpu_names")
                .and_then(serde_json::Value::as_array)
                .map(|arr| {
                    arr.iter()
                        .filter_map(|v| v.as_str().map(|s| s.trim().to_owned()))
                        .collect()
                })
                .unwrap_or_default();
            self.gpu_vendors = data
                .get("gpu_vendors")
                .and_then(serde_json::Value::as_array)
                .map(|arr| {
                    arr.iter()
                        .filter_map(|v| v.as_str().map(str::to_owned))
                        .collect()
                })
                .unwrap_or_default();
            self.gpu_count = data
                .get("gpu_count")
                .and_then(serde_json::Value::as_u64)
                .unwrap_or(0) as usize;
            self.gpu_detected = self.gpu_count > 0;
            self.disk_types = data
                .get("disk_types")
                .and_then(serde_json::Value::as_object)
                .map(|obj| {
                    obj.iter()
                        .filter_map(|(k, v)| v.as_str().map(|s| (k.clone(), s.to_owned())))
                        .collect()
                })
                .unwrap_or_default();
            return true;
        }

        if let Some(cpu) = data.get("cpu") {
            if let Some(usage) = cpu.get("usage").and_then(serde_json::Value::as_f64) {
                self.cpu_usage = usage;
            }
            if let Some(temp) = cpu.get("temp").and_then(serde_json::Value::as_i64) {
                self.cpu_temp = temp as i32;
            }
        }
        if let Some(ram) = data.get("ram") {
            if let Some(usage) = ram.get("usage").and_then(serde_json::Value::as_f64) {
                self.ram_usage = usage;
            }
            if let Some(total) = ram.get("total").and_then(serde_json::Value::as_f64) {
                self.ram_total = total;
            }
            if let Some(used) = ram.get("used").and_then(serde_json::Value::as_f64) {
                self.ram_used = used;
            }
            if let Some(avail) = ram.get("available").and_then(serde_json::Value::as_f64) {
                self.ram_available = avail;
            }
        }
        if let Some(disk_usage) = data
            .get("disk")
            .and_then(|d| d.get("usage"))
            .and_then(serde_json::Value::as_object)
        {
            self.disk_usage = disk_usage
                .iter()
                .filter_map(|(k, v)| v.as_f64().map(|pct| (k.clone(), pct)))
                .collect();
        }
        if let Some(gpu) = data.get("gpu") {
            if let Some(usages) = gpu.get("usages").and_then(serde_json::Value::as_array) {
                self.gpu_usages = usages.iter().map(|v| v.as_f64().unwrap_or(0.0)).collect();
            }
            if let Some(temps) = gpu.get("temps").and_then(serde_json::Value::as_array) {
                self.gpu_temps = temps
                    .iter()
                    .map(|v| v.as_i64().unwrap_or(-1) as i32)
                    .collect();
            }
        }
        // B4.1: telemetría de red RX/TX (payload `network` del sistema monitor).
        if let Some(net) = data.get("network").filter(|v| !v.is_null()) {
            if let Some(iface) = net.get("iface").and_then(serde_json::Value::as_str) {
                self.net_iface = iface.to_owned();
            }
            if let Some(rx) = net.get("rx_bps").and_then(serde_json::Value::as_u64) {
                self.net_rx_bps = rx;
            }
            if let Some(tx) = net.get("tx_bps").and_then(serde_json::Value::as_u64) {
                self.net_tx_bps = tx;
            }
            let current = self.net_rx_bps.max(self.net_tx_bps) as f64;
            self.net_peak_bps = current.max(self.net_peak_bps * NET_PEAK_DECAY);
        }
        self.update_history();
        true
    }

    fn update_history(&mut self) {
        self.total_data_points += 1;
        let max_pts = self.max_history_points.max(1);
        push_bounded(&mut self.cpu_history, self.cpu_usage / 100.0, max_pts);
        push_bounded(&mut self.cpu_temp_history, self.cpu_temp, max_pts);
        push_bounded(&mut self.ram_history, self.ram_usage / 100.0, max_pts);

        if self.gpu_detected && self.gpu_count > 0 {
            while self.gpu_histories.len() < self.gpu_count {
                self.gpu_histories.push(Vec::new());
            }
            while self.gpu_temp_histories.len() < self.gpu_count {
                self.gpu_temp_histories.push(Vec::new());
            }
            for i in 0..self.gpu_count {
                let usage = self.gpu_usages.get(i).copied().unwrap_or(0.0).max(0.0);
                let temp = self.gpu_temps.get(i).copied().unwrap_or(-1);
                push_bounded(&mut self.gpu_histories[i], usage / 100.0, max_pts);
                push_bounded(&mut self.gpu_temp_histories[i], temp, max_pts);
            }
        }
    }
}

#[cfg(test)]
#[path = "../../test/metrics/tests.rs"]
mod tests;
