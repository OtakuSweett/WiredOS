//! - **Left panel** (`leftPanelWidth`, 300 expanded): a `SearchInput` (h48,
//!   `pane` variant, radius(4), prefix icon pill) over a notes list whose
//!   rows carry the delete / rename / expand-with-options modes;
//! - **Right panel**: the rich-text (HTML WYSIWYG) editor column or the
//!   Markdown split editor column, each with its formatting toolbar, or the
//!   `notes.select_or_create` placeholder when no note is open.
//!
//! Data flows through the daemon (`notes.list` / `notes.get` / `notes.save` /
//! `notes.delete`, `daemon_main.rs:3951-3990`) via `backend::async_call`,
//! (`src/notes.rs`) owns `~/.local/share/wiredos-notes/{index.json,notes/}`.
//!
//! filtering with the "Create note …" affordance, delete/rename modes with
//! their 68×32 action containers, the expandable per-note option list, note
//! ordering (Ctrl+Up/Down), and the auto-save debounce.
//!
//! - the rich-text editor is a `TextView` with a pango tag table (bold /
//!   italic / underline / strikeout / size / alignment) plus an HTML
//!   parse/serialize round-trip for the `h1`-`h6`/`p`/`b`/`i`/`u`/`s`/`br`
//!   subset the editor produces — Qt's `TextEdit.RichText` has no GTK twin;
//! - the Markdown preview is a `TextView` rendered from a small Markdown
//!   parser (headings / bold / italic / code / links) because GTK has no
//!   `TextEdit.MarkdownText`;
//!   selection font, which GTK cannot query at a bare cursor position);
//! - transient Behaviors/Animations (action-container slide, highlight
//!   color/size, spinner rotation easing) are instant or linear;
//!   applied through the same tag mechanism.

use crate::components::StyledRect;
use crate::shell::icons;
use crate::surfaces::network::wifi::add_motion_hover;
use crate::surfaces::theme_common;
use crate::theme::{ThemePalette, parse_hex_rgb, styling_radius};
use gtk4::gdk;
use gtk4::glib;
use gtk4::pango;
use gtk4::prelude::*;
use gtk4::{
    Box, DrawingArea, Entry, EventControllerKey, EventControllerMotion, Justification, Label,
    Orientation, ScrolledWindow, TextBuffer, TextTag, TextTagTable, TextView, WrapMode,
};
use serde_json::{Value, json};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

// de god files). Cada submódulo conserva el comportamiento 1:1; los
// re-exports mantienen la API pública/`pub(crate)` estable para el resto
// del crate.
mod editor_wire;
mod html_edit;
mod markup_parse;
mod md_edit;
mod note_actions;
mod note_list;
mod right_panel;
mod search;
#[cfg(test)]
#[path = "../../../test/surfaces/notes_tab/tests.rs"]
mod tests;
mod text_helpers;
mod toolbars;
use editor_wire::*;
use html_edit::*;
use markup_parse::*;
use md_edit::*;
use note_actions::*;
use note_list::*;
use right_panel::*;
use search::*;
use text_helpers::*;
use toolbars::*;

pub(crate) const LEFT_PANEL_WIDTH_EXPANDED: i32 = 300;
pub(crate) const PANEL_SPACING: i32 = 8;
pub(crate) const SEARCH_INPUT_HEIGHT: i32 = 48;
pub(crate) const PREFIX_PILL_SIZE: i32 = 32;
pub(crate) const SEPARATOR_WIDTH: i32 = 2;
pub(crate) const LIST_TOP_MARGIN: i32 = 8;
pub(crate) const ROW_HEIGHT: i32 = 48;

// ── Note model ──

#[derive(Clone, Debug)]
struct NoteEntry {
    id: String,
    title: String,
    /// preview, so this stays empty (kept for filter fidelity).
    preview: String,
    /// ISO-8601 string (`modified`), empty when unknown.
    modified: String,
    is_markdown: bool,
    is_create_button: bool,
    note_name_to_create: String,
}

