//! Tests unitarios del supervisor nativo (sin efectos sobre el proceso real).

use std::path::Path;

// ---- gpu.rs: matriz de entorno pura ----

#[test]
fn intel_only_plan() {
    let g = super::gpu::Gpus {
        intel: true,
        amd: false,
        nvidia: false,
    };
    let p = super::gpu::plan(g, true);
    assert!(p.contains(&("LIBVA_DRIVER_NAME", Some("iHD"))));
    assert!(p.contains(&("MESA_LOADER_DRIVER_OVERRIDE", Some("iris"))));
    assert!(p.contains(&(
        "__EGL_VENDOR_LIBRARY_FILENAMES",
        Some("/usr/share/glvnd/egl_vendor.d/50_mesa.json")
    )));
    assert!(p.contains(&("MESA_DISK_CACHE_SINGLE_FILE", Some("1"))));
    assert!(p.contains(&("__GL_SHADER_DISK_CACHE", Some("1"))));
    assert!(p.contains(&("MALLOC_TRIM_THRESHOLD_", Some("65536"))));
}

#[test]
fn intel_only_without_mesa_json_skips_egl() {
    let g = super::gpu::Gpus {
        intel: true,
        amd: false,
        nvidia: false,
    };
    let p = super::gpu::plan(g, false);
    assert!(
        !p.iter()
            .any(|(k, _)| *k == "__EGL_VENDOR_LIBRARY_FILENAMES")
    );
}

#[test]
fn amd_only_plan() {
    let g = super::gpu::Gpus {
        intel: false,
        amd: true,
        nvidia: false,
    };
    let p = super::gpu::plan(g, true);
    assert!(p.contains(&("LIBVA_DRIVER_NAME", Some("radeonsi"))));
    assert!(p.contains(&("MESA_LOADER_DRIVER_OVERRIDE", Some("radeonsi"))));
}

#[test]
fn nvidia_only_unsets_mesa_overrides() {
    let g = super::gpu::Gpus {
        intel: false,
        amd: false,
        nvidia: true,
    };
    let p = super::gpu::plan(g, true);
    assert!(p.contains(&("LIBVA_DRIVER_NAME", Some("nvidia"))));
    assert!(p.contains(&("GBM_BACKEND", Some("nvidia-drm"))));
    assert!(p.contains(&("__GLX_VENDOR_LIBRARY_NAME", Some("nvidia"))));
    assert!(p.contains(&("__EGL_VENDOR_LIBRARY_FILENAMES", None)));
    assert!(p.contains(&("MESA_LOADER_DRIVER_OVERRIDE", None)));
    // Sin overrides Mesa en NVIDIA puro.
    assert!(!p.contains(&("MESA_LOADER_DRIVER_OVERRIDE", Some("iris"))));
}

#[test]
fn hybrid_intel_nvidia_offloads_to_iris() {
    let g = super::gpu::Gpus {
        intel: true,
        amd: false,
        nvidia: true,
    };
    let p = super::gpu::plan(g, true);
    assert!(p.contains(&("LIBVA_DRIVER_NAME", Some("iHD"))));
    assert!(p.contains(&("MESA_LOADER_DRIVER_OVERRIDE", Some("iris"))));
    assert!(!p.contains(&("GBM_BACKEND", Some("nvidia-drm"))));
}

#[test]
fn hybrid_amd_nvidia_offloads_to_radeonsi() {
    let g = super::gpu::Gpus {
        intel: false,
        amd: true,
        nvidia: true,
    };
    let p = super::gpu::plan(g, true);
    assert!(p.contains(&("LIBVA_DRIVER_NAME", Some("radeonsi"))));
}

#[test]
fn no_gpu_still_sets_cache_and_malloc() {
    let g = super::gpu::Gpus::default();
    let p = super::gpu::plan(g, false);
    assert!(p.contains(&("MESA_DISK_CACHE_SINGLE_FILE", Some("1"))));
    assert!(p.contains(&(
        "MALLOC_CONF",
        Some("background_thread:false,dirty_decay_ms:0,muzzy_decay_ms:0,thp:never,retain:false")
    )));
    assert!(!p.iter().any(|(k, _)| *k == "LIBVA_DRIVER_NAME"));
}

