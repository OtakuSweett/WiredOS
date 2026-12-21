use crate::shell::i18n;
use crate::shell::icons;
use gtk4::gdk;
use gtk4::glib;
use gtk4::prelude::*;
use gtk4::{
    Box, CenterBox, Entry, EventControllerKey, EventControllerMotion, GestureClick, Label, ListBox,
    ListBoxRow, Orientation, Revealer, RevealerTransitionType, ScrolledWindow,
};
use std::cell::{Cell, RefCell};
use std::fs;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;

pub const SEARCH_BAR_HEIGHT: i32 = 48;
pub const PREFIX_PILL_SIZE: i32 = 32;
pub const ICON_PILL_SIZE: i32 = 32;
pub const CLEAR_BTN_IDLE_WIDTH: i32 = 48;
pub const CLEAR_BTN_CONFIRM_WIDTH: i32 = 140;
pub const ROW_BASE_HEIGHT: i32 = 48;
pub const COMPACT_LIST_HEIGHT: i32 = 240;
const SKIN_TONE_ROW_HEIGHT: i32 = 36;
const SKIN_TONE_VISIBLE_COUNT: i32 = 3;

#[derive(Debug, PartialEq, Eq)]
pub struct EmojiRowSpec<'a> {
    pub symbol: &'a str,
    pub label: &'a str,
    pub supports_tones: bool,
}

pub fn clear_button_size(confirm: bool) -> (i32, i32) {
    let w = if confirm {
        CLEAR_BTN_CONFIRM_WIDTH
    } else {
        CLEAR_BTN_IDLE_WIDTH
    };
    (w, SEARCH_BAR_HEIGHT)
}

pub fn row_total_height(expanded: bool, supports_tones: bool) -> i32 {
    if expanded && supports_tones {
        ROW_BASE_HEIGHT + 4 + (SKIN_TONE_ROW_HEIGHT * SKIN_TONE_VISIBLE_COUNT) + 8
    } else {
        ROW_BASE_HEIGHT
    }
}

pub fn extract_emoji_row_spec(item: &serde_json::Value) -> Option<EmojiRowSpec<'_>> {
    let symbol = item.get("emoji").and_then(serde_json::Value::as_str)?;
    if symbol.is_empty() {
        return None;
    }
    let label = item
        .get("search")
        .or_else(|| item.get("name"))
        .and_then(serde_json::Value::as_str)
        .unwrap_or("");
    let supports_tones = item
        .get("skin_tone_support")
        .and_then(serde_json::Value::as_bool)
        .unwrap_or(false);
    Some(EmojiRowSpec {
        symbol,
        label,
        supports_tones,
    })
}

pub const SKIN_TONES: &[(&str, &str)] = &[
    ("Light", "🏻"),
    ("Medium-Light", "🏼"),
    ("Medium", "🏽"),
    ("Medium-Dark", "🏾"),
    ("Dark", "🏿"),
];

pub fn skin_tone_name(modifier: &str) -> &'static str {
    SKIN_TONES
        .iter()
        .find(|(_, m)| *m == modifier)
        .map(|(name, _)| match *name {
            "Light" => "light",
            "Medium-Light" => "medium-light",
            "Medium" => "medium",
            "Medium-Dark" => "medium-dark",
            "Dark" => "dark",
            _ => "default",
        })
        .unwrap_or("default")
}

#[derive(Clone)]
struct ToneWidgets {
    row_box: Box,
}

