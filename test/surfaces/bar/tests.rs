//! Tests de `bar` — port 1:1 del bloque `mod tests` inline que vivía en
//! comportamiento. `super` resuelve a `bar` (mod.rs), por lo que los
//! `use super::{...}` se conservan tal cual.

use super::{
    AudioPillKind, BarBgConfig, BatterySnapshot, IntegratedDockSlot, WEATHER_DEBUG_TYPES,
    audio_pill_hover_alpha, audio_pill_is_expanded, audio_pill_wave_params, audio_pill_wheel_step,
    audio_wavy_amplitude, audio_wavy_frequency, battery_arc_target_deg, battery_color_rgb,
    battery_detail_glyph, battery_icon_glyph, battery_service_icon_glyph, battery_tooltip_text,
    brightness_icon_rotation, brightness_icon_scale, clock_day_abbrev_i18n,
    clock_debug_time_tooltip, clock_forecast_temp_str, clock_full_date_i18n, clock_month_i18n,
    clock_week_cells, compute_audio_pill_dimensions, compute_control_slider_geometry,
    compute_layout_selector_dimensions, control_slider_tooltip_text, control_slider_value_at,
    control_slider_wheel_step, evaluate_battery_alert, format_battery_duration, format_clock_parts,
    integrated_dock_button_bg_alpha, integrated_dock_button_dimensions,
    integrated_dock_corner_radii, integrated_dock_indicator_layout, integrated_dock_indicator_rgba,
    integrated_dock_preferred_dimensions, integrated_dock_slot, layout_popup_button_radii,
    layout_selector_button_tooltip, layout_selector_display_list, layout_selector_display_name,
    layout_selector_icon, mic_slider_icon, pomodoro_is_resuming, pomodoro_play_button_label,
    pomodoro_should_play_alarm, power_profile_highlight_offset, power_profile_icon,
    tools_button_config, tools_toggle_next_module, volume_slider_icon,
};
use crate::shell::{i18n, icons};
use crate::theme::{StyledRectStyle, ThemePalette, parse_hex_rgb};
use chrono::Datelike;

fn sample_bg(contain_bar: bool, frame_enabled: bool, opacity: f64) -> BarBgConfig {
    BarBgConfig {
        position: "top".into(),
        notch_position: "top".into(),
        contain_bar,
        frame_enabled,
        frame_thickness: 6,
        keep_bar_border: false,
        keep_bar_shadow: false,
        pinned_on_startup: true,
        hover_to_reveal: true,
        hover_region_height: 8,
        show_pin_button: true,
        show_battery: true,
        show_tools_button: true,
        show_theme_button: true,
        available_on_fullscreen: false,
        pill_style: "default".into(),
        use_12h_format: false,
        screen_list: Vec::new(),
        integrated_dock: false,
        dock_position: "bottom".into(),
        enable_corners: true,
        roundness: 16,
        shadow_color: "#000000".into(),
        shadow_opacity: 0.5,
        bar_bg: StyledRectStyle {
            bg_color: "#151217".into(),
            border_color: "#3c383e".into(),
            border_width: 2.0,
            opacity,
        },
    }
}

#[test]
fn bar_bg_margins_padding_radii_and_borders_follow_bar_bg_qml_1_to_1() {
    let transparent = sample_bg(false, false, 0.0);
    assert!(!transparent.show_background());
    assert!(!transparent.shadow_visible());
    assert_eq!(transparent.padding(), 0);
    assert_eq!(transparent.outer_margin(), 4);
    assert_eq!(transparent.corner_size(), 0);
    assert_eq!(transparent.radius(), 16);
    assert!(transparent.enable_border());

    let mut contained = sample_bg(true, true, 1.0);
    assert!(contained.effective_contain_bar());
    assert!(contained.show_background());
    assert!(!contained.shadow_visible());
    assert_eq!(contained.shadow_radius(), 20);
    assert!(!contained.shadow_corners_visible());
    assert_eq!(contained.padding(), 4);
    assert_eq!(contained.outer_margin(), 0);
    assert_eq!(contained.radius(), 20);
    assert!(!contained.enable_border());

    contained.keep_bar_shadow = true;
    assert!(contained.shadow_visible());

    let uncontained = sample_bg(false, false, 0.8);
    assert!(uncontained.shadow_visible());
    assert_eq!(uncontained.shadow_radius(), 0);
    assert!(uncontained.shadow_corners_visible());
    assert_eq!(uncontained.shadow_corner_size(), 20);
}