#[test]
fn detect_at_reads_fake_sysfs() {
    let root = std::env::temp_dir().join("wiredos-boot-gpu-test");
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(root.join("bus/pci/drivers/nvidia")).unwrap();
    std::fs::create_dir_all(root.join("bus/pci/drivers/i915")).unwrap();
    let g = super::gpu::Gpus::detect_at(&root);
    assert!(g.intel && g.nvidia && !g.amd);
    let _ = std::fs::remove_dir_all(&root);
}

// ---- procutil.rs ----

#[test]
fn pid_alive_self() {
    assert!(super::procutil::pid_alive(std::process::id()));
}

#[test]
fn pid_alive_bogus() {
    // 4194304 está muy por encima del pid_max típico.
    assert!(!super::procutil::pid_alive(4_194_304));
}

#[test]
fn pids_by_name_nonexistent_is_empty() {
    assert!(super::procutil::pids_by_name("no-such-proc-xyzzy").is_empty());
}

// ---- session_ready / resolve_bin ----

#[test]
fn session_ready_hyprland_requires_socket2() {
    let dir = std::env::temp_dir().join("wiredos-boot-session-test");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("hypr/sig123")).unwrap();
    std::fs::write(dir.join("wayland-1"), b"").unwrap();
    std::fs::write(dir.join("hypr/sig123/.socket2.sock"), b"").unwrap();

    // Hyprland: wayland + .socket2.sock.
    assert!(super::session_ready_at(&dir, "wayland-1", "sig123", "", ""));
    // Wayland sin socket2 todavía → no listo.
    assert!(!super::session_ready_at(&dir, "wayland-1", "other", "", ""));
    // Falta el socket Wayland.
    assert!(!super::session_ready_at(
        &dir,
        "wayland-9",
        "sig123",
        "",
        ""
    ));
    // Wayland vacío → no listo.
    assert!(!super::session_ready_at(&dir, "", "sig123", "", ""));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn session_ready_sway_and_niri_use_their_own_socket() {
    let dir = std::env::temp_dir().join("wiredos-boot-session-test2");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("wayland-1"), b"").unwrap();
    let sway_sock = dir.join("sway-ipc.sock");
    let niri_sock = dir.join("niri-ipc.sock");
    std::fs::write(&sway_sock, b"").unwrap();
    std::fs::write(&niri_sock, b"").unwrap();
    let sway = sway_sock.to_str().unwrap_or_default();
    let niri = niri_sock.to_str().unwrap_or_default();

    // SwayFX: sin HYPRLAND_INSTANCE_SIGNATURE, confirma con SWAYSOCK.
    assert!(super::session_ready_at(&dir, "wayland-1", "", sway, ""));
    // Niri: confirma con NIRI_SOCKET.
    assert!(super::session_ready_at(&dir, "wayland-1", "", "", niri));
    // Socket IPC inexistente → no listo.
    assert!(!super::session_ready_at(
        &dir,
        "wayland-1",
        "",
        dir.join("gone.sock").to_str().unwrap_or_default(),
        ""
    ));
    // Falta el socket Wayland aunque exista el IPC del compositor.
    assert!(!super::session_ready_at(&dir, "wayland-9", "", sway, ""));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn session_ready_unknown_compositor_needs_only_wayland() {
    let dir = std::env::temp_dir().join("wiredos-boot-session-test3");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("wayland-7"), b"").unwrap();

    // Sin variables de compositor: el socket Wayland basta (evita los 60 s
    // de espera muerta en compositores no Hyprland).
    assert!(super::session_ready_at(&dir, "wayland-7", "", "", ""));
    assert!(!super::session_ready_at(&dir, "wayland-8", "", "", ""));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn resolve_bin_prefers_existing_daemon() {
    let dir = std::env::temp_dir().join("wiredos-boot-bin-test");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join(".local/bin")).unwrap();
    std::fs::write(dir.join(".local/bin/wiredos-daemon"), b"").unwrap();
    assert_eq!(
        super::resolve_bin_at(&dir),
        Path::new(&dir).join(".local/bin/wiredos-daemon")
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn resolve_bin_falls_back_to_legacy_name() {
    let dir = std::env::temp_dir().join("wiredos-boot-bin-test2");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join(".local/bin")).unwrap();
    std::fs::write(dir.join(".local/bin/wiredos"), b"").unwrap();
    assert_eq!(
        super::resolve_bin_at(&dir),
        Path::new(&dir).join(".local/bin/wiredos")
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn timestamp_format() {
    let t = super::timestamp();
    assert_eq!(t.len(), 8, "HH:MM:SS esperado, got {t}");
    assert_eq!(t.matches(':').count(), 2);
}
