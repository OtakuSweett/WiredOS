//! expanded (900×392) variant with `leftPanelWidth: 300` and
//! `prefixIcon: Icons.clipboard`.
//!
//! - left column (width 300): search row (48h: SearchInput + clear button
//!   48→120) + results list (top margin 8) / empty state.
//! - `Separator { vert: true }` (2px, overBackground @ 0.1).
//! - preview panel (fills remaining width): image/file/text preview +
//!   horizontal separator + metadata section (80h) or cactus placeholder.
//!
//! Row delegate (:1153-2435): 48px base; expanded = 48 + 4 + 36·3 + 8 = 168.
//! Content row (:2012): margins 8, height 32, spacing 8: 32×32 icon
//! (StyledRect variant by state, radius(-4), glyph 16px `iconBackground.item`,
//! pin badge 14×14 radius 7 top-right, glyph 8px overPrimary) + column
//! (title Bold fontSize elide + relative time fontSize(-2) opacity 0.8).
//! Delete mode: glyph→trash, title→`Delete "…"?` error color, 68×32 action
//! container (cancel/confirm 32×32 radius 6, glyphs 14px, overError /
//! overErrorContainer when highlighted). Alias mode: glyph→edit, title→inline
//! alias entry (overSecondary Bold), 76×36 container (same button pattern,
//! overSecondary tokens). Expanded: options list (Copy / Open? / Pin-Unpin /
//! Alias / Delete, 36h rows, icon 14px Phosphor Bold + label; current row
//! highlighted with the option's variant, text = textColor).
//!
//! Data: daemon RPC `clipboard.list` (item fields: id, preview, fullContent,
//! mime, isImage, isFile, hash, size, createdAt ms, pinned, alias,
//! displayIndex), `clipboard.getContent` (real content: text or image/file
//! path), `clipboard.copy`, `clipboard.delete`, `clipboard.togglePin`,
//! `clipboard.setAlias`, `clipboard.swap`, `clipboard.clear`,
//! `clipboard.imagePath`, `clipboard.dataUrl`; `clipboard.refresh`
//! `updateFilteredItems` (preview/alias contains query, service order kept).
//!
//! Documented deviations (see MIGRATION_DB.md :194):
//! - Link favicon / Discord-style link embed / animated GIF playback not
//!   ported (static first frame for GIFs; plain text preview).
//! - Behaviors/slide-in animations → instant state (Motion convention).
//!   margins, badge sits flush at the icon corner.
//! - Options keyboard cap counts `isImage` for the Open option while the
//!   no visual impact since min(3, 4) == min(3, 5)).
//!
//! temáticos (model / styles / state / view / wiring / keyboard / render /
//! rows / preview / media / actions). El comportamiento es 1:1 y la API
//! externa (`ClipboardTabView`, `LEFT_PANEL_WIDTH`) se preserva íntegra
//! (único consumidor: `launcher.rs`).

use crate::shell::i18n;
use crate::shell::icons;
use crate::theme::styling_radius;
use gtk4::gdk;
use gtk4::gio::prelude::*;
use gtk4::glib;
use gtk4::prelude::*;
use gtk4::{
    Box, Entry, EventControllerKey, EventControllerMotion, GestureClick, GestureDrag, Label,
    Orientation, Picture, ScrolledWindow,
};
use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

mod actions;
mod keyboard;
mod media;
mod model;
mod preview;
mod preview_data;
mod render;
mod rows;
mod state;
mod styles;
#[cfg(test)]
#[path = "../../../test/surfaces/clipboard_tab/tests.rs"]
mod tests;
mod view;
mod wiring;

use actions::*;
use keyboard::*;
use media::*;
use preview::*;
use render::*;
use rows::*;
use state::*;
use styles::*;

pub use model::*;
pub use view::*;
