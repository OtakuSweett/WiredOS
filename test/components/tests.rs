//! Tests de `components` — port 1:1 del bloque `mod tests` inline que
//! (mod.rs), por lo que el `use super::*;` se conserva tal cual.

use super::*;

#[test]
fn circular_control_arcs_drag_wheel_and_css_match_qml_1_to_1() {
    let def = CircularControlConfig::default();
    assert!(def.show_background);
    assert!((def.icon_scale - 1.0).abs() < 1e-6);
    assert!((def.handle_spacing - 6.0).abs() < 1e-6);
    assert!((def.handle_size - 8.0).abs() < 1e-6);
    assert!((def.line_width - 4.0).abs() < 1e-6);
    assert!((def.gap_angle - 45.0).abs() < 1e-6);

    // `angle = value * (360 - 2*45) = value * 270`
    assert!((circular_control_target_angle(0.5, 45.0) - 135.0).abs() < 1e-6);
    assert!((circular_control_drag_value(0.25, 35.0) - 0.60).abs() < 1e-6);
    assert!((circular_control_drag_value(0.25, -50.0) - 0.0).abs() < 1e-6);
    assert!((circular_control_wheel_step(0.4, -1.0).unwrap() - 0.5).abs() < 1e-6);
    assert!((circular_control_wheel_step(0.4, 1.0).unwrap() - 0.3).abs() < 1e-6);

    let zero_arcs = circular_control_arcs(0.0, 16.0, 45.0, 6.0);
    assert!(zero_arcs.progress_end_rad.is_none());
    assert!(zero_arcs.remaining_arc.is_some());

    let full_arcs = circular_control_arcs(270.0, 16.0, 45.0, 6.0);
    assert!(full_arcs.progress_end_rad.is_some());
    assert!(full_arcs.remaining_arc.is_none());
}

#[test]
fn circular_control_toggle_and_accent_config_defaults() {
    // `set_toggled` / `set_accent_color` mutate `CircularControlConfig`
    // state read by `draw_circular_control` at paint time. Widget
    // instantiation needs a display, so (matching this module's pure-state
    // tests) assert the config contract the setters rely on.
    let def = CircularControlConfig::default();
    assert!(!def.is_toggled, "volume/mic start untoggled");
    assert!(!def.is_toggleable);
    // accent defaults to the palette primary token/hex (non-empty) so the
    // progress arc is always coloured before the caller overrides it.
    assert!(!def.accent_color.is_empty());
}

#[test]
fn circular_seek_bar_geometry_wavy_points_and_pointer_mapping_match_qml_1_to_1() {
    let def = CircularSeekBarConfig::default();
    assert!((def.start_angle_deg - 180.0).abs() < 1e-6);
    assert!((def.span_angle_deg - 180.0).abs() < 1e-6);
    assert!((def.line_width - 6.0).abs() < 1e-6);
    assert!((def.ring_padding - 12.0).abs() < 1e-6);
    assert!((def.handle_spacing - 10.0).abs() < 1e-6);
    assert!((def.target_spacing - 6.0).abs() < 1e-6);
    assert!(def.enabled);

    let g = circular_seek_bar_geometry(140.0, 140.0, &def, 0.5, 6.0);
    assert!((g.radius - 58.0).abs() < 1e-6);
    // `start=180 + 180*0.5 = 270 deg` -> top center `(70, 12)` handle radial line
    assert!((g.current_angle_rad - 270.0_f64.to_radians()).abs() < 1e-6);
    assert!(g.progress_sweep_deg > 80.0 && g.track_sweep_deg > 80.0);

    // Pointer at 9 o'clock (left) -> 0.0, 12 o'clock (top) -> 0.5, 3 o'clock (right) -> 1.0
    assert!(
        (circular_seek_bar_value_from_point(10.0, 70.0, 140.0, 140.0, 180.0, 180.0) - 0.0).abs()
            < 1e-6
    );
    assert!(
        (circular_seek_bar_value_from_point(70.0, 10.0, 140.0, 140.0, 180.0, 180.0) - 0.5).abs()
            < 1e-6
    );
    assert!(
        (circular_seek_bar_value_from_point(130.0, 70.0, 140.0, 140.0, 180.0, 180.0) - 1.0).abs()
            < 1e-6
    );
    // Pointer below center snaps to nearest end (bottom-left -> 0.0, bottom-right -> 1.0)
    assert!(
        (circular_seek_bar_value_from_point(40.0, 110.0, 140.0, 140.0, 180.0, 180.0) - 0.0).abs()
            < 1e-6
    );
    assert!(
        (circular_seek_bar_value_from_point(100.0, 110.0, 140.0, 140.0, 180.0, 180.0) - 1.0).abs()
            < 1e-6
    );

    assert!(
        circular_seek_bar_wavy_arc_points(70.0, 70.0, 58.0, 180.0, 180.05, 8.0, 2.0, 0.0)
            .is_empty()
    );
    let pts = circular_seek_bar_wavy_arc_points(70.0, 70.0, 58.0, 180.0, 220.0, 8.0, 2.0, 0.0);
    assert_eq!(pts.len(), 81);
}

