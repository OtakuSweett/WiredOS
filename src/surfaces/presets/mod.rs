//! (model / state / view / search / guards / list / styles / navigation /
//! monitors / actions / tests). El comportamiento es 1:1 y la API externa
//! (`PresetsSurface`, `AVAILABLE_CONFIG_FILES`) se preserva íntegra.

use crate::shared::presets::{Preset, PresetService};
use crate::shell::i18n;
use crate::shell::icons;
use gtk4::gdk;
use gtk4::glib;
use gtk4::prelude::*;
use gtk4::{
    Box, DrawingArea, Entry, EventControllerKey, EventControllerMotion, EventControllerScroll,
    GestureClick, GestureDrag, Grid, Label, ListBox, ListBoxRow, Orientation, Overlay, Revealer,
    RevealerTransitionType, ScrolledWindow,
};
use gtk4_layer_shell::{Edge, KeyboardMode, Layer, LayerShell};
use std::cell::RefCell;
use std::collections::HashSet;
use std::rc::Rc;

mod actions;
mod guards;
mod list;
mod model;
mod monitors;
mod navigation;
mod search;
mod state;
mod styles;
#[cfg(test)]
#[path = "../../../test/surfaces/presets/tests.rs"]
mod tests;
mod view;

use model::*;
use state::*;

pub use state::PresetsSurface;
