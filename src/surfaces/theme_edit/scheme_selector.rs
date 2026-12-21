//! color-preset picker hosted on the right of the dashboard `WallpapersTab`
//! expanded list paints above the content below).
//!
//! - root 200 wide (:150), height 48 collapsed / 172 expanded
//!   (`40 + 4 + 120 + 8`, :151); outer margins 4 (:169), spacing 4
//!   (:175, :340).
//! - top row: scheme button (height 40, :180) + light switch 72×40
//!   (:280-281), spacing 4 (:175).
//! - list section: height 120 = 3 rows × 40 (:344, :377), topMargin 4
//!   (:345); custom scrollbar 8 wide (:477) × 88 high (:478), vcenter
//!   (:479).
//! - switch thumb 36×36 (:320-321), radius `Styling.radius(-2)` (:322),
//!   x = 2 (light) / 36 (dark) (:323); sun margin-left 10 (:298), moon
//!   margin-right 8 (:310), both 20px (:303, :314).
//!
//! Behaviour:
//! - model = 8 Matugen schemes (:14) + scanned color presets (:15, :28-34);
//!   scheme labels via `wallpapers.scheme_*` i18n keys (:120-132).
//! - selection = `activeColorPreset` first, else `matugenScheme` (:87-114);
//!   button label = preset name | scheme display name | `select_scheme`
//!   (:134-147).
//! - row click applies + collapses (:380-389, :422-433) without emitting
//!   Return applies WITHOUT collapsing (:243-252); hover selects while not
//!   scrolling (:413-421).
//! - keyboard map (:202-262): Tab/Shift+Tab hand focus back to the host,
//!   Space toggles, Left/Right set light mode, Up/Down move the selection
//!   (list keeps it in range — `ApplyRange`, :359-361), Escape collapses and
//!   signals the host.
//! - focus loss collapses like `onActiveFocusChanged` (:184-191).
//! - 50ms position timer centres the selected row after opening (:62-69).
//! - animations: list height/margin/opacity `animDuration` `OutQuart`
//!   (:153-159, :451-473); thumb x 200ms `OutCubic` (:326-332); row colour
//!   `animDuration/2` `OutQuart` (:404-410); highlight move `animDuration/2`
//!   `enabled: Config.animDuration > 0`) — `AnimTrack` snaps at duration 0.
//!
//! `Layout.preferredHeight: 48`) and paints above the `FilterBar` via `z: 1000`
//! this port grows the widget slot (48 → 172) via a measured `gtk4::Overlay`
//! child instead — the layout below is pushed down rather than overpainted. The

// wide instead of littering every function; behavioural lints stay enabled.
#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss,
    clippy::cast_lossless,
    clippy::too_many_lines
)]

use crate::components::draw_styled_rect;
use crate::shell::animation::{AnimTrack, EasingCurve, Motion};
use crate::shell::config::WiredConfig;
use crate::shell::i18n;
use crate::shell::icons::{self, FONT};
use crate::surfaces::network::wifi::rounded_rect;
use crate::theme::{ThemePalette, parse_hex_rgb, styling_radius};
use gtk4::gdk;
use gtk4::prelude::*;
use gtk4::{
    DrawingArea, EventControllerFocus, EventControllerKey, EventControllerMotion, GestureClick,
    GestureDrag, Overlay, glib,
};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

const WIDTH: i32 = 200;
const PAD: f64 = 4.0;
const GAP: f64 = 4.0;
const ROW_H: f64 = 40.0;
const TOP_ROW_H: f64 = 40.0;
const SWITCH_W: f64 = 72.0;
const SWITCH_H: f64 = 40.0;
const THUMB: f64 = 36.0;
const LIST_H: f64 = 120.0;
const SCROLL_W: f64 = 8.0;
const SCROLL_H: f64 = 88.0;
const POS_TIMER_MS: u64 = 50;
const TICK_MS: u64 = 16;
/// suppresses `onClicked` after a real drag).
const CLICK_SLOP: f64 = 4.0;

const MATUGEN_SCHEMES: [&str; 8] = [
    "scheme-content",
    "scheme-expressive",
    "scheme-fidelity",
    "scheme-fruit-salad",
    "scheme-monochrome",
    "scheme-neutral",
    "scheme-rainbow",
    "scheme-tonal-spot",
];

fn scheme_i18n_key(scheme: &str) -> &'static str {
    match scheme {
        "scheme-content" => "wallpapers.scheme_content",
        "scheme-expressive" => "wallpapers.scheme_expressive",
        "scheme-fidelity" => "wallpapers.scheme_fidelity",
        "scheme-fruit-salad" => "wallpapers.scheme_fruit_salad",
        "scheme-monochrome" => "wallpapers.scheme_monochrome",
        "scheme-neutral" => "wallpapers.scheme_neutral",
        "scheme-rainbow" => "wallpapers.scheme_rainbow",
        _ => "wallpapers.scheme_tonal_spot",
    }
}

/// One list entry: a Matugen scheme or a scanned color preset
#[derive(Clone)]
enum Entry {
    Matugen(&'static str),
    Preset(String),
}

impl Entry {
    /// `getSchemeDisplayName` (:120-132): presets keep their name, schemes
    /// resolve through i18n at draw time (language can change live); unknown
    /// schemes fall back to the raw id (`map[scheme] || scheme`, :131).
    fn label(&self) -> String {
        match self {
            Self::Matugen(id) => {
                if MATUGEN_SCHEMES.contains(id) {
                    i18n::t(scheme_i18n_key(id))
                } else {
                    (*id).to_owned()
                }
            }
            Self::Preset(name) => name.clone(),
        }
    }
}

type Callback = Rc<RefCell<Option<Rc<dyn Fn()>>>>;

pub struct SchemeSelector {
    root: Overlay,
    outer_bg: DrawingArea,
    btn_area: DrawingArea,
    switch_area: DrawingArea,
    list_area: DrawingArea,
    scroll_area: DrawingArea,

