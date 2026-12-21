//! D-Bus `org.freedesktop.Notifications` + `notification_utils.js`.
//!
//! (pipeline interno / payload / surface / dbus / botones / animación / icono /
//! html / delegate / grupos / lista / popup). El comportamiento es 1:1 y la
//! API externa se preserva íntegra con `pub use` de cada submódulo.

use gtk4::glib;
use gtk4::prelude::*;
use gtk4::{
    Align, Box as GtkBox, Button, ContentFit, Label, Orientation, Overlay, Picture, gdk as gdk4,
    gio, pango,
};
use gtk4_layer_shell::{Edge, KeyboardMode, Layer, LayerShell};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::{Rc, Weak};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex, OnceLock};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use zbus::interface;
use zbus::object_server::SignalEmitter;
use zbus::zvariant::OwnedValue;

mod animation;
mod app_icon;
mod buttons;
mod dbus;
mod delegate;
mod group_widget;
mod groups;
mod html;
mod internal;
mod list_view;
mod payload;
mod popup;
mod surface;
#[cfg(test)]
#[path = "../../../test/surfaces/notifications/tests.rs"]
mod tests;
pub use animation::*;
pub use app_icon::*;
pub use buttons::*;
pub use dbus::*;
pub use delegate::*;
pub use group_widget::*;
pub use groups::*;
pub use html::*;
pub use internal::*;
pub use list_view::*;
pub use payload::*;
pub use popup::*;