#[test]
fn bar_reveal_pill_style_and_screen_list_match_bar_content_qml() {
    let mut cfg = sample_bg(false, false, 1.0);
    // Pinned without fullscreen always reveals
    assert!(cfg.compute_reveal(true, false, false, false, false, false));
    // Unpinned hides unless hovered, notch_open, or matching-side notch_hovered
    assert!(!cfg.compute_reveal(false, false, false, false, false, false));
    assert!(cfg.compute_reveal(false, true, false, false, false, false));
    assert!(cfg.compute_reveal(false, false, true, false, false, false));
    assert!(cfg.compute_reveal(false, false, false, false, true, false));
    assert!(cfg.compute_reveal(false, false, false, false, false, true));

    // Fullscreen hides unless available_on_fullscreen + revealed trigger
    assert!(!cfg.compute_reveal(true, true, true, true, true, true));
    cfg.available_on_fullscreen = true;
    assert!(cfg.compute_reveal(true, true, false, true, false, false));

    // Pill style radii & screen list filter
    assert_eq!(cfg.outer_pill_radius(), 16.0);
    assert_eq!(cfg.inner_pill_radius(), 16.0);
    cfg.pill_style = "squished".into();
    assert_eq!(cfg.inner_pill_radius(), 8.0);

    assert!(cfg.should_show_on_screen("DP-1"));
    cfg.screen_list = vec!["HDMI-A-1".into()];
    assert!(!cfg.should_show_on_screen("DP-1"));
    assert!(cfg.should_show_on_screen("HDMI-A-1"));
}

#[test]
fn launcher_button_config_resolves_fallback_icon_and_radii_match_qml() {
    let fallback = super::resolve_launcher_icon("");
    assert!(fallback.ends_with("wiredos-icon.svg"));
    assert_eq!(
        super::resolve_launcher_icon(" /usr/share/pixmaps/archlinux-logo.png "),
        "/usr/share/pixmaps/archlinux-logo.png"
    );
    let mut cfg = sample_bg(false, false, 1.0);
    cfg.pill_style = "squished".into();
    let tb = super::launcher_button_config(&cfg);
    assert_eq!(tb.start_radius, Some(16.0));
    assert_eq!(tb.end_radius, Some(8.0));
    assert!(!tb.vertical);
    assert_eq!(
        tb.tooltip_text,
        crate::shell::i18n::t("bar.tooltip.launcher")
    );
    // `keepBarShadow` disables the button shadow; any other combination
    // keeps it enabled (`Config.showBackground` is applied downstream by
    // the ToggleButton renderer).
    let mut contained = sample_bg(true, true, 1.0);
    assert!(!super::launcher_button_config(&contained).enable_shadow);
    contained.keep_bar_shadow = true;
    assert!(super::launcher_button_config(&contained).enable_shadow);
    let no_frame = sample_bg(true, false, 1.0);
    assert!(super::launcher_button_config(&no_frame).enable_shadow);
}

#[test]
fn power_button_config_uses_shutdown_icon_radii_and_i18n_tooltip_match_qml() {
    let mut cfg = sample_bg(false, false, 1.0);
    cfg.pill_style = "squished".into();
    let tb = super::power_button_config(&cfg);
    assert_eq!(tb.button_icon, crate::shell::icons::SHUTDOWN);
    assert_eq!(tb.start_radius, Some(8.0));
    assert_eq!(tb.end_radius, Some(16.0));
    assert!(!tb.vertical);
    assert_eq!(
        tb.tooltip_text,
        crate::shell::i18n::t("bar.tooltip.powermenu")
    );
}

