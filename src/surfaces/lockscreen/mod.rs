use crate::services::{MprisPlayerInfo, MprisService, MprisTrack};
use crate::shell::animation::Motion;
use crate::shell::config::WiredConfig;
use crate::shell::icons;
use crate::surfaces::dashboard::load_mpris_artwork_preserve_aspect;
use crate::surfaces::overlays::corners::{draw_corner_cutouts, rounded_rect};
use crate::surfaces::wallpaper::resolve_wallpaper_path_for_monitor;
use crate::theme::{ThemePalette, parse_hex_rgb};
use chrono::Timelike;
use gtk4::gdk;
use gtk4::gdk_pixbuf::{Colorspace, InterpType, Pixbuf};
use gtk4::glib;
use gtk4::prelude::*;
use gtk4::{
    Box, Button, CssProvider, DrawingArea, EventControllerKey, EventControllerMotion, GestureClick,
    GestureDrag, Label, Orientation, Overlay, PasswordEntry, Popover,
};
use gtk4_layer_shell::{Edge, KeyboardMode, Layer, LayerShell};
use std::cell::{Cell, RefCell};
use std::ffi::{CString, c_char, c_int, c_void};
use std::os::unix::ffi::OsStrExt;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

mod anim;
mod css;
mod draw;
mod greeter;
mod logic;
mod model;
mod pam;
mod player;
mod surface;

use css::refresh_lock_css_for_palette;
use draw::*;
use greeter::*;
use logic::*;
use model::*;
use pam::*;

pub use anim::{vault_lock, vault_unlock};
#[allow(unused_imports)]
pub use css::{lockscreen_capsule_radius, lockscreen_css_for_palette, refresh_lock_css};
#[allow(unused_imports)]
pub use draw::{box_blur_pixbuf, draw_lock_avatar_with_ring, paint_cover_pixbuf};
#[allow(unused_imports)]
pub use greeter::{GreeterTransport, LockBackend};
#[allow(unused_imports)]
pub use logic::{
    LockRingState, lock_player_icon, lock_player_mode_icon, lockscreen_clock_parts,
    lockscreen_ring_state, lockscreen_stagger_progress, out_expo, out_quint,
    wrong_password_shake_offset,
};
pub use model::LockScreenSurface;
#[allow(unused_imports)]
pub use pam::zeroize;

#[cfg(test)]
#[path = "../../../test/surfaces/lockscreen/tests.rs"]
mod tests;