#[derive(Clone)]
struct EmojiRowWidgets {
    item: serde_json::Value,
    row: ListBoxRow,
    outer_box: Box,
    revealer: Revealer,
    tones: Vec<ToneWidgets>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EmojiNavKey {
    Up,
    Down,
    Left,
    Right,
}

#[derive(Default)]
pub struct EmojiNavState {
    pub selected_index: i32,
    pub selected_recent_index: i32,
    pub expanded_item_index: i32,
    pub selected_option_index: i32,
}

pub fn apply_emoji_nav(
    nav: &mut EmojiNavState,
    key: EmojiNavKey,
    total_rows: usize,
    has_recent_row: bool,
    recent_len: usize,
    expanded_has_skin_tones: bool,
) -> bool {
    if nav.expanded_item_index >= 0 {
        if !expanded_has_skin_tones {
            return false;
        }
        match key {
            EmojiNavKey::Down if (nav.selected_option_index as usize) + 1 < SKIN_TONES.len() => {
                nav.selected_option_index += 1;
                return true;
            }
            EmojiNavKey::Up if nav.selected_option_index > 0 => {
                nav.selected_option_index -= 1;
                return true;
            }
            _ => return false,
        }
    }

    let prev = (nav.selected_index, nav.selected_recent_index);
    match key {
        EmojiNavKey::Down => {
            if total_rows > 0 && (nav.selected_index + 1) < total_rows as i32 {
                nav.selected_index += 1;
                if nav.selected_index == 0
                    && has_recent_row
                    && recent_len > 0
                    && nav.selected_recent_index < 0
                {
                    nav.selected_recent_index = 0;
                } else if nav.selected_index != 0 {
                    nav.selected_recent_index = -1;
                }
            }
        }
        EmojiNavKey::Up => {
            if nav.selected_index > 0 {
                nav.selected_index -= 1;
                if nav.selected_index == 0
                    && has_recent_row
                    && recent_len > 0
                    && nav.selected_recent_index < 0
                {
                    nav.selected_recent_index = 0;
                } else if nav.selected_index != 0 {
                    nav.selected_recent_index = -1;
                }
            } else if nav.selected_index == 0 {
                nav.selected_index = -1;
                nav.selected_recent_index = -1;
            }
        }
        EmojiNavKey::Left => {
            if nav.selected_index == 0 && has_recent_row && nav.selected_recent_index > 0 {
                nav.selected_recent_index -= 1;
            }
        }
        EmojiNavKey::Right => {
            if nav.selected_index == 0
                && has_recent_row
                && (nav.selected_recent_index + 1) < recent_len as i32
            {
                nav.selected_recent_index += 1;
            }
        }
    }
    (nav.selected_index, nav.selected_recent_index) != prev
}

struct EmojiInner {
    entry: Entry,
    scrolled: ScrolledWindow,
    list: ListBox,
    clear_btn: Box,
    clear_icon: Label,
    clear_label: Label,
    clear_confirm: Rc<Cell<bool>>,
    clear_hovered: Rc<Cell<bool>>,

    initial_items: Vec<serde_json::Value>,
    recent_items: Vec<serde_json::Value>,
    has_recent_row: bool,
    rows: Vec<EmojiRowWidgets>,

    nav: EmojiNavState,
    generation: u64,
    debounce_timer: Option<glib::SourceId>,

    on_dismiss: Rc<dyn Fn()>,
    on_backspace_empty: Rc<dyn Fn()>,
}

pub struct EmojiTabView {
    pub root: Box,
    pub entry: Entry,
    inner: Rc<RefCell<EmojiInner>>,
}

impl EmojiTabView {
    pub fn new(on_dismiss: Rc<dyn Fn()>, on_backspace_empty: Rc<dyn Fn()>) -> Self {
        let root = Box::new(Orientation::Vertical, 8);

        let search_row = Box::new(Orientation::Horizontal, 8);
        search_row.set_vexpand(false);
        search_row.set_valign(gtk4::Align::Start);
        search_row.set_size_request(-1, SEARCH_BAR_HEIGHT);

        let search_box = Box::new(Orientation::Horizontal, 8);
        search_box.set_hexpand(true);
        search_box.set_vexpand(false);
        search_box.set_valign(gtk4::Align::Center);
        search_box.set_size_request(-1, SEARCH_BAR_HEIGHT);
        search_box.add_css_class("launcher-search-box");

        let pill = CenterBox::new();
        pill.set_size_request(PREFIX_PILL_SIZE, PREFIX_PILL_SIZE);
        pill.set_hexpand(false);
        pill.set_vexpand(false);
        pill.set_halign(gtk4::Align::Start);
        pill.set_valign(gtk4::Align::Center);
        pill.add_css_class("launcher-prefix-pill");
        let pill_lbl = Label::new(Some(icons::EMOJI));
        pill_lbl.set_halign(gtk4::Align::Center);
        pill_lbl.set_valign(gtk4::Align::Center);
        pill_lbl.add_css_class("launcher-prefix-label");
        pill.set_center_widget(Some(&pill_lbl));
        search_box.append(&pill);

        let entry = Entry::new();
        entry.set_hexpand(true);
        entry.set_valign(gtk4::Align::Center);
        entry.set_has_frame(false);
        entry.set_placeholder_text(Some(&i18n::t("emoji.search")));
        entry.add_css_class("launcher-entry");
        search_box.append(&entry);
        search_row.append(&search_box);

        let clear_btn = Box::new(Orientation::Horizontal, 8);
        clear_btn.add_css_class("emoji-clear-btn");
        clear_btn.set_hexpand(false);
        clear_btn.set_vexpand(false);
        clear_btn.set_valign(gtk4::Align::Center);
        clear_btn.set_size_request(CLEAR_BTN_IDLE_WIDTH, SEARCH_BAR_HEIGHT);
        clear_btn.set_focusable(true);
        clear_btn.set_visible(false);

        let clear_icon = Label::new(Some(icons::BROOM));
        clear_icon.set_size_request(32, 32);
        clear_icon.set_halign(gtk4::Align::Center);
        clear_icon.set_valign(gtk4::Align::Center);
        clear_icon.add_css_class("emoji-clear-icon");
        clear_btn.append(&clear_icon);

        let clear_label = Label::new(Some(&i18n::t("emoji.clear_recent")));
        clear_label.set_valign(gtk4::Align::Center);
        clear_label.set_visible(false);
        clear_label.add_css_class("emoji-clear-text");
        clear_btn.append(&clear_label);
        search_row.append(&clear_btn);
        root.append(&search_row);

        let scrolled = ScrolledWindow::new();
        scrolled.set_vexpand(true);
        scrolled.set_size_request(-1, COMPACT_LIST_HEIGHT);
        scrolled.set_hscrollbar_policy(gtk4::PolicyType::Never);
        scrolled.set_propagate_natural_width(false);
        scrolled.set_propagate_natural_height(false);

        let list = ListBox::new();
        list.set_selection_mode(gtk4::SelectionMode::None);
        list.add_css_class("emoji-list");
        scrolled.set_child(Some(&list));
        root.append(&scrolled);

        let recent_items = Self::load_recent_emojis();
        let inner = Rc::new(RefCell::new(EmojiInner {
            entry: entry.clone(),
            scrolled,
            list,
            clear_btn: clear_btn.clone(),
            clear_icon,
            clear_label,
            clear_confirm: Rc::new(Cell::new(false)),
            clear_hovered: Rc::new(Cell::new(false)),
            initial_items: Vec::new(),
            recent_items,
            has_recent_row: false,
            rows: Vec::new(),
            nav: EmojiNavState {
                selected_index: -1,
                selected_recent_index: -1,
                expanded_item_index: -1,
                selected_option_index: 0,
            },
            generation: 0,
            debounce_timer: None,
            on_dismiss,
            on_backspace_empty,
        }));

        Self::wire_clear_button(&clear_btn, &inner);
        Self::wire_entry(&entry, &inner);

        Self { root, entry, inner }
    }

