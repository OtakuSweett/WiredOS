//! Paquete del shell: UI orquestada, estado global, i18n, iconos,
//! config unificada, servidor IPC, backend de suscripciones y
//! utilidades de arranque/memoria/captura — recluidas desde la

pub mod animation;
pub mod backend;
pub mod build_ui;
pub mod config;

pub mod event_pipe;
pub mod global_states;
pub mod i18n;
pub mod icons;
pub mod ipc_server;
pub mod memory;
pub mod polkit_agent;
pub mod startup;
pub mod toplevel_capture;
pub mod tray;
pub mod updates;