#[test]
fn battery_indicator_colors_arcs_icons_and_tooltips_match_qml_1_to_1() {
    let pal = ThemePalette::default();
    assert_eq!(
        battery_color_rgb(&pal, false, 50.0),
        parse_hex_rgb(&pal.over_background)
    );
    assert_eq!(battery_color_rgb(&pal, true, 10.0), parse_hex_rgb(&pal.red));
    assert_eq!(
        battery_color_rgb(&pal, true, 90.0),
        parse_hex_rgb(&pal.green)
    );
    let mid = battery_color_rgb(&pal, true, 50.0);
    let red = parse_hex_rgb(&pal.red);
    let green = parse_hex_rgb(&pal.green);
    assert!((mid.0 - (red.0 + green.0) * 0.5).abs() < 1e-6);

    assert_eq!(battery_arc_target_deg(false, 80.0), 0.0);
    assert_eq!(battery_arc_target_deg(true, 100.0), 270.0);
    assert_eq!(battery_arc_target_deg(true, 50.0), 135.0);

    assert_eq!(battery_icon_glyph(true, true, "balanced"), icons::PLUG);
    assert_eq!(
        battery_icon_glyph(true, false, "balanced"),
        icons::LIGHTNING
    );
    assert_eq!(
        battery_icon_glyph(false, false, "power-saver"),
        icons::POWER_SAVE
    );
    assert_eq!(power_profile_icon("performance"), icons::PERFORMANCE);
    assert_eq!(
        battery_detail_glyph(true, true, 95.0),
        icons::BATTERY_CHARGING
    );
    assert_eq!(battery_detail_glyph(true, false, 95.0), icons::BATTERY_FULL);
    assert_eq!(battery_detail_glyph(true, false, 75.0), icons::BATTERY_HIGH);
    assert_eq!(
        battery_detail_glyph(true, false, 50.0),
        icons::BATTERY_MEDIUM
    );
    assert_eq!(battery_detail_glyph(true, false, 25.0), icons::BATTERY_LOW);
    assert_eq!(battery_detail_glyph(true, false, 5.0), icons::BATTERY_EMPTY);
    assert_eq!(
        battery_detail_glyph(false, false, 50.0),
        icons::BATTERY_EMPTY
    );
    assert_eq!(format_battery_duration(5100), "1h 25m");
    assert_eq!(format_battery_duration(1200), "20m");

    let mut snap = BatterySnapshot::default();
    assert!(!battery_tooltip_text(&snap).is_empty());
    snap.available = true;
    snap.percentage = 72.4;
    snap.is_charging = true;
    let tip = battery_tooltip_text(&snap);
    assert!(tip.contains("72"));

    assert_eq!(
        battery_service_icon_glyph(false, false, 80.0),
        icons::BATTERY_EMPTY
    );
    assert_eq!(
        battery_service_icon_glyph(true, true, 10.0),
        icons::BATTERY_CHARGING
    );
    assert_eq!(
        battery_service_icon_glyph(true, false, 76.0),
        icons::BATTERY_FULL
    );
    assert_eq!(
        battery_service_icon_glyph(true, false, 51.0),
        icons::BATTERY_HIGH
    );
    assert_eq!(
        battery_service_icon_glyph(true, false, 26.0),
        icons::BATTERY_MEDIUM
    );
    assert_eq!(
        battery_service_icon_glyph(true, false, 6.0),
        icons::BATTERY_LOW
    );
    assert_eq!(
        battery_service_icon_glyph(true, false, 5.0),
        icons::BATTERY_EMPTY
    );

    let mut last = 0u8;
    assert!(evaluate_battery_alert(true, false, 50.0, &mut last).is_none());
    let low = evaluate_battery_alert(true, false, 20.4, &mut last).unwrap();
    assert_eq!(low.threshold, 20);
    assert_eq!(low.summary, "Low battery");
    assert!(!low.is_critical);
    assert!(low.body.contains("Battery is at 20%."));
    // Same threshold suppresses repeat
    assert!(evaluate_battery_alert(true, false, 18.0, &mut last).is_none());
    // Dropping <= 10 triggers critical alert
    let crit = evaluate_battery_alert(true, false, 10.9, &mut last).unwrap();
    assert_eq!(crit.threshold, 10);
    assert_eq!(crit.summary, "Critical battery");
    assert!(crit.is_critical);
    // Plugging in resets last threshold
    assert!(evaluate_battery_alert(true, true, 9.0, &mut last).is_none());
    assert_eq!(last, 0);
}

#[test]
fn control_slider_row_geometry_wheel_and_tooltip_match_qml_1_to_1() {
    assert_eq!(control_slider_value_at(-10.0, 200.0), 0.0);
    assert_eq!(control_slider_value_at(100.0, 200.0), 0.5);
    assert_eq!(control_slider_value_at(300.0, 200.0), 1.0);
    assert_eq!(control_slider_value_at(10.0, 0.0), 0.0);

    assert_eq!(control_slider_wheel_step(0.5, -1.0), Some(0.55));
    assert_eq!(control_slider_wheel_step(0.5, 1.0), Some(0.45));
    assert_eq!(control_slider_wheel_step(0.98, -1.0), Some(1.0));
    assert_eq!(control_slider_wheel_step(0.02, 1.0), Some(0.0));
    assert_eq!(control_slider_wheel_step(0.5, 0.0), None);

    assert_eq!(control_slider_tooltip_text(0.456), "46%");
    assert_eq!(control_slider_tooltip_text(1.0), "100%");

    let idle = compute_control_slider_geometry(200.0, 0.5, 4.0, 16.0, 16.0);
    assert_eq!(idle.handle_x, 98.0);
    assert_eq!(idle.handle_w, 4.0);
    assert_eq!(idle.handle_h, 16.0);
    assert_eq!(idle.handle_radius, 2.0);
    assert_eq!(idle.track_radius, 2.0);
    assert_eq!(idle.fill_end, 94.0);
    assert_eq!(idle.bg_start, 106.0);

    let pressed = compute_control_slider_geometry(200.0, 0.5, 2.0, 20.0, 16.0);
    assert_eq!(pressed.handle_x, 99.0);
    assert_eq!(pressed.fill_end, 95.0);
    assert_eq!(pressed.bg_start, 105.0);
}

