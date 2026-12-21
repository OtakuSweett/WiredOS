//! BarSurface — clúster metrics/clock/weather: tick de métricas del
//! compositor, calendario/popup del reloj y rejilla de debug meteorológico,
//! de comportamiento.

use super::*;

impl BarSurface {
    pub fn update_metrics(&self) {
        let now = chrono::Local::now();
        let use_12h = self.state.bg_config.borrow().use_12h_format;
        let (time_str, hours_str, mins_str) = format_clock_parts(&now, use_12h);
        let today = now.date_naive();

        let (weather_avail, weather_sym) = {
            let wv = self.state.clock.weather.borrow();
            (wv.data_available, wv.symbol.clone())
        };
        let day_or_weather = if weather_avail {
            weather_sym
        } else {
            clock_day_abbrev_i18n(today.weekday().num_days_from_sunday())
        };
        if weather_avail {
            self.state.widgets.clock_day_h.add_css_class("weather");
            self.state.widgets.clock_day_v.add_css_class("weather");
        } else {
            self.state.widgets.clock_day_h.remove_css_class("weather");
            self.state.widgets.clock_day_v.remove_css_class("weather");
        }
        self.state.widgets.clock_day_h.set_text(&day_or_weather);
        self.state.widgets.clock_day_v.set_text(&day_or_weather);
        self.state.widgets.clock_time_h.set_text(&time_str);
        self.state.widgets.clock_hours_v.set_text(&hours_str);
        self.state.widgets.clock_mins_v.set_text(&mins_str);

        if *self.state.clock.last_date.borrow() != Some(today) {
            Self::sync_clock_calendar(&self.state, today);
        }

        let next_bat = read_battery_snapshot();
        evaluate_and_notify_battery_alert(&next_bat);
        let changed = *self.state.battery_snap.borrow() != next_bat;
        *self.state.battery_snap.borrow_mut() = next_bat;
        if changed || self.state.bat_popup_open.get() {
            Self::sync_battery_ui(&self.state, changed);
        }
        if self.state.ctrl.popup_open.get() {
            Self::sync_controls_telemetry(Rc::downgrade(&self.state));
        }
    }

    pub(super) fn open_clock_popup(state: &Rc<BarShellState>) {
        let today = chrono::Local::now().date_naive();
        Self::sync_clock_calendar(state, today);
        state.clock.popup_open.set(true);
        state.widgets.clock_btn.add_css_class("popup-open");
        state.widgets.clock_bg.queue_draw();
        state.clock.clock_pop.open();
        crate::services::request_weather_update_if_needed();
    }

    fn sync_clock_calendar(state: &Rc<BarShellState>, today: NaiveDate) {
        *state.clock.last_date.borrow_mut() = Some(today);
        *state.clock.full_date.borrow_mut() = clock_full_date_i18n(today);
        state
            .clock
            .cal_month_lbl
            .set_text(&clock_month_i18n(today.month()));
        let cells = clock_week_cells(today);
        for (idx, (_, dom, is_today)) in cells.into_iter().enumerate() {
            if let Some(lbl) = state.clock.cal_day_nums.get(idx) {
                lbl.set_text(&dom.to_string());
                if is_today {
                    lbl.add_css_class("today");
                } else {
                    lbl.remove_css_class("today");
                }
            }
        }
    }

    pub(super) fn sync_weather_debug_grid(state: &Rc<BarShellState>) {
        let grid = &state.clock.debug_grid;
        while let Some(c) = grid.first_child() {
            grid.remove(&c);
        }
        let selected_code = state.clock.weather.borrow().debug_code;
        for (idx, (code, emoji, name)) in WEATHER_DEBUG_TYPES.iter().enumerate() {
            let row = (idx / 6) as i32;
            let col = (idx % 6) as i32;
            let btn = Button::with_label(emoji);
            btn.add_css_class("weather-debug-btn");
            btn.set_cursor_from_name(Some("pointer"));
            btn.set_tooltip_text(Some(name));
            if *code == selected_code {
                btn.add_css_class("selected");
                if row == 0 && col == 0 {
                    btn.add_css_class("tl");
                }
                if row == 0 && col == 5 {
                    btn.add_css_class("tr");
                }
                if row == 1 && col == 0 {
                    btn.add_css_class("bl");
                }
                if row == 1 && col == 5 {
                    btn.add_css_class("br");
                }
            }
            let picked = *code;
            btn.connect_clicked(move |_| {
                // the service notification refreshes the view (and this grid
                // via `update_weather_view` → `sync_weather_debug_grid`).
                crate::services::weather_set_debug_code(picked);
            });
            grid.attach(&btn, col, row, 1, 1);
        }
    }

    pub fn update_weather_view(&self, view: &ClockWeatherView) {
        *self.state.clock.weather.borrow_mut() = view.clone();
        // temp/description labels, debug toggle state).
        self.state.clock.weather_widget.update(view);
        self.state
            .clock
            .weather_wrapper
            .set_visible(view.data_available);
        self.state
            .clock
            .forecast_panel
            .set_visible(view.data_available && !view.forecast.is_empty());
        self.state.clock.debug_panel.set_visible(view.debug_mode);
        self.state
            .clock
            .debug_time_slider
            .set_value((view.debug_hour / 24.0).clamp(0.0, 1.0));

        let row = &self.state.clock.forecast_row;
        while let Some(c) = row.first_child() {
            row.remove(&c);
        }
        let slice_len = view.forecast.len().min(5);
        for (idx, day) in view.forecast.iter().take(slice_len).enumerate() {
            let col = Box::new(Orientation::Vertical, 2);
            col.set_size_request(49, -1);
            let dn = Label::new(Some(&day.day_name));
            dn.add_css_class("clock-forecast-day");
            let em = make_weather_symbolic_icon(&day.emoji, 20);
            let mx = Label::new(Some(&clock_forecast_temp_str(day.max_temp)));
            mx.add_css_class("clock-forecast-max");
            let mn = Label::new(Some(&clock_forecast_temp_str(day.min_temp)));
            mn.add_css_class("clock-forecast-min");
            col.append(&dn);
            col.append(&em);
            col.append(&mx);
            col.append(&mn);
            row.append(&col);
            // trailing separator IS rendered when fewer than 5 days exist.
            if idx < 4 {
                let sep = Box::new(Orientation::Vertical, 0);
                sep.add_css_class("qml-sep");
                sep.set_size_request(2, 54);
                sep.set_valign(gtk4::Align::Center);
                row.append(&sep);
            }
        }
        Self::sync_weather_debug_grid(&self.state);
        self.update_metrics();
    }

    pub(crate) fn clock_pomodoro_slot(&self) -> &Box {
        &self.state.clock.pomodoro_slot
    }

    pub(crate) fn open_clock_popup_ui(&self) {
        Self::open_clock_popup(&self.state);
    }
}
