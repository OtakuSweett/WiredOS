//! (settings container: 200px sidebar with fuzzy search + section pages) and
//!
//! 0 Network, 1 Bluetooth, 2 Mixer, 3 Effects, 4 Theme, 5 Binds,
//! 6 System, 7 Compositor, 8 WiredOS (Shell), 9 Mods.
//!
//! Panels are migrated one file at a time into this module. Section 2 reuses
//! `dashboard::build_audio_mixer_section` (AudioMixerPanel 1:1). Unmigrated
//! sections show a placeholder page until their panel lands.

use gtk4::gdk;
use gtk4::glib;
use gtk4::pango::EllipsizeMode;
use gtk4::prelude::*;
use gtk4::{
    Box, Button, Entry, EventControllerKey, Image, Label, Orientation, ScrolledWindow, Stack,
};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

use crate::shell::i18n;
use crate::shell::icons;

mod items;
mod model;
mod panel;
mod search;
mod sections;

pub use panel::build_settings_tab;

#[cfg(test)]
#[path = "../../../test/surfaces/settings/tests.rs"]
mod tests;