#[test]
fn controls_button_icons_wave_params_and_sun_transform_match_qml_1_to_1() {
    assert_eq!(volume_slider_icon(0.7, true), icons::SPEAKER_SLASH);
    assert_eq!(volume_slider_icon(0.0, false), icons::SPEAKER_X);
    assert_eq!(volume_slider_icon(0.10, false), icons::SPEAKER_NONE);
    assert_eq!(volume_slider_icon(0.35, false), icons::SPEAKER_LOW);
    assert_eq!(volume_slider_icon(0.80, false), icons::SPEAKER_HIGH);

    assert_eq!(mic_slider_icon(true), icons::MIC_SLASH);
    assert_eq!(mic_slider_icon(false), icons::MIC);

    assert_eq!(audio_wavy_amplitude(0.8, true), 0.5);
    assert_eq!(audio_wavy_frequency(0.8, true), 1.0);
    assert!((audio_wavy_amplitude(0.5, false) - 0.75).abs() < 1e-9);
    assert!((audio_wavy_frequency(0.5, false) - 4.0).abs() < 1e-9);

    assert_eq!(brightness_icon_rotation(0.0), 0.0);
    assert_eq!(brightness_icon_rotation(0.5), 90.0);
    assert_eq!(brightness_icon_rotation(1.0), 180.0);
    assert!((brightness_icon_scale(0.0) - 0.8).abs() < 1e-9);
    assert!((brightness_icon_scale(1.0) - 1.0).abs() < 1e-9);
}

#[test]
fn integrated_dock_slot_radii_and_dimensions_match_qml_1_to_1() {
    assert_eq!(integrated_dock_slot("left"), IntegratedDockSlot::Start);
    assert_eq!(integrated_dock_slot("start"), IntegratedDockSlot::Start);
    assert_eq!(integrated_dock_slot("center"), IntegratedDockSlot::Center);
    assert_eq!(integrated_dock_slot("right"), IntegratedDockSlot::End);
    assert_eq!(integrated_dock_slot("end"), IntegratedDockSlot::End);
    // side slot — everything else (top/bottom/unknown) is Center.
    assert_eq!(integrated_dock_slot("top"), IntegratedDockSlot::Center);
    assert_eq!(integrated_dock_slot("bottom"), IntegratedDockSlot::Center);

    assert_eq!(integrated_dock_preferred_dimensions(false, 88), (96, 36));
    assert_eq!(integrated_dock_preferred_dimensions(true, 88), (36, 96));

    let mut cfg = sample_bg(false, false, 1.0);
    cfg.pill_style = "squished".into();
    cfg.dock_position = "center".into();
    assert_eq!(integrated_dock_corner_radii(&cfg), (16.0, 16.0, 16.0, 16.0));
    cfg.dock_position = "left".into();
    assert_eq!(integrated_dock_corner_radii(&cfg), (8.0, 16.0, 16.0, 8.0));
    cfg.dock_position = "right".into();
    assert_eq!(integrated_dock_corner_radii(&cfg), (16.0, 8.0, 8.0, 16.0));
    // end=outerRadius regardless of dock position → (inner, inner, outer,
    // outer) = (8, 8, 16, 16) squished.
    cfg.position = "left".into();
    assert_eq!(integrated_dock_corner_radii(&cfg), (8.0, 8.0, 16.0, 16.0));
    cfg.dock_position = "center".into();
    assert_eq!(integrated_dock_corner_radii(&cfg), (8.0, 8.0, 16.0, 16.0));
}

#[test]
fn integrated_dock_app_button_sizes_states_and_indicators_match_qml_1_to_1() {
    assert_eq!(
        integrated_dock_button_dimensions(false, false, 18),
        (26, 26)
    );
    assert_eq!(integrated_dock_button_dimensions(true, false, 18), (2, 18));
    assert_eq!(integrated_dock_button_dimensions(true, true, 18), (18, 2));

    assert!((integrated_dock_button_bg_alpha(false, false, false) - 0.0).abs() < 1e-9);
    assert!((integrated_dock_button_bg_alpha(false, true, false) - 0.105).abs() < 1e-9);
    assert!((integrated_dock_button_bg_alpha(false, false, true) - 0.15).abs() < 1e-9);
    assert!((integrated_dock_button_bg_alpha(true, false, false) - 0.3).abs() < 1e-9);
    assert!((integrated_dock_button_bg_alpha(true, true, true) - 1.0).abs() < 1e-9);

    assert_eq!(integrated_dock_indicator_layout(1), (1, 6.0));
    assert_eq!(integrated_dock_indicator_layout(3), (3, 6.0));
    assert_eq!(integrated_dock_indicator_layout(5), (3, 4.0));

    let pal = ThemePalette::default();
    assert_eq!(integrated_dock_indicator_rgba(&pal, true).3, 1.0);
    assert_eq!(integrated_dock_indicator_rgba(&pal, false).3, 0.4);
}

