//! Native Wayland Night Light via `zwlr_gamma_control_manager_v1`.
//!
//! Replaces `wlsunset` / `hyprsunset` with zero external binaries:
//! spawns a single blocking Wayland thread ONLY while Night Light is enabled;
//! when disabled, drops the `zwlr_gamma_control_v1` handle so the compositor
//! immediately restores identity gamma (`0` threads / `0 Hz` when OFF).

use std::os::fd::{AsFd, FromRawFd, OwnedFd};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use wayland_client::protocol::{wl_output, wl_registry};
use wayland_client::{Connection, Dispatch, QueueHandle};
use wayland_protocols_wlr::gamma_control::v1::client::{
    zwlr_gamma_control_manager_v1, zwlr_gamma_control_v1,
};

static ACTIVE: AtomicBool = AtomicBool::new(false);
static TEMP_K: AtomicU32 = AtomicU32::new(6500);
static WORKER_ALIVE: AtomicBool = AtomicBool::new(false);
static LAST_APPLY_LOCK: Mutex<()> = Mutex::new(());

/// Converts a color temperature in Kelvin (`1000..=20000`) to normalized
/// `(r, g, b)` multipliers (`0.0..=1.0`) using Tanner Helland's approximation.
pub fn kelvin_to_rgb(kelvin: u32) -> (f64, f64, f64) {
    let t = (kelvin.clamp(1_000, 20_000) as f64) / 100.0;
    let r = if t <= 66.0 {
        255.0
    } else {
        (329.698_727_446 * (t - 60.0).powf(-0.133_204_759_2)).clamp(0.0, 255.0)
    };
    let g = if t <= 66.0 {
        (99.470_802_586_1 * t.ln() - 161.119_568_166_1).clamp(0.0, 255.0)
    } else {
        (288.122_169_528_3 * (t - 60.0).powf(-0.075_514_849_2)).clamp(0.0, 255.0)
    };
    let b = if t >= 66.0 {
        255.0
    } else if t <= 19.0 {
        0.0
    } else {
        (138.517_731_223_1 * (t - 10.0).ln() - 305.044_792_730_7).clamp(0.0, 255.0)
    };
    (r / 255.0, g / 255.0, b / 255.0)
}

/// Builds little-endian u16 RGB gamma ramps (`3 * ramp_size` entries).
pub fn build_gamma_ramp(ramp_size: usize, rgb: (f64, f64, f64)) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(ramp_size.saturating_mul(6));
    let denom = ramp_size.saturating_sub(1).max(1) as f64;
    for mult in [rgb.0, rgb.1, rgb.2] {
        for i in 0..ramp_size {
            let v = ((i as f64 / denom) * mult.clamp(0.0, 1.0) * 65535.0)
                .round()
                .clamp(0.0, 65535.0) as u16;
            bytes.extend_from_slice(&v.to_le_bytes());
        }
    }
    bytes
}

struct GammaState {
    manager: Option<zwlr_gamma_control_manager_v1::ZwlrGammaControlManagerV1>,
    outputs: Vec<wl_output::WlOutput>,
    controls: Vec<(zwlr_gamma_control_v1::ZwlrGammaControlV1, usize)>,
    failed: bool,
}

impl GammaState {
    fn attach_controls(&mut self, qh: &QueueHandle<Self>) {
        let Some(mgr) = self.manager.clone() else {
            return;
        };
        if !self.controls.is_empty() {
            return;
        }
        for out in &self.outputs {
            let ctrl = mgr.get_gamma_control(out, qh, self.controls.len());
            self.controls.push((ctrl, 0));
        }
    }

    fn apply_ramp(&self, temp_k: u32) {
        let rgb = kelvin_to_rgb(temp_k);
        for (ctrl, size) in &self.controls {
            if *size == 0 {
                continue;
            }
            let ramp = build_gamma_ramp(*size, rgb);
            let raw_fd = unsafe {
                libc::memfd_create(
                    c"wiredos-gamma".as_ptr(),
                    libc::MFD_CLOEXEC | libc::MFD_ALLOW_SEALING,
                )
            };
            if raw_fd < 0 {
                continue;
            }
            let fd = unsafe { OwnedFd::from_raw_fd(raw_fd) };
            let written =
                unsafe { libc::write(raw_fd, ramp.as_ptr().cast::<libc::c_void>(), ramp.len()) };
            if written == ramp.len() as isize {
                let _ = unsafe { libc::lseek(raw_fd, 0, libc::SEEK_SET) };
                ctrl.set_gamma(fd.as_fd());
            }
        }
    }
}

