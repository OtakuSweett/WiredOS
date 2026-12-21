use crate::shared::app_search::{DesktopApp, scan_desktop_apps};
use crate::shared::hypr_ipc::HyprIpc;
use crate::shell::animation::Motion;
use crate::shell::config::WiredConfig;
use crate::shell::i18n;
use crate::shell::icons;
use crate::theme::{ThemePalette, parse_hex_rgb};
use gtk4::gdk;
use gtk4::glib;
use gtk4::prelude::*;
use gtk4::{
    Box, Button, DrawingArea, EventControllerMotion, GestureClick, Label, Orientation, Overlay,
    Revealer, RevealerTransitionType,
};
use gtk4_layer_shell::{Edge, Layer, LayerShell};
use std::cell::{Cell, RefCell};
use std::collections::HashSet;
use std::f64::consts::{FRAC_PI_2, PI};
use std::fs;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::mpsc::channel;
use std::thread;
use std::time::Duration;

mod clients;
mod drawing;
mod matcher;
mod model;
mod pinned;
mod reveal;
mod state;
mod surface;
mod sync;

use drawing::*;
use matcher::*;
use model::*;
use state::*;

pub(crate) use model::RunningClient;
pub use model::{DockItem, DockVisualConfig};
pub use surface::DockSurface;

#[cfg(test)]
#[path = "../../../test/surfaces/dock/tests.rs"]
mod tests;