// ── Panel state ──

/// In-place updater for the rename action container (highlight position and
/// glyph colours); see `NotesUi::rename_setter`.
type RenameSetter = Rc<dyn Fn(i32)>;

struct NotesUi {
    prefix_icon: String,
    on_backspace_empty: Rc<dyn Fn()>,
    on_escape_close: Rc<dyn Fn()>,

    search_text: RefCell<String>,
    all_notes: RefCell<Vec<NoteEntry>>,
    filtered_notes: RefCell<Vec<NoteEntry>>,
    selected_index: Cell<i32>,

    delete_mode: Cell<bool>,
    note_to_delete: RefCell<String>,
    original_selected_index: Cell<i32>,
    delete_button_index: Cell<i32>,

    rename_mode: Cell<bool>,
    note_to_rename: RefCell<String>,
    new_note_name: RefCell<String>,
    rename_selected_index: Cell<i32>,
    rename_button_index: Cell<i32>,
    pending_renamed_note: RefCell<String>,

    expanded_item_index: Cell<i32>,
    selected_option_index: Cell<i32>,

    current_note_id: RefCell<String>,
    current_note_content: RefCell<String>,
    current_note_title: RefCell<String>,
    current_note_is_markdown: Cell<bool>,
    loading_note: Cell<bool>,
    editor_dirty: Cell<bool>,

    preformat_bold: Cell<Option<bool>>,
    preformat_italic: Cell<Option<bool>>,
    preformat_underline: Cell<Option<bool>>,
    preformat_strikeout: Cell<Option<bool>>,
    preformat_font_size: Cell<Option<i32>>,
    md_current_heading: RefCell<String>,

    // Widgets that mutate on state changes.
    list_box: RefCell<Option<Box>>,
    list_vadjustment: RefCell<Option<gtk4::Adjustment>>,
    root_widget: RefCell<Option<gtk4::Overlay>>,
    right_panel: RefCell<Option<Box>>,
    search_entry: RefCell<Option<Entry>>,
    html_editor: RefCell<Option<TextView>>,
    md_editor: RefCell<Option<TextView>>,
    md_preview: RefCell<Option<TextView>>,
    md_heading_label: RefCell<Option<Label>>,
    font_size_field: RefCell<Option<Entry>>,
    loading_overlay: RefCell<Option<DrawingArea>>,
    save_debounce: RefCell<Option<glib::SourceId>>,
    /// In-place updater for the rename action container (highlight position
    /// and glyph colours), registered when the container is built. Left and
    /// Right in rename mode must NOT rebuild the list (the rename entry
    /// keeps focus and cursor), so keys/hover call this instead.
    rename_setter: RefCell<Option<RenameSetter>>,

    // Rich-text (HTML) editor infrastructure.
    html_tags: RefCell<Option<Rc<HtmlTags>>>,
    md_tags: RefCell<Option<Rc<MdTags>>>,
    /// In-place updaters for the HTML toolbar active states (B/I/U/S,
    /// alignment, font size), called by `html_toolbar_refresh`. Stored on the
    /// UI (not inside the refresh closure) to avoid an Rc cycle; the refresh
    /// closure captures a `Weak<NotesUi>`.
    html_toolbar_syncs: RefCell<Vec<Rc<dyn Fn()>>>,
    /// Refreshes the HTML toolbar active states (B/I/U/S, alignment, font
    /// size field) without rebuilding it.
    html_toolbar_refresh: RefCell<Option<Rc<dyn Fn()>>>,
    /// Markdown split-view scroll containers (ratio-based scroll sync).
    md_editor_scroll: RefCell<Option<ScrolledWindow>>,
    md_preview_scroll: RefCell<Option<ScrolledWindow>>,
    /// Scroll-sync guard between the markdown editor and preview.
    syncing_scroll: Cell<bool>,
    /// `onLengthChanged`/`onCursorPositionChanged`).
    last_cursor: Cell<i32>,
    last_len: Cell<i32>,
    html_placeholder_label: RefCell<Option<Label>>,
    md_placeholder_label: RefCell<Option<Label>>,
}