#[test]
fn bg_shadow_spec_and_css_match_qml_1_to_1() {
    let spec = bg_shadow_spec();
    assert!(spec.enabled);
    assert!((spec.horizontal_offset - 0.0).abs() < 1e-6);
    assert!((spec.vertical_offset - 2.0).abs() < 1e-6);
    assert!((spec.blur - 0.5).abs() < 1e-6);
    assert!((spec.opacity - 1.0).abs() < 1e-6);
    assert_eq!(spec.color, ThemePalette::load().shadow_color());

    let css = crate::theme::generate_css();
    assert!(css.contains(&format!("0px 2px 16px {}", spec.color)));
}

#[test]
fn bar_popup_geometry_origin_delay_and_sr_popup_match_qml_1_to_1() {
    let def = BarPopupConfig::default();
    assert_eq!(def.popup_padding, 8);
    assert_eq!(def.visual_margin, 8);
    assert_eq!(def.shadow_margin, 16);
    assert_eq!(def.variant, "popup");
    assert!(def.close_on_focus_lost);
    assert_eq!(def.group_id, "bar");
    assert!(!def.click_through_margins);
    assert_eq!(def.content_width, 220);
    assert_eq!(def.content_height, 150);

    assert_eq!(bar_popup_total_dims(220, 150, 16), (252, 182));
    assert_eq!(bar_popup_frame_offset(false, true, 6), 0);
    assert_eq!(bar_popup_frame_offset(true, true, 6), 6);

    // Bar top (`anchorW=40`, `anchorH=32`, `content=220x150`, `frame_offset=6`)
    assert_eq!(
        bar_popup_anchor_rect(BarPopupPosition::Top, 40, 32, 220, 150, 8, 16, 6),
        (-106, 30, 252, 182)
    );
    // Bar bottom
    assert_eq!(
        bar_popup_anchor_rect(BarPopupPosition::Bottom, 40, 32, 220, 150, 8, 16, 0),
        (-106, -174, 252, 182)
    );
    // Bar left & right
    assert_eq!(
        bar_popup_anchor_rect(BarPopupPosition::Left, 32, 40, 220, 150, 8, 16, 6),
        (30, -71, 252, 182)
    );
    assert_eq!(
        bar_popup_anchor_rect(BarPopupPosition::Right, 32, 40, 220, 150, 8, 16, 0),
        (-244, -71, 252, 182)
    );

    assert_eq!(
        bar_popup_popover_offset(BarPopupPosition::Top, 8, 16, 6),
        (0, -2)
    );
    assert_eq!(
        bar_popup_popover_offset(BarPopupPosition::Bottom, 8, 16, 0),
        (0, 8)
    );
    assert_eq!(
        bar_popup_transform_origin(BarPopupPosition::Left),
        BarPopupOrigin::Left
    );
    assert_eq!(bar_popup_close_delay_ms(300), 350);
    assert_eq!(bar_popup_close_delay_ms(0), 50);

    let sr = ThemePalette::default().sr_popup();
    assert_eq!(sr.bg_color, ThemePalette::default().background);
    assert_eq!(sr.border_color, ThemePalette::default().surface_bright);
    assert!((sr.border_width - 2.0).abs() < 1e-6);
    assert!((sr.opacity - 1.0).abs() < 1e-6);
}

