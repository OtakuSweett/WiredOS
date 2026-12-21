//! BarSurface — constructor del chrome (preámbulo de `new()`) y del
//! cambios de comportamiento. `build_chrome` crea la ventana layer-shell,
//! los overlays exterior/interior, el root box y el hover strip;
//! `install_morph_click_closer` añade el GestureClick que cierra un módulo
//! morph abierto al interactuar con la barra (salvo que el press dé en el
//! toggle del módulo activo).

use super::*;

impl BarSurface {
    #[allow(clippy::type_complexity)]
    pub(super) fn build_chrome(
        app: &gtk4::Application,
        monitor: Option<&gtk4::gdk::Monitor>,
    ) -> (
        String,
        bool,
        RefCell<BarBgConfig>,
        gtk4::ApplicationWindow,
        Overlay,
        Revealer,
        Overlay,
        DrawingArea,
        Box,
        Rc<Cell<bool>>,
        Box,
    ) {
        let connector = monitor
            .and_then(|m| m.connector())
            .map(|c| c.to_string())
            .unwrap_or_default();
        let cfg = BarBgConfig::load();
        let initial_pinned = cfg.pinned_on_startup;
        let bg_config = RefCell::new(cfg);
        let window = gtk4::ApplicationWindow::new(app);
        window.init_layer_shell();
        window.set_monitor(monitor);
        // La barra va en Overlay (nivel 3) para quedar encima del frame
        // (`wiredos-frame`, ahora en Top/nivel 2) — en Top la barra quedaba
        // debajo del anillo opaco del frame y no se veían sus iconos.
        // Persistent chrome lives on `Top`: Hyprland draws real fullscreen
        // (mode 2) windows above it and respects its exclusive zone for
        // maximized/tiled windows, so the shell never has to hide itself.
        window.set_layer(Layer::Top);
        window.set_namespace(Some("wiredos-shell-bar"));
        window.set_exclusive_zone(-1);
        window.set_resizable(true);

        let outer_overlay = Overlay::new();
        let revealer = Revealer::new();
        revealer.set_transition_duration(Motion::load().duration(0.5));
        revealer.set_reveal_child(initial_pinned);

        let bg_overlay = Overlay::new();
        let bg_area = DrawingArea::new();
        bg_area.set_hexpand(true);
        bg_area.set_vexpand(true);
        bg_overlay.set_child(Some(&bg_area));

        let root_box = Box::new(Orientation::Horizontal, 4);
        root_box.add_css_class("top-bar");
        let hover_state = Rc::new(Cell::new(false));
        let hover_strip = Box::new(Orientation::Horizontal, 0);

        outer_overlay.set_child(Some(&revealer));
        outer_overlay.add_overlay(&hover_strip);
        outer_overlay.set_measure_overlay(&hover_strip, true);
        bg_overlay.add_overlay(&root_box);
        bg_overlay.set_measure_overlay(&root_box, true);
        {
            let rb_pos = root_box.downgrade();
            bg_overlay.connect_get_child_position(move |ov, widget| {
                let rb = rb_pos.upgrade()?;
                if widget == rb.upcast_ref::<gtk4::Widget>() && ov.width() > 0 && ov.height() > 0 {
                    Some(gtk4::gdk::Rectangle::new(0, 0, ov.width(), ov.height()))
                } else {
                    None
                }
            });
        }
        revealer.set_child(Some(&bg_overlay));
        window.set_child(Some(&outer_overlay));

        (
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
        )
    }

    pub(super) fn install_morph_click_closer(
        window: &gtk4::ApplicationWindow,
        logo_btn: &ToggleButton,
        tools_btn: &ToggleButton,
        power_btn: &ToggleButton,
    ) {
        // While a morph module (dashboard/launcher/tools/…) is open its host
        // cuts this bar's strip out of its input region, so presses here reach
        // the bar. Close the module on bar interaction UNLESS the press hits
        // the toggle button of the currently active morph module — otherwise
        // `connect_pressed` closes it before `connect_released` fires
        // `"toggle <module>"`, causing `toggle()` to see `None` and reopen it.
        {
            let bar_mod_click = gtk4::GestureClick::new();
            bar_mod_click.set_button(0);
            let win_w = window.downgrade();
            let logo_w = logo_btn.widget.downgrade();
            let tools_w = tools_btn.widget.downgrade();
            let power_w = power_btn.widget.downgrade();
            bar_mod_click.connect_pressed(move |_, _, x, y| {
                if crate::components::tray_dnd_active() || !crate::services::has_active_focus_grab()
                {
                    return;
                }
                let hit_toggle_module = win_w
                    .upgrade()
                    .and_then(|win| win.pick(x, y, gtk4::PickFlags::DEFAULT))
                    .and_then(|picked| {
                        let matches_widget = |w_ref: &gtk4::glib::WeakRef<gtk4::Overlay>| {
                            w_ref.upgrade().is_some_and(|w| {
                                let w_widget: &gtk4::Widget = w.upcast_ref();
                                &picked == w_widget || picked.is_ancestor(w_widget)
                            })
                        };
                        if matches_widget(&tools_w) {
                            Some("tools")
                        } else if matches_widget(&logo_w) {
                            Some("launcher")
                        } else if matches_widget(&power_w) {
                            Some("powermenu")
                        } else {
                            None
                        }
                    });
                let active = crate::surfaces::effects::morph::active_module();
                if bar_press_should_close_morph(active.as_deref(), hit_toggle_module) {
                    crate::surfaces::effects::morph::request_close();
                }
            });
            window.add_controller(bar_mod_click);
        }
    }
}