    entries: RefCell<Vec<Entry>>,
    selected: Cell<i32>,
    expanded: Cell<bool>,
    keyboard_nav: Cell<bool>,
    focused: Cell<bool>,
    light: Cell<bool>,
    content_y: Cell<f64>,
    scrolling: Cell<bool>,
    drag_start_y: Cell<f64>,
    drag_offset_y: Cell<f64>,
    scroll_base_y: Cell<f64>,
    last_motion_y: Cell<f64>,

    /// List section height / topMargin / opacity (`animDuration` `OutQuart`).
    h_track: RefCell<AnimTrack>,
    m_track: RefCell<AnimTrack>,
    o_track: RefCell<AnimTrack>,
    /// Switch thumb x: 2 (light) ↔ 36 (dark), 200ms `OutCubic` (:326-332).
    thumb_track: RefCell<AnimTrack>,
    /// Highlight y (selected row × `ROW_H`), `animDuration/2` (:444-447).
    hl_track: RefCell<AnimTrack>,
    /// Per-row colour factor 0→1 (overSurface→primary), `animDuration/2`
    /// `OutQuart` (:404-410).
    row_colors: RefCell<Vec<AnimTrack>>,
    tick: RefCell<Option<glib::SourceId>>,
    pos_timer: RefCell<Option<glib::SourceId>>,
    /// Weak self-reference for timer/tick callbacks (populated in `new`).
    me: RefCell<Option<std::rc::Weak<SchemeSelector>>>,

    on_closed: Callback,
    on_escape: Callback,
    on_tab: Callback,
    on_shift_tab: Callback,
}

impl SchemeSelector {
    pub fn new() -> Rc<Self> {
        let light = WiredConfig::qml_theme_bool("lightMode", false);

        let root = Overlay::new();
        root.set_size_request(WIDTH, -1);

        // `outer_bg` is the growing `StyledRect` pane (:161-164); as the root
        // child it fills the root. The measured `content` overlay below drives
        // the root's natural size (48 collapsed ↔ 172 expanded), so the widget
        // overflows the fixed 48px parent slot and paints above the FilterBar
        // widget's allocation, so this port grows the slot instead (layout
        // pushes down) — the only pixel-faithful option without a popover.
        let outer_bg = DrawingArea::new();
        outer_bg.set_hexpand(true);
        outer_bg.set_vexpand(true);
        root.set_child(Some(&outer_bg));

        // `ColumnLayout { anchors.fill; margins: 4; spacing: 0 }` (:166-170).
        let content = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
        content.set_margin_start(PAD as i32);
        content.set_margin_end(PAD as i32);
        content.set_margin_top(PAD as i32);
        content.set_margin_bottom(PAD as i32);
        content.set_hexpand(true);

        // `RowLayout { spacing: 4 }` (:173-175) — button + light switch.
        let top_row = gtk4::Box::new(gtk4::Orientation::Horizontal, GAP as i32);
        top_row.set_size_request(-1, TOP_ROW_H as i32);

        // Scheme button (:177-277): focusable, drawn manually.
        let btn_area = DrawingArea::new();
        btn_area.set_hexpand(true);
        btn_area.set_size_request(-1, TOP_ROW_H as i32);
        btn_area.set_can_focus(true);

        // Light switch (:279-335): 72×40, no focus (`Qt.NoFocus`).
        let switch_area = DrawingArea::new();
        switch_area.set_size_request(SWITCH_W as i32, SWITCH_H as i32);
        switch_area.set_valign(gtk4::Align::Center);

        top_row.append(&btn_area);
        top_row.append(&switch_area);

        // List section (:338-506): clipping list + custom scrollbar. The
        // `list_section` RowLayout is a plain container; the collapse animation
        // lives on `list_area` (the `ClippingRectangle` equivalent).
        let list_section = gtk4::Box::new(gtk4::Orientation::Horizontal, GAP as i32);

        let list_area = DrawingArea::new();
        list_area.set_hexpand(true);
        // Starts collapsed (height 0, no top margin, transparent); the h/m/o
        // tracks animate these on expand.
        list_area.set_size_request(-1, 0);
        list_area.set_margin_top(0);
        list_area.set_opacity(0.0);

        let scroll_area = DrawingArea::new();
        scroll_area.set_size_request(SCROLL_W as i32, SCROLL_H as i32);
        scroll_area.set_valign(gtk4::Align::Center);
        scroll_area.set_visible(false);

        list_section.append(&list_area);
        list_section.append(&scroll_area);

        content.append(&top_row);
        content.append(&list_section);

        // Measured overlay: the root dimensions to the content, so the
        // expansion animation (list height/margin/opacity tracks) resizes the
        // whole widget rather than overflowing a clipped 48px box.
        root.add_overlay(&content);
        root.set_measure_overlay(&content, true);

        let selector = Rc::new(Self {
            root: root.clone(),
            outer_bg: outer_bg.clone(),
            btn_area: btn_area.clone(),
            switch_area: switch_area.clone(),
            list_area: list_area.clone(),
            scroll_area: scroll_area.clone(),
            entries: RefCell::new(Vec::new()),
            selected: Cell::new(-1),
            expanded: Cell::new(false),
            keyboard_nav: Cell::new(false),
            focused: Cell::new(false),
            light: Cell::new(light),
            content_y: Cell::new(0.0),
            scrolling: Cell::new(false),
            drag_start_y: Cell::new(0.0),
            drag_offset_y: Cell::new(0.0),
            scroll_base_y: Cell::new(0.0),
            last_motion_y: Cell::new(0.0),
            h_track: RefCell::new(AnimTrack::new(0.0, EasingCurve::OutQuart)),
            m_track: RefCell::new(AnimTrack::new(0.0, EasingCurve::OutQuart)),
            o_track: RefCell::new(AnimTrack::new(0.0, EasingCurve::OutQuart)),
            thumb_track: RefCell::new(AnimTrack::new(
                if light { 2.0 } else { 36.0 },
                EasingCurve::OutCubic,
            )),
            hl_track: RefCell::new(AnimTrack::new(0.0, EasingCurve::OutQuart)),
            row_colors: RefCell::new(Vec::new()),
            tick: RefCell::new(None),
            pos_timer: RefCell::new(None),
            me: RefCell::new(None),
            on_closed: Rc::new(RefCell::new(None)),
            on_escape: Rc::new(RefCell::new(None)),
            on_tab: Rc::new(RefCell::new(None)),
            on_shift_tab: Rc::new(RefCell::new(None)),
        });

        *selector.me.borrow_mut() = Some(Rc::downgrade(&selector));
        selector.connect_controllers(&Rc::downgrade(&selector));
        selector.refresh_presets();
        selector.refresh_selection();
        selector.update_scroll_visibility();
        selector.queue_paint();
        selector
    }

