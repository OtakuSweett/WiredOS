//! BarSurface — constructores Controls/Sliders (sección 5) y
//! BatteryIndicator (sección 5b) de `new()`, port 1:1 de
//! autocontenidas.

use super::*;

impl BarSurface {
    pub(super) fn build_controls() -> (Box, DrawingArea, ControlsState) {
        let controls_btn = Box::new(Orientation::Horizontal, 0);
        controls_btn.set_size_request(36, 36);
        controls_btn.set_valign(gtk4::Align::Center);
        controls_btn.set_halign(gtk4::Align::Center);
        controls_btn.set_cursor_from_name(Some("pointer"));
        controls_btn.set_tooltip_text(Some(&i18n::t("bar.tooltip.controls")));
        let controls_area = DrawingArea::new();
        controls_area.set_size_request(36, 36);
        controls_area.set_can_target(false);
        controls_btn.append(&controls_area);

        // contentWidth: 220, contentHeight: 164 }` — card 220×164, inner
        // column 220 − 2·16 = 188 × 132 (`ColumnLayout { spacing: 12 }`,
        // 3*36 + 2*12 = 132).
        let ctrl_popup = BarPopup::new(
            &controls_btn,
            BarPopupConfig {
                popup_padding: 16,
                content_width: 188,
                content_height: 132,
                ..Default::default()
            },
        );
        ctrl_popup.content_box().set_spacing(12);

        let volume_row = ControlSliderRow::new(volume_slider_icon(0.0, false), 0.0);
        volume_row.container.set_margin_end(8);
        volume_row.set_wavy(true);
        volume_row.set_wavy_amplitude(audio_wavy_amplitude(0.0, false));
        volume_row.set_wavy_frequency(audio_wavy_frequency(0.0, false));

        let mic_row = ControlSliderRow::new(mic_slider_icon(false), 0.0);
        mic_row.container.set_margin_end(8);
        mic_row.set_wavy(true);
        mic_row.set_wavy_amplitude(audio_wavy_amplitude(0.0, false));
        mic_row.set_wavy_frequency(audio_wavy_frequency(0.0, false));

        let brightness_row = ControlSliderRow::new(crate::shell::icons::SUN, 0.5);
        brightness_row.container.set_margin_end(8);
        brightness_row.set_wavy(true);
        brightness_row.set_wavy_amplitude(1.5 * 0.5);
        brightness_row.set_wavy_frequency(8.0 * 0.5);
        brightness_row.set_icon_rotation(brightness_icon_rotation(0.5));
        brightness_row.set_icon_scale(brightness_icon_scale(0.5));

        ctrl_popup.content_box().append(&volume_row.container);
        ctrl_popup.content_box().append(&mic_row.container);
        ctrl_popup.content_box().append(&brightness_row.container);

        let ctrl_state = ControlsState {
            sink_vol: Cell::new(0.0),
            sink_muted: Cell::new(false),
            src_vol: Cell::new(0.0),
            src_muted: Cell::new(false),
            brightness: Cell::new(0.5),
            popup_open: Cell::new(false),
            hover_t: RefCell::new(AnimTrack::new(0.0, EasingCurve::Linear)),
            hover_tick_active: Cell::new(false),
            volume_row,
            mic_row,
            brightness_row,
            ctrl_popup,
        };

        (controls_btn, controls_area, ctrl_state)
    }

    #[allow(clippy::type_complexity)]
    pub(super) fn build_battery() -> (
        Button,
        DrawingArea,
        Box,
        Label,
        Label,
        Label,
        Label,
        Box,
        BatterySnapshot,
        Rc<RefCell<BatAnim>>,
        BarPopup,
    ) {
        let battery_btn = Button::new();
        battery_btn.add_css_class("qml-action-btn");
        battery_btn.set_size_request(36, 36);
        battery_btn.set_valign(gtk4::Align::Center);
        battery_btn.set_halign(gtk4::Align::Center);
        let battery_area = DrawingArea::new();
        battery_area.set_size_request(36, 36);
        battery_area.set_can_target(false);
        battery_btn.set_child(Some(&battery_area));

        let initial_bat = read_battery_snapshot();
        {
            let bat_init = initial_bat.clone();
            glib::idle_add_local_once(move || evaluate_and_notify_battery_alert(&bat_init));
        }
        let initial_bat_angle =
            battery_arc_target_deg(initial_bat.available, initial_bat.percentage);
        let bat_anim = Rc::new(RefCell::new(BatAnim {
            angle_deg: initial_bat_angle,
            from: initial_bat_angle,
            target: initial_bat_angle,
            start_us: 0,
            active: false,
        }));

        // (default), contentWidth: max(280, column + 2·8), contentHeight:
        // (available ? 64 : 0) + 36 + 2·8 }` — card width fixed 280 (column
        // implicit ≤ 264), inner column 280 − 2·8 = 264 wide; height tracks
        // battery availability (details card 60 + spacing 4 + profiles 36).
        let bat_popup = BarPopup::new(
            &battery_btn,
            BarPopupConfig {
                popup_padding: 8,
                content_width: 264,
                content_height: if initial_bat.available { 100 } else { 36 },
                ..Default::default()
            },
        );

        let bat_pop_col = Box::new(Orientation::Vertical, 4);

        let details_card = Box::new(Orientation::Horizontal, 12);
        details_card.add_css_class("battery-details-card");
        details_card.set_size_request(-1, 60);
        details_card.set_valign(gtk4::Align::Center);

        let detail_icon = Label::new(Some(icons::BATTERY_FULL));
        detail_icon.set_valign(gtk4::Align::Center);
        details_card.append(&detail_icon);

        let detail_text_col = Box::new(Orientation::Vertical, 2);
        detail_text_col.set_hexpand(true);
        detail_text_col.set_valign(gtk4::Align::Center);
        let detail_title = Label::new(None);
        detail_title.add_css_class("battery-details-title");
        detail_title.set_halign(gtk4::Align::Start);
        let detail_sub = Label::new(None);
        detail_sub.add_css_class("battery-details-sub");
        detail_sub.set_halign(gtk4::Align::Start);
        detail_sub.set_ellipsize(gtk4::pango::EllipsizeMode::End);
        detail_sub.set_single_line_mode(true);
        detail_text_col.append(&detail_title);
        detail_text_col.append(&detail_sub);
        details_card.append(&detail_text_col);

        let detail_pct = Label::new(Some("0%"));
        detail_pct.add_css_class("battery-details-pct");
        detail_pct.set_valign(gtk4::Align::Center);
        details_card.append(&detail_pct);

        bat_pop_col.append(&details_card);

        let profiles_row = Box::new(Orientation::Horizontal, 4);
        profiles_row.set_hexpand(true);
        bat_pop_col.append(&profiles_row);
        bat_popup.content_box().append(&bat_pop_col);

        (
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
        )
    }
}
