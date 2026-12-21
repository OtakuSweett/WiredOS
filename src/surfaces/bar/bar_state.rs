//! Estado compartido de la barra — structs de estado port 1:1 de los

use super::*;

pub(super) struct WsAnimState {
    pub(super) occupied: Vec<bool>,
    pub(super) vertical: bool,
    pub(super) idx1: f64,
    pub(super) idx2: f64,
    pub(super) from1: f64,
    pub(super) from2: f64,
    pub(super) target: f64,
    pub(super) t0: i64,
    pub(super) r#gen: u64,
    /// `width` animate with `OutQuad` over `max(0, animDuration - 100)`ms
    /// (`Behavior` gated by `Config.animDuration > 0`). New delegates
    /// (capsule count grows) appear instantly at their final value; extra
    /// delegates (count shrinks) are destroyed instantly — mirrored by
    /// truncating the track list.
    pub(super) caps: Vec<WsCapAnim>,
    pub(super) cap_gen: u64,
}

pub(super) struct WsCapAnim {
    pub(super) x: AnimTrack,
    pub(super) w: AnimTrack,
}

pub(super) struct WorkspaceSlot {
    pub(super) ws_id: i32,
    pub(super) wrap: Overlay,
    pub(super) button: Button,
    pub(super) num_label: Label,
    pub(super) h_icons_fixed: gtk4::Fixed,
    pub(super) v_icons_col: Box,
    pub(super) last_icons_sig: String,
}

#[derive(Clone, Copy)]
pub(super) struct PinAnim {
    pub(super) progress: f64, // 0.0 = unpinned (45deg), 1.0 = pinned (0deg)
    pub(super) from: f64,
    pub(super) target: f64,
    pub(super) start_us: i64,
    pub(super) active: bool,
}

pub(super) struct BarWidgets {
    pub(super) logo_btn: ToggleButton,
    pub(super) ws_pill_wrap: Box,
    pub(super) ws_bg_area: DrawingArea,
    pub(super) ws_inner_overlay: Overlay,
    pub(super) ws_slots_box: Box,
    pub(super) ws_special_btn: Button,
    pub(super) ws_special_name: Label,
    pub(super) ws_slots: RefCell<Vec<WorkspaceSlot>>,
    pub(super) ws_rendered_sig: RefCell<Option<(Vec<i32>, bool)>>,
    pub(super) layout_btn: Box,
    pub(super) layout_area: DrawingArea,
    pub(super) pin_btn: Button,
    pub(super) pin_area: DrawingArea,
    pub(super) tray_box: Box,
    pub(super) theme_btn: ToggleButton,
    pub(super) tools_btn: ToggleButton,
    pub(super) integrated_dock_wrap: Overlay,
    pub(super) integrated_dock_bg: DrawingArea,
    pub(super) integrated_dock_scroll: ScrolledWindow,
    pub(super) integrated_dock_items_box: Box,
    pub(super) controls_btn: Box,
    pub(super) controls_area: DrawingArea,
    pub(super) battery_btn: Button,
    pub(super) battery_area: DrawingArea,
    pub(super) clock_btn: Box,
    pub(super) clock_bg: DrawingArea,
    pub(super) clock_h_row: Box,
    pub(super) clock_v_col: Box,
    pub(super) clock_day_h: Label,
    pub(super) clock_time_h: Label,
    pub(super) clock_day_v: Label,
    pub(super) clock_hours_v: Label,
    pub(super) clock_mins_v: Label,
    pub(super) power_btn: ToggleButton,
}