    pub fn widget(&self) -> &Overlay {
        &self.root
    }

    /// `signal schemeSelectorClosed` (:42).
    pub fn set_on_closed(&self, cb: Rc<dyn Fn()>) {
        *self.on_closed.borrow_mut() = Some(cb);
    }

    /// `signal escapePressedOnScheme` (:43).
    pub fn set_on_escape(&self, cb: Rc<dyn Fn()>) {
        *self.on_escape.borrow_mut() = Some(cb);
    }

    /// `openAndFocus()` (:47-54): expand, refresh selection, arm keyboard
    /// navigation, focus the button, then centre the list after 50ms. Called
    /// `WallpapersTab` focus chain is ported (DB row 229).
    pub fn open_and_focus(&self) {
        self.set_expanded(true);
        self.refresh_selection();
        self.keyboard_nav.set(true);
        self.focused.set(true);
        self.btn_area.grab_focus();
        self.restart_pos_timer();
    }

    /// Rescan color presets (`GlobalStates.wallpaperManager.colorPresets`,
    /// :15) and rebuild the model + per-row colour tracks.
    pub fn refresh_presets(&self) {
        let mut entries: Vec<Entry> = MATUGEN_SCHEMES
            .iter()
            .map(|id| Entry::Matugen(id))
            .collect();
        for name in crate::surfaces::wallpaper::scan_color_presets() {
            entries.push(Entry::Preset(name));
        }
        *self.entries.borrow_mut() = entries;
        let count = self.entries.borrow().len();
        *self.row_colors.borrow_mut() = (0..count)
            .map(|_| AnimTrack::new(0.0, EasingCurve::OutQuart))
            .collect();
        self.update_scroll_visibility();
        self.list_area.queue_draw();
    }

    /// `updateSelectedIndex()` (:87-114): active preset wins, else the active
    /// Matugen scheme; keeps the previous index when neither resolves.
    pub fn refresh_selection(&self) {
        let entries = self.entries.borrow();
        let active_preset = crate::surfaces::wallpaper::wallpaper_cache_string("activeColorPreset");
        let active_matugen = crate::surfaces::wallpaper::wallpaper_cache_string("matugenScheme");
        let mut index = -1i32;
        if !active_preset.is_empty() {
            index = entries
                .iter()
                .position(|e| matches!(e, Entry::Preset(n) if n == &active_preset))
                .map_or(-1, |i| i as i32);
        } else if !active_matugen.is_empty() {
            index = entries
                .iter()
                .position(|e| matches!(e, Entry::Matugen(id) if *id == active_matugen))
                .map_or(-1, |i| i as i32);
        }
        drop(entries);
        if index != -1 {
            self.selected.set(index);
            // Colour tracks follow the new selection instantly (no animation
            let mut colors = self.row_colors.borrow_mut();
            for (i, track) in colors.iter_mut().enumerate() {
                let target = if i as i32 == index { 1.0 } else { 0.0 };
                track.current = target;
                track.from = target;
                track.target = target;
                track.active = false;
            }
            drop(colors);
            self.hl_track.borrow_mut().current = index as f64 * ROW_H;
        }
        self.btn_area.queue_draw();
        self.list_area.queue_draw();
    }

    // ── Internal state transitions ────────────────────────────────────────

    fn set_expanded(&self, expanded: bool) {
        if self.expanded.get() == expanded {
            return;
        }
        self.expanded.set(expanded);
        let dur = Motion::load().duration(1.0);
        let now = glib::monotonic_time();
        let height = if expanded { LIST_H } else { 0.0 };
        let margin = if expanded { GAP } else { 0.0 };
        let opacity = if expanded { 1.0 } else { 0.0 };
        let mut needs = false;
        needs |= self.h_track.borrow_mut().set_target(height, dur, now);
        needs |= self.m_track.borrow_mut().set_target(margin, dur, now);
        needs |= self.o_track.borrow_mut().set_target(opacity, dur, now);
        if needs {
            self.start_tick();
        } else {
            self.apply_frame();
        }
        self.update_scroll_visibility();
        self.list_area.queue_draw();
    }