#[test]
fn context_menu_filters_tray_nodes_icons_text_and_defaults_match_qml_1_to_1() {
    let def = ContextMenuConfig::default();
    assert_eq!(def.menu_width, 160);
    assert_eq!(def.item_height, 32);
    assert!(def.menu_type.is_empty());

    assert_eq!(clean_context_menu_text(":///   Settings  "), "Settings");
    assert!(context_menu_is_valid_icon("\u{e268}"));
    assert!(!context_menu_is_valid_icon("/usr/share/icons/foo.png"));
    assert!(!context_menu_is_valid_icon("file://bar"));
    assert!(context_menu_is_image_icon("file:///tmp/a.png"));
    assert!(context_menu_is_image_icon("application-x-executable"));
    assert!(!context_menu_is_image_icon("open"));

    let nodes = vec![
        TrayMenuNode {
            id: 1,
            label: ":/// Show".into(),
            icon_name: "view-refresh-symbolic".into(),
            icon_data_png: vec![],
            is_separator: false,
            has_submenu: false,
            enabled: true,
            visible: true,
            button_type: 0,
            check_state: 0,
            children: vec![],
        },
        TrayMenuNode {
            id: 2,
            label: String::new(),
            icon_name: String::new(),
            icon_data_png: vec![],
            is_separator: true,
            has_submenu: false,
            enabled: false,
            visible: true,
            button_type: 0,
            check_state: 0,
            children: vec![],
        },
        TrayMenuNode {
            id: 3,
            label: "   ".into(),
            icon_name: String::new(),
            icon_data_png: vec![],
            is_separator: false,
            has_submenu: false,
            enabled: true,
            visible: true,
            button_type: 0,
            check_state: 0,
            children: vec![],
        },
    ];
    let built = build_context_menu_items_from_tray(&nodes, |_| {});
    assert_eq!(built.len(), 2);
    assert_eq!(built[0].text, "Show");
    assert!(built[0].is_image_icon);
    assert!(built[1].is_separator);
}

#[test]
fn diagonal_stripe_pattern_defaults_count_and_marquee_offset_match_qml_1_to_1() {
    let def = DiagonalStripePatternConfig::default();
    assert_eq!(def.stripe_color, "#FF0028");
    assert_eq!(def.stripe_width, 8);
    assert_eq!(def.stripe_spacing, 20);
    assert_eq!(def.animation_duration_ms, 1000);
    assert!(def.animation_running);

    assert_eq!(diagonal_stripe_count(300.0, 20.0, 8), 40);
    assert!((diagonal_stripe_x(0, 20, 0.0) - (-20.0)).abs() < 1e-6);
    assert!((diagonal_stripe_x(2, 20, 5.0) - 15.0).abs() < 1e-6);
    assert!((diagonal_stripe_x(2, 20, 25.0) - 15.0).abs() < 1e-6);
}

#[test]
fn options_menu_width_highlight_y_radius_and_has_icons_match_qml_1_to_1() {
    let def = OptionsMenuConfig::default();
    assert_eq!(def.menu_width, 140);
    assert_eq!(def.item_height, 36);
    assert_eq!(def.border_width, 2);
    assert_eq!(options_menu_item_radius(16), 10);
    assert_eq!(options_menu_item_radius(6), 0);

    assert_eq!(options_menu_auto_width(&[], |_| 50.0), 120);
    let items = vec![
        ContextMenuItem {
            icon: "\u{e47e}".into(),
            ..ContextMenuItem::action("Open Terminal", || {})
        },
        ContextMenuItem::separator(),
        ContextMenuItem::action("Close", || {}),
    ];
    assert!(options_menu_has_icons(&items));
    // `"Open Terminal"` simulated width 104 + 24 (icon) + 40 = 168
    assert_eq!(
        options_menu_auto_width(&items, |s| s.len() as f64 * 8.0),
        168
    );
    // Very wide label clamps to 300
    assert_eq!(options_menu_auto_width(&items, |_| 400.0), 300);

    // `y` starts at `8`; item 0 -> `8`, separator (idx 1) adds `10`, item 2 -> `8 + 36 + 10 = 54`
    assert!((options_menu_highlight_y(&items, Some(0), 36) - 8.0).abs() < 1e-6);
    assert!((options_menu_highlight_y(&items, Some(2), 36) - 54.0).abs() < 1e-6);
    assert!((options_menu_highlight_y(&items, None, 36) - 8.0).abs() < 1e-6);
}