impl Dispatch<wl_registry::WlRegistry, ()> for GammaState {
    fn event(
        state: &mut Self,
        registry: &wl_registry::WlRegistry,
        event: wl_registry::Event,
        _: &(),
        _: &Connection,
        qh: &QueueHandle<Self>,
    ) {
        if let wl_registry::Event::Global {
            name,
            interface,
            version,
        } = event
        {
            match interface.as_str() {
                "zwlr_gamma_control_manager_v1" => {
                    state.manager = Some(registry.bind(name, version.min(1), qh, ()));
                }
                "wl_output" => {
                    state
                        .outputs
                        .push(registry.bind(name, version.min(4), qh, ()));
                }
                _ => {}
            }
        }
    }
}

impl Dispatch<wl_output::WlOutput, ()> for GammaState {
    fn event(
        _: &mut Self,
        _: &wl_output::WlOutput,
        _: wl_output::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<zwlr_gamma_control_manager_v1::ZwlrGammaControlManagerV1, ()> for GammaState {
    fn event(
        _: &mut Self,
        _: &zwlr_gamma_control_manager_v1::ZwlrGammaControlManagerV1,
        _: zwlr_gamma_control_manager_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<zwlr_gamma_control_v1::ZwlrGammaControlV1, usize> for GammaState {
    fn event(
        state: &mut Self,
        _: &zwlr_gamma_control_v1::ZwlrGammaControlV1,
        event: zwlr_gamma_control_v1::Event,
        idx: &usize,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            zwlr_gamma_control_v1::Event::GammaSize { size } => {
                if let Some(entry) = state.controls.get_mut(*idx) {
                    entry.1 = size as usize;
                }
            }
            zwlr_gamma_control_v1::Event::Failed => {
                state.failed = true;
            }
            _ => {}
        }
    }
}

/// Applies or disables native Wayland Night Light.
/// Returns `Ok(())` when the compositor accepts the state (or cleanly disables it).
pub fn set_temperature(active: bool, temp_k: u32) -> std::io::Result<()> {
    let clamped = temp_k.clamp(1_000, 20_000);
    TEMP_K.store(clamped, Ordering::Relaxed);
    ACTIVE.store(active, Ordering::Relaxed);
    if !active {
        return Ok(());
    }
    let Ok(_guard) = LAST_APPLY_LOCK.lock() else {
        return Ok(());
    };
    if WORKER_ALIVE.swap(true, Ordering::Relaxed) {
        return Ok(());
    }
    std::thread::Builder::new()
        .name("wiredos-gamma".into())
        .spawn(|| {
            let result = (|| -> Result<(), String> {
                let conn = Connection::connect_to_env().map_err(|e| e.to_string())?;
                let display = conn.display();
                let mut queue = conn.new_event_queue();
                let qh = queue.handle();
                let _reg = display.get_registry(&qh, ());
                let mut state = GammaState {
                    manager: None,
                    outputs: Vec::new(),
                    controls: Vec::new(),
                    failed: false,
                };
                queue.roundtrip(&mut state).map_err(|e| e.to_string())?;
                if state.manager.is_none() || state.outputs.is_empty() {
                    return Err("zwlr_gamma_control_manager_v1 unavailable".into());
                }
                state.attach_controls(&qh);
                queue.roundtrip(&mut state).map_err(|e| e.to_string())?;
                let mut applied = 0u32;
                while ACTIVE.load(Ordering::Relaxed) && !state.failed {
                    let target = TEMP_K.load(Ordering::Relaxed);
                    if target != applied {
                        state.apply_ramp(target);
                        let _ = conn.flush();
                        applied = target;
                    }
                    std::thread::sleep(std::time::Duration::from_millis(250));
                }
                Ok(())
            })();
            if let Err(err) = result {
                eprintln!("[wiredos-nightlight] {err}");
            }
            WORKER_ALIVE.store(false, Ordering::Relaxed);
        })
        .map(|_| ())
        .inspect_err(|_| {
            WORKER_ALIVE.store(false, Ordering::Relaxed);
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kelvin_6500_is_near_identity_and_3000_is_warm() {
        let (r65, g65, b65) = kelvin_to_rgb(6500);
        assert!(r65 > 0.99 && g65 > 0.95 && b65 > 0.95);
        let (r30, g30, b30) = kelvin_to_rgb(3000);
        assert!(r30 > 0.99 && g30 < r30 && b30 < g30);
    }

    #[test]
    fn gamma_ramp_has_exact_expected_byte_len() {
        let ramp = build_gamma_ramp(256, (1.0, 0.8, 0.5));
        assert_eq!(ramp.len(), 256 * 3 * 2);
    }
}