    fn toggle_expanded(&self) {
        let expanded = !self.expanded.get();
        self.set_expanded(expanded);
        if expanded {
            self.refresh_selection();
            self.restart_pos_timer();
        }
    }

    /// Arrow/hover selection change (:231-242, :413-421): animate the two
    /// colour tracks + highlight move, keep the row inside the viewport
    /// (`ApplyRange`, :359-361).
    fn set_selected(&self, index: i32) {
        let count = self.entries.borrow().len() as i32;
        if index < 0 || index >= count || index == self.selected.get() {
            return;
        }
        let old = self.selected.get();
        self.selected.set(index);
        let dur = Motion::load().duration(0.5);
        let now = glib::monotonic_time();
        let mut needs = false;
        {
            let mut colors = self.row_colors.borrow_mut();
            if let Some(track) = colors.get_mut(old as usize) {
                needs |= track.set_target(0.0, dur, now);
            }
            if let Some(track) = colors.get_mut(index as usize) {
                needs |= track.set_target(1.0, dur, now);
            }
        }
        needs |= self
            .hl_track
            .borrow_mut()
            .set_target(index as f64 * ROW_H, dur, now);
        if needs {
            self.start_tick();
        }
        self.ensure_visible(index);
        self.list_area.queue_draw();
    }

    /// `ApplyRange` with `preferredHighlightBegin/End` 0..height).
    fn ensure_visible(&self, index: i32) {
        let max_y = self.max_content_y();
        let row_top = index as f64 * ROW_H;
        let mut y = self.content_y.get();
        if row_top < y {
            y = row_top;
        }
        if row_top + ROW_H > y + LIST_H {
            y = row_top + ROW_H - LIST_H;
        }
        self.content_y.set(y.clamp(0.0, max_y));
        self.list_area.queue_draw();
        self.scroll_area.queue_draw();
    }

    /// `positionViewAtIndex(selected, ListView.Center)` (:56-60).
    fn center_selected(&self) {
        let index = self.selected.get();
        if index < 0 {
            return;
        }
        let max_y = self.max_content_y();
        let target = (index as f64 * ROW_H + ROW_H / 2.0 - LIST_H / 2.0).clamp(0.0, max_y);
        self.content_y.set(target);
        self.list_area.queue_draw();
        self.scroll_area.queue_draw();
    }

    fn max_content_y(&self) -> f64 {
        let content_h = self.content_height();
        (content_h - LIST_H).max(0.0)
    }

    fn content_height(&self) -> f64 {
        self.entries.borrow().len() as f64 * ROW_H
    }

    /// `visible: schemeListView.contentHeight > schemeListView.height`
    /// (:481), gated on `expanded` so the scrollbar reserves no space while
    fn update_scroll_visibility(&self) {
        self.scroll_area
            .set_visible(self.expanded.get() && self.content_height() > LIST_H);
    }

    /// Apply the selected entry: preset → `setColorPreset`, scheme →
    /// `setMatugenScheme` (:243-252, :380-389, :422-433). `collapse`
    /// distinguishes click (closes, no signal) from Return (stays open).
    fn apply_selected(&self, collapse: bool) {
        let index = self.selected.get();
        if index < 0 {
            return;
        }
        let entry = self.entries.borrow().get(index as usize).cloned();
        let Some(entry) = entry else { return };
        let result = match &entry {
            Entry::Preset(name) => crate::surfaces::wallpaper::set_active_color_preset(name),
            Entry::Matugen(id) => crate::surfaces::wallpaper::set_matugen_scheme(id),
        };
        if result.is_err() {
            return;
        }
        self.refresh_selection();
        if collapse {
            // `onActiveFocusChanged` clears navigation and collapses;
            // `schemeSelectorClosed` is NOT emitted here (:387).
            self.keyboard_nav.set(false);
            self.focused.set(false);
            self.set_expanded(false);
        }
    }

    /// Switch toggle / Left / Right keys: persist light mode and re-run
    /// Matugen (`Config.theme.lightMode` setter, :224-228, :285-287).
    fn set_light(&self, light: bool) {
        if self.light.get() == light {
            return;
        }
        self.light.set(light);
        let _ = crate::surfaces::wallpaper::set_light_mode(light);
        let dur = 200u32; // `Behavior on x { duration: 200 }` (:329)
        let now = glib::monotonic_time();
        let target = if light { 2.0 } else { 36.0 };
        if self.thumb_track.borrow_mut().set_target(target, dur, now) {
            self.start_tick();
        }
        self.switch_area.queue_draw();
    }

    // ── Paint ─────────────────────────────────────────────────────────────

    fn queue_paint(&self) {
        self.outer_bg.queue_draw();
        self.btn_area.queue_draw();
        self.switch_area.queue_draw();
        self.list_area.queue_draw();
        self.scroll_area.queue_draw();
    }

    /// `variant: keyboardNavigationActive && schemeButton.activeFocus
    ///  ? "focus" : "pane"` (:162)
    fn variant(&self) -> &'static str {
        if self.keyboard_nav.get() && self.focused.get() {
            "focus"
        } else {
            "pane"
        }
    }