    pub fn prepare(&self, initial_query: &str) {
        {
            let mut state = self.inner.borrow_mut();
            state.recent_items = Self::load_recent_emojis();
            state.clear_confirm.set(false);
            state.nav = EmojiNavState {
                selected_index: -1,
                selected_recent_index: -1,
                expanded_item_index: -1,
                selected_option_index: 0,
            };
            state
                .entry
                .set_placeholder_text(Some(&i18n::t("emoji.search")));
            state.clear_label.set_text(&i18n::t("emoji.clear_recent"));
            if state.entry.text() != initial_query {
                state.entry.set_text(initial_query);
            }
        }
        Self::sync_clear_button(&self.inner);
        Self::load_or_search(&self.inner, initial_query);
    }

    fn wire_clear_button(btn: &Box, inner: &Rc<RefCell<EmojiInner>>) {
        let motion = EventControllerMotion::new();
        let weak_enter = Rc::downgrade(inner);
        motion.connect_enter(move |_, _, _| {
            if let Some(inner) = weak_enter.upgrade() {
                inner.borrow().clear_hovered.set(true);
                Self::sync_clear_button(&inner);
            }
        });
        let weak_leave = Rc::downgrade(inner);
        motion.connect_leave(move |_| {
            if let Some(inner) = weak_leave.upgrade() {
                inner.borrow().clear_hovered.set(false);
                Self::sync_clear_button(&inner);
            }
        });
        btn.add_controller(motion);

        let click = GestureClick::new();
        click.set_button(gdk::BUTTON_PRIMARY);
        let weak_click = Rc::downgrade(inner);
        click.connect_released(move |_, _, _, _| {
            let Some(inner) = weak_click.upgrade() else {
                return;
            };
            let confirmed = inner.borrow().clear_confirm.get();
            if confirmed {
                Self::clear_recent_emojis();
                {
                    let mut state = inner.borrow_mut();
                    state.recent_items.clear();
                    state.clear_confirm.set(false);
                    state.nav.selected_index = -1;
                    state.nav.selected_recent_index = -1;
                }
                Self::sync_clear_button(&inner);
                let initial = inner.borrow().initial_items.clone();
                Self::rebuild_list(&inner, &initial, true);
                inner.borrow().entry.grab_focus();
            } else {
                inner.borrow().clear_confirm.set(true);
                Self::sync_clear_button(&inner);
            }
        });
        btn.add_controller(click);
    }