#[test]
fn position_slider_value_colors_and_wavy_params_match_qml_1_to_1() {
    let def = PositionSliderConfig::default();
    assert!(!def.has_player);
    assert!(!def.is_playing);
    assert!(!def.use_custom_colors);
    assert!((def.length_secs - 1.0).abs() < 1e-6);

    assert!((position_slider_value(false, 50.0, 100.0) - 0.0).abs() < 1e-6);
    assert!((position_slider_value(true, 50.0, 0.0) - 0.0).abs() < 1e-6);
    assert!((position_slider_value(true, 30.0, 120.0) - 0.25).abs() < 1e-6);
    assert!((position_slider_value(true, 200.0, 120.0) - 1.0).abs() < 1e-6);

    assert_eq!(position_slider_wavy_params(false, false), (0.0, 0.0, 4.0));
    assert_eq!(position_slider_wavy_params(true, false), (0.0, 0.0, 8.0));
    assert_eq!(position_slider_wavy_params(true, true), (1.0, 8.0, 8.0));

    let pal = ThemePalette::default();
    assert_eq!(
        position_slider_colors(&pal, &def),
        (pal.sr_item("overprimary"), pal.shadow.clone())
    );
    let custom = PositionSliderConfig {
        use_custom_colors: true,
        custom_progress_color: "#112233".into(),
        custom_background_color: "#445566".into(),
        ..def
    };
    assert_eq!(
        position_slider_colors(&pal, &custom),
        ("#112233".to_owned(), "#445566".to_owned())
    );
}

#[test]
fn theme_shadow_spec_and_css_match_shadow_qml_1_to_1() {
    // opacity 0.5) no dependen del theme.json vivo — el usuario puede aplicar
    // un preset (p. ej. Caelestiax: blur 0.96) que los cambie.
    let pal = ThemePalette::default();
    let (x, y, blur, opacity, col) = pal.theme_shadow_params_with_theme(None);
    assert_eq!((x, y), (0, 0));
    assert!((blur - 1.0).abs() < 1e-6);
    assert!((opacity - 0.5).abs() < 1e-6);
    assert_eq!(col, pal.shadow_color());

    // El wrapper vivo conserva el contrato del spec (enabled/color).
    let sh = theme_shadow_spec();
    assert!(sh.enabled);
    assert_eq!(sh.color, ThemePalette::load().shadow_color());

    // El CSS generado aplica la misma fórmula: `box-shadow: {x}px {y}px
    // {round(blur*24)}px …` con los parámetros vivos.
    let css = crate::theme::generate_css();
    assert!(css.contains(".theme-shadow"));
    let (lx, ly, lblur, _, _) = pal.theme_shadow_params();
    let px = (lblur * 24.0).round() as i32;
    assert!(css.contains(&format!("box-shadow: {lx}px {ly}px {px}px")));
}

#[test]
fn styled_rect_variants_fill_mode_and_halftone_math_match_qml_1_to_1() {
    let pal = ThemePalette::default();
    // `transparent` se fuerza a opacity/border/radius 0 incluso con overrides
    // vivos, así que cubre también el wrapper vivo (`styled_rect_config`).
    let tr = pal.styled_rect_config("transparent");
    assert!((tr.opacity - 0.0).abs() < 1e-6);
    assert!((tr.border_width - 0.0).abs() < 1e-6);
    assert_eq!(tr.radius, Some(0.0));

    // (un preset del usuario puede cambiarlos).
    let pop = pal.styled_rect_config_with_theme("popup", None);
    assert_eq!(pop.gradient_stops[0].0, pal.background);
    assert_eq!(pop.border_color, pal.surface_bright);
    assert!((pop.border_width - 2.0).abs() < 1e-6);
    assert_eq!(
        styled_rect_fill_mode(&pop),
        StyledRectFillMode::SolidSingleStop
    );

    let err = pal.styled_rect_config_with_theme("error", None);
    assert_eq!(err.gradient_stops[0].0, pal.error);
    assert_eq!(err.item_color, pal.over_error);

    let barbg = pal.styled_rect_config_with_theme("barbg", None);
    assert!((barbg.opacity - 0.0).abs() < 1e-6);

    let mut multi = pop.clone();
    multi.gradient_stops.push((pal.primary.clone(), 1.0));
    assert_eq!(
        styled_rect_fill_mode(&multi),
        StyledRectFillMode::LinearGradient
    );
    multi.gradient_type = "radial".into();
    assert_eq!(
        styled_rect_fill_mode(&multi),
        StyledRectFillMode::RadialGradient
    );
    multi.gradient_type = "halftone".into();
    assert_eq!(styled_rect_fill_mode(&multi), StyledRectFillMode::Halftone);

    assert!((halftone_dot_radius(-10.0, 0.0, 100.0, 0.0, 2.0) - 2.2).abs() < 1e-6);
    assert!((halftone_dot_radius(50.0, 0.0, 100.0, 0.0, 2.0) - 1.0).abs() < 1e-6);
    assert!((halftone_dot_radius(110.0, 0.0, 100.0, 0.0, 2.0) - 0.0).abs() < 1e-6);
}