#[test]
fn layout_selector_dimensions_icons_names_and_vertical_order_match_qml_1_to_1() {
    assert_eq!(layout_selector_icon("dwindle"), icons::DWINDLE);
    assert_eq!(layout_selector_icon("master"), icons::MASTER);
    assert_eq!(layout_selector_icon("scrolling"), icons::SCROLLING);
    assert_eq!(layout_selector_icon("monocle"), icons::MONOCLE);
    assert_eq!(layout_selector_icon("other"), icons::DWINDLE);

    assert_eq!(layout_selector_display_name("dwindle"), "Dwindle");
    assert_eq!(layout_selector_display_name("master"), "Master");
    assert_eq!(layout_selector_display_name("scrolling"), "Scrolling");
    assert_eq!(layout_selector_display_name("monocle"), "Monocle");
    assert_eq!(layout_selector_display_name("hy3"), "hy3");

    assert!(layout_selector_button_tooltip("master").contains("Master"));

    assert_eq!(
        layout_popup_button_radii(false, true, false, 16.0),
        (16.0, 16.0, 16.0, 16.0)
    );
    assert_eq!(
        layout_popup_button_radii(true, true, false, 16.0),
        (16.0, 16.0, 8.0, 8.0)
    );
    assert_eq!(
        layout_popup_button_radii(true, false, false, 16.0),
        (8.0, 8.0, 8.0, 8.0)
    );
    assert_eq!(
        layout_popup_button_radii(true, false, true, 16.0),
        (8.0, 8.0, 16.0, 16.0)
    );

    let layouts = vec![
        "dwindle".to_owned(),
        "master".to_owned(),
        "scrolling".to_owned(),
    ];
    assert_eq!(
        layout_selector_display_list(&layouts, false),
        vec!["dwindle", "master", "scrolling"]
    );
    assert_eq!(
        layout_selector_display_list(&layouts, true),
        vec!["scrolling", "master", "dwindle"]
    );

    assert_eq!(compute_layout_selector_dimensions(3, false), (104, 36));
    assert_eq!(compute_layout_selector_dimensions(3, true), (36, 104));
    assert_eq!(compute_layout_selector_dimensions(2, false), (70, 36));
}

#[test]
fn mic_slider_dimensions_hover_wheel_and_external_wave_gate_match_qml_1_to_1() {
    assert_eq!(compute_audio_pill_dimensions(false, false), (36, 36));
    assert_eq!(compute_audio_pill_dimensions(true, false), (150, 36));
    assert_eq!(compute_audio_pill_dimensions(true, true), (36, 150));

    assert_eq!(audio_pill_hover_alpha(true, false), 0.25);
    assert_eq!(audio_pill_hover_alpha(true, true), 0.0);
    assert_eq!(audio_pill_hover_alpha(false, false), 0.0);

    assert_eq!(audio_pill_wheel_step(0.5, -1.0, false), None);
    assert_eq!(audio_pill_wheel_step(0.5, -1.0, true), Some(0.6));
    assert_eq!(audio_pill_wheel_step(0.5, 1.0, true), Some(0.4));
    assert_eq!(audio_pill_wheel_step(0.95, -1.0, true), Some(1.0));
    assert_eq!(audio_pill_wheel_step(0.05, 1.0, true), Some(0.0));

    assert_eq!(audio_pill_wave_params(false, 0.8, false), (0.0, 0.0));
    assert_eq!(audio_pill_wave_params(true, 0.8, true), (0.5, 1.0));
    assert!((audio_pill_wave_params(true, 0.5, false).0 - 0.75).abs() < 1e-9);
    assert!((audio_pill_wave_params(true, 0.5, false).1 - 4.0).abs() < 1e-9);
}

#[test]
fn power_profile_selector_highlight_offset_reverse_order_and_sizes_match_qml_1_to_1() {
    assert_eq!(power_profile_highlight_offset(0), 2.0);
    assert_eq!(power_profile_highlight_offset(1), 36.0);
    assert_eq!(power_profile_highlight_offset(2), 70.0);

    let profiles = vec![
        "power-saver".to_owned(),
        "balanced".to_owned(),
        "performance".to_owned(),
    ];
    assert_eq!(
        layout_selector_display_list(&profiles, true),
        vec!["performance", "balanced", "power-saver"]
    );
    assert_eq!(compute_layout_selector_dimensions(3, false), (104, 36));
    assert_eq!(compute_layout_selector_dimensions(3, true), (36, 104));
    assert_eq!(compute_layout_selector_dimensions(0, false), (4, 36));
}

#[test]
fn tools_button_icon_tooltip_and_toggle_target_match_qml_1_to_1() {
    let (icon, tooltip) = tools_button_config();
    assert_eq!(icon, icons::TOOLBOX);
    assert!(!tooltip.is_empty());
    assert_eq!(tools_toggle_next_module(None), "tools");
    assert_eq!(tools_toggle_next_module(Some("launcher")), "tools");
    assert_eq!(tools_toggle_next_module(Some("tools")), "");

    // Deterministic bar toggle cycle: closed -> open -> closed.
    let mut active: Option<&'static str> = None;
    assert!(!super::bar_press_should_close_morph(active, Some("tools")));
    let next = tools_toggle_next_module(active);
    active = (!next.is_empty()).then_some(next);
    assert_eq!(active, Some("tools"));

    // Pressing tools_btn while tools is open must NOT close on press (would reopen on release).
    assert!(!super::bar_press_should_close_morph(active, Some("tools")));
    let next2 = tools_toggle_next_module(active);
    active = (!next2.is_empty()).then_some(next2);
    assert_eq!(active, None);

    // Pressing any other bar button while tools is open closes tools immediately.
    assert!(super::bar_press_should_close_morph(Some("tools"), None));
    assert!(super::bar_press_should_close_morph(
        Some("tools"),
        Some("launcher")
    ));
}

