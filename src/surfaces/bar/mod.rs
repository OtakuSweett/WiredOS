use crate::components::{
    BarPopup, BarPopupConfig, BarPopupPosition, TintedConfig, TintedImage, ToggleButton,
    ToggleButtonConfig, draw_phosphor_icon,
};
use crate::shared::hypr_ipc::HyprIpc;
use crate::shell::animation::{AnimTrack, EasingCurve, Motion};
use crate::shell::config::WiredConfig;
use crate::shell::i18n;
use crate::shell::icons;
use crate::surfaces::overlays::corners::rounded_rect;
use crate::theme::{StyledRectStyle, ThemePalette, parse_hex_rgb, styling_radius};
use chrono::{Datelike, NaiveDate};
use gtk4::glib;
use gtk4::prelude::*;
use gtk4::{
    Box, Button, DrawingArea, EventControllerMotion, EventControllerScroll,
    EventControllerScrollFlags, GestureClick, GestureDrag, Image, Label, Orientation, Overlay,
    PolicyType, Revealer, RevealerTransitionType, ScrolledWindow, gdk,
};
use gtk4_layer_shell::{Edge, Layer, LayerShell};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::f64::consts::{FRAC_PI_2, PI};
use std::rc::Rc;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

// Cada submodule conserva el comportamiento 1:1; los re-exports mantienen
// la API pública/`pub(crate)` estable para el resto del crate.
mod audio_pill;
mod bar_bg_config;
mod bar_bg_draw;
mod bar_buttons;
mod bar_state;
mod bar_surface_battery;
mod bar_surface_bg_layout;
mod bar_surface_build_buttons;
mod bar_surface_build_chrome;
mod bar_surface_build_clock;
mod bar_surface_build_controls;
mod bar_surface_build_layout;
mod bar_surface_build_tray;
mod bar_surface_build_workspaces;
mod bar_surface_controls;
mod bar_surface_dock;
mod bar_surface_layout;
mod bar_surface_metrics;
mod bar_surface_reveal;
mod bar_surface_root_layout;
mod bar_surface_systray;
mod bar_surface_systray_item;
mod bar_surface_systray_menu;
mod bar_surface_systray_render;
mod bar_surface_wire_clock;
mod bar_surface_wire_controls;
mod bar_surface_wire_systray;
mod bar_surface_workspaces;
mod bar_widgets;
mod battery;
mod clock;
mod control_slider;
mod control_slider_build;
mod control_slider_inputs;
mod control_slider_row;
mod integrated_dock;
mod layout_selector;
mod power_profile_selector;
mod weather_widget;
use audio_pill::*;
pub use audio_pill::{brightness_icon_rotation, brightness_icon_scale};
use bar_bg_config::*;
use bar_bg_draw::*;
use bar_buttons::*;
use bar_state::*;
pub use bar_state::{ClockWeatherView, WeatherForecastDay};
use bar_widgets::*;
use battery::*;
pub use clock::*;
use control_slider::*;
use control_slider_inputs::*;
use control_slider_row::*;
use integrated_dock::*;
use layout_selector::*;
#[allow(unused_imports)]
use power_profile_selector::*;
mod pomodoro;
mod pomodoro_controller;
mod pomodoro_popup;
mod pomodoro_timer;
mod systray;
pub(crate) use pomodoro::*;
pub use pomodoro_controller::PomodoroController;
use systray::*;
mod weather_data;
mod weather_icons;
use weather_data::*;
use weather_icons::*;
#[allow(unused_imports)]
mod workspaces;
use workspaces::*;

pub struct BarSurface {
    pub window: gtk4::ApplicationWindow,
    pub connector: String,
    state: Rc<BarShellState>,
    pub hover_state: Rc<Cell<bool>>,
}

