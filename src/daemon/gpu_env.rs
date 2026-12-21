//! Detección GPU vía sysfs y matriz de variables de entorno Mesa/NVIDIA.
//!
//! Espejo nativo del `wiredos-boot` bash (eliminado): mismos paths sysfs
//! (`/sys/bus/pci/drivers/{i915,xe,amdgpu,radeon,nvidia}`), mismas variables,
//! cero herramientas externas. La lógica de decisión es pura (`plan`) y se
//! prueba sin tocar el entorno del proceso; `apply` sólo materializa.

use std::path::Path;

/// Presencia de cada familia GPU según los directorios de driver sysfs.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Gpus {
    pub intel: bool,
    pub amd: bool,
    pub nvidia: bool,
}

impl Gpus {
    /// Detección en el sysfs real.
    pub fn detect() -> Self {
        Self::detect_at(Path::new("/sys"))
    }

    /// Detección con raíz inyectable (tests).
    pub fn detect_at(sys: &Path) -> Self {
        let driver = |name: &str| sys.join("bus/pci/drivers").join(name).exists();
        Self {
            intel: driver("i915") || driver("xe"),
            amd: driver("amdgpu") || driver("radeon"),
            nvidia: driver("nvidia"),
        }
    }
}

const MESA_EGL_JSON: &str = "/usr/share/glvnd/egl_vendor.d/50_mesa.json";

/// Variable que fija el catálogo EGL de Mesa (sólo existe con mesa instalado).
pub fn mesa_egl_json_present() -> bool {
    Path::new(MESA_EGL_JSON).exists()
}

/// Plan de entorno como pares `(variable, valor)`; `None` = unset explícito.
///
/// Matriz espejo del bash:
/// - Intel (solo o híbrida con NVIDIA) → VA-API iHD + Mesa iris.
/// - AMD (solo o híbrida con NVIDIA) → VA-API radeonsi + Mesa radeonsi.
/// - NVIDIA dedicado puro → nvidia-drm/GBM + GLX nvidia, sin overrides Mesa.
fn set(name: &'static str, value: &'static str) -> (&'static str, Option<&'static str>) {
    (name, Some(value))
}

fn unset(name: &'static str) -> (&'static str, Option<&'static str>) {
    (name, None)
}

/// Plan completo: GPU + cachés de shaders/Mesa + tunables glibc malloc.
///
/// migración a GTK4/Rust (ningún binario de WiredOS las lee).
pub fn plan(gpus: Gpus, mesa_json: bool) -> Vec<(&'static str, Option<&'static str>)> {
    let mut v: Vec<(&'static str, Option<&'static str>)> = Vec::with_capacity(8);
    let mut push = |e: (&'static str, Option<&'static str>)| v.push(e);

    let intel_only = gpus.intel && !gpus.nvidia;
    let amd_only = gpus.amd && !gpus.nvidia;
    let nvidia_only = gpus.nvidia && !gpus.intel && !gpus.amd;
    let hybrid_intel = gpus.intel && gpus.nvidia;
    let hybrid_amd = gpus.amd && gpus.nvidia;

    if intel_only || hybrid_intel {
        push(set("LIBVA_DRIVER_NAME", "iHD"));
        push(set("MESA_LOADER_DRIVER_OVERRIDE", "iris"));
        if mesa_json {
            push(set(
                "__EGL_VENDOR_LIBRARY_FILENAMES",
                "/usr/share/glvnd/egl_vendor.d/50_mesa.json",
            ));
        }
    } else if amd_only || hybrid_amd {
        push(set("LIBVA_DRIVER_NAME", "radeonsi"));
        push(set("MESA_LOADER_DRIVER_OVERRIDE", "radeonsi"));
        if mesa_json {
            push(set(
                "__EGL_VENDOR_LIBRARY_FILENAMES",
                "/usr/share/glvnd/egl_vendor.d/50_mesa.json",
            ));
        }
    } else if nvidia_only {
        push(set("LIBVA_DRIVER_NAME", "nvidia"));
        push(set("GBM_BACKEND", "nvidia-drm"));
        push(set("__GLX_VENDOR_LIBRARY_NAME", "nvidia"));
        push(unset("__EGL_VENDOR_LIBRARY_FILENAMES"));
        push(unset("MESA_LOADER_DRIVER_OVERRIDE"));
    }

    push(set("MESA_DISK_CACHE_SINGLE_FILE", "1"));
    push(set("__GL_SHADER_DISK_CACHE", "1"));
    push(set(
        "MALLOC_CONF",
        "background_thread:false,dirty_decay_ms:0,muzzy_decay_ms:0,thp:never,retain:false",
    ));
    push(set("MALLOC_TRIM_THRESHOLD_", "65536"));
    push(set("MALLOC_MMAP_THRESHOLD_", "65536"));
    v
}

/// Materializa el plan en el entorno del proceso (antes de any spawn: los
/// hijos heredan). `unsafe` por edition 2024 (`set_var`/`remove_var`).
pub fn apply(entries: &[(&'static str, Option<&'static str>)]) {
    for (name, value) in entries {
        // SAFETY: ejecución single-thread aquí (supervisor arranca antes de
        // spawning hijos); ningún otro hilo toca el entorno concurrentemente.
        unsafe {
            match value {
                Some(v) => std::env::set_var(name, v),
                None => std::env::remove_var(name),
            }
        }
    }
}

/// Atajo de un paso: detecta, planea y aplica.
pub fn apply_detected() {
    apply(&plan(Gpus::detect(), mesa_egl_json_present()));
}
