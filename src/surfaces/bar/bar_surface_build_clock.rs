//! BarSurface — constructor del botón Clock y su popup
//! Calendar/Weather/Pomodoro (sección 6 de `new()`), port 1:1 de
//! comportamiento. La sección es autocontenida: no lee widgets externos.

use super::*;

impl BarSurface {
    pub(super) fn build_clock() -> (
        Box,
        DrawingArea,
        Box,
        Box,
        Label,
        Label,
        Label,
        Label,
        Label,
        ClockState,
    ) {
        let clock_btn = Box::new(Orientation::Horizontal, 0);
        clock_btn.add_css_class("clock-btn");
        clock_btn.set_valign(gtk4::Align::Center);
        clock_btn.set_halign(gtk4::Align::Center);
        clock_btn.set_cursor_from_name(Some("pointer"));

        let clock_overlay = Overlay::new();
        let clock_bg = DrawingArea::new();
        clock_bg.set_can_target(false);
        clock_overlay.set_child(Some(&clock_bg));

        let clock_content_wrap = Box::new(Orientation::Vertical, 0);
        clock_content_wrap.set_valign(gtk4::Align::Center);
        clock_content_wrap.set_halign(gtk4::Align::Center);

        // Horizontal: `RowLayout { spacing: 8 }` + `implicitWidth = row + 24` (`12px` each end)
        let clock_h_row = Box::new(Orientation::Horizontal, 8);
        clock_h_row.set_size_request(-1, 36);
        clock_h_row.set_margin_start(12);
        clock_h_row.set_margin_end(12);
        clock_h_row.set_valign(gtk4::Align::Center);
        clock_h_row.set_halign(gtk4::Align::Center);
        let clock_day_h = Label::new(Some("Mo"));
        clock_day_h.add_css_class("clock-btn-day-text");
        let clock_sep_h = Box::new(Orientation::Vertical, 0);
        clock_sep_h.add_css_class("qml-sep");
        // `Layout.fillHeight` — the RowLayout implicit height is 20 (texts at
        // fontSize(14) measure shorter), so the separator renders 2×20.
        clock_sep_h.set_size_request(2, 20);
        clock_sep_h.set_valign(gtk4::Align::Center);
        let clock_time_h = Label::new(Some("00:00"));
        clock_time_h.add_css_class("clock-btn-time-text");
        clock_h_row.append(&clock_day_h);
        clock_h_row.append(&clock_sep_h);
        clock_h_row.append(&clock_time_h);

        // Vertical: `ColumnLayout { spacing: 4 }` + `implicitHeight = col + 24` (`12px` each end)
        let clock_v_col = Box::new(Orientation::Vertical, 4);
        clock_v_col.set_size_request(36, -1);
        clock_v_col.set_margin_top(12);
        clock_v_col.set_margin_bottom(12);
        clock_v_col.set_halign(gtk4::Align::Center);
        clock_v_col.set_valign(gtk4::Align::Center);
        let clock_day_v = Label::new(Some("Mo"));
        clock_day_v.add_css_class("clock-btn-day-text");
        clock_day_v.set_halign(gtk4::Align::Center);
        let clock_sep_v = Box::new(Orientation::Horizontal, 0);
        clock_sep_v.add_css_class("qml-sep");
        // `Layout.fillWidth` — fills the ColumnLayout width (min 20).
        clock_sep_v.set_size_request(20, 2);
        clock_sep_v.set_halign(gtk4::Align::Fill);
        let clock_hours_v = Label::new(Some("00"));
        clock_hours_v.add_css_class("clock-btn-time-text");
        clock_hours_v.set_halign(gtk4::Align::Center);
        let clock_mins_v = Label::new(Some("00"));
        clock_mins_v.add_css_class("clock-btn-time-text");
        clock_mins_v.set_halign(gtk4::Align::Center);
        clock_v_col.append(&clock_day_v);
        clock_v_col.append(&clock_sep_v);
        clock_v_col.append(&clock_hours_v);
        clock_v_col.append(&clock_mins_v);
        clock_v_col.set_visible(false);

        clock_content_wrap.append(&clock_h_row);
        clock_content_wrap.append(&clock_v_col);
        clock_overlay.add_overlay(&clock_content_wrap);
        clock_overlay.set_measure_overlay(&clock_content_wrap, true);
        clock_btn.append(&clock_overlay);

        // "transparent", popupPadding: 0, contentWidth/Height: popupColumn }`
        // (natural sizing; the three inner cards carry the "popup" variant).
        let clock_pop = BarPopup::new(
            &clock_btn,
            BarPopupConfig {
                popup_padding: 0,
                variant: "transparent".to_owned(),
                content_width: 0,
                content_height: 0,
                ..Default::default()
            },
        );

        let clock_popup_col = Box::new(Orientation::Vertical, 4);

        // Card 1: Mini weekly calendar (`width: 316`, `height: content + 32`)
        let cal_wrapper = Box::new(Orientation::Vertical, 4);
        cal_wrapper.add_css_class("clock-popup-card");
        cal_wrapper.set_size_request(316, -1);
        let cal_content = Box::new(Orientation::Vertical, 4);
        cal_content.set_halign(gtk4::Align::Center);
        cal_content.set_margin_top(16);
        cal_content.set_margin_bottom(16);

        let cal_header = Box::new(Orientation::Horizontal, 0);
        let cal_month_lbl = Label::new(None);
        cal_month_lbl.add_css_class("clock-cal-month");
        cal_month_lbl.set_halign(gtk4::Align::Start);
        cal_month_lbl.set_margin_start(4);
        cal_header.append(&cal_month_lbl);
        cal_content.append(&cal_header);

        let days_row = Box::new(Orientation::Horizontal, 4);
        let day_hdr_keys = [
            "calendar.day.mon",
            "calendar.day.tue",
            "calendar.day.wed",
            "calendar.day.thu",
            "calendar.day.fri",
            "calendar.day.sat",
            "calendar.day.sun",
        ];
        let mut cal_day_nums = Vec::with_capacity(7);
        for key in day_hdr_keys {
            let dcol = Box::new(Orientation::Vertical, 2);
            dcol.set_size_request(36, -1);
            let dhdr = Label::new(Some(&i18n::t(key)));
            dhdr.add_css_class("clock-cal-dayname");
            dhdr.set_halign(gtk4::Align::Center);
            let dnum = Label::new(Some("1"));
            dnum.add_css_class("clock-cal-num");
            dnum.set_size_request(28, 28);
            dnum.set_halign(gtk4::Align::Center);
            dnum.set_valign(gtk4::Align::Center);
            dcol.append(&dhdr);
            dcol.append(&dnum);
            days_row.append(&dcol);
            cal_day_nums.push(dnum);
        }
        cal_content.append(&days_row);
        cal_wrapper.append(&cal_content);
        clock_popup_col.append(&cal_wrapper);

        // Card 2: Weather + 5-day Forecast + Debug Panel (`width: 316`, `visible: dataAvailable`)
        let weather_wrapper = Box::new(Orientation::Vertical, 0);
        weather_wrapper.add_css_class("clock-popup-card");
        weather_wrapper.set_size_request(316, -1);
        weather_wrapper.set_visible(false);
        let weather_inner = Box::new(Orientation::Vertical, 4);
        weather_inner.set_margin_top(8);
        weather_inner.set_margin_bottom(8);
        weather_inner.set_margin_start(8);
        weather_inner.set_margin_end(8);
        // true`, `animationsEnabled: clockPopup.isOpen`; the widget root is
        // a ClippingRectangle radius 0 → GTK overflow Hidden.
        let weather_widget = super::weather_widget::WeatherWidget::new();
        weather_widget.overlay.set_size_request(300, 140);
        weather_widget.overlay.set_overflow(gtk4::Overflow::Hidden);
        weather_inner.append(&weather_widget.overlay);

        let forecast_panel = Box::new(Orientation::Vertical, 0);
        forecast_panel.add_css_class("clock-pane");
        forecast_panel.set_size_request(300, -1);
        forecast_panel.set_visible(false);
        let forecast_row = Box::new(Orientation::Horizontal, 4);
        forecast_row.set_margin_top(8);
        forecast_row.set_margin_bottom(8);
        forecast_row.set_margin_start(8);
        forecast_row.set_margin_end(8);
        forecast_row.set_halign(gtk4::Align::Center);
        forecast_panel.append(&forecast_row);
        weather_inner.append(&forecast_panel);

        let debug_panel = Box::new(Orientation::Vertical, 4);
        debug_panel.set_size_request(300, -1);
        debug_panel.set_visible(false);
        let debug_slider_pane = Box::new(Orientation::Vertical, 0);
        debug_slider_pane.add_css_class("clock-pane");
        debug_slider_pane.set_size_request(300, 36);
        let debug_time_slider = ControlSliderRow::new(icons::CLOCK, 0.5);
        debug_time_slider.container.set_margin_start(12);
        debug_time_slider.container.set_margin_end(12);
        debug_slider_pane.append(&debug_time_slider.container);
        debug_panel.append(&debug_slider_pane);

        let debug_grid_pane = Box::new(Orientation::Vertical, 0);
        debug_grid_pane.add_css_class("clock-pane");
        debug_grid_pane.set_size_request(300, 72);
        let debug_grid = gtk4::Grid::new();
        debug_grid.set_margin_top(4);
        debug_grid.set_margin_bottom(4);
        debug_grid.set_margin_start(4);
        debug_grid.set_margin_end(4);
        debug_grid.set_row_spacing(2);
        debug_grid.set_column_spacing(2);
        debug_grid.set_column_homogeneous(true);
        debug_grid.set_row_homogeneous(true);
        debug_grid_pane.append(&debug_grid);
        debug_panel.append(&debug_grid_pane);

        weather_inner.append(&debug_panel);
        weather_wrapper.append(&weather_inner);
        clock_popup_col.append(&weather_wrapper);

        // Card 3: Pomodoro Wrapper (`width: 316`, inner `Pomodoro` 300px slot)
        let pomodoro_wrapper = Box::new(Orientation::Vertical, 0);
        pomodoro_wrapper.add_css_class("clock-popup-card");
        pomodoro_wrapper.set_size_request(316, -1);
        let pomodoro_slot = Box::new(Orientation::Vertical, 0);
        pomodoro_slot.set_size_request(300, -1);
        pomodoro_slot.set_margin_top(8);
        pomodoro_slot.set_margin_bottom(8);
        pomodoro_slot.set_margin_start(8);
        pomodoro_slot.set_margin_end(8);
        pomodoro_wrapper.append(&pomodoro_slot);
        clock_popup_col.append(&pomodoro_wrapper);

        clock_pop.content_box().append(&clock_popup_col);

        let clock_state = ClockState {
            popup_open: Cell::new(false),
            hover_t: RefCell::new(AnimTrack::new(0.0, EasingCurve::Linear)),
            hover_tick_active: Cell::new(false),
            last_date: RefCell::new(None),
            full_date: RefCell::new(String::new()),
            weather: RefCell::new(ClockWeatherView::default()),
            clock_pop: clock_pop.clone(),
            cal_month_lbl,
            cal_day_nums,
            weather_wrapper,
            weather_widget,
            forecast_panel,
            forecast_row,
            debug_panel,
            debug_time_slider,
            debug_grid,
            pomodoro_slot,
        };

        (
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
        )
    }
}
