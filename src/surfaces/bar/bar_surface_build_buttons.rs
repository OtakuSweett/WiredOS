//! BarSurface — constructores LauncherButton (sección 1) y
//! PowerButton theme/tools/power (sección 7) de `new()`, port 1:1 de

use super::*;

impl BarSurface {
    pub(super) fn build_launcher(bg_config: &RefCell<BarBgConfig>) -> ToggleButton {
        // launcher is open, else open; both paths clear launcher state first.
        // Distinct from `GlobalShortcuts.toggleLauncher` (the "launcher" IPC
        // case), which only closes on the empty apps tab.
        ToggleButton::new(launcher_button_config(&bg_config.borrow()), || {
            let _ = crate::shell::ipc_server::send_ipc_command("launcher button");
        })
    }

    pub(super) fn build_power(
        bg_config: &RefCell<BarBgConfig>,
    ) -> (ToggleButton, ToggleButton, ToggleButton) {
        let theme_btn = ToggleButton::new(theme_button_config(&bg_config.borrow()), || {
            let _ = crate::shell::ipc_server::send_ipc_command("toggle presets");
        });
        let tools_btn = {
            let (icon, tip) = tools_button_config();
            ToggleButton::new(
                crate::components::ToggleButtonConfig {
                    button_icon: icon.to_owned(),
                    tooltip_text: tip,
                    radius: bg_config.borrow().outer_pill_radius(),
                    enable_shadow: bg_config.borrow().shadow_pad() > 0,
                    ..Default::default()
                },
                || {
                    let _ = crate::shell::ipc_server::send_ipc_command("toggle tools");
                },
            )
        };
        let power_btn = ToggleButton::new(power_button_config(&bg_config.borrow()), || {
            let _ = crate::shell::ipc_server::send_ipc_command("toggle powermenu");
        });

        (theme_btn, tools_btn, power_btn)
    }
}