#[derive(Clone, Debug, PartialEq)]
pub struct WeatherForecastDay {
    pub day_name: String,
    pub emoji: String,
    pub max_temp: f64,
    pub min_temp: f64,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ClockWeatherView {
    pub data_available: bool,
    pub symbol: String,
    pub forecast: Vec<WeatherForecastDay>,
    pub debug_mode: bool,
    pub debug_hour: f64,
    pub debug_code: i32,
    pub current_temp: f64,
    pub unit: String,
    pub blend_day: f64,
    pub blend_evening: f64,
    pub blend_night: f64,
    pub weather_effect: String,
    pub weather_intensity: f64,
    pub is_day: bool,
    pub sun_progress: f64,
    pub description: String,
}

pub(super) struct ClockState {
    pub(super) popup_open: Cell<bool>,
    pub(super) hover_t: RefCell<AnimTrack>,
    pub(super) hover_tick_active: Cell<bool>,
    pub(super) last_date: RefCell<Option<NaiveDate>>,
    pub(super) full_date: RefCell<String>,
    pub(super) weather: RefCell<ClockWeatherView>,
    pub(super) clock_pop: BarPopup,
    pub(super) cal_month_lbl: Label,
    pub(super) cal_day_nums: Vec<Label>,
    pub(super) weather_wrapper: Box,
    pub(super) weather_widget: super::weather_widget::WeatherWidget,
    pub(super) forecast_panel: Box,
    pub(super) forecast_row: Box,
    pub(super) debug_panel: Box,
    pub(super) debug_time_slider: ControlSliderRow,
    pub(super) debug_grid: gtk4::Grid,
    pub(super) pomodoro_slot: Box,
}

pub(super) struct LayoutBtnState {
    pub(super) compositor_layout: RefCell<String>,
    pub(super) available_layouts: RefCell<Vec<String>>,
    pub(super) popup_open: Cell<bool>,
    pub(super) hover_t: RefCell<AnimTrack>,
    pub(super) hover_tick_active: Cell<bool>,
    pub(super) layout_popup: BarPopup,
}

pub(super) struct ControlsState {
    pub(super) sink_vol: Cell<f64>,
    pub(super) sink_muted: Cell<bool>,
    pub(super) src_vol: Cell<f64>,
    pub(super) src_muted: Cell<bool>,
    pub(super) brightness: Cell<f64>,
    pub(super) popup_open: Cell<bool>,
    pub(super) hover_t: RefCell<AnimTrack>,
    pub(super) hover_tick_active: Cell<bool>,
    pub(super) volume_row: ControlSliderRow,
    pub(super) mic_row: ControlSliderRow,
    pub(super) brightness_row: ControlSliderRow,
    pub(super) ctrl_popup: BarPopup,
}

#[derive(Clone, Debug, PartialEq)]
pub struct BatterySnapshot {
    pub available: bool,
    pub percentage: f64,
    pub is_charging: bool,
    pub is_plugged_in: bool,
    pub time_to_full: String,
    pub time_to_empty: String,
    pub current_profile: String,
    pub available_profiles: Vec<String>,
}

impl Default for BatterySnapshot {
    fn default() -> Self {
        Self {
            available: false,
            percentage: 0.0,
            is_charging: false,
            is_plugged_in: false,
            time_to_full: String::new(),
            time_to_empty: String::new(),
            current_profile: "balanced".into(),
            available_profiles: vec![
                "power-saver".into(),
                "balanced".into(),
                "performance".into(),
            ],
        }
    }
}

#[derive(Clone, Copy)]
pub(super) struct BatAnim {
    pub(super) angle_deg: f64,
    pub(super) from: f64,
    pub(super) target: f64,
    pub(super) start_us: i64,
    pub(super) active: bool,
}

pub(super) struct BatteryPopWidgets {
    pub(super) details_card: Box,
    pub(super) detail_icon: Label,
    pub(super) detail_title: Label,
    pub(super) detail_sub: Label,
    pub(super) detail_pct: Label,
    pub(super) profiles_row: Box,
}

pub(super) struct SysTrayState {
    pub(super) items: RefCell<Vec<crate::shell::tray::TrayEntry>>,
    pub(super) hidden_ids: RefCell<Vec<String>>,
    /// Tanda 2 deviation (user request): persisted drag order of the
    /// overflow popup (`systrayOrder`); absent ids keep backend order.
    pub(super) order: RefCell<Vec<String>>,
    pub(super) pill_bg_area: DrawingArea,
    pub(super) inner_box: Box,
    pub(super) visible_box: Box,
    pub(super) chevron_wrap: Overlay,
    pub(super) chevron_area: DrawingArea,
    pub(super) overflow_pop: crate::components::BarPopup,
    pub(super) active_child_menu: RefCell<Option<crate::components::BarPopup>>,
    pub(super) overflow_overlay: Overlay,
    pub(super) overflow_grid: gtk4::Grid,
    pub(super) overflow_empty_lbl: Label,
    pub(super) overflow_drop_bg: DrawingArea,
    pub(super) chev_hovered: Cell<bool>,
    pub(super) chev_drag_hot: Cell<bool>,
    pub(super) popup_open: Cell<bool>,
    pub(super) popup_drag_hot: Cell<bool>,
    pub(super) chev_overlay_t: RefCell<AnimTrack>,
    pub(super) chev_opacity_t: RefCell<AnimTrack>,
    pub(super) chev_rot_t: RefCell<AnimTrack>,
    pub(super) popup_overlay_t: RefCell<AnimTrack>,
    pub(super) anim_ticking: Cell<bool>,
}

pub(super) struct BarShellState {
    pub(super) window: gtk4::ApplicationWindow,
    pub(super) hypr: Rc<RefCell<Option<HyprIpc>>>,
    pub(super) connector: String,
    pub(super) monitor: RefCell<Option<gtk4::gdk::Monitor>>,
    pub(super) outer_overlay: Overlay,
    pub(super) revealer: Revealer,
    pub(super) bg_overlay: Overlay,
    pub(super) hover_strip: Box,
    pub(super) bg_area: DrawingArea,
    pub(super) root_box: Box,
    pub(super) widgets: BarWidgets,
    pub(super) bg_config: RefCell<BarBgConfig>,
    pub(super) pinned: Cell<bool>,
    pub(super) mouse_over: Cell<bool>,
    pub(super) hover_active: Cell<bool>,
    pub(super) fullscreen: Cell<bool>,
    pub(super) notch_hovered: Cell<bool>,
    pub(super) notch_open: Cell<bool>,
    pub(super) revealed: Cell<bool>,
    pub(super) last_layout_sig: Cell<Option<(bool, bool, IntegratedDockSlot)>>,
    pub(super) hide_delay_timer: RefCell<Option<glib::SourceId>>,
    pub(super) desktop_apps: Vec<crate::shared::app_search::DesktopApp>,
    pub(super) dock_raw_clients: RefCell<Vec<crate::surfaces::dock::RunningClient>>,
    pub(super) dock_active_addr: RefCell<Option<String>>,
    pub(super) dock_items: RefCell<Vec<crate::surfaces::dock::DockItem>>,
    pub(super) dock_focus_cycle: RefCell<HashMap<String, usize>>,
    pub(super) pin_hovered: Cell<bool>,
    pub(super) pin_pressed: Cell<bool>,
    pub(super) pin_anim: Rc<RefCell<PinAnim>>,
    pub(super) battery_snap: RefCell<BatterySnapshot>,
    pub(super) bat_hovered: Cell<bool>,
    // and :163-168 icon color ColorAnimation (`animDuration/2`), both ported
    // as animated tracks like the sibling bar buttons (layout/controls/clock).
    pub(super) bat_hover_t: RefCell<AnimTrack>,
    pub(super) bat_hover_tick: Cell<bool>,
    pub(super) bat_icon_t: RefCell<AnimTrack>,
    pub(super) bat_icon_tick: Cell<bool>,
    pub(super) bat_popup_open: Cell<bool>,
    pub(super) bat_anim: Rc<RefCell<BatAnim>>,
    pub(super) bat_popup: BarPopup,
    pub(super) bat_pop_ui: BatteryPopWidgets,
    pub(super) layout: LayoutBtnState,
    pub(super) ctrl: ControlsState,
    pub(super) clock: ClockState,
    pub(super) systray: SysTrayState,
    pub(super) ws_area: DrawingArea,
    pub(super) ws_anim: Rc<RefCell<WsAnimState>>,
    pub(super) active_module: RefCell<Option<String>>,
    pub(super) hover_state: Rc<Cell<bool>>,
}
