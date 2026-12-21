//! Launcher: búsqueda de apps y pestañas de prefijos (portapapeles, emoji,
//!
//! cambios de comportamiento. La API externa se preserva ídem (`LauncherSurface`
//! reexportada por `surfaces/mod.rs`; consumidores verificados con grep).

use crate::shared::app_search::{
    DesktopApp, fuzzy_query_apps, scan_desktop_apps, validate_icon_with,
};
use crate::shell::config::WiredConfig;
use crate::shell::i18n;
use crate::shell::icons;
use crate::surfaces::clipboard_tab::ClipboardTabView;
use crate::surfaces::notes_tab::NotesTabView;
use emoji_tab::EmojiTabView;
use gtk4::gdk;
use gtk4::glib;
use gtk4::prelude::*;
use gtk4::{
    Box, Entry, EventControllerKey, EventControllerMotion, GestureClick, Label, ListBox,
    ListBoxRow, Orientation, Revealer, RevealerTransitionType, ScrolledWindow, Stack,
};
use gtk4_layer_shell::{Edge, Layer, LayerShell};
use std::cell::{Cell, RefCell};
use std::fs;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

const COMPACT_WIDTH: i32 = 464;
const COMPACT_HEIGHT: i32 = 296;
const EXPANDED_WIDTH: i32 = 900;
const EXPANDED_HEIGHT: i32 = 392;
const ROW_BASE_HEIGHT: i32 = 48;
const OPTION_HEIGHT: i32 = 36;
const BATCH_SIZE: usize = 10;

mod actions;
mod construct;
mod emoji_tab;
mod model;
mod navigation;
mod rows;

#[cfg(test)]
#[path = "../../../test/surfaces/launcher/tests.rs"]
mod tests;
use model::*;

#[derive(Clone)]
struct OptionWidgets {
    row_box: Box,
    icon_lbl: Label,
    text_lbl: Label,
    variant_class: RefCell<String>,
}

#[derive(Clone)]
struct AppRowWidgets {
    app: DesktopApp,
    row: ListBoxRow,
    outer_box: Box,
    revealer: Revealer,
    options: [OptionWidgets; 3],
}

struct LauncherInner {
    window_weak: glib::WeakRef<gtk4::ApplicationWindow>,
    root_box: Box,
    stack: Stack,
    scrolled: ScrolledWindow,
    app_entry: Entry,
    app_list: ListBox,
    clip_entry: Entry,
    clip_tab: Option<ClipboardTabView>,
    emoji_tab: Option<EmojiTabView>,
    notes_tab: Option<NotesTabView>,

    all_apps: Vec<DesktopApp>,
    filtered_apps: Vec<DesktopApp>,
    rendered_rows: Vec<AppRowWidgets>,
    loaded_count: usize,
    batch_timer: Option<glib::SourceId>,
    batch_gen: u64,

    prefixes: PrefixSet,
    current_tab: usize,
    prefix_disabled: bool,
    nav: NavState,

    focus_retry_timer: Option<glib::SourceId>,
}

pub struct LauncherSurface {
    pub window: gtk4::ApplicationWindow,
    pub entry: Entry,
    inner: Rc<RefCell<LauncherInner>>,
}

impl LauncherSurface {
    pub fn prepare(&self) {
        let app_entry = {
            let mut state = self.inner.borrow_mut();
            state.prefixes = PrefixSet::load();
            state.prefix_disabled = false;
            state.nav = NavState {
                selected_index: -1,
                expanded_item_index: -1,
                selected_option_index: 0,
            };
            state.filtered_apps = fuzzy_query_apps(&state.all_apps, "");
            state
                .app_entry
                .set_placeholder_text(Some(&i18n::t("launcher.search")));
            state.app_entry.clone()
        };
        app_entry.set_text("");
        Self::switch_tab(&self.inner, 0, None);
        Self::rebuild_app_model(&self.inner);
        Self::fetch_daemon_apps(&self.inner);
    }

    pub fn prepare_emoji(&self) {
        self.prepare();
        Self::switch_tab(&self.inner, 2, Some(""));
    }

    /// no search entry so no prefix text is set).
    pub fn prepare_tmux(&self) {
        self.prepare();
        Self::switch_tab(&self.inner, 3, None);
    }

    /// the notes tab (`NotesTab`, tab 4, expanded `900×392` with `leftPanelWidth: 300`).
    pub fn prepare_notes(&self) {
        self.prepare();
        Self::switch_tab(&self.inner, 4, Some(""));
    }

    pub fn notes_search_is_empty(&self) -> bool {
        self.inner
            .borrow()
            .notes_tab
            .as_ref()
            .is_none_or(|nt| nt.search_entry.text().is_empty())
    }

    /// Opens the launcher directly on the clipboard tab (tab 1) with an empty
    /// search entry so the placeholder is shown and the entire clipboard
    /// history appears unfiltered (never pre-filled with `"cc"`).
    pub fn prepare_clipboard(&self) {
        self.prepare();
        Self::switch_tab(&self.inner, 1, Some(""));
    }

    /// Returns `true` when pressing the clipboard shortcut again should close
    /// the launcher (search entry is empty).
    pub fn clipboard_search_is_closable(&self) -> bool {
        let inner = self.inner.borrow();
        inner.clip_entry.text().is_empty()
    }

    /// `GlobalShortcuts.toggleLauncher`/`toggleLauncherWithPrefix` state reads:
    /// the current launcher tab, and whether the apps tab (0) query is empty.
    pub fn current_tab(&self) -> usize {
        self.inner.borrow().current_tab
    }

    pub fn is_on_empty_apps_tab(&self) -> bool {
        let inner = self.inner.borrow();
        inner.current_tab == 0 && inner.app_entry.text().is_empty()
    }

    /// clears the search query and the selection index. Does NOT reset the
    /// `onToggle` on both the close and the open paths.
    pub fn clear_launcher_state(&self) {
        let app_entry = {
            let mut state = self.inner.borrow_mut();
            state.nav.selected_index = -1;
            state.app_entry.clone()
        };
        app_entry.set_text("");
    }
}

fn build_search_box(prefix_icon: Option<&str>, placeholder: &str) -> (Box, Entry) {
    let row = Box::new(Orientation::Horizontal, 8);
    row.add_css_class("launcher-search-box");

    if let Some(glyph) = prefix_icon {
        let pill = Box::new(Orientation::Vertical, 0);
        pill.set_size_request(32, 32);
        pill.set_valign(gtk4::Align::Center);
        pill.add_css_class("launcher-prefix-pill");
        let lbl = Label::new(Some(glyph));
        lbl.set_vexpand(true);
        lbl.set_hexpand(true);
        lbl.set_valign(gtk4::Align::Center);
        lbl.set_halign(gtk4::Align::Center);
        lbl.add_css_class("launcher-prefix-label");
        pill.append(&lbl);
        row.append(&pill);
    }

    let entry = Entry::new();
    entry.set_hexpand(true);
    entry.set_valign(gtk4::Align::Center);
    entry.set_has_frame(false);
    entry.set_placeholder_text(Some(placeholder));
    entry.add_css_class("launcher-entry");
    row.append(&entry);
    (row, entry)
}
