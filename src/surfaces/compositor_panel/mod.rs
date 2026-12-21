//! used by the panel + the inline components (`SectionButton` 23-65,
//! `ToggleRow` 101-174, `NumberInputRow` 177-246, `DecimalInputRow` 249-321,
//! `BorderGradientRow` 324-449, `CompositorTabButton` 452-513).
//!
//! - `currentSection` (`""`, `"general"`, `"colors"`, `"shadows"`, `"blur"`)
//!   drives the titlebar title, whether the back action appears, and which
//!   is ever shown, so a rebuild per navigation is equivalent);
//! - the tab row (`axctl` | `coming soon`, 140×36) is visible only on the
//!   root page; the placeholder page (300h, clock 64px) replaces the
//!   compositor page on tab 1;
//! - dirty state lives in `GlobalStates.compositorHasChanges` (snapshot on
//!   immediately and fires the live apply (`compositor.apply` daemon RPC =
//!   Hyprland eval + axctl TOML regen, GameMode-aware — the Rust counterpart
//! - the color picker is a persistent overlay covering the whole panel
//!   (titlebar included); a selection runs the captured callback and keeps
//!
//! Documented deviations (GTK4/cairo cannot reproduce 1:1):
//! - picker/content slide+fade (`±30px`, `animDuration/2` `OutQuart`, lines
//!   524-544 + 1173-1193) → instant show/hide (same convention as
//!   `ThemePanel`);
//! - `CompositorTabButton.enableShadow` (BgShadow) pending the global shadow
//!   parity pass;
//!   focus loss); validators clamp on commit instead of per keystroke;
//! - `Flow` → `FlowBox` (same wrapping, 8px spacing on both axes);
//! - entry font styling is process-init CSS (`.tp-input`) like every other
//!   panel input, while Labels re-read `Config.theme.font`/`fontSize` on
//!   every rebuild.

use crate::components::{
    StyledRect, StyledToolTip, StyledToolTipConfig, draw_phosphor_icon, tint_pixbuf_with_color,
};
use crate::shell::icons;
use crate::surfaces::network::wifi::{ActionButton, ToggleSwitch};
use crate::surfaces::theme_common;
use crate::surfaces::theme_edit::color_picker::ColorPickerView;
use gtk4::gdk;
use gtk4::gdk_pixbuf::Pixbuf;
use gtk4::prelude::*;
use gtk4::{Box, DrawingArea, Entry, FlowBox, Image, Label, Orientation, ScrolledWindow};
use serde_json::{Value, json};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

mod config;
mod gradient;
mod helpers;
mod menu;
mod model;
mod navigation;
mod panel;
mod picker;
mod placeholder;
mod rows;
mod sections;
mod tabs;

#[cfg(test)]
#[path = "../../../test/surfaces/compositor_panel/tests.rs"]
mod tests;
use config::*;
use gradient::*;
use helpers::*;
use menu::*;
use model::*;
use navigation::*;
use picker::*;
use placeholder::*;
use rows::*;
use sections::*;
use tabs::*;

pub use panel::build_compositor_panel;
