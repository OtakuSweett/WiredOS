//! Proveedor thread-local regenerable al cambiar el tema (patrón lockscreen):
//! `build_dashboard_css` genera el CSS desde la paleta actual,
//! `ensure_dashboard_css` lo aplica la primera vez y `refresh_dashboard_css`
//! reemplaza el contenido del provider en vivo.
use super::*;

thread_local! {
    static DASH_CSS_PROVIDER: RefCell<Option<gtk4::CssProvider>> = const { RefCell::new(None) };
}

/// Genera el CSS del dashboard desde la paleta actual del tema.
fn build_dashboard_css() -> String {
    let p = ThemePalette::load();
    let common = p.styled_rect_config("common");
    let focus = p.styled_rect_config("focus");
    let primary = p.styled_rect_config("primary");
    let internal = p.styled_rect_config("internalbg");
    let first_color = |config: &crate::theme::StyledRectFullConfig, fallback: &str| {
        let css = crate::theme::styled_rect_to_css_background(config);
        if css != "transparent" {
            return css;
        }
        let opacity = config.opacity.clamp(0.0, 1.0);
        if opacity >= 0.999 {
            fallback.to_owned()
        } else {
            let (r, g, b) = parse_hex_rgb(fallback);
            format!(
                "rgba({}, {}, {}, {:.3})",
                (r * 255.0).round() as u8,
                (g * 255.0).round() as u8,
                (b * 255.0).round() as u8,
                opacity
            )
        }
    };
    let wifi_font_size =
        crate::shell::config::WiredConfig::qml_theme_integer("fontSize", 14).max(8);
    let wifi_font_family: String =
        crate::shell::config::WiredConfig::qml_theme_string("font", "Roboto Condensed")
            .chars()
            .filter(|character| {
                character.is_ascii_alphanumeric() || *character == ' ' || *character == '-'
            })
            .collect();
    let sp_mono_font: String =
        crate::shell::config::WiredConfig::qml_theme_string("monoFont", "Iosevka Nerd Font Mono")
            .chars()
            .filter(|character| {
                character.is_ascii_alphanumeric() || *character == ' ' || *character == '-'
            })
            .collect();
    let sp_mono_size =
        crate::shell::config::WiredConfig::qml_theme_integer("monoFontSize", 14).max(8);
    let wifi_radius = crate::theme::styling_radius(4);
    let set_radius = crate::theme::styling_radius(-6);
    let wifi_band_radius = crate::theme::styling_radius(-4);
    let wifi_action_radius = crate::theme::styling_radius(4);
    let wifi_transition = Motion::load().duration(1.0);
    let css = format!(
            "
.dash-sidebar-btn {{
    min-width: 48px; min-height: 48px; padding: 0; margin: 0; border-radius: {wifi_radius}px;
    background: transparent; border: none; color: {over_background};
}}
/* `Dashboard.qml:260-268`: background Rectangle ALWAYS transparent; only the
   glyph color changes (active → srItem(primary), inactive → overBackground).
   The glyph is a separate `label` node whose color the theme sets directly, so
   the button's `color` does not cascade — target the label explicitly. */
.dash-sidebar-btn label {{ color: {over_background}; }}
.dash-sidebar-btn.active {{
    background: {wifi_primary};
}}
.dash-sidebar-btn.active label {{ color: {wifi_primary_fg}; }}
/* `Dashboard.qml:270-273`: sidebar tab glyphs are Icons.font (Phosphor-Bold)
   at pixelSize 24, weight Medium — not the generic 18px icon size. */
.dash-sidebar-btn.phosphor-icon, .dash-sidebar-btn.nerd-icon {{
    font-size: 24px; font-weight: 400;
}}
/* Dashboard.qml:293-347 — gear container (StyledRect variant common, hover
   focus, radius Styling.radius(4), z:-1) + gear icon Button (z:1). When
   `GlobalStates.settingsWindowVisible` the container fades to opacity 0
   (:303, Behavior OutCubic animDuration) and the icon turns
   `Styling.srItem(\"primary\")` (:333, ColorAnimation OutCubic animDuration).
   `.settings-active` is declared after `:hover` so it wins while settings is
   open (QML opacity 0 hides the background regardless of hover). */
.dash-gear-btn {{
    background: {wifi_common};
    transition: background-color {wifi_transition}ms cubic-bezier(0.215, 0.61, 0.355, 1),
                color {wifi_transition}ms cubic-bezier(0.215, 0.61, 0.355, 1);
}}
.dash-gear-btn:hover {{ background: {wifi_focus}; }}
.dash-gear-btn.settings-active {{
    background-color: transparent;
    color: {wifi_primary_fg};
}}
.phosphor-icon {{
    font-family: 'Phosphor-Bold', 'Phosphor', sans-serif; font-size: 18px;
}}
.nerd-icon {{
    font-family: 'JetBrainsMono Nerd Font', monospace; font-size: 18px;
}}
.dash-sidebar-btn.phosphor-icon, .dash-sidebar-btn.nerd-icon {{ font-size: 24px; }}
.dash-pane-box {{
    background: transparent; border: none;
    border-radius: 16px;
}}
.dash-inner-box {{
    background: transparent; border-radius: 12px;
}}
.wiredos-popout-window {{
    background-color: {surface_container_low};
    color: {over_background};
}}
.popout-title {{
    font-family: \"{wifi_font_family}\", sans-serif; font-size: 16px;
    font-weight: 700; color: {over_surface};
}}
.popout-section-card {{
    background-color: {surface_container};
    border-radius: 16px;
    padding: 12px 14px;
    border: 1px solid rgba(255,255,255,0.06);
}}
.popout-section-title {{
    font-family: \"{wifi_font_family}\", sans-serif; font-size: 12px;
    font-weight: 700; color: {over_surface_variant};
}}
button.popout-header-btn {{
    min-height: 32px; padding: 6px 14px; border: 1px solid rgba(255,255,255,0.07);
    border-radius: 999px; background: {wifi_internal};
    color: {over_background}; font-family: \"{wifi_font_family}\", sans-serif;
    font-size: {wifi_action_font_size}px; font-weight: 500;
    transition: background-color 150ms cubic-bezier(0.33, 1, 0.68, 1), opacity 120ms ease;
}}
button.popout-header-btn:hover {{ background: {wifi_focus}; }}
button.popout-header-btn:active {{ opacity: 0.78; }}
button.popout-header-btn.primary, button.popout-header-btn.primary label {{
    background: {wifi_primary}; color: {wifi_primary_fg}; font-weight: 600;
}}
button.popout-header-btn.primary:hover {{ opacity: 0.9; }}
button.popout-pill-tab {{
    min-height: 32px; padding: 6px 14px; border: 1px solid rgba(255,255,255,0.06);
    border-radius: 999px; background: {wifi_internal};
    color: {over_surface_variant}; font-family: \"{wifi_font_family}\", sans-serif;
    font-size: {wifi_action_font_size}px; font-weight: 500;
    transition: background-color 150ms cubic-bezier(0.33, 1, 0.68, 1), color 150ms ease, opacity 120ms ease;
}}
button.popout-pill-tab label {{ color: {over_surface_variant}; font-weight: 500; }}
button.popout-pill-tab:hover {{ background: {wifi_focus}; color: {over_background}; }}
button.popout-pill-tab:hover label {{ color: {over_background}; }}
button.popout-pill-tab:active {{ opacity: 0.8; }}
button.popout-pill-tab.active, button.popout-pill-tab.active label {{
    background: {wifi_primary}; color: {wifi_primary_fg}; font-weight: 600;
    border-color: transparent;
}}
button.popout-pill-tab.active:hover {{ opacity: 0.92; }}
.metrics-node-seg {{
    padding: 2px;
    border-radius: 999px;
    border: 1px solid {outline};
    background: transparent;
}}
button.metrics-node-btn {{
    min-height: 20px;
    padding: 2px 10px;
    border: none;
    border-radius: 999px;
    background: transparent;
    color: {over_surface_variant};
    font-family: \"{wifi_font_family}\", sans-serif;
    font-size: 11px;
    font-weight: 500;
    transition: background-color 140ms ease, color 140ms ease;
}}
button.metrics-node-btn label {{ color: {over_surface_variant}; font-weight: 500; font-size: 11px; }}
button.metrics-node-btn:hover {{ color: {over_surface}; }}
button.metrics-node-btn:hover label {{ color: {over_surface}; }}
button.metrics-node-btn.active {{
    background: {wifi_primary};
    color: {wifi_primary_fg};
    font-weight: 600;
}}
button.metrics-node-btn.active label {{ color: {wifi_primary_fg}; font-weight: 600; }}
.metrics-node-summary {{
    font-family: \"{wifi_font_family}\", sans-serif;
    font-size: 11px;
    color: {over_surface_variant};
}}
button.popout-profile-btn {{
    min-height: 36px; padding: 7px 12px; border: 1px solid rgba(255,255,255,0.04);
    border-radius: 12px; background-color: {surface_container};
    color: {over_background}; font-family: \"{wifi_font_family}\", sans-serif;
    font-size: {wifi_font_size}px; font-weight: 500;
    transition: background-color 150ms cubic-bezier(0.33, 1, 0.68, 1), opacity 120ms ease;
}}
button.popout-profile-btn:hover {{ background: {wifi_focus}; }}
button.popout-profile-btn:active {{ opacity: 0.8; }}
button.popout-profile-btn.selected, button.popout-profile-btn.selected label {{
    background: {wifi_primary}; color: {wifi_primary_fg}; font-weight: 600;
    border-color: transparent;
}}
.popout-active-dot {{
    color: {bt_green}; font-size: 10px;
}}
button.popout-profile-btn.selected .popout-active-dot {{
    color: {wifi_primary_fg};
}}
entry.popout-entry {{
    min-height: 36px; padding: 6px 12px; border: 1px solid rgba(255,255,255,0.08);
    border-radius: 12px; background: {wifi_internal};
    color: {over_background}; font-family: \"{wifi_font_family}\", sans-serif;
    font-size: {wifi_font_size}px;
    transition: border-color 150ms ease, background-color 150ms ease;
}}
entry.popout-entry:focus {{ border-color: {primary}; }}
entry.popout-entry:disabled {{ opacity: 0.45; }}
button.popout-apply-btn, button.popout-apply-btn label {{
    min-height: 36px; padding: 6px 20px; border: none;
    border-radius: 999px; background: {wifi_primary}; color: {wifi_primary_fg};
    font-family: \"{wifi_font_family}\", sans-serif; font-size: {wifi_font_size}px;
    font-weight: 600;
    transition: opacity 150ms ease;
}}
button.popout-apply-btn:hover {{ opacity: 0.9; }}
button.popout-apply-btn:active {{ opacity: 0.75; }}
button.popout-apply-btn:disabled {{ opacity: 0.5; }}
.popout-toast {{
    border-radius: 12px; padding: 8px 14px;
    background-color: {surface_container}; border: 1px solid rgba(255,255,255,0.08);
    font-family: \"{wifi_font_family}\", sans-serif; font-size: {wifi_action_font_size}px;
    color: {over_background};
}}
.popout-toast.success {{
    background-color: rgba(110, 231, 183, 0.14);
    border-color: rgba(110, 231, 183, 0.35);
    color: {bt_green};
}}
.popout-toast.error {{
    background-color: rgba(248, 113, 113, 0.14);
    border-color: rgba(248, 113, 113, 0.35);
    color: {bt_error};
}}
.popout-toast.info {{
    background-color: rgba(255, 255, 255, 0.06);
    border-color: rgba(255,255,255,0.12);
    color: {over_background};
}}
.popout-device-card {{
    background-color: {surface_container}; border-radius: 16px; padding: 10px 12px;
    border: 1px solid rgba(255,255,255,0.06);
    transition: background-color 150ms cubic-bezier(0.33, 1, 0.68, 1);
}}
.popout-device-card:hover {{ background: {wifi_focus}; }}
.dash-sidebar-btn.phosphor-icon label {{
    font-family: 'Phosphor-Bold', 'Phosphor', sans-serif; font-size: 26px;
}}
.dash-sidebar-btn.nerd-icon label {{
    font-family: 'JetBrainsMono Nerd Font', monospace; font-size: 26px;
}}
.dash-pane {{
    background-color: {surface_container}; border: 1px solid rgba(255,255,255,0.06);
    border-radius: 20px; padding: 12px;
}}
/* MetricsTab.qml:115-119 — left panel is a TRANSPARENT rectangle pinned to
   Layout.preferredWidth 250. GTK4 CSS has no `max-width` property (the
   parser warns and skips it), so the exact 250 width is enforced with
   `set_size_request(250, …)` on the widget instead; `min-width` keeps the
   column from collapsing below the QML width. */
.dash-metrics-left {{
    min-width: 250px; background: transparent;
}}
/* MetricsTab.qml:205-274 — user/host/OS rows: icon in srItem(overprimary)
   and text in overBackground Medium at the theme fontSize. */
.dash-metric-icon {{
    color: {sr_overprimary}; font-size: {metric_icon_size}px;
}}
.dash-metric-os-icon {{
    font-family: \"Symbols Nerd Font Mono\", sans-serif;
    color: {sr_overprimary}; font-size: {metric_icon_size}px;
}}
.dash-metric-text {{
    color: {over_background}; font-weight: 500; font-size: {wifi_font_size}px;
}}
.dash-metric-detail {{
    color: {over_background}; font-size: {wifi_sub_font_size}px;
}}
.dash-metric-pct {{
    color: {over_background}; font-weight: 500; font-size: {wifi_sub_font_size}px;
}}
.dash-metric-interval {{
    color: {over_background}; font-weight: 700; font-size: {wifi_font_size}px;
}}
.dash-metric-zoom-icon {{
    color: {over_background}; font-size: 18px;
}}
.dash-metric-slider trough {{
    min-height: 3px;
    border-radius: 999px;
    background-color: {surface};
}}
.dash-metric-slider highlight {{
    min-height: 3px;
    border-radius: 999px;
    background-color: {sr_overprimary};
}}
.dash-metric-slider slider {{
    min-width: 12px;
    min-height: 12px;
    margin: -5px 0;
    border-radius: 999px;
    background-color: {sr_overprimary};
    border: none;
    box-shadow: none;
}}
/* MetricsTab.qml:291-296 — System caption: fontSize(-2), overBackground. */
.dash-metric-caption {{
    color: {over_background}; font-size: {wifi_sub_font_size}px;
}}
/* MetricsTab.qml:592-596 — chart inner rect: internalbg, radius(0). */
.dash-chart-inner {{
    background: {wifi_internal}; border-radius: 0px;
}}
.dash-set-side {{
    background: {wifi_common}; border-radius: {wifi_radius}px;
}}
.dash-set-search {{
    min-height: 32px; padding: 4px 10px; border: none;
    border-radius: {wifi_radius}px; background: {wifi_internal};
    color: {over_background}; font-family: \"{wifi_font_family}\", sans-serif;
    font-size: {wifi_font_size}px;
}}
.dash-set-item {{
    min-height: 48px; padding: 0 10px; border: none;
    border-radius: {set_radius}px; background: transparent;
}}
.dash-set-item.active {{ background: {wifi_primary}; }}
.dash-set-icon {{ font-size: 20px; color: {over_background}; }}
.dash-set-item.active .dash-set-icon {{ color: {wifi_primary_fg}; }}
.dash-set-label {{
    font-family: \"{wifi_font_family}\", sans-serif; font-size: {wifi_font_size}px;
    color: {over_background};
}}
.dash-set-item.active .dash-set-label {{ color: {wifi_primary_fg}; font-weight: 700; }}
.dash-set-sub {{
    font-family: \"{wifi_font_family}\", sans-serif; font-size: {wifi_sub_font_size}px;
    color: {over_surface_variant};
}}
.dash-card-title {{
    font-family: 'Roboto Condensed', sans-serif; font-size: 14px; font-weight: 700; color: {over_surface};
}}
.dash-card-sub {{
    font-family: 'Roboto Condensed', sans-serif; font-size: 12px; color: {over_surface_variant};
}}
.dash-qbtn {{
    min-width: 44px; min-height: 44px; border-radius: 999px;
    background-color: {surface_container_low}; border: none; color: {over_surface};
}}
.dash-qbtn label {{ color: {over_surface}; }}
.dash-qbtn.active {{
    background: {wifi_primary}; color: {wifi_primary_fg};
}}
.dash-qbtn.active label {{ color: {wifi_primary_fg}; }}
/* User request: column-5 radial controls (volume/mic) are perfect circles,
   not rounded squares. Two-class selector outranks theme.rs `.circular-control`
   regardless of provider order. */
.circular-control.dash-circle {{
    border-radius: 999px;
    min-width: 48px;
    min-height: 48px;
}}
/* `FullPlayer.qml:628-652` MediaIconButton: bare icon Text (20px), no circle,
   hover → primary. The 44px `.dash-qbtn` circle inflated the player natural
   width to 252 and squeezed the widgets column (parity FAIL, fixed 2026-12-10). */
.dash-media-btn {{
    min-width: 0px; min-height: 0px; padding: 0px;
    background: transparent; border: none; color: {over_background};
}}
.dash-media-btn label {{ color: {over_background}; }}
.dash-media-btn:hover, .dash-media-btn:hover label {{ color: {sr_overprimary}; }}
.wifi-network-card {{
    background: {wifi_common}; border-radius: {wifi_radius}px; padding-bottom: 8px;
    transition: background-color {wifi_transition}ms cubic-bezier(0.33, 1, 0.68, 1);
}}
.wifi-network-card:hover {{ background: {wifi_focus}; }}
.wifi-item-ssid {{
    font-family: \"{wifi_font_family}\", sans-serif; font-size: {wifi_font_size}px;
    font-weight: 500; color: {over_background};
}}
.wifi-item-subtitle {{
    font-family: \"{wifi_font_family}\", sans-serif; font-size: {wifi_sub_font_size}px;
    color: {over_surface_variant};
}}
.wifi-item-signal {{ font-size: 20px; color: {over_background}; }}
.wifi-item-signal.active {{ color: {wifi_active_signal}; }}
.wifi-item-lock {{ font-size: 10px; color: {over_surface_variant}; }}
.wifi-band-badge {{
    background: {wifi_common}; border-radius: {wifi_band_radius}px;
}}
.wifi-band-text {{
    font-family: \"{wifi_font_family}\", sans-serif; font-size: 10px;
    font-weight: 700; color: {over_surface_variant};
}}
button.wifi-item-action {{
    min-width: 100px; min-height: 32px; padding: 0 12px; border: none;
    border-radius: 999px; font-family: \"{wifi_font_family}\", sans-serif;
    font-size: {wifi_action_font_size}px;
    transition: opacity 140ms ease, background-color 140ms ease;
}}
button.wifi-item-action:hover {{ opacity: 0.88; }}
button.wifi-item-action:active {{ opacity: 0.72; }}
button.wifi-item-action.connect, button.wifi-item-action.connect label {{ background: {wifi_primary}; color: {wifi_primary_fg}; font-weight: 500; }}
button.wifi-item-action.disconnect, button.wifi-item-action.disconnect label {{ background: {wifi_internal}; color: {over_surface_variant}; font-weight: 500; }}
.wifi-password-entry {{
    min-height: 40px; padding: 8px 16px; border: none;
    border-radius: 999px; background: {wifi_internal};
    color: {over_background}; font-family: \"{wifi_font_family}\", sans-serif;
    font-size: {wifi_font_size}px;
}}
.dash-cal-title {{
    font-family: 'Roboto Condensed', sans-serif; font-size: {cal_font_size}px;
    font-weight: 700; color: {cal_title_item};
}}
.dash-cal-nav-item {{
    font-family: 'Phosphor-Bold', 'Phosphor', sans-serif; font-size: 16px;
    color: {cal_nav_item};
}}
.dash-wall-btn {{
    background: transparent; border: 2px solid transparent; border-radius: 14px; padding: 0px;
    min-width: 110px; min-height: 110px;
}}
.dash-wall-btn.current {{ border-color: {primary}; background-color: {surface_container}; }}
.dash-wall-btn.dash-wall-video-placeholder {{ background-color: {surface_container}; }}
.dash-wall-card {{
    border-radius: 12px;
}}
.dash-wall-current-badge {{
    background-color: {surface_container};
    color: {over_background};
    font-family: \"{wifi_font_family}\", sans-serif;
    font-size: 10px;
    font-weight: 700;
    padding: 3px 6px;
}}
.wall-search-entry {{
    background: {wifi_common};
    color: {over_background};
    border: none;
    border-radius: 999px;
    padding: 0px 14px;
    min-height: 40px;
    min-width: 185px;
    font-family: \"{wifi_font_family}\", sans-serif;
    font-size: {wifi_font_size}px;
}}
.wall-pill-capsule {{
    background: {wifi_common};
    border-radius: 999px;
    padding: 4px 5px 4px 12px;
    min-height: 40px;
}}
.wall-pill-label {{
    color: {over_background};
    font-family: \"{wifi_font_family}\", sans-serif;
    font-size: {wifi_action_font_size}px;
    font-weight: 500;
}}
button.wall-pill-circle {{
    min-width: 30px; min-height: 30px; padding: 0px;
    border-radius: 999px; border: none;
    background: {wifi_internal};
    color: transparent;
}}
button.wall-pill-circle label {{
    font-family: 'Phosphor-Bold', 'Phosphor', sans-serif;
    font-size: 14px;
    color: transparent;
}}
button.wall-pill-circle:checked {{
    background: {wifi_primary};
    color: {wifi_primary_fg};
}}
button.wall-pill-circle:checked label {{
    color: {wifi_primary_fg};
}}
.mixer-title {{
    /* PanelTitlebar.qml:33 — `font.family: Config.theme.font`. */
    font-family: \"{wifi_font_family}\", sans-serif; font-size: {wifi_font_size}px;
    font-weight: 500; color: {over_background};
}}
.mixer-section {{
    /* AudioMixerPanel.qml:172-175/207-210 — `Config.theme.font`,
       `Styling.fontSize(-1)`, `Font.Medium`, `Colors.overSurfaceVariant`. */
    font-family: \"{wifi_font_family}\", sans-serif; font-size: {wifi_action_font_size}px;
    font-weight: 500; color: {over_surface_variant};
}}
.mixer-detail {{
    /* AudioVolumeEntry.qml:127-128/160-161 — `font.family: Config.theme.font`,
       `Styling.fontSize(-2)`. */
    font-family: \"{wifi_font_family}\", sans-serif; font-size: {wifi_sub_font_size}px;
    color: {over_surface_variant};
}}
.mixer-empty {{
    /* AudioMixerPanel.qml:237-239 — `Config.theme.font`, fontSize(-1),
       `Colors.outline`. */
    font-family: \"{wifi_font_family}\", sans-serif; font-size: {wifi_action_font_size}px;
    color: {outline};
}}
.mixer-seg-label {{
    /* AudioMixerPanel.qml:93-95/137-139 — `Config.theme.font`,
       `Styling.fontSize(-1)`, `Font.Medium`; color inherits from CSS so
       GTK4 repaints it on the exact same frame when presets/themes change. */
    font-family: \"{wifi_font_family}\", sans-serif; font-size: {wifi_action_font_size}px;
    font-weight: 500; color: {over_background};
}}
.mixer-seg-label.selected {{
    color: {mixer_selected_fg};
}}
.mixer-device-name {{
    /* AudioDeviceItem.qml:65 — `font.family: Config.theme.font` (configurable,
       ≡ the dashboard-wide `wifi_font_family` token). */
    font-family: \"{wifi_font_family}\", sans-serif; font-size: {wifi_font_size}px;
    font-weight: 400; color: {over_background};
}}
.mixer-device-name.selected {{
    font-weight: 700; color: {mixer_selected_fg};
}}
.wifi-panel-title {{
    font-family: \"{wifi_font_family}\", sans-serif; font-size: {wifi_font_size}px;
    font-weight: 500; color: {over_background};
}}
.wifi-panel-status {{
    font-family: \"{wifi_font_family}\", sans-serif; font-size: {wifi_sub_font_size}px;
    color: {wifi_active_signal};
}}
.wifi-panel-status.limited {{ color: {warning}; }}
.wifi-panel-empty {{
    font-family: \"{wifi_font_family}\", sans-serif; font-size: {wifi_font_size}px;
    color: {over_surface_variant};
}}
.bt-panel-title {{
    font-family: \"{wifi_font_family}\", sans-serif; font-size: {wifi_font_size}px;
    font-weight: 500; color: {over_background};
}}
.bt-panel-empty {{
    font-family: \"{wifi_font_family}\", sans-serif; font-size: {wifi_font_size}px;
    color: {over_surface_variant};
}}
.bt-item-icon {{ font-size: 20px; color: {over_background}; }}
.bt-item-icon.connected {{ color: {wifi_active_signal}; }}
.bt-item-name {{
    font-family: \"{wifi_font_family}\", sans-serif; font-size: {wifi_font_size}px;
    font-weight: 500; color: {over_background};
}}
.bt-item-subtitle {{
    font-family: \"{wifi_font_family}\", sans-serif; font-size: {wifi_sub_font_size}px;
    color: {over_surface_variant};
}}
.bt-battery {{ font-size: 18px; }}
.bt-battery.green {{ color: {bt_green}; }}
.bt-battery.yellow {{ color: {bt_yellow}; }}
.bt-battery.red {{ color: {bt_red}; }}
.bt-battery.error {{ color: {bt_error}; }}
button.bt-item-forget, button.bt-item-forget label {{
    min-width: 80px; min-height: 32px; padding: 0 12px; border: none;
    border-radius: 999px; background: {bt_error_bg};
    color: {bt_error_fg}; font-family: \"{wifi_font_family}\", sans-serif;
    font-size: {wifi_action_font_size}px;
    transition: opacity 140ms ease;
}}
button.bt-item-forget:hover {{ opacity: 0.88; }}
button.bt-item-forget:active {{ opacity: 0.72; }}
button.bt-item-action {{
    min-width: 100px; min-height: 32px; padding: 0 12px; border: none;
    border-radius: 999px; font-family: \"{wifi_font_family}\", sans-serif;
    font-size: {wifi_action_font_size}px;
    transition: opacity 140ms ease, background-color 140ms ease;
}}
button.bt-item-action:hover {{ opacity: 0.88; }}
button.bt-item-action:active {{ opacity: 0.72; }}
button.bt-item-action.connect, button.bt-item-action.connect label {{ background: {wifi_primary}; color: {wifi_primary_fg}; font-weight: 500; }}
button.bt-item-action.disconnect, button.bt-item-action.disconnect label {{ background: {wifi_internal}; color: {over_surface_variant}; font-weight: 500; }}
.ef-panel-title {{
    font-family: \"{wifi_font_family}\", sans-serif; font-size: {wifi_font_size}px;
    font-weight: 500; color: {over_background};
}}
.ef-panel-status {{
    font-family: \"{wifi_font_family}\", sans-serif; font-size: {wifi_sub_font_size}px;
    color: {bt_error};
}}
.ef-panel-empty {{
    font-family: \"{wifi_font_family}\", sans-serif; font-size: {wifi_font_size}px;
    color: {over_surface_variant};
}}
.ef-section-label {{
    font-family: \"{wifi_font_family}\", sans-serif; font-size: {wifi_action_font_size}px;
    font-weight: 500; color: {over_surface_variant};
}}
button.ef-preset {{
    padding: 0; border: none; border-radius: {wifi_action_radius}px;
    background: {wifi_common};
}}
button.ef-preset:hover {{ background: {wifi_focus}; }}
button.ef-preset.active, button.ef-preset.active label {{
    background: {wifi_primary}; border-radius: {wifi_band_radius}px;
    color: {wifi_primary_fg};
}}
.ef-preset-icon {{
    font-size: {wifi_action_font_size}px; color: {wifi_primary_fg};
    transition: opacity 100ms ease-out;
}}
.ef-preset-text {{
    font-family: \"{wifi_font_family}\", sans-serif; font-size: {wifi_action_font_size}px;
    color: {over_background};
}}
button.ef-preset.active .ef-preset-text {{
    font-weight: 700; color: {wifi_primary_fg};
}}
.ef-active-icon {{ font-size: 14px; color: {wifi_active_signal}; }}
.ef-active-name {{
    font-family: \"{wifi_font_family}\", sans-serif; font-size: {wifi_action_font_size}px;
    color: {over_background};
}}
/* ThemePanel (section 4) — theme_common/color_button/color_picker/
   gradient_stops_editor/variant_editor/theme_panel support classes. */
.tp-caption {{
    font-family: \"{wifi_font_family}\", sans-serif; font-size: {tp_caption_size}px;
}}
.tp-body {{
    font-family: \"{wifi_font_family}\", sans-serif; font-size: {wifi_font_size}px;
}}
.tp-title {{
    font-family: \"{wifi_font_family}\", sans-serif; font-size: {wifi_action_font_size}px;
    font-weight: 500; color: {over_surface_variant};
}}
.tp-title-lg {{
    font-family: \"{wifi_font_family}\", sans-serif; font-size: {tp_title_lg_size}px;
    font-weight: 500; color: {over_background};
}}
.tp-value {{
    font-family: \"{wifi_font_family}\", sans-serif; font-size: {wifi_font_size}px;
    color: {over_background};
}}
.tp-value-lg {{
    font-family: \"{wifi_font_family}\", sans-serif; font-size: {tp_title_lg_size}px;
    font-weight: 700; color: {over_background};
}}
.tp-value-accent {{
    font-family: \"{wifi_font_family}\", sans-serif; font-size: {wifi_font_size}px;
    font-weight: 700; color: {wifi_active_signal};
}}
.tp-accent {{
    font-family: \"{wifi_font_family}\", sans-serif; font-size: {wifi_font_size}px;
    color: {wifi_active_signal};
}}
.tp-faint {{
    font-family: \"{wifi_font_family}\", sans-serif; font-size: {wifi_action_font_size}px;
    color: {over_background};
}}
.tp-axis {{
    font-family: \"{wifi_font_family}\", sans-serif; font-size: {wifi_action_font_size}px;
    color: {over_surface_variant};
}}
.tp-row-label {{
    font-family: \"{wifi_font_family}\", sans-serif; font-size: {wifi_font_size}px;
    color: {over_background};
}}
.tp-hint {{
    font-family: \"{wifi_font_family}\", sans-serif; font-size: {wifi_action_font_size}px;
    color: {over_surface_variant};
}}
.tp-mono {{ font-family: monospace; }}
.tp-input {{
    background: transparent; border: none; box-shadow: none; outline: none;
    padding: 0; color: {over_background};
    font-family: \"{wifi_font_family}\", sans-serif; font-size: {wifi_font_size}px;
}}
.tp-input:focus {{ box-shadow: none; border: none; }}
.tp-input placeholder {{
    color: {over_surface_variant}; opacity: 0.6;
}}
.tp-input-mono {{
    font-family: monospace; font-size: {wifi_font_size}px;
}}
/* SystemPanel prefix/disk entries: Config.theme.monoFont +
   Styling.monoFontSize(0) (SystemPanel.qml:1250-1251, :596-597). */
.sp-mono-input {{
    font-family: '{sp_mono_font}', monospace; font-size: {sp_mono_size}px;
}}
/* ModsPanel source/setting text fields (:500-525, :1240-1258): transparent
   over a StyledRect background, fontSize(-1) (≡ wifi_action_font_size),
   placeholder Colors.outline at full opacity. */
.mods-input {{
    background: transparent; border: none; box-shadow: none; outline: none;
    padding: 0; color: {over_background};
    font-family: \"{wifi_font_family}\", sans-serif; font-size: {wifi_action_font_size}px;
}}
.mods-input:focus {{ box-shadow: none; border: none; }}
.mods-input placeholder {{ color: {outline}; }}
/* ModsPanel sort-row SearchInput (SearchInput.qml:85-94): fontSize(0),
   overBackground text, outline placeholder. */
.mods-search-input {{
    background: transparent; border: none; box-shadow: none; outline: none;
    padding: 0; color: {over_background};
    font-family: \"{wifi_font_family}\", sans-serif; font-size: {wifi_font_size}px;
}}
.mods-search-input placeholder {{ color: {outline}; }}
.tp-position-input {{
    background: transparent; border: none; box-shadow: none; outline: none;
    padding: 0; min-height: 0; color: {over_background};
    font-family: monospace; font-size: {wifi_action_font_size}px;
}}
.tp-caret {{ font-size: 14px; }}
.tp-caret-sm {{ font-size: 12px; }}
.tp-back-icon {{ font-size: 16px; }}
.tp-picker-icon {{ font-size: 14px; }}
.tp-type-icon {{ font-size: 14px; }}
.tp-trash-icon {{ font-size: 12px; }}
.tp-cell-label {{
    font-family: \"{wifi_font_family}\", sans-serif; font-size: {tp_caption_size}px;
}}
.tp-sep, .cp-sep {{
    background-color: {outline}; opacity: 0.2;
}}
scroller.tp-hscroll scrollbar {{
    background: {wifi_common}; border-radius: 4px;
}}
scroller.tp-hscroll scrollbar > trough > slider {{
    background: {wifi_active_signal}; border-radius: 4px; min-height: 8px;
}}
/* ── NotesTab (notes/NotesTab.qml) ── */
/* Search entry (SearchInput.qml:85-93 pane variant): transparent over the
   pane rect, theme font, overBackground text, outline placeholder. */
.nt-search {{
    background: transparent; border: none; box-shadow: none; outline: none;
    padding: 0; min-height: 0; color: {over_background};
    font-family: \"{wifi_font_family}\", sans-serif; font-size: {wifi_font_size}px;
}}
.nt-search:focus {{ box-shadow: none; border: none; }}
.nt-search placeholder {{ color: {outline}; }}
/* Rename entry (NotesTab.qml:1556-1566): overSecondary bold theme font. */
.nt-rename {{
    background: transparent; border: none; box-shadow: none; outline: none;
    padding: 0; min-height: 0; color: {nt_over_secondary}; font-weight: 700;
    font-family: \"{wifi_font_family}\", sans-serif; font-size: {wifi_font_size}px;
}}
.nt-rename:focus {{ box-shadow: none; border: none; }}
/* Options container (NotesTab.qml:1763+): plain, no visual properties. */
.nt-options {{ background: transparent; border: none; box-shadow: none; }}
/* Font-size field (NotesTab.qml:2075-2083): 14px theme font, overSurface
   text, overPrimary while focused. */
.nt-size-field {{
    background: transparent; border: none; box-shadow: none; outline: none;
    padding: 0; color: {over_surface};
    font-family: \"{wifi_font_family}\", sans-serif; font-size: 14px;
}}
.nt-size-field:focus {{ color: {over_primary}; }}
/* Rich-text editor (NotesTab.qml:2518-2536): theme font, overSurface. */
.nt-editor {{
    background: transparent; border: none; box-shadow: none; outline: none;
    color: {over_surface};
    font-family: \"{wifi_font_family}\", sans-serif; font-size: {wifi_font_size}px;
}}
/* Markdown editor (NotesTab.qml:3100-3117): monoFont Medium weight. */
.nt-editor-mono {{
    background: transparent; border: none; box-shadow: none; outline: none;
    color: {over_surface};
    font-family: '{sp_mono_font}', monospace; font-size: {sp_mono_size}px;
    font-weight: 500;
}}
/* Markdown preview (NotesTab.qml:3237-3250): theme font, overSurface. */
.nt-preview {{
    background: transparent; border: none; box-shadow: none; outline: none;
    color: {over_surface};
    font-family: \"{wifi_font_family}\", sans-serif; font-size: {wifi_font_size}px;
}}
/* FullPlayer (FullPlayer.qml:375-540): theme-font metadata + duration and
   the 22px play/pause glyph in the primary item colour. */
.fp-title {{
    font-family: \"{wifi_font_family}\", sans-serif; font-size: {fp_title_size}px;
    font-weight: 700; color: {over_background};
}}
.fp-sub {{
    font-family: \"{wifi_font_family}\", sans-serif; font-size: {wifi_font_size}px;
    color: {over_background};
}}
.fp-duration {{
    font-family: \"{wifi_font_family}\", sans-serif; font-size: {fp_duration_size}px;
    color: {over_background};
}}
.fp-play-icon {{
    font-family: 'Phosphor-Bold', 'Phosphor', sans-serif; font-size: 22px;
    color: {over_primary};
}}
",
            surface_container = p.surface,
            surface_container_low = p.surface_container_low,
            primary = p.primary,
            over_primary = p.over_primary,
            sr_overprimary = p.sr_item("overprimary"),
            surface = p.surface,
            over_surface = p.over_surface,
            over_surface_variant = p.over_surface_variant,
            over_background = p.over_background,
            outline = p.outline,
            nt_over_secondary = p.resolve_color("overSecondary"),
            mixer_selected_fg = p.sr_item("primary"),
            warning = p.resolve_color("warning"),
            bt_green = p.green.clone(),
            bt_yellow = p.yellow.clone(),
            bt_red = p.red.clone(),
            bt_error = p.error.clone(),
            bt_error_bg = first_color(&p.styled_rect_config("error"), &p.error),
            bt_error_fg = p.sr_item("error"),
            wifi_common = first_color(&common, &p.surface),
            wifi_focus = first_color(&focus, &p.surface_bright),
            wifi_primary = first_color(&primary, &p.primary),
            wifi_primary_fg = p.sr_item("primary"),
            wifi_internal = first_color(&internal, &p.surface_dim),
            wifi_active_signal = p.sr_item("overprimary"),
            wifi_font_size = wifi_font_size,
            wifi_font_family = wifi_font_family,
            sp_mono_font = sp_mono_font,
            sp_mono_size = sp_mono_size,
            wifi_sub_font_size = (wifi_font_size - 2).max(8),
            wifi_action_font_size = (wifi_font_size - 1).max(8),
            tp_caption_size = (wifi_font_size - 2).max(8),
            tp_title_lg_size = wifi_font_size + 1,
            wifi_radius = wifi_radius,
            wifi_band_radius = wifi_band_radius,
            wifi_action_radius = wifi_action_radius,
            wifi_transition = wifi_transition,
            cal_font_size = wifi_font_size,
            cal_title_item = p.sr_item("internalbg"),
            cal_nav_item = p.sr_item("overprimary"),
            fp_title_size = wifi_font_size + 2,
            metric_icon_size = wifi_font_size + 2,
            fp_duration_size = (wifi_font_size - 2).max(8),
        );
    css
}

/// Aplica el CSS del dashboard la primera vez (idempotente: registra el
/// provider en la pantalla una sola vez).
pub fn ensure_dashboard_css() {
    DASH_CSS_PROVIDER.with(|slot| {
        let mut borrow = slot.borrow_mut();
        let provider = borrow.get_or_insert_with(|| {
            let p = gtk4::CssProvider::new();
            crate::theme::add_css_provider(&p, gtk4::STYLE_PROVIDER_PRIORITY_APPLICATION);
            p
        });
        provider.load_from_data(&build_dashboard_css());
    });
}

/// Refresca el CSS del dashboard con la paleta actual (cambio de tema).
/// Si el dashboard aún no se ha creado, no hay provider que actualizar.
pub fn refresh_dashboard_css() {
    DASH_CSS_PROVIDER.with(|slot| {
        let mut borrow = slot.borrow_mut();
        if let Some(provider) = borrow.as_mut() {
            provider.load_from_data(&build_dashboard_css());
        }
    });
}