// ── Public view ──

/// `NotesTab` host view. Mirrors `EmojiTabView`'s integration shape: the
/// launcher appends `root` to its tab-4 stack and keeps `search_entry` for
/// focus management (`LauncherSurface::focus_active_search_input`).
pub struct NotesTabView {
    pub root: gtk4::Overlay,
    pub search_entry: Entry,
    /// Owns the tab state for the view's lifetime (widget callbacks also
    /// hold strong clones; this keeps ownership explicit).
    ui: Rc<NotesUi>,
}

impl NotesTabView {
    /// `leftPanelWidth` (300 expanded / 464 compact); `prefixIcon` is
    pub fn new(
        left_panel_width: i32,
        prefix_icon: &str,
        on_backspace_empty: Rc<dyn Fn()>,
        on_escape_close: Rc<dyn Fn()>,
    ) -> Self {
        let root = gtk4::Overlay::new();

        // Main two-panel row (`RowLayout spacing 8`).
        let main_row = Box::new(Orientation::Horizontal, PANEL_SPACING);
        main_row.set_hexpand(true);
        main_row.set_vexpand(true);

        let ui = Rc::new(NotesUi {
            prefix_icon: prefix_icon.to_string(),
            on_backspace_empty,
            on_escape_close,
            search_text: RefCell::new(String::new()),
            all_notes: RefCell::new(Vec::new()),
            filtered_notes: RefCell::new(Vec::new()),
            selected_index: Cell::new(-1),
            delete_mode: Cell::new(false),
            note_to_delete: RefCell::new(String::new()),
            original_selected_index: Cell::new(-1),
            delete_button_index: Cell::new(0),
            rename_mode: Cell::new(false),
            note_to_rename: RefCell::new(String::new()),
            new_note_name: RefCell::new(String::new()),
            rename_selected_index: Cell::new(-1),
            rename_button_index: Cell::new(1),
            pending_renamed_note: RefCell::new(String::new()),
            expanded_item_index: Cell::new(-1),
            selected_option_index: Cell::new(0),
            current_note_id: RefCell::new(String::new()),
            current_note_content: RefCell::new(String::new()),
            current_note_title: RefCell::new(String::new()),
            current_note_is_markdown: Cell::new(false),
            loading_note: Cell::new(false),
            editor_dirty: Cell::new(false),
            preformat_bold: Cell::new(None),
            preformat_italic: Cell::new(None),
            preformat_underline: Cell::new(None),
            preformat_strikeout: Cell::new(None),
            preformat_font_size: Cell::new(None),
            md_current_heading: RefCell::new("P".to_string()),
            list_box: RefCell::new(None),
            list_vadjustment: RefCell::new(None),
            root_widget: RefCell::new(None),
            right_panel: RefCell::new(None),
            search_entry: RefCell::new(None),
            html_editor: RefCell::new(None),
            md_editor: RefCell::new(None),
            md_preview: RefCell::new(None),
            md_heading_label: RefCell::new(None),
            font_size_field: RefCell::new(None),
            loading_overlay: RefCell::new(None),
            save_debounce: RefCell::new(None),
            rename_setter: RefCell::new(None),
            html_tags: RefCell::new(None),
            md_tags: RefCell::new(None),
            html_toolbar_syncs: RefCell::new(Vec::new()),
            html_toolbar_refresh: RefCell::new(None),
            md_editor_scroll: RefCell::new(None),
            md_preview_scroll: RefCell::new(None),
            syncing_scroll: Cell::new(false),
            last_cursor: Cell::new(0),
            last_len: Cell::new(0),
            html_placeholder_label: RefCell::new(None),
            md_placeholder_label: RefCell::new(None),
        });

        let left_panel = Box::new(Orientation::Vertical, 0);
        left_panel.set_size_request(left_panel_width, -1);
        left_panel.set_hexpand(false);
        left_panel.set_vexpand(true);

        let (search_rect, search_entry) = build_search_input(&ui);
        left_panel.append(&search_rect.overlay);
        *ui.search_entry.borrow_mut() = Some(search_entry.clone());
        wire_search_entry(&search_entry, &ui);

        let list_scroll = ScrolledWindow::new();
        list_scroll.set_vexpand(true);
        list_scroll.set_hscrollbar_policy(gtk4::PolicyType::Never);
        list_scroll.set_propagate_natural_width(false);
        list_scroll.set_propagate_natural_height(false);
        list_scroll.set_margin_top(LIST_TOP_MARGIN);
        let list_box = Box::new(Orientation::Vertical, 0);
        list_box.set_vexpand(true);
        list_scroll.set_child(Some(&list_box));
        *ui.list_box.borrow_mut() = Some(list_box.clone());
        left_panel.append(&list_scroll);
        main_row.append(&left_panel);

        main_row.append(&separator(true));

        // ── Right panel (rebuilt per open note) ──
        let right_panel = Box::new(Orientation::Vertical, PANEL_SPACING);
        right_panel.set_hexpand(true);
        right_panel.set_vexpand(true);
        *ui.right_panel.borrow_mut() = Some(right_panel.clone());
        main_row.append(&right_panel);

        root.set_child(Some(&main_row));
        *ui.list_vadjustment.borrow_mut() = Some(list_scroll.vadjustment());
        // takes focus in delete/rename mode so its key controller owns the
        // navigation keys instead of the search entry.
        root.set_can_focus(true);
        *ui.root_widget.borrow_mut() = Some(root.clone());

        // Bubble phase — the rename entry consumes its own Left/Right/Return/
        // Escape first; this is the fallback + the delete-mode owner.
        {
            let key = EventControllerKey::new();
            let ui2 = Rc::clone(&ui);
            key.connect_key_pressed(move |_, keyval, _, _| handle_root_key(&ui2, keyval));
            root.add_controller(key);
        }

        let loading = DrawingArea::new();
        loading.set_hexpand(true);
        loading.set_vexpand(true);
        loading.set_visible(false);
        loading.set_draw_func(|_, cr, w, h| {
            let pal = ThemePalette::load();
            let (r, g, b) = parse_hex_rgb(&pal.background);
            rounded_rect_fill(
                cr,
                f64::from(w),
                f64::from(h),
                styling_radius(4),
                (r, g, b),
                0.8,
            );
            let (ir, ig, ib) = parse_hex_rgb(&pal.over_surface);
            crate::components::draw_phosphor_icon(
                cr,
                f64::from(w) / 2.0,
                f64::from(h) / 2.0,
                icons::SPINNER_GAP,
                24.0,
                0.0,
                1.0,
                (ir, ig, ib),
            );
        });
        *ui.loading_overlay.borrow_mut() = Some(loading.clone());
        root.add_overlay(&loading);

        // Initial paint + data load (`Component.onCompleted: refreshNotes`).
        rebuild_list(&ui);
        rebuild_right_panel(&ui);
        refresh_notes(&ui);

        Self {
            root,
            search_entry,
            ui,
        }
    }

    /// the launcher's `switch_tab` initial query. Setting the text fires the
    /// `onSearchTextChanged`.
    pub fn prepare(&self, initial_query: &str) {
        self.search_entry.set_text(initial_query);
        self.search_entry.grab_focus();
    }

    pub fn escape_busy(&self) -> bool {
        self.ui.delete_mode.get()
            || self.ui.rename_mode.get()
            || self.ui.expanded_item_index.get() >= 0
    }
}
