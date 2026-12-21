//! Data plane: every `ModsService.*` call maps to a daemon JSON-RPC
//! `mods.*` method via `crate::shell::backend::async_call` (≡ `BackendService.call`),
//! served by the native `crate::daemon::mods::ModsManager` (daemon_main.rs:3291-3469).
//!
//! absent from the daemon payload (`valid`, `compatible`, `untested`,
//! `dependencyState`, `affectedFiles`, `commands`, `conflicts`, `order`,
//! `homepage`, `revision`, `authorUrl`, `error`, `compatibilityError`,
//! `untestedMessage`, `unknownFields`, `hasSettings`) read as `undefined` →
//! daemon.
//!
//! temáticos (i18n / fields / helpers / action_button / meta_row / state /
//! service / settings_io / titlebar / banner / cards / sort_row / list /
//! details / setting_row / footer / confirm / panel). El comportamiento es
//! 1:1 y la API externa sigue siendo `build_mods_panel` (único consumidor:
//! `settings.rs`).

use crate::components::StyledRect;
use crate::shell::icons;
use crate::surfaces::network::wifi::add_motion_hover;
use crate::theme::{ThemePalette, parse_hex_rgb, styling_radius};
use gtk4::gdk;
use gtk4::glib;
use gtk4::pango;
use gtk4::prelude::*;
use gtk4::{
    Box, DrawingArea, Entry, EventControllerFocus, EventControllerKey, GestureClick, GestureDrag,
    Label, Orientation, Overlay, ScrolledWindow,
};
use serde_json::Value;
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

mod action_button;
mod banner;
mod cards;
mod confirm;
mod details;
mod fields;
mod footer;
mod helpers;
mod i18n;
mod list;
mod meta_row;
mod panel;
mod service;
mod setting_row;
mod settings_io;
mod sort_row;
mod state;
#[cfg(test)]
#[path = "../../../test/surfaces/mods_panel/tests.rs"]
mod tests;
mod titlebar;

use action_button::*;
use banner::*;
use cards::*;
use confirm::*;
use details::*;
use fields::*;
use footer::*;
use helpers::*;
use i18n::*;
use list::*;
use meta_row::*;
use panel::*;
use service::*;
use setting_row::*;
use settings_io::*;
use sort_row::*;
use state::*;
use titlebar::*;

pub use panel::build_mods_panel;