    fn paint_outer(&self, cr: &gtk4::cairo::Context, w: i32, h: i32) {
        let pal = ThemePalette::load();
        let cfg = pal.styled_rect_config(self.variant());
        draw_styled_rect(
            cr,
            f64::from(w),
            f64::from(h),
            styling_radius(4), // `radius: Styling.radius(4)` (:163)
            &cfg,
            -1.0,
            true,
            false,
        );
    }

    /// Scheme button: `Colors.background` radius 0 (:264-267) + label
    /// `Colors.overSurface`, Config font, vcenter, leftPadding 8
    /// (:269-276). Text = `getCurrentDisplayName()` (:134-147).
    #[allow(clippy::many_single_char_names)]
    fn paint_button(cr: &gtk4::cairo::Context, w: i32, h: i32) {
        let pal = ThemePalette::load();
        let wf = f64::from(w);
        let hf = f64::from(h);
        let r = hf * 0.5;
        let btn_cfg = pal.styled_rect_config("internalbg");
        draw_styled_rect(cr, wf, hf, r, &btn_cfg, -1.0, true, false);

        let (r, g, b) = parse_hex_rgb(&pal.over_surface);
        cr.set_source_rgb(r, g, b);
        draw_centered_text(
            cr,
            &Self::current_display_name(),
            &ui_font(),
            f64::from(font_size()),
            false,
            8.0,
            hf / 2.0,
        );
    }

    /// `getCurrentDisplayName()` (:134-147).
    fn current_display_name() -> String {
        let active_preset = crate::surfaces::wallpaper::wallpaper_cache_string("activeColorPreset");
        if !active_preset.is_empty() {
            return active_preset;
        }
        let active_matugen = crate::surfaces::wallpaper::wallpaper_cache_string("matugenScheme");
        if !active_matugen.is_empty() {
            if MATUGEN_SCHEMES.contains(&active_matugen.as_str()) {
                return i18n::t(scheme_i18n_key(&active_matugen));
            }
            return active_matugen;
        }
        i18n::t("wallpapers.select_scheme")
    }

    /// Light switch (:289-334): `Colors.background` radius 0, sun left
    /// (margin 10), moon right (margin 8), 20px Phosphor, thumb 36×36
    /// primary radius(-2) at animated x (thumb under icons: z 0 vs 1).
    fn paint_switch(&self, cr: &gtk4::cairo::Context, w: i32, h: i32) {
        let pal = ThemePalette::load();
        let wf = f64::from(w);
        let hf = f64::from(h);
        let r = hf * 0.5;
        let track_cfg = pal.styled_rect_config("internalbg");
        draw_styled_rect(cr, wf, hf, r, &track_cfg, -1.0, true, false);

        let light = self.light.get();
        let on_thumb = pal.sr_item("primary");

        // Thumb (z: 0, :317-333) — uses StyledRect `primary` so it adapts to every preset.
        let thumb_x = self.thumb_track.borrow().current;
        let thumb_y = (hf - THUMB) / 2.0;
        let thumb_cfg = pal.styled_rect_config("primary");
        let _ = cr.save();
        cr.translate(thumb_x, thumb_y);
        draw_styled_rect(cr, THUMB, THUMB, THUMB / 2.0, &thumb_cfg, -1.0, true, false);
        let _ = cr.restore();

        // Sun: anchors.left margin 10, 20px (:295-304).
        let sun_color = if light {
            &on_thumb
        } else {
            &pal.over_background
        };
        let (sr, sg, sb) = parse_hex_rgb(sun_color);
        cr.set_source_rgb(sr, sg, sb);
        draw_centered_text(cr, icons::SUN, FONT, 20.0, false, 10.0, hf / 2.0);

        // Moon: anchors.right margin 8, 20px (:306-315).
        let moon_color = if light {
            &pal.over_background
        } else {
            &on_thumb
        };
        let (mr, mg, mb) = parse_hex_rgb(moon_color);
        cr.set_source_rgb(mr, mg, mb);
        let moon_w = glyph_width(cr, icons::MOON, FONT, 20.0);
        draw_centered_text(
            cr,
            icons::MOON,
            FONT,
            20.0,
            false,
            wf - 8.0 - moon_w,
            hf / 2.0,
        );
    }

    /// List area: `Colors.background` radius 0 container (:342-348), primary
    /// highlight behind the selected row (z:-1, :437-442), rows 40px with
    /// 8px left padding, colour lerped per selection factor, bold when
    /// selected (:372-411). Content scrolls via `content_y`.
    #[allow(clippy::many_single_char_names)]
    fn paint_list(&self, cr: &gtk4::cairo::Context, w: i32, h: i32) {
        let pal = ThemePalette::load();
        let wf = f64::from(w);
        let hf = f64::from(h);
        let (br, bg, bb) = parse_hex_rgb(&pal.background);
        let r = hf * 0.5;
        rounded_rect(cr, 0.0, 0.0, wf, hf, r);
        cr.set_source_rgb(br, bg, bb);
        let _ = cr.fill();

        let _ = cr.save();
        cr.rectangle(0.0, 0.0, wf, hf);
        cr.clip();

        let selected = self.selected.get();
        if selected >= 0 {
            let hy = self.hl_track.borrow().current - self.content_y.get();
            if hy > -ROW_H && hy < hf {
                let (pr, pg, pb) = parse_hex_rgb(&pal.sr_item("primary"));
                cr.set_source_rgb(pr, pg, pb);
                cr.rectangle(0.0, hy, wf, ROW_H);
                let _ = cr.fill();
            }
        }

        let family = ui_font();
        let px = f64::from(font_size());
        let colors = self.row_colors.borrow();
        let entries = self.entries.borrow();
        let content_y = self.content_y.get();
        let first = (content_y / ROW_H).floor().max(0.0) as usize;
        let last = ((content_y + hf) / ROW_H).ceil().max(0.0) as usize;
        let base = parse_hex_rgb(&pal.over_surface);
        let primary = parse_hex_rgb(&pal.sr_item("primary"));
        for (i, entry) in entries.iter().enumerate() {
            if i < first || i > last {
                continue;
            }
            let row_y = i as f64 * ROW_H - content_y;
            let factor = colors.get(i).map_or(0.0, |t| t.current);
            let r = base.0 + (primary.0 - base.0) * factor;
            let g = base.1 + (primary.1 - base.1) * factor;
            let b = base.2 + (primary.2 - base.2) * factor;
            cr.set_source_rgb(r, g, b);
            draw_centered_text(
                cr,
                &entry.label(),
                &family,
                px,
                selected == i as i32,
                8.0,
                row_y + ROW_H / 2.0,
            );
        }
        let _ = cr.restore();
    }