    fn sync_clear_button(inner: &Rc<RefCell<EmojiInner>>) {
        let state = inner.borrow();
        let show = !state.recent_items.is_empty() && state.entry.text().is_empty();
        state.clear_btn.set_visible(show);
        let confirm = state.clear_confirm.get();
        let hover = state.clear_hovered.get();
        let (w, h) = clear_button_size(confirm);
        state.clear_btn.set_size_request(w, h);
        state.clear_btn.remove_css_class("confirm");
        state.clear_btn.remove_css_class("focus");
        if confirm {
            state.clear_btn.add_css_class("confirm");
            state.clear_icon.set_text(icons::XEYES);
            state.clear_label.set_visible(true);
        } else {
            if hover {
                state.clear_btn.add_css_class("focus");
            }
            state.clear_icon.set_text(icons::BROOM);
            state.clear_label.set_visible(false);
        }
    }

    /// Applies one emoji-search query and refreshes the view. Returns
    /// `false` when the state cell was temporarily borrowed by a re-entrant
    /// signal path so the caller defers to the next idle tick instead of
    /// panicking (zero `BorrowMutError` rule).
    fn apply_query(inner: &Rc<RefCell<EmojiInner>>, q: &str) -> bool {
        {
            let Ok(mut state) = inner.try_borrow_mut() else {
                return false;
            };
            state.clear_confirm.set(false);
            state.nav.expanded_item_index = -1;
            state.nav.selected_option_index = 0;
        }
        Self::sync_clear_button(inner);
        Self::load_or_search(inner, q);
        true
    }

    fn wire_entry(entry: &Entry, inner: &Rc<RefCell<EmojiInner>>) {
        let weak_changed = Rc::downgrade(inner);
        entry.connect_changed(move |e| {
            let q = e.text().to_string();
            let Some(inner) = weak_changed.upgrade() else {
                return;
            };
            if !Self::apply_query(&inner, &q) {
                // Re-entrant borrow: defer one idle tick (never panic).
                let weak_retry = Rc::downgrade(&inner);
                glib::idle_add_local_once(move || {
                    if let Some(inner) = weak_retry.upgrade() {
                        Self::apply_query(&inner, &q);
                    }
                });
            }
        });

        let key_ctrl = EventControllerKey::new();
        key_ctrl.set_propagation_phase(gtk4::PropagationPhase::Capture);
        let weak_keys = Rc::downgrade(inner);
        key_ctrl.connect_key_pressed(move |_, key, _, mods| {
            let Some(inner) = weak_keys.upgrade() else {
                return glib::Propagation::Proceed;
            };
            Self::handle_key(&inner, key, mods)
        });
        entry.add_controller(key_ctrl);
    }

    fn handle_key(
        inner: &Rc<RefCell<EmojiInner>>,
        key: gdk::Key,
        mods: gdk::ModifierType,
    ) -> glib::Propagation {
        let is_shift = mods.contains(gdk::ModifierType::SHIFT_MASK);
        match key {
            gdk::Key::BackSpace => {
                if inner.borrow().entry.text().is_empty() {
                    let cb = inner.borrow().on_backspace_empty.clone();
                    cb();
                    return glib::Propagation::Stop;
                }
                glib::Propagation::Proceed
            }
            gdk::Key::Escape => {
                let (was_expanded, has_text, dismiss_cb) = {
                    let mut state = inner.borrow_mut();
                    if state.nav.expanded_item_index >= 0 {
                        state.nav.expanded_item_index = -1;
                        state.nav.selected_option_index = 0;
                        (true, false, state.on_dismiss.clone())
                    } else {
                        let empty = state.entry.text().is_empty();
                        (false, !empty, state.on_dismiss.clone())
                    }
                };
                if was_expanded {
                    Self::refresh_styles(inner);
                } else if has_text {
                    let state = inner.borrow();
                    state.entry.set_text("");
                    state.entry.grab_focus();
                } else {
                    dismiss_cb();
                }
                glib::Propagation::Stop
            }
            gdk::Key::Return | gdk::Key::KP_Enter => {
                if is_shift {
                    let mut state = inner.borrow_mut();
                    let sel = state.nav.selected_index;
                    if sel >= 0 && (sel as usize) < state.rows.len() {
                        let is_normal_tone = !(state.has_recent_row && sel == 0)
                            && state.rows[sel as usize]
                                .item
                                .get("skin_tone_support")
                                .and_then(serde_json::Value::as_bool)
                                .unwrap_or(false);
                        if is_normal_tone {
                            state.nav.expanded_item_index = if state.nav.expanded_item_index == sel
                            {
                                -1
                            } else {
                                sel
                            };
                            state.nav.selected_option_index = 0;
                            drop(state);
                            Self::refresh_styles(inner);
                            Self::scroll_to_selected(inner);
                        }
                    }
                    return glib::Propagation::Stop;
                }
                Self::activate_current(inner);
                glib::Propagation::Stop
            }
            _ => {
                let nav_key = match key {
                    gdk::Key::Down => Some(EmojiNavKey::Down),
                    gdk::Key::Up => Some(EmojiNavKey::Up),
                    gdk::Key::Left => Some(EmojiNavKey::Left),
                    gdk::Key::Right => Some(EmojiNavKey::Right),
                    _ => None,
                };
                let Some(nk) = nav_key else {
                    return glib::Propagation::Proceed;
                };
                let changed = {
                    let mut state = inner.borrow_mut();
                    let s = &mut *state;
                    let total = s.rows.len();
                    let has_recent = s.has_recent_row;
                    let recent_len = s.recent_items.len();
                    let exp_has_tones = s.nav.expanded_item_index >= 0
                        && s.rows
                            .get(s.nav.expanded_item_index as usize)
                            .and_then(|r| r.item.get("skin_tone_support"))
                            .and_then(serde_json::Value::as_bool)
                            .unwrap_or(false);
                    apply_emoji_nav(&mut s.nav, nk, total, has_recent, recent_len, exp_has_tones)
                };
                if changed {
                    Self::refresh_styles(inner);
                    Self::scroll_to_selected(inner);
                }
                glib::Propagation::Stop
            }
        }
    }