#[test]
fn reconnected_bar_modules_and_battery_visibility_follow_config() {
    let cfg = super::BarBgConfig::load();
    assert!(cfg.show_battery);
    assert!(cfg.show_tools_button);
    assert!(cfg.show_theme_button);

    let theme_cfg = super::theme_button_config(&cfg);
    assert_eq!(theme_cfg.button_icon, crate::shell::icons::MAGIC_WAND);

    let mut snap = super::BatterySnapshot {
        available: false,
        available_profiles: Vec::new(),
        ..Default::default()
    };
    assert!(!super::should_show_bar_battery(&snap, true));
    snap.available = true;
    assert!(super::should_show_bar_battery(&snap, true));
    assert!(!super::should_show_bar_battery(&snap, false));
    snap.available = false;
    snap.available_profiles = vec!["balanced".to_string(), "performance".to_string()];
    assert!(super::should_show_bar_battery(&snap, true));
}

#[test]
fn volume_slider_auto_expands_on_external_change_and_matches_qml_1_to_1() {
    assert!(!audio_pill_is_expanded(
        AudioPillKind::Microphone,
        false,
        false,
        true
    ));
    assert!(audio_pill_is_expanded(
        AudioPillKind::Volume,
        false,
        false,
        true
    ));
    assert!(audio_pill_is_expanded(
        AudioPillKind::Microphone,
        false,
        true,
        false
    ));
    assert_eq!(volume_slider_icon(0.0, false), icons::SPEAKER_X);
    assert_eq!(volume_slider_icon(0.15, false), icons::SPEAKER_NONE);
    assert_eq!(volume_slider_icon(0.30, false), icons::SPEAKER_LOW);
    assert_eq!(volume_slider_icon(0.90, false), icons::SPEAKER_HIGH);
    assert_eq!(volume_slider_icon(0.50, true), icons::SPEAKER_SLASH);
}

#[test]
fn clock_formats_calendar_week_forecast_temps_and_debug_grid_match_qml_1_to_1() {
    use chrono::TimeZone;
    let dt = chrono::FixedOffset::east_opt(0)
        .unwrap()
        .with_ymd_and_hms(2026, 12, 4, 9, 5, 0)
        .unwrap();
    assert_eq!(
        format_clock_parts(&dt, false),
        ("09:05".into(), "09".into(), "05".into())
    );
    assert_eq!(
        format_clock_parts(&dt, true),
        ("9:05 am".into(), "9".into(), "05 am".into())
    );

    let dt_pm = chrono::FixedOffset::east_opt(0)
        .unwrap()
        .with_ymd_and_hms(2026, 12, 4, 0, 7, 0)
        .unwrap();
    assert_eq!(
        format_clock_parts(&dt_pm, true),
        ("12:07 am".into(), "12".into(), "07 am".into())
    );

    let today = chrono::NaiveDate::from_ymd_opt(2026, 12, 4).unwrap();
    let week = clock_week_cells(today);
    assert_eq!(week.len(), 7);
    assert_eq!(week[0].1, 30);
    assert_eq!(week[4].1, 4);
    assert!(week[4].2);
    assert!(!week[0].2);
    assert!(!clock_day_abbrev_i18n(today.weekday().num_days_from_sunday()).is_empty());
    assert!(!clock_month_i18n(today.month()).is_empty());
    assert!(clock_full_date_i18n(today).contains("2026"));

    assert_eq!(clock_forecast_temp_str(12.4), "+12°");
    assert_eq!(clock_forecast_temp_str(0.0), "+0°");
    assert_eq!(clock_forecast_temp_str(-3.6), "-4°");
    assert_eq!(clock_debug_time_tooltip(6.5), "06:30");
    assert_eq!(WEATHER_DEBUG_TYPES.len(), 12);
}

#[test]
fn clock_indicator_constants_match_qml_1_to_1() {
    let css = crate::theme::generate_css();
    assert!(css.contains(".clock-indicator"));
    assert!(css.contains("font-size: 20px;"));
    assert!(!icons::CLOCK.is_empty());
}

