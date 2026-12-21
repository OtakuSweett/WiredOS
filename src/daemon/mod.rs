//! preámbulo, `ClientContext`, el CLI de wallpapers, el manejador de
//! apagado, `main()`, el bucle IPC (`handle_client`) y el supervisor de
//! shell; aquí viven los clústeres de info de sistema, utilidades,
//! modos/estados globales, portapapeles, capturas y Lens.

mod clipboard;
mod firewall;
pub mod ipc;
mod lens;
mod modes;
pub mod nightlight;
mod screenshot;
mod sysinfo;
mod utils;

// Ficheros de servicios del daemon recluidos desde la raíz de `src/`
pub mod apps;
pub mod barcode;
pub mod bluetooth;
pub mod compositor_toml;
pub mod easyeffects;
pub mod emoji;
pub mod gpu_env;
pub mod hardware;
pub mod idle;
pub mod keybinds;
pub mod keystore;
pub mod mods;
pub mod notes;
pub mod ocr;
pub mod recorder;
pub mod special;
pub mod vault;
pub mod virtual_keyboard;
pub mod window_ops;

pub use clipboard::*;
pub use firewall::*;
pub use lens::*;
pub use modes::*;
pub use screenshot::*;
pub use sysinfo::*;
pub use utils::*;
