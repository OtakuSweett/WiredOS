use super::*;

/// output/input segment background variant.
pub fn mixer_variant(selected: bool, hover: bool) -> &'static str {
    if selected {
        "primary"
    } else if hover {
        "focus"
    } else {
        "common"
    }
}

pub fn mixer_radius(selected: bool, unselected_delta: i32) -> f64 {
    crate::theme::styling_radius(if selected { -4 } else { unselected_delta })
}

pub fn mixer_mute_icon(muted: bool, base_icon: &'static str) -> &'static str {
    if muted {
        icons::SPEAKER_SLASH
    } else {
        base_icon
    }
}

/// Escapes text for Pango markup (device/app display names are untrusted).
#[cfg(test)]
pub fn mixer_escape_markup(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

/// the default `Styling.srItem("overprimary")`.
pub fn mixer_progress_token(
    muted: bool,
    protection_triggered: bool,
    is_main_device: bool,
) -> Option<&'static str> {
    if muted {
        Some("outline")
    } else if protection_triggered && is_main_device {
        Some("warning")
    } else {
        None
    }
}

/// One `audio.devices` payload entry (`hardware::AudioDeviceInfo` JSON).
#[derive(Debug, Default, PartialEq)]
pub struct MixerDevice {
    pub name: String,
    pub friendly_name: String,
    pub is_default: bool,
}

pub fn mixer_device_from_json(value: &serde_json::Value) -> MixerDevice {
    MixerDevice {
        name: value
            .get("name")
            .and_then(serde_json::Value::as_str)
            .unwrap_or("")
            .to_string(),
        friendly_name: value
            .get("friendly_name")
            .and_then(serde_json::Value::as_str)
            .unwrap_or("Unknown")
            .to_string(),
        is_default: value
            .get("is_default")
            .and_then(serde_json::Value::as_bool)
            .unwrap_or(false),
    }
}

/// One `audio.streams` payload entry (`hardware::AudioAppNodeInfo` JSON).
#[derive(Debug, Default, PartialEq)]
pub struct MixerAppNode {
    pub index: u32,
    pub display_name: String,
    pub volume: u16,
    pub muted: bool,
}

pub fn mixer_app_node_from_json(value: &serde_json::Value) -> MixerAppNode {
    MixerAppNode {
        index: value
            .get("index")
            .and_then(serde_json::Value::as_u64)
            .unwrap_or(0) as u32,
        display_name: value
            .get("display_name")
            .and_then(serde_json::Value::as_str)
            .unwrap_or("Unknown")
            .to_string(),
        volume: value
            .get("volume")
            .and_then(serde_json::Value::as_u64)
            .unwrap_or(0) as u16,
        muted: value
            .get("muted")
            .and_then(serde_json::Value::as_bool)
            .unwrap_or(false),
    }
}

/// Parses an `audio.devices` / `audio.streams` result payload.
pub fn mixer_devices_from_result(result: &serde_json::Value, key: &str) -> Vec<MixerDevice> {
    result
        .get(key)
        .and_then(serde_json::Value::as_array)
        .map(|arr| arr.iter().map(mixer_device_from_json).collect())
        .unwrap_or_default()
}

pub fn mixer_streams_from_result(result: &serde_json::Value, key: &str) -> Vec<MixerAppNode> {
    result
        .get(key)
        .and_then(serde_json::Value::as_array)
        .map(|arr| arr.iter().map(mixer_app_node_from_json).collect())
        .unwrap_or_default()
}

pub fn mixer_pct_label(volume: f64) -> String {
    format!("{}%", (volume * 100.0).round())
}

/// Cell holding the mixer render closure; subscriptions and initial fetches
/// trigger it after mutating `MixerUi`.
pub type MixerRenderCell = Rc<RefCell<Option<Rc<dyn Fn()>>>>;

/// Shared mixer-section state: written by the initial fetches and the
/// `Audio` service bindings + `AudioMixerPanel.showOutput`).
#[derive(Debug, Default, PartialEq)]
pub struct MixerUi {
    pub show_output: bool,
    pub output_devices: Vec<MixerDevice>,
    pub input_devices: Vec<MixerDevice>,
    pub output_nodes: Vec<MixerAppNode>,
    pub input_nodes: Vec<MixerAppNode>,
    pub sink_volume: u16,
    pub sink_muted: bool,
    pub source_volume: u16,
    pub source_muted: bool,
    pub protection_enabled: bool,
    pub protection_triggered: bool,
    pub ready: bool,
}

pub fn mixer_json_u16(value: &serde_json::Value, key: &str) -> u16 {
    value
        .get(key)
        .and_then(serde_json::Value::as_u64)
        .unwrap_or(0)
        .min(u16::MAX as u64) as u16
}

/// Parses one daemon RPC response (`volume.get` / `audio.devices` /
/// `audio.streams`) into the shared mixer state.
pub fn mixer_apply_response(method: &str, resp: &serde_json::Value, st: &mut MixerUi) {
    let result = resp.get("result").unwrap_or(resp);
    match method {
        "audio.devices" => {
            st.output_devices = mixer_devices_from_result(result, "outputDevices");
            st.input_devices = mixer_devices_from_result(result, "inputDevices");
        }
        "audio.streams" => {
            st.output_nodes = mixer_streams_from_result(result, "outputAppNodes");
            st.input_nodes = mixer_streams_from_result(result, "inputAppNodes");
        }
        _ => {
            st.sink_volume = mixer_json_u16(result, "volume");
            st.sink_muted = result
                .get("muted")
                .and_then(serde_json::Value::as_bool)
                .unwrap_or(false);
            st.source_volume = mixer_json_u16(result, "source_volume");
            st.source_muted = result
                .get("source_muted")
                .and_then(serde_json::Value::as_bool)
                .unwrap_or(false);
            st.protection_enabled = result
                .get("protection_enabled")
                .and_then(serde_json::Value::as_bool)
                .unwrap_or(false);
            st.ready = true;
        }
    }
}

/// radius(-4), icon 14px `overBackground`. Returns the widget, the glyph cell
/// (state-driven icon swaps) and the icon area (queue_draw + tooltip).
pub fn mixer_action_button(
    icon: &str,
    tooltip: &str,
    on_click: Rc<dyn Fn()>,
) -> (gtk4::Overlay, Rc<RefCell<String>>, DrawingArea) {
    let rect = crate::components::StyledRect::new("common");
    rect.overlay.set_size_request(28, 28);
    rect.set_radius(crate::theme::styling_radius(-4));
    let glyph = Rc::new(RefCell::new(icon.to_string()));
    let area = DrawingArea::new();
    area.set_content_width(28);
    area.set_content_height(28);
    area.set_tooltip_text(Some(&crate::shell::i18n::t(tooltip)));
    {
        let g = Rc::clone(&glyph);
        area.set_draw_func(move |_, cr, w, h| {
            let pal = ThemePalette::load();
            let rgb = parse_hex_rgb(&pal.over_background);
            crate::components::draw_phosphor_icon(
                cr,
                f64::from(w) / 2.0,
                f64::from(h) / 2.0,
                &g.borrow(),
                14.0,
                0.0,
                1.0,
                rgb,
            );
        });
    }
    rect.set_child(&area);
    {
        let hover = Rc::new(Cell::new(false));
        let rect_c = rect.clone();
        let hover_c = Rc::clone(&hover);
        let sync: Rc<dyn Fn()> = Rc::new(move || {
            rect_c.set_variant(if hover_c.get() { "focus" } else { "common" });
        });
        mixer_add_hover(&rect, hover, sync);
    }
    {
        let gesture = gtk4::GestureClick::new();
        gesture.connect_released(move |g, _, _, _| {
            if g.current_button() == gdk::BUTTON_PRIMARY {
                on_click();
            }
        });
        rect.overlay.add_controller(gesture);
    }
    (rect.overlay, glyph, area)
}

/// radius(-4)/4, icon 18px + elided name + ACCEPT indicator; click selects
/// the default sink/source.
pub struct MixerDeviceRow {
    pub rect: crate::components::StyledRect,
    pub icon_area: DrawingArea,
    pub name_label: Label,
    pub check_area: DrawingArea,
    pub hover: Rc<Cell<bool>>,
    pub selected: Rc<Cell<bool>>,
    pub icon_hex: Rc<RefCell<String>>,
}

impl MixerDeviceRow {
    pub fn new(is_output: bool, name: &str, selected: bool) -> Rc<Self> {
        let rect = crate::components::StyledRect::new("common");
        rect.overlay.set_size_request(-1, 40); // implicitHeight: 40
        let row = Box::new(Orientation::Horizontal, 12);
        row.set_margin_start(12);
        row.set_margin_end(12);
        row.set_margin_top(8);
        row.set_margin_bottom(8);

        let icon_area = DrawingArea::new();
        icon_area.set_content_width(20);
        icon_area.set_content_height(24);
        let glyph = if is_output {
            icons::SPEAKER_HIGH
        } else {
            icons::MIC
        };
        let icon_hex = Rc::new(RefCell::new(String::new()));
        let selected_cell = Rc::new(Cell::new(selected));
        {
            let glyph = glyph.to_string();
            let sel = Rc::clone(&selected_cell);
            icon_area.set_draw_func(move |_, cr, w, h| {
                let pal = ThemePalette::load();
                let hex = if sel.get() {
                    pal.sr_item("primary")
                } else {
                    pal.over_background.clone()
                };
                let rgb = parse_hex_rgb(&hex);
                crate::components::draw_phosphor_icon(
                    cr,
                    f64::from(w) / 2.0,
                    f64::from(h) / 2.0,
                    &glyph,
                    18.0,
                    0.0,
                    1.0,
                    rgb,
                );
            });
        }

        let name_label = Label::new(Some(name));
        name_label.add_css_class("mixer-device-name");
        name_label.set_hexpand(true);
        name_label.set_ellipsize(pango::EllipsizeMode::End);
        name_label.set_halign(gtk4::Align::Start);

        let check_area = DrawingArea::new();
        check_area.set_content_width(18);
        check_area.set_content_height(24);
        check_area.set_visible(selected);
        {
            check_area.set_draw_func(move |_, cr, w, h| {
                let pal = ThemePalette::load();
                let rgb = parse_hex_rgb(&pal.sr_item("primary"));
                crate::components::draw_phosphor_icon(
                    cr,
                    f64::from(w) / 2.0,
                    f64::from(h) / 2.0,
                    icons::ACCEPT,
                    16.0,
                    0.0,
                    1.0,
                    rgb,
                );
            });
        }

        row.append(&icon_area);
        row.append(&name_label);
        row.append(&check_area);
        rect.set_child(&row);

        Rc::new(Self {
            rect,
            icon_area,
            name_label,
            check_area,
            hover: Rc::new(Cell::new(false)),
            selected: selected_cell,
            icon_hex,
        })
    }

    /// Syncs variant/radius/icon color/name weight/indicator visibility
    pub fn sync(&self) {
        let selected = self.selected.get();
        self.rect
            .set_variant(mixer_variant(selected, self.hover.get()));
        self.rect.set_radius(mixer_radius(selected, 4));
        let pal = ThemePalette::load();
        *self.icon_hex.borrow_mut() = if selected {
            pal.sr_item("primary")
        } else {
            pal.over_background.clone()
        };
        self.icon_area.queue_draw();
        if selected {
            self.name_label.add_css_class("selected");
        } else {
            self.name_label.remove_css_class("selected");
        }
        self.check_area.set_visible(selected);
    }
}

pub fn mixer_add_hover(
    rect: &crate::components::StyledRect,
    hover: Rc<Cell<bool>>,
    sync: Rc<dyn Fn()>,
) {
    let motion = gtk4::EventControllerMotion::new();
    {
        let hover = Rc::clone(&hover);
        let sync = Rc::clone(&sync);
        motion.connect_enter(move |_, _, _| {
            hover.set(true);
            sync();
        });
    }
    {
        let hover = Rc::clone(&hover);
        let sync = Rc::clone(&sync);
        motion.connect_leave(move |_| {
            hover.set(false);
            sync();
        });
    }
    rect.overlay.add_controller(motion);
}

/// + label fontSize(-1) Medium in the variant item color, radius(-4)/0.
pub struct MixerSegment {
    pub rect: crate::components::StyledRect,
    pub icon_area: DrawingArea,
    pub label: Label,
    pub hover: Rc<Cell<bool>>,
    pub selected: Rc<Cell<bool>>,
    pub text: String,
    pub icon_hex: Rc<RefCell<String>>,
}

impl MixerSegment {
    pub fn new(icon_glyph: &str, text: &str) -> Rc<Self> {
        let rect = crate::components::StyledRect::new("common");
        rect.overlay.set_size_request(-1, 32); // Layout.preferredHeight: 32
        rect.overlay.set_cursor_from_name(Some("pointer"));
        let content = Box::new(Orientation::Horizontal, 8);
        content.set_margin_start(12); // Row + 24px total padding
        content.set_margin_end(12);
        content.set_valign(gtk4::Align::Center);
        content.set_halign(gtk4::Align::Center);
        let icon_area = DrawingArea::new();
        icon_area.set_content_width(18);
        icon_area.set_content_height(18);
        icon_area.set_can_target(false);
        let icon_hex = Rc::new(RefCell::new(String::new()));
        {
            let glyph = icon_glyph.to_string();
            let rect_c = rect.clone();
            icon_area.set_draw_func(move |_, cr, w, h| {
                let rgb = parse_hex_rgb(&rect_c.item_color());
                crate::components::draw_phosphor_icon(
                    cr,
                    f64::from(w) / 2.0,
                    f64::from(h) / 2.0,
                    &glyph,
                    14.0,
                    0.0,
                    1.0,
                    rgb,
                );
            });
        }
        let label = Label::new(None);
        label.add_css_class("mixer-seg-label");
        content.append(&icon_area);
        content.append(&label);
        rect.set_child(&content);
        let seg = Rc::new(Self {
            rect,
            icon_area,
            label,
            hover: Rc::new(Cell::new(false)),
            selected: Rc::new(Cell::new(false)),
            text: text.to_string(),
            icon_hex,
        });
        seg.sync();
        seg
    }

    pub fn sync(&self) {
        let selected = self.selected.get();
        self.rect
            .set_variant(mixer_variant(selected, self.hover.get()));
        self.rect.set_radius(mixer_radius(selected, 0));
        let hex = self.rect.item_color();
        *self.icon_hex.borrow_mut() = hex.clone();
        self.icon_area.queue_draw();
        self.label.set_text(&self.text);
        if selected {
            self.label.add_css_class("selected");
        } else {
            self.label.remove_css_class("selected");
        }
    }
}

/// Linear RGB interpolation for the two `Behavior on color` blocks of
/// `ColorAnimation { duration: Config.animDuration / 2 }` with no easing
/// (≡ `Linear`); disabled (instant set) when `Config.animDuration <= 0`.
/// Mirrors `crate::shell::animation::AnimTrack` semantics: retargeting mid-flight
/// interpolates from the current animated value.
#[derive(Clone, Copy, Debug)]
pub struct ColorTrack {
    pub current: [f64; 3],
    pub from: [f64; 3],
    pub target: [f64; 3],
    pub start_us: i64,
    pub duration_us: f64,
    pub active: bool,
}

impl ColorTrack {
    pub fn new(rgb: (f64, f64, f64)) -> Self {
        let v = [rgb.0, rgb.1, rgb.2];
        Self {
            current: v,
            from: v,
            target: v,
            start_us: 0,
            duration_us: 0.0,
            active: false,
        }
    }

    /// Retargets the animation; returns `true` when the tick loop must run.
    pub fn set_target(&mut self, rgb: (f64, f64, f64), duration_ms: f64, now_us: i64) -> bool {
        let target = [rgb.0, rgb.1, rgb.2];
        if self.target == target && !self.active {
            return false;
        }
        if duration_ms <= 0.0 || self.current == target {
            self.current = target;
            self.from = target;
            self.target = target;
            self.active = false;
            return false;
        }
        self.from = self.current;
        self.target = target;
        self.start_us = now_us;
        self.duration_us = duration_ms * 1000.0;
        self.active = true;
        true
    }

    /// Advances the interpolation; returns `true` while still running.
    pub fn advance(&mut self, now_us: i64) -> bool {
        if !self.active {
            return false;
        }
        let raw = ((now_us - self.start_us) as f64 / self.duration_us).clamp(0.0, 1.0);
        for i in 0..3 {
            self.current[i] = self.from[i] + (self.target[i] - self.from[i]) * raw;
        }
        if raw >= 1.0 {
            self.current = self.target;
            self.active = false;
        }
        self.active
    }

    pub fn hex(&self) -> String {
        format!(
            "#{:02x}{:02x}{:02x}",
            (self.current[0] * 255.0).round() as u8,
            (self.current[1] * 255.0).round() as u8,
            (self.current[2] * 255.0).round() as u8
        )
    }
}

/// Retargets a color track and runs the 16ms tick loop (the pattern of
/// `ResourceItem::ensure_tick`). `apply` receives the interpolated hex color
/// immediately (no animation needed) or on every frame while running.
pub fn retarget_color_track(
    track: &Rc<RefCell<ColorTrack>>,
    ticking: &Rc<Cell<bool>>,
    timer: &Rc<RefCell<Option<glib::SourceId>>>,
    target: (f64, f64, f64),
    duration_ms: f64,
    apply: &Rc<dyn Fn(String)>,
) {
    let now = glib::monotonic_time();
    let needs_tick = track.borrow_mut().set_target(target, duration_ms, now);
    if !needs_tick {
        apply(track.borrow().hex());
        return;
    }
    if ticking.get() {
        // The loop is already ticking this track — retargeting is enough.
        return;
    }
    ticking.set(true);
    let track_c = Rc::clone(track);
    let ticking_c = Rc::clone(ticking);
    let timer_c = Rc::clone(timer);
    let apply_c = Rc::clone(apply);
    let id = glib::timeout_add_local(Duration::from_millis(16), move || {
        let now = glib::monotonic_time();
        let running = track_c.borrow_mut().advance(now);
        apply_c(track_c.borrow().hex());
        if running {
            glib::ControlFlow::Continue
        } else {
            ticking_c.set(false);
            *timer_c.borrow_mut() = None;
            glib::ControlFlow::Break
        }
    });
    *timer.borrow_mut() = Some(id);
}

/// `Config.animDuration > 0`, `ColorAnimation { duration:
/// Config.animDuration / 2 }`.
pub fn mixer_color_anim_ms() -> f64 {
    let anim = crate::shell::config::WiredConfig::qml_theme_integer("animDuration", 300);
    if anim <= 0 {
        0.0
    } else {
        f64::from(anim) / 2.0
    }
}

/// radius(4)) + volume slider, then name + separator + protection indicator +
/// percentage.
pub struct MixerVolumeEntry {
    pub row: Box,
    pub mute_rect: crate::components::StyledRect,
    pub mute_area: DrawingArea,
    pub slider: crate::components::StyledSlider,
    pub name_label: Label,
    pub shield_area: DrawingArea,
    pub pct_label: Label,
    pub muted: Rc<Cell<bool>>,
    pub pct: Rc<Cell<u16>>,
    pub pending: Rc<Cell<i64>>,
    pub timer: Rc<RefCell<Option<glib::SourceId>>>,
    /// `Behavior on color` (:68-73) / `Behavior on progressColor` (:110-115).
    pub mute_track: Rc<RefCell<ColorTrack>>,
    pub mute_ticking: Rc<Cell<bool>>,
    pub mute_timer: Rc<RefCell<Option<glib::SourceId>>>,
    pub mute_apply: Rc<dyn Fn(String)>,
    pub progress_track: Rc<RefCell<ColorTrack>>,
    pub progress_ticking: Rc<Cell<bool>>,
    pub progress_timer: Rc<RefCell<Option<glib::SourceId>>>,
    pub progress_apply: Rc<dyn Fn(String)>,
}

impl MixerVolumeEntry {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        is_main: bool,
        base_icon: &'static str,
        name: &str,
        volume_pct: u16,
        muted: bool,
        protection_triggered: bool,
        on_set_volume: Rc<dyn Fn(i64)>,
        on_toggle_mute: Rc<dyn Fn()>,
    ) -> Rc<Self> {
        let row = Box::new(Orientation::Vertical, 4);
        row.set_size_request(-1, 56); // implicitHeight: 56

        let top = Box::new(Orientation::Horizontal, 8);
        let mute_rect = crate::components::StyledRect::new("common");
        mute_rect.overlay.set_size_request(32, 32);
        mute_rect.set_radius(crate::theme::styling_radius(4));
        let mute_area = DrawingArea::new();
        mute_area.set_content_width(32);
        mute_area.set_content_height(32);
        mute_area.set_can_target(true);
        mute_area.set_cursor_from_name(Some("pointer"));
        let muted_cell = Rc::new(Cell::new(muted));
        let mute_icon_hex = Rc::new(RefCell::new(String::new()));
        let mute_epoch = Rc::new(Cell::new(crate::theme::current_theme_epoch()));
        {
            let mc = Rc::clone(&muted_cell);
            let ih = Rc::clone(&mute_icon_hex);
            let ep = Rc::clone(&mute_epoch);
            mute_area.set_draw_func(move |_, cr, w, h| {
                let cur_epoch = crate::theme::current_theme_epoch();
                if ep.get() != cur_epoch {
                    let pal = ThemePalette::load();
                    *ih.borrow_mut() = if mc.get() {
                        pal.error.clone()
                    } else {
                        pal.over_background.clone()
                    };
                    ep.set(cur_epoch);
                }
                let glyph = mixer_mute_icon(mc.get(), base_icon);
                let rgb = parse_hex_rgb(&ih.borrow());
                crate::components::draw_phosphor_icon(
                    cr,
                    f64::from(w) / 2.0,
                    f64::from(h) / 2.0,
                    glyph,
                    16.0,
                    0.0,
                    1.0,
                    rgb,
                );
            });
        }
        mute_rect.set_child(&mute_area);
        top.append(&mute_rect.overlay);

        let progress_hex = Rc::new(RefCell::new(String::new()));
        let slider = crate::components::StyledSlider::new(crate::components::StyledSliderConfig {
            vertical: false,
            value: (f64::from(volume_pct) / 100.0).clamp(0.0, 1.0),
            scroll: false,
            ..Default::default()
        });
        slider.area.set_size_request(-1, 20); // Layout.preferredHeight: 20
        slider.area.set_hexpand(true);
        top.append(&slider.area);
        row.append(&top);

        // Row 2: name + separator + protection indicator + percentage
        let bottom = Box::new(Orientation::Horizontal, 8);
        let name_label = Label::new(Some(name));
        name_label.add_css_class("mixer-detail");
        name_label.set_halign(gtk4::Align::Start);
        bottom.append(&name_label);
        // radius(0), NO margins). A plain `gtk4::Separator` would render the
        let separator = DrawingArea::new();
        separator.set_content_height(2);
        separator.set_hexpand(true);
        separator.set_valign(gtk4::Align::Center);
        separator.set_draw_func(|_, cr, w, h| {
            let pal = ThemePalette::load();
            let (r, g, b) = parse_hex_rgb(&pal.over_background);
            cr.set_source_rgba(r, g, b, 0.1);
            cr.rectangle(0.0, 0.0, f64::from(w), f64::from(h));
            let _ = cr.fill();
        });
        bottom.append(&separator);
        let shield_area = DrawingArea::new();
        shield_area.set_content_width(14);
        shield_area.set_content_height(16);
        shield_area.set_visible(protection_triggered && is_main);
        shield_area.set_tooltip_text(Some(&crate::shell::i18n::t("controls.volume_protection")));
        {
            shield_area.set_draw_func(move |_, cr, w, h| {
                let pal = ThemePalette::load();
                let rgb = parse_hex_rgb(&pal.resolve_color("warning"));
                crate::components::draw_phosphor_icon(
                    cr,
                    f64::from(w) / 2.0,
                    f64::from(h) / 2.0,
                    icons::SHIELD_CHECK,
                    12.0,
                    0.0,
                    1.0,
                    rgb,
                );
            });
        }
        bottom.append(&shield_area);
        let pct_cell = Rc::new(Cell::new(volume_pct));
        let pct_label = Label::new(Some(&mixer_pct_label(f64::from(volume_pct) / 100.0)));
        pct_label.add_css_class("mixer-detail");
        pct_label.set_halign(gtk4::Align::End);
        bottom.append(&pct_label);
        row.append(&bottom);

        // `Behavior on color` / `Behavior on progressColor` (:68-73/:110-115)
        // drivers: the tracks start at the initial colors so the first
        // initial value bindings).
        let mute_apply: Rc<dyn Fn(String)> = {
            let hex = Rc::clone(&mute_icon_hex);
            let area = mute_area.clone();
            Rc::new(move |value: String| {
                *hex.borrow_mut() = value;
                area.queue_draw();
            })
        };
        let progress_apply: Rc<dyn Fn(String)> = {
            let hex = Rc::clone(&progress_hex);
            let slider_c = slider.clone();
            Rc::new(move |value: String| {
                slider_c.set_progress_color(&value);
                *hex.borrow_mut() = value;
            })
        };
        let pal_init = ThemePalette::load();
        let mute_track = Rc::new(RefCell::new(ColorTrack::new(parse_hex_rgb(&if muted {
            pal_init.error.clone()
        } else {
            pal_init.over_background.clone()
        }))));
        let progress_init = match mixer_progress_token(muted, protection_triggered, is_main) {
            Some(token) => pal_init.resolve_color(token),
            None => pal_init.sr_item("overprimary"),
        };
        let progress_track = Rc::new(RefCell::new(ColorTrack::new(parse_hex_rgb(&progress_init))));

        let entry = Rc::new(Self {
            row,
            mute_rect,
            mute_area,
            slider,
            name_label,
            shield_area,
            pct_label,
            muted: muted_cell,
            pct: pct_cell,
            pending: Rc::new(Cell::new(i64::from(volume_pct))),
            timer: Rc::new(RefCell::new(None)),
            mute_track,
            mute_ticking: Rc::new(Cell::new(false)),
            mute_timer: Rc::new(RefCell::new(None)),
            mute_apply,
            progress_track,
            progress_ticking: Rc::new(Cell::new(false)),
            progress_timer: Rc::new(RefCell::new(None)),
            progress_apply,
        });

        {
            let gesture = gtk4::GestureClick::new();
            gesture.connect_released(move |g, _, _, _| {
                if g.current_button() == gdk::BUTTON_PRIMARY {
                    on_toggle_mute();
                }
            });
            entry.mute_rect.overlay.add_controller(gesture);
        }
        {
            let hover = Rc::new(Cell::new(false));
            let entry_w = Rc::downgrade(&entry);
            let sync_rc: Rc<dyn Fn()> = {
                let hover_c = Rc::clone(&hover);
                Rc::new(move || {
                    if let Some(entry) = entry_w.upgrade() {
                        entry.sync_mute_hover(&hover_c);
                    }
                })
            };
            mixer_add_hover(&entry.mute_rect, Rc::clone(&hover), sync_rc);
        }

        // threshold approximated by the integer-percent quantization).
        {
            let pending = Rc::clone(&entry.pending);
            let timer = Rc::clone(&entry.timer);
            let pct = Rc::clone(&entry.pct);
            let pct_label = entry.pct_label.clone();
            let slider_ref = entry.slider.clone();
            let set = Rc::clone(&on_set_volume);
            slider_ref.on_value_changed(move |value| {
                let next = (value * 100.0).round() as i64;
                pending.set(next);
                pct.set(next.clamp(0, u16::MAX as i64) as u16);
                pct_label.set_text(&mixer_pct_label(value));
                if let Some(id) = timer.borrow_mut().take() {
                    crate::shell::animation::safe_remove_source(id);
                }
                let timer_after = Rc::clone(&timer);
                let set_after = Rc::clone(&set);
                let pending_after = Rc::clone(&pending);
                let id = glib::timeout_add_local_once(Duration::from_millis(120), move || {
                    *timer_after.borrow_mut() = None;
                    set_after(pending_after.get());
                });
                *timer.borrow_mut() = Some(id);
            });
        }

        entry.sync_colors(is_main, protection_triggered);
        entry
    }

    pub fn sync_mute_hover(&self, hover: &Rc<Cell<bool>>) {
        self.mute_rect
            .set_variant(if hover.get() { "focus" } else { "common" });
    }

    /// Refreshes mute icon color + slider progress color + shield visibility +
    /// changes animate through the `Behavior on color` tracks (Linear,
    /// `animDuration / 2`); the first call applies instantly because the
    /// tracks were initialized with the same colors.
    pub fn sync_colors(&self, is_main: bool, protection_triggered: bool) {
        let pal = ThemePalette::load();
        let muted = self.muted.get();
        let icon_target = if muted {
            pal.error.clone()
        } else {
            pal.over_background.clone()
        };
        retarget_color_track(
            &self.mute_track,
            &self.mute_ticking,
            &self.mute_timer,
            parse_hex_rgb(&icon_target),
            mixer_color_anim_ms(),
            &self.mute_apply,
        );
        let progress = match mixer_progress_token(muted, protection_triggered, is_main) {
            Some(token) => pal.resolve_color(token),
            None => pal.sr_item("overprimary"),
        };
        retarget_color_track(
            &self.progress_track,
            &self.progress_ticking,
            &self.progress_timer,
            parse_hex_rgb(&progress),
            mixer_color_anim_ms(),
            &self.progress_apply,
        );
        self.shield_area
            .set_visible(protection_triggered && is_main);
        // the LITERAL texts "Unmute"/"Mute" (not i18n keys); kept in sync
        // with the mute state (every state change flows through here via
        // `set_volume_pct` + `sync_colors`).
        self.mute_area
            .set_tooltip_text(Some(if muted { "Unmute" } else { "Mute" }));
    }

    /// Programmatic volume/mute update from a broadcast (no RPC feedback:
    /// `StyledSlider::set_value` does not fire `on_value_changed`).
    pub fn set_volume_pct(&self, volume_pct: u16, muted: bool) {
        self.muted.set(muted);
        self.pct.set(volume_pct);
        self.pending.set(i64::from(volume_pct));
        self.slider
            .set_value((f64::from(volume_pct) / 100.0).clamp(0.0, 1.0));
        self.pct_label
            .set_text(&mixer_pct_label(f64::from(volume_pct) / 100.0));
    }

    /// Updates the displayed device/app name (main entry name changes when the
    /// default sink/source changes without toggling output/input).
    pub fn set_name(&self, name: &str) {
        self.name_label.set_text(name);
    }
}