    /// Custom scrollbar (:476-505): track `Colors.background` radius 0,
    /// thumb primary radius 0; only drawn while visible (content overflows).
    fn paint_scroll(&self, cr: &gtk4::cairo::Context, w: i32, h: i32) {
        let pal = ThemePalette::load();
        let wf = f64::from(w);
        let hf = f64::from(h);
        let (br, bg, bb) = parse_hex_rgb(&pal.background);
        let r = hf * 0.5;
        rounded_rect(cr, 0.0, 0.0, wf, hf, r);
        cr.set_source_rgb(br, bg, bb);
        let _ = cr.fill();

        let content_h = self.content_height();
        if content_h <= LIST_H {
            return;
        }
        let size = LIST_H / content_h;
        let thumb_h = (size * hf).max(8.0);
        let position = self.content_y.get() / content_h;
        let thumb_y = position * (hf - thumb_h);
        let (pr, pg, pb) = parse_hex_rgb(&pal.sr_item("primary"));
        cr.set_source_rgb(pr, pg, pb);
        cr.rectangle(0.0, thumb_y, wf, thumb_h);
        let _ = cr.fill();
    }

    // ── Controllers ───────────────────────────────────────────────────────

    fn connect_controllers(&self, weak: &std::rc::Weak<Self>) {
        // Outer rect paint.
        {
            let w = weak.clone();
            self.outer_bg.set_draw_func(move |_, cr, wd, h| {
                let Some(s) = w.upgrade() else { return };
                s.paint_outer(cr, wd, h);
            });
        }
        // Button paint + click (`onClicked`, :193-200).
        {
            self.btn_area.set_draw_func(move |_, cr, wd, h| {
                Self::paint_button(cr, wd, h);
            });
            let click = GestureClick::new();
            let w2 = weak.clone();
            click.connect_released(move |g, _, _, _| {
                if g.current_button() != gdk::BUTTON_PRIMARY {
                    return;
                }
                let Some(s) = w2.upgrade() else { return };
                s.btn_area.grab_focus();
                s.focused.set(true);
                // `onClicked` (:194): mouse clicks keep `keyboardNavigationActive`
                // false — the "focus" pane variant only appears via
                // `openAndFocus()` (host focus chain, DB row 229).
                s.keyboard_nav.set(false);
                s.toggle_expanded();
            });
            self.btn_area.add_controller(click);
        }
        // Focus loss collapses (`onActiveFocusChanged`, :184-191).
        {
            let focus = EventControllerFocus::new();
            let w = weak.clone();
            focus.connect_leave(move |_| {
                let Some(s) = w.upgrade() else { return };
                s.focused.set(false);
                s.keyboard_nav.set(false);
                if s.expanded.get() {
                    s.set_expanded(false);
                }
                s.outer_bg.queue_draw();
            });
            self.btn_area.add_controller(focus);
        }
        // Switch paint (:289-334).
        {
            let w = weak.clone();
            self.switch_area.set_draw_func(move |_, cr, wd, h| {
                let Some(s) = w.upgrade() else { return };
                s.paint_switch(cr, wd, h);
            });
        }
        // List paint (:342-448).
        {
            let w = weak.clone();
            self.list_area.set_draw_func(move |_, cr, wd, h| {
                let Some(s) = w.upgrade() else { return };
                s.paint_list(cr, wd, h);
            });
        }
        // Scrollbar paint (:486-494).
        {
            let w = weak.clone();
            self.scroll_area.set_draw_func(move |_, cr, wd, h| {
                let Some(s) = w.upgrade() else { return };
                s.paint_scroll(cr, wd, h);
            });
        }
        // Switch click (`onCheckedChanged`, :285-287).
        {
            let click = GestureClick::new();
            let w = weak.clone();
            click.connect_released(move |g, _, _, _| {
                if g.current_button() != gdk::BUTTON_PRIMARY {
                    return;
                }
                let Some(s) = w.upgrade() else { return };
                s.set_light(!s.light.get());
            });
            self.switch_area.add_controller(click);
        }
        // List: one drag controller covers hover-scroll AND click (a drag
        // below the slop scrolls, below CLICK_SLOP counts as a click that
        // applies + collapses, :380-389/:422-433); continuous motion drives
        // hover selection while not scrolling (:413-421, `interactive: true`
        // :356-357).
        {
            let drag = GestureDrag::new();
            let w = weak.clone();
            drag.connect_drag_begin(move |_, _, _| {
                let Some(s) = w.upgrade() else { return };
                s.scrolling.set(true);
                s.scroll_base_y.set(s.content_y.get());
                s.drag_offset_y.set(0.0);
            });
            let w2 = weak.clone();
            drag.connect_drag_update(move |_, _, dy| {
                let Some(s) = w2.upgrade() else { return };
                s.drag_offset_y.set(dy);
                let max_y = s.max_content_y();
                let y = (s.scroll_base_y.get() - dy).clamp(0.0, max_y);
                s.content_y.set(y);
                s.list_area.queue_draw();
                s.scroll_area.queue_draw();
            });
            let w3 = weak.clone();
            drag.connect_drag_end(move |_, _, _| {
                let Some(s) = w3.upgrade() else { return };
                let was_click = s.drag_offset_y.get().abs() < CLICK_SLOP;
                s.scrolling.set(false);
                if was_click {
                    let release_y = s.last_motion_y.get();
                    if let Some(index) = s.row_at(release_y) {
                        s.set_selected(index);
                        s.apply_selected(true);
                    }
                }
            });
            self.list_area.add_controller(drag);

            let motion = EventControllerMotion::new();
            let w4 = weak.clone();
            motion.connect_motion(move |_, _, y| {
                let Some(s) = w4.upgrade() else { return };
                s.last_motion_y.set(y);
                if s.scrolling.get() || !s.expanded.get() {
                    return;
                }
                if let Some(index) = s.row_at(y) {
                    s.set_selected(index);
                }
            });
            self.list_area.add_controller(motion);
        }
        // Scrollbar drag (:496-504): handle position maps to contentY.
        {
            let drag = GestureDrag::new();
            let w = weak.clone();
            drag.connect_drag_begin(move |_, _, y| {
                let Some(s) = w.upgrade() else { return };
                s.drag_start_y.set(y);
                s.scroll_base_y.set(s.content_y.get());
            });
            let w2 = weak.clone();
            drag.connect_drag_update(move |_, _, dy| {
                let Some(s) = w2.upgrade() else { return };
                let content_h = s.content_height();
                if content_h <= LIST_H {
                    return;
                }
                let size = LIST_H / content_h;
                let thumb_h = (size * SCROLL_H).max(8.0);
                let pointer = s.drag_start_y.get() + dy;
                let handle_y = (pointer - thumb_h / 2.0).clamp(0.0, SCROLL_H - thumb_h);
                let position = handle_y / (SCROLL_H - thumb_h);
                s.content_y.set(position * content_h);
                s.list_area.queue_draw();
                s.scroll_area.queue_draw();
            });
            self.scroll_area.add_controller(drag);
        }
        // Keyboard (`Keys.onPressed`, :202-262). Capture phase: Tab/Shift+Tab
        // are consumed here so GTK does not also run focus navigation.
        {
            let keys = EventControllerKey::new();
            keys.set_propagation_phase(gtk4::PropagationPhase::Capture);
            let w = weak.clone();
            keys.connect_key_pressed(move |_, keyval, _, modifiers| {
                let Some(s) = w.upgrade() else {
                    return glib::Propagation::Proceed;
                };
                if keyval == gdk::Key::Tab {
                    if s.keyboard_nav.get() {
                        s.keyboard_nav.set(false);
                        // focus hand-off (`focusNextElement`) is the host focus
                        // chain (DB row 229), not wired here.
                        if s.expanded.get() {
                            s.set_expanded(false);
                        }
                        if modifiers.contains(gdk::ModifierType::SHIFT_MASK) {
                            if let Some(cb) = s.on_shift_tab.borrow().clone() {
                                cb();
                            }
                        } else if let Some(cb) = s.on_tab.borrow().clone() {
                            cb();
                        }
                        return glib::Propagation::Stop;
                    }
                    return glib::Propagation::Proceed;
                }
                if keyval == gdk::Key::space {
                    s.toggle_expanded();
                    return glib::Propagation::Stop;
                }
                if keyval == gdk::Key::Left {
                    s.set_light(true);
                    return glib::Propagation::Stop;
                }
                if keyval == gdk::Key::Right {
                    s.set_light(false);
                    return glib::Propagation::Stop;
                }
                if !s.expanded.get() {
                    return glib::Propagation::Proceed;
                }
                match keyval {
                    gdk::Key::Down => {
                        let count = s.entries.borrow().len() as i32;
                        if s.selected.get() < count - 1 {
                            s.set_selected(s.selected.get() + 1);
                        }
                        glib::Propagation::Stop
                    }
                    gdk::Key::Up => {
                        if s.selected.get() > 0 {
                            s.set_selected(s.selected.get() - 1);
                        }
                        glib::Propagation::Stop
                    }
                    gdk::Key::Return | gdk::Key::KP_Enter => {
                        s.apply_selected(false);
                        glib::Propagation::Stop
                    }
                    gdk::Key::Escape => {
                        s.keyboard_nav.set(false);
                        s.focused.set(false);
                        if s.expanded.get() {
                            s.set_expanded(false);
                        }
                        if let Some(cb) = s.on_escape.borrow().clone() {
                            cb();
                        }
                        glib::Propagation::Stop
                    }
                    _ => glib::Propagation::Proceed,
                }
            });
            self.root.add_controller(keys);
        }
    }

