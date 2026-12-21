//! header subset + the inline components (`SectionButton` 22-64,
//! `NumberInputRow` 1090-1158, `TextInputRow` 1161-1221, `PrefixRow`
//! 1224-1271, `ToggleRow` 1274-1355).
//!
//!
//! - `currentSection` (`""` menu | `prefixes` | `weather` | `language` |
//!   `performance` | `system` | `idle` | `terminal` | `clipboard`) drives the
//!   titlebar title and the back action;
//! - there is NO dirty/apply/discard state: every edit writes the config
//!   file immediately (`statusText: ""`, actions = back only, lines 84-105);
//! - the only `GlobalStates.markShellChanged()` calls come from the idle
//!   section (lines 726-901) — the flag then surfaces in other panels'
//! - modules outside the `set_qml_module_value` allow-list (`prefix`,
//!   `performance`) go through `read/write_qml_module_object_at`; nested
//!   objects (`system.idle`, `system.clipboard`) merge like the OCR writes;
//! - the clipboard tmpfs toggle also calls the daemon
//!   (`clipboard.setTmpMode`, line 1062) through `backend::async_call`.
//!
//! Documented deviations (GTK4/cairo cannot reproduce 1:1):
//! - checkbox opacity/scale Behaviors (lines 1320-1345) → instant state
//!   (same convention as `BindsPanel`'s checkbox);
//!   (`!text && !activeFocus`); reproduced with an `EventControllerFocus`
//!   that swaps the placeholder text;
//! - `Config.theme.monoFont`/`monoFontSize` entry styling is process-init
//!   CSS (`.sp-mono-input`) like every other panel input;
//!   rendered at `fontSize(0)`.

use crate::components::StyledRect;
use crate::shell::icons;
use crate::surfaces::network::wifi::{ActionButton, add_motion_hover};
use crate::surfaces::theme_common;
use crate::theme::{ThemePalette, parse_hex_rgb, styling_radius};
use gtk4::gdk;
use gtk4::prelude::*;
use gtk4::{
    Box, DrawingArea, Entry, EventControllerFocus, FlowBox, Label, Orientation, ScrolledWindow,
};
use serde_json::{Value, json};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

mod chips;
mod config;
mod helpers;
mod model;
mod panel;
mod pure_helpers;
mod rows;
mod sections_idle;
mod sections_menu;
mod sections_perf_system;
mod sections_terminal_clipboard;
mod sections_weather_lang;

use chips::*;
use config::*;
use helpers::*;
use model::*;
use panel::{rebuild, section_button};
use pure_helpers::*;
use rows::*;
use sections_idle::*;
use sections_menu::*;
use sections_perf_system::*;
use sections_terminal_clipboard::*;
use sections_weather_lang::*;

pub use panel::build_system_panel;

#[cfg(test)]
#[path = "../../../test/surfaces/system_panel/tests.rs"]
mod tests;