#[test]
fn pomodoro_states_labels_and_alarm_gate_match_qml_1_to_1() {
    let cfg = crate::shell::config::PomodoroConfig::default();
    assert!(!pomodoro_is_resuming(false, false, 1500, true, &cfg));
    assert!(pomodoro_is_resuming(false, false, 1499, true, &cfg));
    assert!(!pomodoro_is_resuming(true, false, 1499, true, &cfg));
    assert!(!pomodoro_is_resuming(false, true, 0, true, &cfg));

    assert_eq!(
        pomodoro_play_button_label(false, false, true, false),
        i18n::t("pomodoro.start_work")
    );
    assert_eq!(
        pomodoro_play_button_label(false, false, false, false),
        i18n::t("pomodoro.start_rest")
    );
    assert_eq!(
        pomodoro_play_button_label(true, false, true, false),
        i18n::t("pomodoro.pause")
    );
    assert_eq!(
        pomodoro_play_button_label(false, false, true, true),
        i18n::t("pomodoro.resume")
    );
    assert_eq!(
        pomodoro_play_button_label(false, true, true, false),
        i18n::t("pomodoro.stop_alarm")
    );

    assert!(pomodoro_should_play_alarm(true, true, true));
    assert!(pomodoro_should_play_alarm(false, false, true));
    assert!(pomodoro_should_play_alarm(false, true, false));
    assert!(!pomodoro_should_play_alarm(false, true, true));

    let css = crate::theme::generate_css();
    for cls in [
        ".pomodoro-pill-btn",
        ".pomodoro-reset-btn",
        ".pomodoro-timer-input",
        ".pomodoro-colon",
        ".pomodoro-ctrl-btn",
        ".pomodoro-play-btn",
        ".pomodoro-setting-label",
    ] {
        assert!(css.contains(cls), "missing css class {cls}");
    }
}

#[test]
fn bar_weather_pill_logic_and_open_meteo_parsing_match_qml_1_to_1() {
    use super::{
        BarWeatherFetchResult, WeatherTarget, weather_code_emoji, weather_fetch_with_transport,
        weather_format_temp, weather_parse_target, weather_percent_encode,
        weather_retry_backoff_ms, weather_vertical_temp_text,
    };

    assert_eq!(weather_code_emoji(0), "☀️");
    assert_eq!(weather_code_emoji(52), "🌦️");
    assert_eq!(weather_code_emoji(57), "🧊");
    assert_eq!(weather_code_emoji(73), "❄️");
    assert_eq!(weather_code_emoji(95), "⛈️");
    assert_eq!(weather_code_emoji(999), "❓");

    assert_eq!(
        weather_percent_encode("São Paulo, BR #1!"),
        "São%20Paulo%2C%20BR%20%231%21"
    );
    assert_eq!(weather_parse_target("   "), WeatherTarget::GeoIp);
    assert_eq!(
        weather_parse_target(" 19.4326 , -99.1332 "),
        WeatherTarget::Coordinates {
            lat: "19.4326".into(),
            lon: "-99.1332".into(),
        }
    );
    assert_eq!(
        weather_parse_target("Tokyo"),
        WeatherTarget::GeocodeCity("Tokyo".into())
    );

    assert_eq!(weather_format_temp(-0.2, "C"), "0°C");
    assert_eq!(weather_format_temp(20.0, "F"), "68°F");
    assert_eq!(weather_vertical_temp_text(true, "68°F"), "68°");
    assert_eq!(weather_vertical_temp_text(false, "68°F"), "68°F");

    assert_eq!(weather_retry_backoff_ms(1), 5_000);
    assert_eq!(weather_retry_backoff_ms(2), 10_000);
    assert_eq!(weather_retry_backoff_ms(3), 20_000);
    assert_eq!(weather_retry_backoff_ms(10), 600_000);

    let mut requested_urls = Vec::new();
    let res = weather_fetch_with_transport("Mexico City", "C", |url| {
        requested_urls.push(url.to_owned());
        if url.contains("geocoding-api.open-meteo.com") {
            Some(serde_json::json!({
                "results": [{ "latitude": 19.43, "longitude": -99.13 }]
            }))
        } else {
            Some(serde_json::json!({
                "current_weather": { "weathercode": 2, "temperature": 21.6 }
            }))
        }
    })
    .expect("weather fetch succeeds");
    assert_eq!(
        res,
        BarWeatherFetchResult {
            lat: "19.43".into(),
            lon: "-99.13".into(),
            symbol: "⛅".into(),
            temp: "22°C".into(),
        }
    );
    assert_eq!(requested_urls.len(), 2);

    let css = crate::theme::generate_css();
    assert!(css.contains(".bar-weather-symbol"));
    assert!(css.contains(".bar-weather-temp"));
}