    fn load_or_search(inner: &Rc<RefCell<EmojiInner>>, query: &str) {
        let r#gen = {
            let mut state = inner.borrow_mut();
            state.generation = state.generation.wrapping_add(1);
            if let Some(t) = state.debounce_timer.take() {
                crate::shell::animation::safe_remove_source(t);
            }
            if query.is_empty() && !state.initial_items.is_empty() {
                let initial = state.initial_items.clone();
                state.nav.selected_index = -1;
                state.nav.selected_recent_index = -1;
                drop(state);
                Self::rebuild_list(inner, &initial, true);
                return;
            }
            state.generation
        };

        let search_text = query.trim().to_string();
        let show_recent = search_text.is_empty();
        let delay_ms = if show_recent { 0 } else { 100 };
        let weak = Rc::downgrade(inner);
        let timer = glib::timeout_add_local_once(Duration::from_millis(delay_ms), move || {
            let Some(inner) = weak.upgrade() else {
                return;
            };
            inner.borrow_mut().debounce_timer = None;
            let (method, params) = if search_text.is_empty() {
                (
                    "emoji.list",
                    serde_json::json!({ "offset": 0, "limit": 50 }),
                )
            } else {
                (
                    "emoji.search",
                    serde_json::json!({ "query": search_text, "limit": 60 }),
                )
            };
            let weak_res = Rc::downgrade(&inner);
            crate::shell::backend::async_call(method, params, move |res| {
                let Some(inner) = weak_res.upgrade() else {
                    return;
                };
                if inner.borrow().generation != r#gen {
                    return;
                }
                let Ok(val) = res else {
                    return;
                };
                let Some(items) = val.as_array().cloned() else {
                    return;
                };
                {
                    let mut state = inner.borrow_mut();
                    if show_recent {
                        state.initial_items = items.clone();
                        state.nav.selected_index = -1;
                    } else {
                        state.nav.selected_index = if items.is_empty() { -1 } else { 0 };
                    }
                    state.nav.selected_recent_index = -1;
                    state.nav.expanded_item_index = -1;
                }
                Self::rebuild_list(&inner, &items, show_recent);
            });
        });
        inner.borrow_mut().debounce_timer = Some(timer);
    }

    fn rebuild_list(
        inner: &Rc<RefCell<EmojiInner>>,
        items: &[serde_json::Value],
        _show_recent: bool,
    ) {
        let list = {
            let mut state = inner.borrow_mut();
            while let Some(child) = state.list.first_child() {
                state.list.remove(&child);
            }
            state.rows.clear();
            state.has_recent_row = false;
            state.list.clone()
        };

        let mut row_widgets = Vec::new();
        for item in items.iter().take(60) {
            let row_idx = row_widgets.len();
            if let Some(rw) = Self::build_normal_emoji_row(inner, item, row_idx) {
                list.append(&rw.row);
                row_widgets.push(rw);
            }
        }

        inner.borrow_mut().rows = row_widgets;
        Self::refresh_styles(inner);
    }

    fn build_normal_emoji_row(
        inner: &Rc<RefCell<EmojiInner>>,
        item: &serde_json::Value,
        row_idx: usize,
    ) -> Option<EmojiRowWidgets> {
        let spec = extract_emoji_row_spec(item)?;
        let symbol = spec.symbol;
        let search_label = spec.label;
        let supports_tones = spec.supports_tones;

        let row = ListBoxRow::new();
        row.set_activatable(false);
        row.set_focusable(false);
        row.add_css_class("emoji-list-row");

        let outer_box = Box::new(Orientation::Vertical, 0);
        outer_box.add_css_class("launcher-row");
        outer_box.set_overflow(gtk4::Overflow::Hidden);

        // so `size_request` doesn't stack with margins to 64px.
        let header = Box::new(Orientation::Horizontal, 8);
        header.set_size_request(-1, ROW_BASE_HEIGHT);
        header.set_margin_start(8);
        header.set_margin_end(8);

        let icon_pill = CenterBox::new();
        icon_pill.set_size_request(ICON_PILL_SIZE, ICON_PILL_SIZE);
        icon_pill.set_hexpand(false);
        icon_pill.set_vexpand(false);
        icon_pill.set_halign(gtk4::Align::Start);
        icon_pill.set_valign(gtk4::Align::Center);
        icon_pill.add_css_class("emoji-icon-pill");
        let glyph = Label::new(Some(symbol));
        glyph.set_halign(gtk4::Align::Center);
        glyph.set_valign(gtk4::Align::Center);
        glyph.add_css_class("emoji-glyph-24");
        icon_pill.set_center_widget(Some(&glyph));
        header.append(&icon_pill);

        let title = Label::new(Some(search_label));
        title.set_hexpand(true);
        title.set_halign(gtk4::Align::Start);
        title.set_valign(gtk4::Align::Center);
        title.set_ellipsize(gtk4::pango::EllipsizeMode::End);
        title.add_css_class("launcher-row-title");
        header.append(&title);

        let motion = EventControllerMotion::new();
        let weak_h = Rc::downgrade(inner);
        motion.connect_enter(move |_, _, _| {
            if let Some(inner) = weak_h.upgrade() {
                let changed = {
                    let mut state = inner.borrow_mut();
                    if state.nav.selected_index != row_idx as i32 {
                        state.nav.selected_index = row_idx as i32;
                        state.nav.selected_recent_index = -1;
                        true
                    } else {
                        false
                    }
                };
                if changed {
                    Self::refresh_styles(&inner);
                }
            }
        });
        header.add_controller(motion);

        let click = GestureClick::new();
        click.set_button(gdk::BUTTON_PRIMARY);
        let weak_c = Rc::downgrade(inner);
        let record = item.clone();
        click.connect_released(move |_, _, _, _| {
            let Some(inner) = weak_c.upgrade() else {
                return;
            };
            if supports_tones {
                {
                    let mut state = inner.borrow_mut();
                    state.nav.selected_index = row_idx as i32;
                    state.nav.expanded_item_index =
                        if state.nav.expanded_item_index == row_idx as i32 {
                            -1
                        } else {
                            row_idx as i32
                        };
                    state.nav.selected_option_index = 0;
                }
                Self::refresh_styles(&inner);
                Self::scroll_to_selected(&inner);
            } else {
                Self::copy_emoji(&inner, &record, "");
            }
        });
        header.add_controller(click);
        outer_box.append(&header);

        let revealer = Revealer::new();
        revealer.set_transition_type(RevealerTransitionType::SlideDown);
        revealer.set_transition_duration(crate::shell::animation::Motion::load().duration(1.0));
        revealer.set_reveal_child(false);

        let mut tones = Vec::new();
        if supports_tones {
            let tones_scroll = ScrolledWindow::new();
            tones_scroll.set_margin_start(8);
            tones_scroll.set_margin_end(8);
            tones_scroll.set_margin_bottom(8);
            tones_scroll.set_margin_top(4);
            tones_scroll.set_hscrollbar_policy(gtk4::PolicyType::Never);
            tones_scroll.set_size_request(-1, SKIN_TONE_ROW_HEIGHT * SKIN_TONE_VISIBLE_COUNT);
            tones_scroll.add_css_class("launcher-options-box");

            let tones_col = Box::new(Orientation::Vertical, 0);
            for (t_idx, (tone_name, modifier)) in SKIN_TONES.iter().enumerate() {
                let tone_row = Box::new(Orientation::Horizontal, 8);
                tone_row.set_size_request(-1, SKIN_TONE_ROW_HEIGHT);
                tone_row.add_css_class("launcher-opt-row");

                let inner_row = Box::new(Orientation::Horizontal, 8);
                inner_row.set_margin_start(8);
                inner_row.set_margin_end(8);
                inner_row.set_margin_top(8);
                inner_row.set_margin_bottom(8);

                let g_lbl = Label::new(Some(&format!("{symbol}{modifier}")));
                g_lbl.add_css_class("emoji-glyph-20");
                let n_lbl = Label::new(Some(tone_name));
                n_lbl.set_hexpand(true);
                n_lbl.set_halign(gtk4::Align::Start);
                n_lbl.add_css_class("launcher-opt-text");
                inner_row.append(&g_lbl);
                inner_row.append(&n_lbl);
                tone_row.append(&inner_row);

                let t_motion = EventControllerMotion::new();
                let weak_tm = Rc::downgrade(inner);
                t_motion.connect_enter(move |_, _, _| {
                    if let Some(inner) = weak_tm.upgrade() {
                        {
                            let mut state = inner.borrow_mut();
                            state.nav.selected_option_index = t_idx as i32;
                        }
                        Self::refresh_styles(&inner);
                    }
                });
                tone_row.add_controller(t_motion);

                let t_click = GestureClick::new();
                t_click.set_button(gdk::BUTTON_PRIMARY);
                let weak_tc = Rc::downgrade(inner);
                let record_tc = item.clone();
                let mod_str = (*modifier).to_string();
                t_click.connect_released(move |_, _, _, _| {
                    if let Some(inner) = weak_tc.upgrade() {
                        Self::copy_emoji(&inner, &record_tc, &mod_str);
                    }
                });
                tone_row.add_controller(t_click);

                tones_col.append(&tone_row);
                tones.push(ToneWidgets { row_box: tone_row });
            }
            tones_scroll.set_child(Some(&tones_col));
            revealer.set_child(Some(&tones_scroll));
            outer_box.append(&revealer);
        }

        row.set_child(Some(&outer_box));
        Some(EmojiRowWidgets {
            item: item.clone(),
            row,
            outer_box,
            revealer,
            tones,
        })
    }

    fn refresh_styles(inner: &Rc<RefCell<EmojiInner>>) {
        let state = inner.borrow();
        let sel = state.nav.selected_index;
        let exp = state.nav.expanded_item_index;
        let sel_opt = state.nav.selected_option_index;

        for (idx, rw) in state.rows.iter().enumerate() {
            if state.has_recent_row && idx == 0 {
                continue;
            }
            let idx_i32 = idx as i32;
            let is_exp = idx_i32 == exp;
            let is_sel = idx_i32 == sel && !is_exp;
            if is_exp {
                rw.outer_box.add_css_class("expanded");
                rw.outer_box.remove_css_class("selected");
            } else if is_sel {
                rw.outer_box.add_css_class("selected");
                rw.outer_box.remove_css_class("expanded");
            } else {
                rw.outer_box.remove_css_class("selected");
                rw.outer_box.remove_css_class("expanded");
            }
            rw.revealer.set_reveal_child(is_exp);

            for (t_idx, tone) in rw.tones.iter().enumerate() {
                if is_exp && t_idx as i32 == sel_opt {
                    tone.row_box.add_css_class("opt-primary");
                    tone.row_box.add_css_class("active");
                } else {
                    tone.row_box.remove_css_class("opt-primary");
                    tone.row_box.remove_css_class("active");
                }
            }
        }
    }

    fn scroll_to_selected(inner: &Rc<RefCell<EmojiInner>>) {
        let state = inner.borrow();
        let idx = state.nav.selected_index;
        if idx < 0 {
            state.scrolled.vadjustment().set_value(0.0);
            return;
        }
        let exp_h = f64::from(row_total_height(true, true));
        let mut y = 0.0;
        for i in 0..idx {
            y += if i == state.nav.expanded_item_index {
                exp_h
            } else {
                f64::from(row_total_height(false, false))
            };
        }
        let h = if idx == state.nav.expanded_item_index {
            exp_h
        } else {
            f64::from(row_total_height(false, false))
        };
        let adj = state.scrolled.vadjustment();
        let top = adj.value();
        let page = adj.page_size().max(ROW_BASE_HEIGHT as f64);
        if y < top {
            adj.set_value(y);
        } else if y + h > top + page {
            adj.set_value((y + h - page).max(0.0));
        }
    }

    fn activate_current(inner: &Rc<RefCell<EmojiInner>>) {
        let (record, modifier) = {
            let state = inner.borrow();
            if state.nav.expanded_item_index >= 0 {
                let Some(rw) = state.rows.get(state.nav.expanded_item_index as usize) else {
                    return;
                };
                let modifier = SKIN_TONES
                    .get(state.nav.selected_option_index as usize)
                    .map(|(_, m)| *m)
                    .unwrap_or("");
                (rw.item.clone(), modifier)
            } else if state.has_recent_row && state.nav.selected_index == 0 {
                let r_idx = state.nav.selected_recent_index;
                if r_idx < 0 || (r_idx as usize) >= state.recent_items.len() {
                    return;
                }
                (state.recent_items[r_idx as usize].clone(), "")
            } else if state.nav.selected_index >= 0 {
                let Some(rw) = state.rows.get(state.nav.selected_index as usize) else {
                    return;
                };
                (rw.item.clone(), "")
            } else {
                return;
            }
        };
        Self::copy_emoji(inner, &record, modifier);
    }

    fn copy_emoji(inner: &Rc<RefCell<EmojiInner>>, record: &serde_json::Value, modifier: &str) {
        let base_emoji = record
            .get("emoji")
            .and_then(serde_json::Value::as_str)
            .unwrap_or("");
        if base_emoji.is_empty() {
            return;
        }
        let emoji_to_copy = format!("{base_emoji}{modifier}");
        let mut recent_record = record.clone();
        if let Some(obj) = recent_record.as_object_mut() {
            obj.insert(
                "emoji".into(),
                serde_json::Value::String(emoji_to_copy.clone()),
            );
            if !modifier.is_empty() {
                let tone = skin_tone_name(modifier);
                let name = obj
                    .get("name")
                    .and_then(serde_json::Value::as_str)
                    .unwrap_or("")
                    .to_owned();
                obj.insert(
                    "name".into(),
                    serde_json::Value::String(format!("{name} ({tone})")),
                );
                let slug = obj
                    .get("slug")
                    .and_then(serde_json::Value::as_str)
                    .unwrap_or("")
                    .to_owned();
                obj.insert(
                    "search".into(),
                    serde_json::Value::String(format!("{name} {slug} {tone}")),
                );
            }
        }
        Self::record_recent_emoji(&recent_record);
        (inner.borrow().on_dismiss)();

        let text = emoji_to_copy.clone();
        crate::shell::backend::async_call(
            "clipboard.emojiType",
            serde_json::json!({ "emoji": emoji_to_copy, "defer": true }),
            move |res| {
                let copied = res
                    .ok()
                    .and_then(|v| v.get("copied").and_then(serde_json::Value::as_bool))
                    .unwrap_or(false);
                if !copied {
                    return;
                }
                glib::timeout_add_local_once(Duration::from_millis(350), move || {
                    crate::shell::backend::async_call(
                        "input.type",
                        serde_json::json!({ "text": text }),
                        |_| {},
                    );
                });
            },
        );
    }

    fn recent_emojis_path() -> PathBuf {
        crate::shared::paths::home_dir().join(".cache/wiredos/emojis.json")
    }

    fn load_recent_emojis() -> Vec<serde_json::Value> {
        fs::read_to_string(Self::recent_emojis_path())
            .ok()
            .and_then(|raw| serde_json::from_str::<Vec<serde_json::Value>>(&raw).ok())
            .unwrap_or_default()
    }

    fn clear_recent_emojis() {
        let path = Self::recent_emojis_path();
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let temp = path.with_extension("json.tmp");
        if fs::write(&temp, b"[]").is_ok() {
            let _ = fs::rename(temp, path);
        }
    }

    fn record_recent_emoji(item: &serde_json::Value) {
        let emoji = item
            .get("emoji")
            .and_then(serde_json::Value::as_str)
            .unwrap_or("");
        if emoji.is_empty() {
            return;
        }
        let mut recent = Self::load_recent_emojis();
        let prev_usage = recent
            .iter()
            .find(|e| e.get("emoji").and_then(serde_json::Value::as_str) == Some(emoji))
            .and_then(|e| e.get("usage").and_then(serde_json::Value::as_u64))
            .unwrap_or(0);
        recent.retain(|e| e.get("emoji").and_then(serde_json::Value::as_str) != Some(emoji));
        let mut selected = item.as_object().cloned().unwrap_or_default();
        selected.insert("usage".into(), serde_json::Value::from(prev_usage + 1));
        selected.insert(
            "lastUsed".into(),
            serde_json::Value::from(
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap_or_default()
                    .as_millis() as u64,
            ),
        );
        recent.push(serde_json::Value::Object(selected));
        recent.sort_by(|a, b| {
            let au = a
                .get("usage")
                .and_then(serde_json::Value::as_u64)
                .unwrap_or(0);
            let bu = b
                .get("usage")
                .and_then(serde_json::Value::as_u64)
                .unwrap_or(0);
            let at = a
                .get("lastUsed")
                .and_then(serde_json::Value::as_u64)
                .unwrap_or(0);
            let bt = b
                .get("lastUsed")
                .and_then(serde_json::Value::as_u64)
                .unwrap_or(0);
            bu.cmp(&au).then_with(|| bt.cmp(&at))
        });
        recent.truncate(50);
        let path = Self::recent_emojis_path();
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        if let Ok(data) = serde_json::to_vec_pretty(&recent) {
            let temp = path.with_extension("json.tmp");
            if fs::write(&temp, data).is_ok() {
                let _ = fs::rename(temp, path);
            }
        }
    }
}

#[cfg(test)]
#[path = "../../../test/surfaces/launcher/emoji_tab/tests.rs"]
mod tests;