    /// Row index under a list-area y coordinate (content-space aware).
    fn row_at(&self, y: f64) -> Option<i32> {
        let index = ((y + self.content_y.get()) / ROW_H).floor() as i32;
        let count = self.entries.borrow().len() as i32;
        if index >= 0 && index < count {
            Some(index)
        } else {
            None
        }
    }

    // ── Animation tick ────────────────────────────────────────────────────

    fn restart_pos_timer(&self) {
        if let Some(id) = self.pos_timer.borrow_mut().take() {
            id.remove();
        }
        let me = self.me.borrow().clone();
        let id = glib::timeout_add_local_once(Duration::from_millis(POS_TIMER_MS), move || {
            let Some(s) = me.as_ref().and_then(std::rc::Weak::upgrade) else {
                return;
            };
            s.center_selected();
        });
        *self.pos_timer.borrow_mut() = Some(id);
    }

    fn start_tick(&self) {
        if self.tick.borrow().is_some() {
            return;
        }
        let me = self.me.borrow().clone();
        let id = glib::timeout_add_local(Duration::from_millis(TICK_MS), move || {
            let Some(s) = me.as_ref().and_then(std::rc::Weak::upgrade) else {
                return glib::ControlFlow::Break;
            };
            let running = s.advance_frame();
            if running {
                glib::ControlFlow::Continue
            } else {
                *s.tick.borrow_mut() = None;
                glib::ControlFlow::Break
            }
        });
        *self.tick.borrow_mut() = Some(id);
    }

