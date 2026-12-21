//! (settings section 5, 2057 lines) + the `ui/config/KeybindActions.js`
//! catalog subset the panel UI consumes (`getActionOptions`, `getActionFields`,
//! `defaultArgs`, `describeAction`, `ensureAction`, `actionFromLegacy`,
//! (`keybindsPath` = `$XDG_CONFIG_HOME/wiredos/binds.json` (:39), atomic
//! writes, default bootstrap when missing, `repairKeybinds` (:1232-1365)).
//!
//! Data ground truth: the whole JSON document is kept in memory and written
//! back verbatim (unknown keys preserved, ≡ `FileView`/`JsonAdapter`); the
//! panel mutates `wiredos` / `custom` and re-saves (≡ adapter mutation →
//! `onAdapterUpdated` → `writeAdapter`).
//!
//! External commands: `hyprctl keyword unbind …` on delete (≡
//! action re-reads the file (≡ `Config.keybindsLoader.reload()`).
//!
//! Known cross-pair observation (NOT fixed here): the daemon applies keybinds
//! from `keybinds::keybinds_config_path()` = `~/.config/wiredos/config/
//! panel) is `~/.config/wiredos/binds.json` — daemon-side path belongs to the
//! CompositorKeybinds/daemon pair.
//!
//! temáticos (catálogo / persistencia / formato / panel / lista / edición).
//! El comportamiento es 1:1 y la API externa sigue siendo
//! `build_binds_panel` (único consumidor: `settings.rs`).

use crate::components::StyledRect;
use crate::shell::icons;
use crate::surfaces::network::wifi::{ActionButton, add_motion_hover};
use crate::theme::{ThemePalette, parse_hex_rgb, styling_radius};
use gtk4::gdk;
use gtk4::glib;
use gtk4::pango;
use gtk4::prelude::*;
use gtk4::{
    Box, DrawingArea, Entry, EventControllerFocus, GestureClick, Label, Orientation, Overlay,
    Popover, ScrolledWindow,
};
use serde_json::{Map, Value, json};
use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

mod catalog;
mod catalog_ops;
mod defaults;
mod edit;
mod edit_controls;
mod edit_view;
mod format;
mod list;
mod panel;
mod persist;
#[cfg(test)]
#[path = "../../../test/surfaces/binds_panel/tests.rs"]
mod tests;
use catalog::*;
use catalog_ops::*;
use defaults::*;
use edit::*;
use edit_controls::*;
use edit_view::*;
use format::*;
use list::*;
use panel::*;
use persist::*;

pub use panel::build_binds_panel;