#[test]
fn styled_slider_step_snap_handles_and_wheel_match_qml_1_to_1() {
    let def = StyledSliderConfig::default();
    assert!(!def.vertical);
    assert!((def.wavy_amplitude - 0.8).abs() < 1e-6);
    assert!((def.wavy_frequency - 8.0).abs() < 1e-6);
    assert!(def.smooth_drag);
    assert!(def.scroll);
    assert!(def.tooltip);
    assert!(!def.update_on_release);
    assert_eq!(def.icon_pos, StyledSliderIconPos::Start);
    assert!((def.size - 100.0).abs() < 1e-6);
    assert!((def.thickness - 4.0).abs() < 1e-6);
    assert!((def.handle_spacing - 4.0).abs() < 1e-6);
    assert!(def.resize_parent);
    assert!(def.slider_visible);
    assert!(def.icon_clickable);
    assert_eq!(def.snap_mode, StyledSliderSnapMode::None);

    assert!((styled_slider_apply_step(0.37, 0.0) - 0.37).abs() < 1e-6);
    assert!((styled_slider_apply_step(0.37, 0.25) - 0.25).abs() < 1e-6);
    assert!((styled_slider_apply_step(0.38, 0.25) - 0.5).abs() < 1e-6);

    assert_eq!(styled_slider_handle_dims(false, 4.0, false), (4.0, 16.0));
    assert_eq!(styled_slider_handle_dims(true, 4.0, false), (2.0, 20.0));
    assert_eq!(styled_slider_handle_dims(true, 10.0, true), (22.0, 2.0));

    assert!((styled_slider_wheel_step(0.4, -1.0, 0.0).unwrap() - 0.5).abs() < 1e-6);
    assert!((styled_slider_wheel_step(0.4, 1.0, 0.05).unwrap() - 0.35).abs() < 1e-6);
}

#[test]
fn styled_tooltip_defaults_visibility_and_css_match_qml_1_to_1() {
    let def = StyledToolTipConfig::default();
    assert!(def.tooltip_text.is_empty());
    assert!(def.description.is_empty());
    assert!(!def.show);
    assert_eq!(def.delay_ms, 1000);
    assert_eq!(def.timeout_ms, -1);

    assert!(!styled_tooltip_should_show(false, "Hello"));
    assert!(!styled_tooltip_should_show(true, ""));
    assert!(styled_tooltip_should_show(true, "Hello"));
}

#[test]
fn tinted_palette_gaussian_and_full_tint_pixbuf_match_qml_1_to_1() {
    assert_eq!(crate::theme::TINTED_OPTIMIZED_PALETTE.len(), 26);
    let pal = ThemePalette::default();
    assert_eq!(pal.optimized_tint_palette().len(), 26);

    let src = Pixbuf::from_bytes(
        &glib::Bytes::from_owned(vec![200, 40, 60, 128]),
        Colorspace::Rgb,
        true,
        8,
        1,
        1,
        4,
    );
    // Inactive preserves exact source bytes
    let untouched = tint_pixbuf(
        &src,
        TintedConfig {
            active: false,
            full_tint: false,
        },
        &pal,
    );
    assert_eq!(untouched.read_pixel_bytes().as_ref(), &[200, 40, 60, 128]);

    // Full tint maps RGB to `sr_item("overprimary")` while preserving alpha 128
    let full = tint_pixbuf(
        &src,
        TintedConfig {
            active: true,
            full_tint: true,
        },
        &pal,
    );
    let expected = parse_hex_rgb(&pal.sr_item("overprimary"));
    let px = full.read_pixel_bytes();
    assert_eq!(px.as_ref()[0], (expected.0 * 255.0).round() as u8);
    assert_eq!(px.as_ref()[3], 128);

    // Gaussian tint preserves alpha 128 and shifts RGB toward palette distribution
    let g = tint_pixbuf(
        &src,
        TintedConfig {
            active: true,
            full_tint: false,
        },
        &pal,
    );
    assert_eq!(g.read_pixel_bytes().as_ref()[3], 128);
}