impl BarSurface {
    pub fn new(
        app: &gtk4::Application,
        ipc: Rc<RefCell<Option<HyprIpc>>>,
        monitor: Option<&gtk4::gdk::Monitor>,
    ) -> Self {
        // Chrome: ventana layer-shell + overlays + root box + hover strip: ver
        // `bar_surface_build_chrome.rs` (`build_chrome`).
        let (
            connector,
            initial_pinned,
            bg_config,
            window,
            outer_overlay,
            revealer,
            bg_overlay,
            bg_area,
            root_box,
            hover_state,
            hover_strip,
        ) = Self::build_chrome(app, monitor);

        // 1. LauncherButton: ver `bar_surface_build_buttons.rs`
        // (input: `bg_config`).
        let logo_btn = Self::build_launcher(&bg_config);

        // 2. Workspaces — special bar + cápsulas: ver
        // `bar_surface_build_workspaces.rs` (input: `ipc`).
        let (
            ws_pill_wrap,
            ws_bg_area,
            ws_inner_overlay,
            ws_slots_box,
            ws_special_btn,
            ws_special_name,
            ws_area,
            ws_anim,
        ) = Self::build_workspaces(&ipc);

        // 3.+3b. Layout Selector + Bar Pin: ver
        // `bar_surface_build_layout.rs` (input: `initial_pinned`).
        let (layout_btn, layout_area, layout_state, pin_btn, pin_area, pin_anim) =
            Self::build_layout(initial_pinned);

        // 4.+4b. SysTray + IntegratedDock: ver
        // `bar_surface_build_tray.rs` (secciones autocontenidas).
        let (tray_box, systray_state) = Self::build_tray();
        let (
            integrated_dock_wrap,
            integrated_dock_bg,
            integrated_dock_scroll,
            integrated_dock_items_box,
        ) = Self::build_dock();

        // 5.+5b. Controls + BatteryIndicator: ver
        // `bar_surface_build_controls.rs` (secciones autocontenidas).
        let (controls_btn, controls_area, ctrl_state) = Self::build_controls();
        let (
            battery_btn,
            battery_area,
            details_card,
            detail_icon,
            detail_title,
            detail_sub,
            detail_pct,
            profiles_row,
            initial_bat,
            bat_anim,
            bat_popup,
        ) = Self::build_battery();

        // 6. Clock — botón + popup Calendar/Weather/Pomodoro: ver
        // `bar_surface_build_clock.rs` (sección autocontenida).
        let (
            clock_btn,
            clock_bg,
            clock_h_row,
            clock_v_col,
            clock_day_h,
            clock_time_h,
            clock_day_v,
            clock_hours_v,
            clock_mins_v,
            clock_state,
        ) = Self::build_clock();

        // 7. PowerButton (theme/tools/power): ver
        // `bar_surface_build_buttons.rs` (input: `bg_config`).
        let (theme_btn, tools_btn, power_btn) = Self::build_power(&bg_config);

        // Morph click closer (cierra módulos morph abiertos al interactuar
        // con la barra): ver `bar_surface_build_chrome.rs`.
        Self::install_morph_click_closer(&window, &logo_btn, &tools_btn, &power_btn);

        let state = Rc::new(BarShellState {
            window: window.clone(),
            hypr: Rc::clone(&ipc),
            connector: connector.clone(),
            monitor: RefCell::new(monitor.cloned()),
            outer_overlay: outer_overlay.clone(),
            revealer,
            bg_overlay,
            hover_strip,
            bg_area: bg_area.clone(),
            root_box,
            widgets: BarWidgets {
                logo_btn,
                ws_pill_wrap,
                ws_bg_area: ws_bg_area.clone(),
                ws_inner_overlay,
                ws_slots_box,
                ws_special_btn,
                ws_special_name,
                ws_slots: RefCell::new(Vec::new()),
                ws_rendered_sig: RefCell::new(None),
                layout_btn: layout_btn.clone(),
                layout_area: layout_area.clone(),
                pin_btn: pin_btn.clone(),
                pin_area: pin_area.clone(),
                tray_box: tray_box.clone(),
                theme_btn,
                tools_btn,
                integrated_dock_wrap: integrated_dock_wrap.clone(),
                integrated_dock_bg: integrated_dock_bg.clone(),
                integrated_dock_scroll: integrated_dock_scroll.clone(),
                integrated_dock_items_box: integrated_dock_items_box.clone(),
                controls_btn: controls_btn.clone(),
                controls_area: controls_area.clone(),
                battery_btn: battery_btn.clone(),
                battery_area: battery_area.clone(),
                clock_btn: clock_btn.clone(),
                clock_bg: clock_bg.clone(),
                clock_h_row,
                clock_v_col,
                clock_day_h,
                clock_time_h,
                clock_day_v,
                clock_hours_v,
                clock_mins_v,
                power_btn,
            },
            bg_config,
            pinned: Cell::new(initial_pinned),
            mouse_over: Cell::new(false),
            hover_active: Cell::new(false),
            fullscreen: Cell::new(false),
            notch_hovered: Cell::new(false),
            notch_open: Cell::new(false),
            revealed: Cell::new(initial_pinned),
            last_layout_sig: Cell::new(None),
            hide_delay_timer: RefCell::new(None),
            desktop_apps: crate::shared::app_search::scan_desktop_apps(),
            dock_raw_clients: RefCell::new(Vec::new()),
            dock_active_addr: RefCell::new(None),
            dock_items: RefCell::new(Vec::new()),
            dock_focus_cycle: RefCell::new(HashMap::new()),
            pin_hovered: Cell::new(false),
            pin_pressed: Cell::new(false),
            pin_anim,
            battery_snap: RefCell::new(initial_bat),
            bat_hovered: Cell::new(false),
            bat_hover_t: RefCell::new(AnimTrack::new(0.0, EasingCurve::Linear)),
            bat_hover_tick: Cell::new(false),
            bat_icon_t: RefCell::new(AnimTrack::new(0.0, EasingCurve::Linear)),
            bat_icon_tick: Cell::new(false),
            bat_popup_open: Cell::new(false),
            bat_anim,
            bat_popup,
            bat_pop_ui: BatteryPopWidgets {
                details_card,
                detail_icon,
                detail_title,
                detail_sub,
                detail_pct,
                profiles_row,
            },
            layout: layout_state,
            ctrl: ctrl_state,
            clock: clock_state,
            systray: systray_state,
            ws_area,
            ws_anim,
            active_module: RefCell::new(None),
            hover_state: Rc::clone(&hover_state),
        });

        Self::wire_clock(state.clone(), &clock_bg, &clock_btn);

        Self::wire_layout(state.clone(), &layout_area, &layout_btn);

        Self::wire_controls(state.clone(), &controls_area, &controls_btn);

        Self::wire_dock(state.clone(), &integrated_dock_bg, &integrated_dock_scroll);

        Self::wire_battery(state.clone(), &battery_area, &battery_btn);

        Self::wire_workspaces_bg(state.clone(), &ws_bg_area);

        Self::wire_bg(state.clone(), &bg_area);

        Self::wire_systray(state.clone());

        Self::wire_pin(state.clone(), &outer_overlay, &pin_area, &pin_btn);

        Self::apply_bg_layout(&state);
        Self::sync_pin_visual(&state);
        Self::sync_battery_ui(&state, true);
        Self::sync_controls_telemetry(Rc::downgrade(&state));
        Self::render_integrated_dock_items(&state);
        Self::update_reveal(&state);

        Self {
            window,
            connector,
            state,
            hover_state,
        }
    }
}

#[cfg(test)]
#[path = "../../../test/surfaces/bar/tests.rs"]
mod tests;
