//! `DockSurface`: construcción de la ventana del dock por monitor y
//! callbacks externos (overview).

use super::*;

pub struct DockSurface {
    pub(super) state: Rc<DockState>,
}

impl DockSurface {
    pub fn queue_draw_all(&self) {
        self.state.window.queue_draw();
    }
    pub fn new_for_monitor(
        app: &gtk4::Application,
        monitor: Option<&gdk::Monitor>,
        on_overview: Option<Rc<dyn Fn()>>,
    ) -> Self {
        let cfg = DockVisualConfig::load();
        let connector = monitor
            .and_then(|m| m.connector())
            .map(|c| c.to_string())
            .filter(|c| !c.is_empty());

        let window = gtk4::ApplicationWindow::new(app);
        window.init_layer_shell();
        window.set_monitor(monitor);
        // Persistent chrome on `Top` (see bar chrome): fullscreen mode 2
        // covers it via compositor layering.
        window.set_layer(Layer::Top);
        window.set_namespace(Some("wiredos-dock"));
        window.set_exclusive_zone(-1);

        let outer_overlay = Overlay::new();

        let revealer = Revealer::new();
        revealer.set_transition_duration(Motion::load().duration(1.0 / 3.0));
        revealer.set_reveal_child(false);

        let dock_holder = Box::new(Orientation::Vertical, 0);

        let dock_overlay = Overlay::new();
        let bg_area = DrawingArea::new();
        bg_area.set_hexpand(true);
        bg_area.set_vexpand(true);

        let content_holder = Box::new(Orientation::Vertical, 0);
        let content_box = Box::new(Orientation::Horizontal, cfg.spacing);
        content_box.set_valign(gtk4::Align::Center);
        content_box.set_halign(gtk4::Align::Center);
        content_holder.append(&content_box);

        let outline_area = DrawingArea::new();
        outline_area.set_hexpand(true);
        outline_area.set_vexpand(true);
        outline_area.set_can_target(false);
        outline_area.set_can_focus(false);

        dock_overlay.set_child(Some(&bg_area));
        dock_overlay.add_overlay(&content_holder);
        dock_overlay.set_measure_overlay(&content_holder, true);
        dock_overlay.add_overlay(&outline_area);
        dock_overlay.set_measure_overlay(&outline_area, false);

        dock_holder.append(&dock_overlay);
        revealer.set_child(Some(&dock_holder));

        // Edge hover hitbox matching `hoverRegionHeight + frameOffset`
        let hover_strip = Box::new(Orientation::Horizontal, 0);

        outer_overlay.set_child(Some(&revealer));
        outer_overlay.add_overlay(&hover_strip);
        outer_overlay.set_measure_overlay(&hover_strip, true);
        window.set_child(Some(&outer_overlay));

        let desktop_apps = scan_desktop_apps();
        let pinned_apps = Self::load_pinned_apps_with(&desktop_apps);
        let initial_pinned = cfg.pinned_on_startup;

        let pin_anim = Rc::new(RefCell::new(PinAnimState {
            progress: if initial_pinned { 1.0 } else { 0.0 },
            from: if initial_pinned { 1.0 } else { 0.0 },
            target: if initial_pinned { 1.0 } else { 0.0 },
            start_us: 0,
            active: false,
        }));

        let state = Rc::new(DockState {
            window: window.clone(),
            revealer,
            dock_holder,
            hover_strip,
            bg_area: bg_area.clone(),
            outline_area: outline_area.clone(),
            content_holder,
            content_box,
            pin_button: RefCell::new(None),
            pin_anim,
            connector,
            config: RefCell::new(cfg),
            pinned: Cell::new(initial_pinned),
            hovered: Cell::new(false),
            has_windows: Cell::new(false),
            active_window_fullscreen: Cell::new(false),
            revealed: Cell::new(false),
            pinned_apps: RefCell::new(pinned_apps),
            desktop_apps: RefCell::new(desktop_apps),
            current_items: RefCell::new(Vec::new()),
            last_layout_key: RefCell::new(None),
            focus_cycle: RefCell::new(std::collections::HashMap::new()),
            on_overview: RefCell::new(on_overview),
            ipc: HyprIpc::new(),
        });

        // Wire Cairo background and outline draw callbacks via Weak reference
        {
            let st_weak = Rc::downgrade(&state);
            bg_area.set_draw_func(move |_, cr, w, h| {
                let Some(st) = st_weak.upgrade() else {
                    return;
                };
                let cfg = st.config.borrow();
                draw_dock_background(cr, w as f64, h as f64, &cfg);
            });
        }
        {
            let st_weak = Rc::downgrade(&state);
            outline_area.set_draw_func(move |_, cr, w, h| {
                let Some(st) = st_weak.upgrade() else {
                    return;
                };
                let cfg = st.config.borrow();
                draw_dock_outline(cr, w as f64, h as f64, &cfg);
            });
        }

        // Hover tracking across dock & trigger strip (`hover_to_reveal` + `keep_hidden` + fullscreen)
        let hover_grace_timer: Rc<RefCell<Option<glib::SourceId>>> = Rc::new(RefCell::new(None));
        let motion = EventControllerMotion::new();
        {
            let st_weak = Rc::downgrade(&state);
            let timer_weak = Rc::downgrade(&hover_grace_timer);
            motion.connect_enter(move |_, _, _| {
                if let Some(t) = timer_weak.upgrade()
                    && let Some(id) = t.borrow_mut().take()
                {
                    crate::shell::animation::safe_remove_source(id);
                }
                if let Some(st) = st_weak.upgrade() {
                    st.hovered.set(true);
                    Self::update_reveal(&st);
                }
            });
        }
        {
            let st_weak = Rc::downgrade(&state);
            let timer_weak = Rc::downgrade(&hover_grace_timer);
            let motion_weak = motion.downgrade();
            motion.connect_leave(move |_| {
                let Some(t_rc) = timer_weak.upgrade() else {
                    return;
                };
                if let Some(id) = t_rc.borrow_mut().take() {
                    crate::shell::animation::safe_remove_source(id);
                }
                let st_t = st_weak.clone();
                let m_t = motion_weak.clone();
                let t_self = Rc::downgrade(&t_rc);
                // Short 80ms check prevents spurious collapse during child button pointer transitions
                let id = glib::timeout_add_local_once(Duration::from_millis(80), move || {
                    if let Some(t) = t_self.upgrade() {
                        *t.borrow_mut() = None;
                    }
                    let still_inside = m_t.upgrade().is_some_and(|m| m.contains_pointer());
                    if let Some(st) = st_t.upgrade()
                        && !still_inside
                    {
                        st.hovered.set(false);
                        Self::update_reveal(&st);
                    }
                });
                *t_rc.borrow_mut() = Some(id);
            });
        }
        outer_overlay.add_controller(motion);

        let surface = Self { state };
        surface.refresh();

        // Listen for Hyprland window, workspace, monitor and fullscreen events
        // using the shared kernel self-pipe (`EventPipe`, 0 Hz idle polling).
        let (tx_events, rx_events) = channel::<()>();
        let rx_rc = Rc::new(RefCell::new(rx_events));
        let st_ev = Rc::downgrade(&surface.state);
        let wake_pipe = std::sync::Arc::new(crate::shell::event_pipe::EventPipe::new(move || {
            let Some(st) = st_ev.upgrade() else {
                return;
            };
            let mut dirty = false;
            while rx_rc.borrow().try_recv().is_ok() {
                dirty = true;
            }
            if dirty {
                Self::sync_dock(&st);
            }
        }));
        if let Some(ref ipc_conn) = surface.state.ipc {
            let event_socket = ipc_conn.event_socket_path.clone();
            let wake_tx = std::sync::Arc::clone(&wake_pipe);
            thread::spawn(move || {
                use std::io::{BufRead, BufReader};
                use std::os::unix::net::UnixStream;
                if let Ok(stream) = UnixStream::connect(event_socket) {
                    let reader = BufReader::new(stream);
                    for line in reader.lines().map_while(Result::ok) {
                        if line.starts_with("openwindow>>")
                            || line.starts_with("closewindow>>")
                            || line.starts_with("activewindow>>")
                            || line.starts_with("activewindowv2>>")
                            || line.starts_with("movewindow>>")
                            || line.starts_with("workspace>>")
                            || line.starts_with("workspacev2>>")
                            || line.starts_with("fullscreen>>")
                            || line.starts_with("focusedmon>>")
                            || line.starts_with("focusedmonv2>>")
                            || line.starts_with("windowtitle>>")
                        {
                            let _ = tx_events.send(());
                            wake_tx.notify();
                        }
                    }
                }
            });
        }

        let st_map = Rc::downgrade(&surface.state);
        surface.state.window.connect_map(move |_| {
            let Some(st) = st_map.upgrade() else {
                return;
            };
            let latest_pinned = Self::load_pinned_apps_with(&st.desktop_apps.borrow());
            if *st.pinned_apps.borrow() != latest_pinned {
                *st.pinned_apps.borrow_mut() = latest_pinned;
                Self::sync_dock(&st);
            }
        });

        surface
    }

    pub fn set_overview_callback(&self, cb: Rc<dyn Fn()>) {
        *self.state.on_overview.borrow_mut() = Some(cb);
    }
}
