//! Reusable GTK4 UI primitives (`modules/components/*` parity).

use crate::shared::hypr_ipc::HyprIpc;
use crate::shell::animation::{AnimTrack, EasingCurve, Motion};
#[cfg(test)]
use crate::shell::tray::TrayMenuNode;
use crate::surfaces::overlays::corners::rounded_rect;
use crate::theme::{ThemePalette, parse_hex_rgb, styling_radius};
use gtk4::gdk;
use gtk4::gdk_pixbuf::{Colorspace, Pixbuf};
use gtk4::glib;
use gtk4::prelude::*;
use gtk4::{
    Align, Application, ApplicationWindow, Box, Button, DrawingArea, EventControllerKey,
    EventControllerMotion, EventControllerScroll, EventControllerScrollFlags, Fixed, GestureClick,
    GestureDrag, Image, Label, Orientation, Overlay,
};
use gtk4_layer_shell::{Edge, KeyboardMode, Layer, LayerShell};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::f64::consts::{FRAC_PI_2, PI};
use std::rc::{Rc, Weak};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

mod bar_popup;
pub use bar_popup::*;

mod styled_slider;
pub use styled_slider::*;

mod circular_seek_bar;
pub use circular_seek_bar::*;

mod options_menu;
pub use options_menu::*;

mod circular_control;
pub use circular_control::*;

mod styled_rect;
pub use styled_rect::*;

mod toggle_button;
pub use toggle_button::*;

mod context_menu;
pub use context_menu::*;

mod position_slider;
pub use position_slider::*;

mod styled_tool_tip;
pub use styled_tool_tip::*;

mod tinted;
pub use tinted::*;

mod carousel_progress;
pub use carousel_progress::*;

mod diagonal_stripe;
pub use diagonal_stripe::*;

mod bg_shadow;
pub use bg_shadow::*;

mod expressive_shapes;
pub use expressive_shapes::*;

#[cfg(test)]
#[path = "../../test/components/tests.rs"]
mod tests;
