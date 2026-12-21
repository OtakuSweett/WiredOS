pub mod bar;
pub mod binds_panel;
pub mod bluetooth;
pub mod capture;
pub mod clipboard_tab;
pub mod compositor_panel;
pub mod dashboard;
pub mod dock;
pub mod effects;
pub mod filter_bar;
pub mod firewall_panel;
pub mod launcher;
pub mod lockscreen;
pub mod menus;
pub mod mods_panel;
pub mod network;
pub mod notch;
pub mod notes_tab;
pub mod notifications;
pub mod overlays;
pub mod overview;
pub mod polkit_dialog;
pub mod presets;
pub mod settings;
pub mod settings_window;
pub mod shell_panel;
pub mod system_panel;
pub mod text_common;
pub mod theme_common;
pub mod theme_edit;
pub mod wallpaper;

pub use bar::BarSurface;
pub use dashboard::DashboardSurface;
pub use dock::DockSurface;
pub use launcher::LauncherSurface;
pub use lockscreen::LockScreenSurface;
pub use menus::powermenu::PowerMenuSurface;
pub use menus::tools::ToolsSurface;
pub use notch::NotchSurface;
pub use notifications::NotificationsSurface;
pub use overlays::corners::CornersSurface;
pub use overlays::desktop::DesktopSurface;
pub use overlays::osd::OsdSurface;
pub use overlays::reservation::ReservationWindows;
pub use overview::OverviewSurface;
pub use presets::PresetsSurface;
pub use wallpaper::WallpaperSurface;

/// Returns whether `candidate` exists in the current GTK icon theme (or `false` headless).
pub fn gtk_theme_has_icon(candidate: &str) -> bool {
    gtk4::gdk::Display::default()
        .map(|d| gtk4::IconTheme::for_display(&d).has_icon(candidate))
        .unwrap_or(false)
}

pub fn resolve_gtk_icon_for_class(
    desktop_apps: &[crate::shared::app_search::DesktopApp],
    raw_class: &str,
) -> String {
    let guessed =
        crate::shared::app_search::guess_icon_with(desktop_apps, raw_class, gtk_theme_has_icon);
    let validated = crate::shared::app_search::validate_icon_with(&guessed, gtk_theme_has_icon);
    if validated == "image-missing" && !guessed.is_empty() {
        guessed
    } else {
        validated
    }
}

/// `Notifications.notifyInternal` `"Unable to launch application"` on error).
pub fn launch_desktop_app_async(app_id: &str, exec: &str, app_name: &str, run_in_terminal: bool) {
    let fallback_cmd = exec.to_string();
    let fallback_name = app_name.to_string();
    crate::shell::backend::async_call(
        "apps.launch",
        serde_json::json!({ "id": app_id, "exec": exec }),
        move |res| {
            let ok = res
                .ok()
                .and_then(|v| v.get("success").and_then(serde_json::Value::as_bool))
                .unwrap_or(false);
            if !ok
                && let Err(err) = crate::shared::app_launch::launch_exec(
                    &fallback_cmd,
                    &fallback_name,
                    run_in_terminal,
                )
            {
                let err_str = err.to_string();
                let body = if err_str.is_empty() {
                    "The desktop application could not be started."
                } else {
                    err_str.as_str()
                };
                notifications::notify_internal(notifications::InternalNotificationRequest {
                    app_name: "WiredOS",
                    summary: "Unable to launch application",
                    body,
                    urgency: 1,
                    history_priority: 0,
                    expire_timeout: -1,
                    replace_key: "",
                    actions: &[],
                    on_action: std::sync::Arc::new(|_| {}),
                });
            }
        },
    );
}