#[test]
fn toggle_button_corners_overlay_opacity_and_icon_kind_match_qml_1_to_1() {
    let def = ToggleButtonConfig::default();
    assert_eq!(def.icon_size, 18);
    assert!(def.enable_shadow);
    assert!(!def.vertical);
    assert!(!def.icon_tint);
    assert!(!def.icon_full_tint);

    assert!(!toggle_button_is_icon_path("\u{e47e}"));
    assert!(toggle_button_is_icon_path("/usr/share/icons/arch.svg"));

    assert_eq!(
        toggle_button_corner_radii(false, 16.0, 4.0),
        (16.0, 4.0, 4.0, 16.0)
    );
    assert_eq!(
        toggle_button_corner_radii(true, 16.0, 4.0),
        (16.0, 16.0, 4.0, 4.0)
    );
    assert!((toggle_button_overlay_opacity(true, true) - 0.22).abs() < 1e-6);
    assert!((toggle_button_overlay_opacity(false, true) - 0.12).abs() < 1e-6);
    assert!((toggle_button_overlay_opacity(false, false) - 0.0).abs() < 1e-6);
}

#[test]
fn bar_popup_origin_clamps_right_and_bottom_edges_without_clipping() {
    // 356px popup (316 card + 20*2 shadow margin) near right edge of 1920x1080 monitor.
    let (x, y) = super::clamp_bar_popup_origin(1700, 40, 356, 480, 1920, 1080, 20, 8);
    assert!(x + 356 <= 1920);
    assert_eq!(x, 1920 - 356);
    assert_eq!(y, 40);

    // When edge_pad exceeds shadow_margin, preserves the extra outer margin.
    let (x2, y2) = super::clamp_bar_popup_origin(1750, 900, 356, 480, 1920, 1080, 8, 16);
    assert!(x2 + 356 <= 1920 - 8);
    assert!(y2 + 480 <= 1080 - 8);
}

#[test]
fn expressive_m3_shapes_preset_isolation_and_spring_convergence() {
    assert!(is_expressive_m3_preset("WiredOS Default"));
    assert!(is_expressive_m3_preset("Caelestiax"));
    assert!(!is_expressive_m3_preset("Frutiger Aqua"));
    assert!(!is_expressive_m3_preset("Frutiger Aero"));
    assert!(!is_expressive_m3_preset("Manga"));
    assert!(!is_expressive_m3_preset("Dotsquared"));
    assert!(!is_expressive_m3_preset("Liquid Glass"));
    assert!(!is_expressive_m3_preset("Retro"));

    assert_eq!(emphasized_decelerate(0.0), 0.0);
    assert_eq!(emphasized_decelerate(1.0), 1.0);
    assert!(emphasized_decelerate(0.5) > 0.8);
    assert!(emphasized_decelerate(f64::NAN).is_finite());

    let mut v = 0.0;
    let mut vel = 0.0;
    let mut moving = true;
    for _ in 0..240 {
        moving = damped_spring_step(&mut v, &mut vel, 1.0, 1.0 / 60.0, 260.0, 32.0);
        assert!(v.is_finite() && vel.is_finite());
        if !moving {
            break;
        }
    }
    assert!(!moving, "spring must settle to 0 Hz");
    assert_eq!(v, 1.0);
    assert_eq!(vel, 0.0);

    let surf =
        gtk4::cairo::ImageSurface::create(gtk4::cairo::Format::ARgb32, 64, 64).expect("surface");
    let cr = gtk4::cairo::Context::new(&surf).expect("ctx");
    squircle_path(&cr, 32.0, 32.0, 20.0, 20.0, 4.0);
    let _ = cr.fill();
    clover_path(&cr, 32.0, 32.0, 20.0, 8, 0.12, 0.0);
    let _ = cr.fill();
    segmented_pill_path(&cr, 4.0, 16.0, 56.0, 32.0, 16.0, 4.0, 0, 2);
    let _ = cr.fill();
}