#[test]
fn systray_chevron_grid_radii_and_drop_overlays_match_qml_1_to_1() {
    use super::{
        systray_chevron_icon, systray_chevron_icon_opacity, systray_chevron_overlay_alpha,
        systray_corner_radii, systray_overflow_grid_dims,
    };

    assert_eq!(systray_chevron_icon("top"), icons::CARET_DOWN);
    assert_eq!(systray_chevron_icon("bottom"), icons::CARET_UP);
    assert_eq!(systray_chevron_icon("left"), icons::CARET_RIGHT);
    assert_eq!(systray_chevron_icon("right"), icons::CARET_LEFT);

    assert_eq!(systray_overflow_grid_dims(0), (1, 1, 20, 20));
    assert_eq!(systray_overflow_grid_dims(3), (3, 1, 76, 20));
    assert_eq!(systray_overflow_grid_dims(5), (5, 1, 132, 20));
    assert_eq!(systray_overflow_grid_dims(7), (5, 2, 132, 48));

    assert_eq!(
        systray_corner_radii(false, 4.0, 12.0),
        (4.0, 12.0, 4.0, 12.0)
    );
    assert_eq!(
        systray_corner_radii(true, 4.0, 12.0),
        (4.0, 4.0, 12.0, 12.0)
    );

    assert_eq!(systray_chevron_overlay_alpha(false, false), 0.0);
    assert_eq!(systray_chevron_overlay_alpha(false, true), 0.12);
    assert_eq!(systray_chevron_overlay_alpha(true, true), 0.45);
    assert_eq!(systray_chevron_icon_opacity(false), 0.8);
    assert_eq!(systray_chevron_icon_opacity(true), 1.0);

    let css = crate::theme::generate_css();
    assert!(css.contains(".systray-overflow-empty"));
    assert!(css.contains(".systray-item-btn"));
    assert!(css.contains(".systray-item-img.dragging"));
    assert!(css.contains(".systray-menu-item"));
    assert!(css.contains(".systray-menu-sep-wrap"));
    assert!(css.contains("min-height: 36px;"));
    assert!(css.contains("min-height: 10px;"));
    assert!(css.contains("border-radius"));
}

#[test]
fn workspaces_dynamic_multi_monitor_special_and_spatial_icons_match_qml_1_to_1() {
    use super::{
        workspaces_compute_slots, workspaces_display_num, workspaces_group_for_monitor,
        workspaces_horizontal_icon_positions_with, workspaces_occupied_ranges,
        workspaces_special_name, workspaces_vertical_icons_with,
    };
    use crate::shared::hypr_ipc::{CompositorClient, CompositorMonitor, CompositorWorkspace};

    assert_eq!(workspaces_group_for_monitor("HDMI-A-2", 1, 10), 1);
    assert_eq!(workspaces_group_for_monitor("DP-2", 15, 10), 0);
    assert_eq!(workspaces_group_for_monitor("eDP-1", 12, 10), 1);

    assert_eq!(workspaces_display_num(10, false, 10), "0");
    assert_eq!(workspaces_display_num(20, false, 10), "0");
    assert_eq!(workspaces_display_num(14, false, 10), "4");
    assert_eq!(workspaces_display_num(14, true, 10), "14");

    let mon_sp = CompositorMonitor {
        special_workspace_id: -98,
        special_workspace_name: "special:magic".into(),
        ..Default::default()
    };
    assert_eq!(workspaces_special_name(&mon_sp).as_deref(), Some("magic"));
    assert_eq!(workspaces_special_name(&CompositorMonitor::default()), None);

    let occ: std::collections::HashSet<i32> = [2, 5, 9].into_iter().collect();
    let dyn_ws = vec![
        CompositorWorkspace {
            id: 9,
            ..Default::default()
        },
        CompositorWorkspace {
            id: 2,
            ..Default::default()
        },
        CompositorWorkspace {
            id: 5,
            ..Default::default()
        },
    ];
    // Active workspace 6 not yet in dynamic list -> inserted cleanly at sorted index 2
    let (slot_ids, occ_flags, active_idx) = workspaces_compute_slots(true, 10, 0, 6, &dyn_ws, &occ);
    assert_eq!(slot_ids, vec![2, 5, 6, 9]);
    assert_eq!(occ_flags, vec![true, true, false, true]);
    assert_eq!(active_idx, 2);
    assert_eq!(workspaces_occupied_ranges(&occ_flags), vec![(0, 1), (3, 3)]);

    // Spatial horizontal 2-window stacked vs side-by-side layout
    let c1 = CompositorClient {
        class: "kitty".into(),
        at: [0, 0],
        size: [1920, 500],
        ..Default::default()
    };
    let c2 = CompositorClient {
        class: "zen".into(),
        at: [0, 520],
        size: [1920, 500],
        ..Default::default()
    };
    let pos = workspaces_horizontal_icon_positions_with(
        &[c1.clone(), c2.clone()],
        1920,
        1080,
        28.0,
        |c| Some(c.to_owned()),
    );
    assert_eq!(pos.len(), 2);
    assert!(pos[0].2 < pos[1].2);

    let c3 = CompositorClient {
        class: "kitty".into(),
        ..Default::default()
    };
    let c4 = CompositorClient {
        class: "code".into(),
        ..Default::default()
    };
    let (v_icons, v_sz) = workspaces_vertical_icons_with(&[c1, c2, c3, c4], |c| Some(c.to_owned()));
    assert_eq!(v_icons, vec!["kitty", "zen", "code"]);
    assert_eq!(v_sz, 8);

    let css = crate::theme::generate_css();
    assert!(css.contains(".ws-special-btn"));
    assert!(css.contains("font-size: 13px;"));
}