    /// Advances every track, applies the frame (size requests, opacity,
    /// redraws); returns `true` while any animation is still running.
    fn advance_frame(&self) -> bool {
        let now = glib::monotonic_time();
        let mut running = false;
        {
            let mut h = self.h_track.borrow_mut();
            let mut m = self.m_track.borrow_mut();
            let mut o = self.o_track.borrow_mut();
            running |= h.advance(now);
            running |= m.advance(now);
            running |= o.advance(now);
            // `ClippingRectangle` (:342-348): height/topMargin/opacity animate
            // on the list itself, so it (and the whole widget) collapse to 0
            // when closed instead of overflowing a fixed box.
            self.list_area
                .set_size_request(-1, h.current.round() as i32);
            self.list_area.set_margin_top(m.current.round() as i32);
            self.list_area.set_opacity(o.current.clamp(0.0, 1.0));
        }
        {
            let mut thumb = self.thumb_track.borrow_mut();
            running |= thumb.advance(now);
        }
        {
            let mut hl = self.hl_track.borrow_mut();
            running |= hl.advance(now);
        }
        {
            let mut colors = self.row_colors.borrow_mut();
            for track in colors.iter_mut() {
                running |= track.advance(now);
            }
        }
        self.root.queue_resize();
        self.queue_paint();
        running
    }

    /// Snap layout tracks to their targets without animating (also used when
    /// `Config.animDuration` is 0 — `AnimTrack` snaps at duration 0, so this
    /// only matters for the initial frame).
    fn apply_frame(&self) {
        let height = if self.expanded.get() { LIST_H } else { 0.0 };
        let margin = if self.expanded.get() { GAP } else { 0.0 };
        let opacity = if self.expanded.get() { 1.0 } else { 0.0 };
        self.h_track.borrow_mut().current = height;
        self.m_track.borrow_mut().current = margin;
        self.o_track.borrow_mut().current = opacity;
        self.list_area.set_size_request(-1, height.round() as i32);
        self.list_area.set_margin_top(margin.round() as i32);
        self.list_area.set_opacity(opacity);
        self.root.queue_resize();
        self.queue_paint();
    }
}

// ── Helpers ────────────────────────────────────────────────────────────────

/// `Config.theme.font` sanitized (same filter as `filter_bar.rs`).
fn ui_font() -> String {
    crate::surfaces::text_common::sanitize_family(&WiredConfig::qml_theme_string(
        "font",
        "Roboto Condensed",
    ))
}

/// `Config.theme.fontSize` (floor 8).
fn font_size() -> i32 {
    crate::surfaces::text_common::font_size(0)
}

/// Draws `text` with the Config font, vertically centred on `y_center`,
/// left edge at `x` (repo text pattern, `dashboard.rs:276-290`). Bold when
fn draw_centered_text(
    cr: &gtk4::cairo::Context,
    text: &str,
    family: &str,
    px: f64,
    bold: bool,
    x: f64,
    y_center: f64,
) {
    let _ = cr.save();
    cr.select_font_face(
        family,
        gtk4::cairo::FontSlant::Normal,
        if bold {
            gtk4::cairo::FontWeight::Bold
        } else {
            gtk4::cairo::FontWeight::Normal
        },
    );
    cr.set_font_size(px);
    if let Ok(ext) = cr.text_extents(text) {
        cr.move_to(x, y_center - ext.y_bearing() - ext.height() / 2.0);
        let _ = cr.show_text(text);
    }
    let _ = cr.restore();
}

/// Rendered width of `text` in `family`/`px` (for right-aligned glyphs).
fn glyph_width(cr: &gtk4::cairo::Context, text: &str, family: &str, px: f64) -> f64 {
    let _ = cr.save();
    cr.select_font_face(
        family,
        gtk4::cairo::FontSlant::Normal,
        gtk4::cairo::FontWeight::Normal,
    );
    cr.set_font_size(px);
    let width = cr
        .text_extents(text)
        .map_or(0.0, |ext| ext.x_advance() + ext.x_bearing());
    let _ = cr.restore();
    width
}
