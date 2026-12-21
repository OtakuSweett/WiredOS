//! header subset + the inline components (`SectionButton` 53-95,
//! `ActionButton` 97-148, `ToggleRow` 151-227, `NumberInputRow` 230-298,
//! `TextInputRow` 301-360, `SelectorRow` 363-445, `ScreenListRow` 448-529).
//!
//!
//! - `currentSection` (`""` menu | `bar` | `frame` | `notch` | `workspaces` |
//!   `overview` | `dock` | `lockscreen` | `desktop` | `system`) drives the
//!   titlebar title, the back action and which section column is visible;
//! - every edit calls `GlobalStates.markShellChanged()` (snapshot on the
//!   first edit through `GlobalStatesCoordinator`) then writes
//!   `config/<module>.json` through `WiredConfig::set_qml_module_value`;
//! - dirty state lives in `GlobalStates.shellHasChanges`; the titlebar
//!   discard/apply actions run `discard_shell_changes_at` /
//!   `apply_shell_changes_at` over `SHELL_SECTIONS`;
//! - the color picker is a persistent overlay covering the whole panel
//!   (titlebar included) used by the desktop text color row; a selection
//!
//! Documented deviations (GTK4/cairo cannot reproduce 1:1):
//! - picker/content slide+fade (`±30px`, `animDuration/2` `OutQuart`, lines
//!   540-560 + 1885-1905) → instant show/hide (same convention as
//!   `CompositorPanel`);
//! - `IntValidator` filters per keystroke; the GTK entries clamp on commit
//!   (same convention as `CompositorPanel`);
//! - `localeCompare`-free ordering; `toFixed(2)` uses Rust's `{:.2}`
//!   formatting (ties round differently on exact halves — unreachable here);
//! - entry font styling is process-init CSS (`.tp-input`) like every other
//!   panel input, while Labels re-read `Config.theme.font`/`fontSize` on
//!   every rebuild;
//! - visibility-bound rows (`frame.containBar`, `notch.noMediaDisplay`,
//!   re-evaluate the same way.

use crate::components::{StyledRect, StyledSlider, StyledSliderConfig, StyledSliderSnapMode};
use crate::shell::icons;
use crate::surfaces::network::wifi::{ActionButton, ToggleSwitch};
use crate::surfaces::theme_common;
use crate::surfaces::theme_edit::{color_button, color_picker::ColorPickerView};
use gtk4::gdk;
use gtk4::prelude::*;
use gtk4::{Box, DrawingArea, Entry, FlowBox, Label, Orientation, ScrolledWindow};
use serde_json::Value;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

mod config;
mod helpers;
mod model;
mod panel;
mod picker;
mod rows;
mod sections_layout;
mod sections_shell;
mod sections_system;
mod selector;

use config::*;
use helpers::*;
use model::*;
use panel::{rebuild, section_button};
use picker::*;
use rows::*;
use sections_layout::*;
use sections_shell::*;
use sections_system::*;
use selector::*;

pub use panel::build_shell_panel;

#[cfg(test)]
#[path = "../../../test/surfaces/shell_panel/tests.rs"]
mod tests;
