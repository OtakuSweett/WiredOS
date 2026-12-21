//! Módulos compartidos por `wiredos-shell` y `wiredos-daemon`: ambos
//! binarios declaran los 14 como `pub mod` a través de este
//! una parte, por eso el paquete permite dead_code global.
#![allow(dead_code)]

pub mod app_launch;
pub mod app_search;
pub mod audio_feedback;
pub mod compositor;
pub mod dbus;
pub mod desktop;
pub mod hypr_ipc;
pub mod metrics;
pub mod network;
pub mod niri_ipc;
pub mod paths;
pub mod power;
pub mod presets;
pub mod rfkill;
pub mod state;
pub mod sway_ipc;
pub mod wayland_screenshot;
pub mod weather;
