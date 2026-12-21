//! bar, overview panel) → `OverviewView` (Loader grid/scrolling) → `Overview`
//! (workspace grid) → `OverviewWindow` (window delegates). The Rust shell
//! merges those layers into a single layer-shell `ApplicationWindow`
//! (documented architectural convention); the scrolling layout
//! (DB :249/:250) — this surface renders the grid path.
//!
//! Documented deviations (global conventions / platform limits):
//! - `ScreencopyView` live previews require daemon-side per-toplevel
//!   screencopy (not available); `Config.performance.windowPreview` is false
//!   centered app icon, search/hover borders) is the faithful target and is
//!   rendered 1:1.
//! - Cell wallpapers: `TintedWallpaper` source is the lockscreen frame path
//!   `~/.cache/wiredos/lockscreen/<name>.jpg`). The wallpaper image is
//!   rendered aspect-fill; the duotone tint layer (25-color mapping) is NOT
//!   reproduced (cairo limitation, documented).
//! - MultiEffect shadows on the search/overview panels are not reproduced.
//! - Behaviors (x/y/width/height/color/border/indicator OutQuart) are
//!   instant (global convention).
//! - The dragged delegate is not raised above siblings (GTK Fixed has no
//!   z-order API); overlap during a drag is transient.
//! - Single click acts on first release (`n_press == 1`); a second release
//!   within the gesture (`n_press == 2`) performs the double-click action —
//! - Monitor origin assumed (0, 0) and monitorScale 1.0 (hyprctl monitors
//!   JSON exposes neither x/y nor scale here).
//!   the compositor every 500ms while visible and rebuilds on change.
//! - Tooltips are native GTK tooltips (convention) instead of the custom
//!   inverseSurface Rectangle.
//! - A same-workspace floating reposition keeps the dragged position until
//!   supersedes it).

use crate::shared::hypr_ipc::HyprIpc;
use crate::theme::{parse_hex_rgb, styling_radius};
use gtk4::gdk;
use gtk4::gdk_pixbuf::Pixbuf;
use gtk4::glib;
use gtk4::prelude::*;
use gtk4::{Box, DrawingArea, Entry, EventControllerKey, Image, Label, Orientation};
use gtk4_layer_shell::{Edge, KeyboardMode, Layer, LayerShell};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::path::Path;
use std::rc::{Rc, Weak};
use std::time::Duration;

mod controls;
mod css;
mod data;
mod geom;
mod rebuild;
mod state;
mod surface;

pub use css::refresh_ov_css;
pub use surface::OverviewSurface;

#[cfg(test)]
#[path = "../../../test/surfaces/overview/tests.rs"]
mod tests;
