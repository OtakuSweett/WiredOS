//! Orquestador de construcción de la UI (`build_ui`): crea y cablea
//! todas las superficies por monitor, el morph host, tray/SNI, workers
//! de snapshot, timers, suscripciones de backend y el despachador IPC.
//!
//! aceptado >400L por diseño (precedente: `daemon_main.rs` 1501L).

use super::{animation, backend, config, global_states, ipc_server, tray, updates};
use crate::load_css;
use crate::shared::hypr_ipc::HyprIpc;
use crate::shared::{hypr_ipc, presets, weather};
use crate::shell::startup::{
    WorkspaceSnapshot, fetch_workspace_snapshot, ipc_media_seek, load_frame_options,
    sync_monitor_reservations,
};
use crate::surfaces;
use crate::surfaces::{
    BarSurface, CornersSurface, DashboardSurface, DesktopSurface, DockSurface, LauncherSurface,
    LockScreenSurface, NotchSurface, NotificationsSurface, OsdSurface, OverviewSurface,
    PowerMenuSurface, PresetsSurface, ReservationWindows, ToolsSurface, WallpaperSurface,
};
use crate::{components, services, theme};
use gtk4::gdk;
use gtk4::glib;
use gtk4::prelude::*;
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::mpsc::channel;
use std::thread;
use std::time::Duration;

/// Guards against re-entrant UI construction. GApplication may deliver a second
/// `activate` (e.g. a remote instance forwarding activation during a daemon
/// respawn race); rebuilding the whole surface tree on each one duplicates every
/// widget and can balloon RSS into the gigabytes. Build once, ignore the rest.
static UI_BUILT: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Every crashed shell instance used to orphan one wallpaper: the child was
/// tracked in a process-static PID and the reaper thread died with the
/// process. Before spawning a fresh wallpaper, terminate any instance that is
/// not ours so the count never grows again.
fn kill_stale_wallpapers() {
    let me = std::process::id() as i64;
    let Ok(entries) = std::fs::read_dir("/proc") else {
        return;
    };
    for entry in entries.flatten() {
        let pid: i64 = match entry.file_name().to_string_lossy().parse() {
            Ok(pid) => pid,
            Err(_) => continue,
        };
        if pid == me {
            continue;
        }
        let Ok(cmdline) = std::fs::read_to_string(format!("/proc/{pid}/cmdline")) else {
            continue;
        };
        let is_wallpaper = cmdline
            .split('\0')
            .any(|arg| arg == "wiredos-wallpaper" || arg.ends_with("/wiredos-wallpaper"));
        if is_wallpaper {
            unsafe { libc::kill(pid as i32, libc::SIGTERM) };
        }
    }
}

fn spawn_or_reload_wl_shm_wallpaper() {
    use std::sync::atomic::{AtomicI32, Ordering};
    static WP_PID: AtomicI32 = AtomicI32::new(0);
    let pid = WP_PID.load(Ordering::Relaxed);
    if pid > 0 && unsafe { libc::kill(pid, libc::SIGUSR1) } == 0 {
        return;
    }
    let bin = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(|dir| dir.join("wiredos-wallpaper")))
        .filter(|p| p.is_file())
        .unwrap_or_else(|| std::path::PathBuf::from("wiredos-wallpaper"));
    kill_stale_wallpapers();
    if let Ok(mut child) = std::process::Command::new(bin)
        .env("WIREDOS_SHELL_PID", std::process::id().to_string())
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
    {
        let new_pid = child.id() as i32;
        WP_PID.store(new_pid, Ordering::Relaxed);
        std::thread::spawn(move || {
            let _ = child.wait();
            let _ = WP_PID.compare_exchange(new_pid, 0, Ordering::Relaxed, Ordering::Relaxed);
        });
    }
}

pub fn build_ui(app: &gtk4::Application) {
    if UI_BUILT.swap(true, std::sync::atomic::Ordering::SeqCst) {
        return;
    }
    services::MprisService::start();
    let ipc = match HyprIpc::new() {
        Some(i) => {
            println!("[IPC] Connected to Hyprland UNIX socket.");
            Rc::new(RefCell::new(Some(i)))
        }
        None => {
            eprintln!("[IPC] WARN: Hyprland socket not found. Running in standalone mode.");
            Rc::new(RefCell::new(None))
        }
    };

    // 1. Create Surfaces
    // One wallpaper + bar + La Gota per monitor (each monitor has its own workspace block)
    let mut monitors: Vec<gdk::Monitor> = Vec::new();
    if let Some(display) = gdk::Display::default() {
        let list = display.monitors();
        for i in 0..list.n_items() {
            if let Some(m) = list.item(i).and_then(|o| o.downcast::<gdk::Monitor>().ok()) {
                monitors.push(m);
            }
        }
    }
    let mon_opts: Vec<Option<gdk::Monitor>> = if monitors.is_empty() {
        vec![None]
    } else {
        monitors.into_iter().map(Some).collect()
    };
    let region_selector = surfaces::capture::region_select::RegionSelector::new(app, &mon_opts);
    surfaces::capture::region_select::install(region_selector);
    surfaces::capture::mirror::install(app);
    surfaces::menus::tools::register_mirror_hook(Rc::new(surfaces::capture::mirror::toggle));
    surfaces::capture::screenrecord::install(app, &mon_opts);
    surfaces::menus::tools::register_screenrecord_hook(Rc::new(
        surfaces::capture::screenrecord::open,
    ));
    surfaces::capture::screenshot_preview::install(app, &mon_opts);
    let frame_options = load_frame_options();
    let corners: Vec<Rc<CornersSurface>> = mon_opts
        .iter()
        .map(|m| Rc::new(CornersSurface::new(app, m.as_ref(), frame_options)))
        .collect();
    let use_wl_shm_wallpaper = !surfaces::wallpaper::persisted_wallpaper_needs_gl();
    if use_wl_shm_wallpaper {
        spawn_or_reload_wl_shm_wallpaper();
    }
    let wallpapers: Rc<RefCell<Vec<Rc<WallpaperSurface>>>> =
        Rc::new(RefCell::new(if use_wl_shm_wallpaper {
            Vec::new()
        } else {
            mon_opts
                .iter()
                .map(|m| Rc::new(WallpaperSurface::new(app, m.as_ref())))
                .collect()
        }));
    let global_states = global_states::GlobalStatesCoordinator::shared();
    for (idx, w) in wallpapers.borrow().iter().enumerate() {
        let conn = mon_opts
            .get(idx)
            .and_then(|m| m.as_ref())
            .and_then(|m| m.connector())
            .map(|c| c.to_string())
            .unwrap_or_else(|| format!("monitor-{idx}"));
        global_states.register_screen_wallpaper(&conn, &w.window);
    }
    if !use_wl_shm_wallpaper && let Some(display) = gdk::Display::default() {
        let list = display.monitors();
        let app_hp = app.clone();
        let walls_hp = Rc::downgrade(&wallpapers);
        let gs_hp = Rc::clone(&global_states);
        list.connect_items_changed(move |models, _, _, _| {
            let Some(walls_rc) = walls_hp.upgrade() else {
                return;
            };
            let mut current_monitors = Vec::new();
            for i in 0..models.n_items() {
                if let Some(m) = models
                    .item(i)
                    .and_then(|o| o.downcast::<gdk::Monitor>().ok())
                {
                    current_monitors.push(m);
                }
            }
            let mut walls = walls_rc.borrow_mut();
            walls.retain(|w| {
                let keep = gtk4_layer_shell::LayerShell::monitor(&w.window)
                    .is_some_and(|wm| current_monitors.iter().any(|cm| cm == &wm));
                if !keep {
                    w.window.close();
                }
                keep
            });
            for m in &current_monitors {
                let already = walls
                    .iter()
                    .any(|w| gtk4_layer_shell::LayerShell::monitor(&w.window).as_ref() == Some(m));
                if !already {
                    let nw = Rc::new(WallpaperSurface::new(&app_hp, Some(m)));
                    if let Some(conn) = m.connector() {
                        gs_hp.register_screen_wallpaper(conn.as_str(), &nw.window);
                    }
                    nw.show();
                    walls.push(nw);
                }
            }
            for w in walls.iter() {
                w.reload_wallpaper();
            }
        });
    }
    global_states.start_layout_sync(Rc::clone(&ipc));
    let desktops: Vec<Rc<DesktopSurface>> = mon_opts
        .iter()
        .map(|m| Rc::new(DesktopSurface::new(app, m.as_ref())))
        .collect();
    let bars: Vec<Rc<BarSurface>> = mon_opts
        .iter()
        .map(|m| Rc::new(BarSurface::new(app, Rc::clone(&ipc), m.as_ref())))
        .collect();
    let pomodoro = {
        let bars_weak: Vec<_> = bars.iter().map(Rc::downgrade).collect();
        let ctrl = surfaces::bar::PomodoroController::new(Rc::new(move || {
            if let Some(bar) = bars_weak.first().and_then(|w| w.upgrade()) {
                bar.open_clock_popup_ui();
            }
        }));
        for bar in &bars {
            ctrl.attach_to_bar(bar);
        }
        ctrl
    };
    let notches: Vec<Rc<NotchSurface>> = mon_opts
        .iter()
        .map(|m| Rc::new(NotchSurface::new(app, m.as_ref())))
        .collect();
    let notch_conn: Vec<String> = mon_opts
        .iter()
        .map(|m| {
            m.as_ref()
                .and_then(|m| m.connector())
                .map(|c| c.to_string())
                .unwrap_or_default()
        })
        .collect();
    let notch = Rc::clone(&notches[0]);
    let docks: Vec<Rc<DockSurface>> = mon_opts
        .iter()
        .map(|m| Rc::new(DockSurface::new_for_monitor(app, m.as_ref(), None)))
        .collect();
    let reservations: Vec<Rc<ReservationWindows>> = mon_opts
        .iter()
        .map(|m| Rc::new(ReservationWindows::new(app, m.as_ref())))
        .collect();
    sync_monitor_reservations(&bars, &docks, &reservations);
    let bar_pin_cb: Rc<dyn Fn()> = {
        let bars_w: Vec<_> = bars.iter().map(Rc::downgrade).collect();
        let docks_w: Vec<_> = docks.iter().map(Rc::downgrade).collect();
        let res_w: Vec<_> = reservations.iter().map(Rc::downgrade).collect();
        Rc::new(move || {
            for bw in &bars_w {
                if let Some(b) = bw.upgrade() {
                    b.toggle_pin();
                }
            }
            let b_up: Vec<_> = bars_w.iter().filter_map(|w| w.upgrade()).collect();
            let d_up: Vec<_> = docks_w.iter().filter_map(|w| w.upgrade()).collect();
            let r_up: Vec<_> = res_w.iter().filter_map(|w| w.upgrade()).collect();
            sync_monitor_reservations(&b_up, &d_up, &r_up);
        })
    };
    global_states.subscribe_bar_pin_toggled(&bar_pin_cb);
    let notifications = NotificationsSurface::new(app);
    let overview = Rc::new(OverviewSurface::new(app, Rc::clone(&ipc)));
    let launcher = Rc::new(LauncherSurface::new(app));
    let powermenu = Rc::new(PowerMenuSurface::new(app));
    let osd = Rc::new(OsdSurface::new(app));
    let tools = Rc::new(ToolsSurface::new(app));
    let dashboard = Rc::new(DashboardSurface::new(app, Rc::clone(&notifications)));
    // Lazy-built on first toggle and destroyed 20s after close (0 MB idle).
    surfaces::settings_window::install_app(app.clone());
    let lockscreens: Vec<Rc<LockScreenSurface>> = mon_opts
        .iter()
        .map(|m| Rc::new(LockScreenSurface::new_for_monitor(app, m.as_ref(), None)))
        .collect();
    {
        let lock_weaks: Vec<_> = lockscreens.iter().map(Rc::downgrade).collect();
        for ls in &lockscreens {
            let targets = lock_weaks.clone();
            ls.set_unlock_callback(Rc::new(move || {
                for weak in &targets {
                    if let Some(screen) = weak.upgrade() {
                        screen.begin_unlock();
                    }
                }
                // (successful PAM auth) → optional user vault unlock hook. Fired once per
                // unlock event (the callback runs once, then unlocks every
                // monitor's lockscreen).
                surfaces::lockscreen::vault_unlock();
            }));
        }
    }
    // Lazy vault on startup by default (saves ~155 MB RAM at boot by not
    // launching KeePassXC until explicitly needed or unlocked via
    // `WIREDOS_VAULT_AUTOSTART=1` / `vault.unlock`).
    if std::env::var("WIREDOS_VAULT_AUTOSTART").as_deref() == Ok("1") {
        surfaces::lockscreen::vault_unlock();
    }
    let presets = Rc::new(PresetsSurface::new(app));

    // La Gota morph host: Launcher / Dashboard / Tools / PowerMenu expand out of the notch
    let morph = surfaces::effects::morph::MorphHost::new(
        app,
        notches
            .iter()
            .zip(notch_conn.iter())
            .map(|(n, c)| (c.clone(), Rc::clone(n)))
            .collect(),
    );
    // Register the bar windows so the morph host can cut the bar strip out of
    // its input region while a module is open (bar stays usable — user request).
    morph.set_bar_windows(bars.iter().map(|b| b.window.clone()).collect());
    {
        let l = Rc::clone(&launcher);
        let launcher_hook: Rc<dyn Fn()> = Rc::new(move || {
            l.prepare();
            let e = l.entry.clone();
            glib::idle_add_local_once(move || {
                e.grab_focus();
            });
        });
        morph.adopt("launcher", &launcher.window, launcher_hook, None);
        let d = Rc::clone(&dashboard);
        morph.adopt(
            "dashboard",
            &dashboard.window,
            Rc::new(move || d.prepare()),
            None,
        );

        morph.adopt(
            "tools",
            &tools.window,
            Rc::new(surfaces::menus::tools::prepare),
            Some(Rc::new(surfaces::menus::tools::handle_key)),
        );
        morph.adopt(
            "powermenu",
            &powermenu.window,
            Rc::new(surfaces::menus::powermenu::prepare),
            Some(Rc::new(surfaces::menus::powermenu::handle_key)),
        );
        let ov = Rc::clone(&overview);
        let ov_hook: Rc<dyn Fn()> = Rc::new(move || {
            ov.prepare();
            let e = ov.entry.clone();
            glib::idle_add_local_once(move || {
                e.grab_focus();
            });
        });
        let ov_key = Rc::clone(&overview);
        morph.adopt(
            "overview",
            &overview.window,
            ov_hook,
            Some(Rc::new(move |key| ov_key.handle_key(key))),
        );
    }
    for dock in &docks {
        let morph_weak = Rc::downgrade(&morph);
        let presets_weak = Rc::downgrade(&presets);
        dock.set_overview_callback(Rc::new(move || {
            if let Some(p) = presets_weak.upgrade()
                && p.window.is_visible()
            {
                p.close();
            }
            if let Some(m) = morph_weak.upgrade() {
                m.toggle("overview");
            }
        }));
    }
    surfaces::effects::morph::install(Rc::clone(&morph));
    surfaces::effects::morph::set_open_size("launcher", 464, 296);
    // 896→948 (AI Mode)→964 (margen simétrico para v_col sin clipping).
    surfaces::effects::morph::set_open_size("dashboard", 964, 368);
    for n in &notches {
        let m_w = Rc::downgrade(&morph);
        n.set_open_on_hover_callback(Rc::new(move |open| {
            let Some(m) = m_w.upgrade() else {
                return;
            };
            if open {
                if m.active_module().is_none() {
                    m.open("dashboard");
                }
            } else if m.active_module().as_deref() == Some("dashboard") {
                m.close();
            }
        }));
    }
    let morph_ipc = Rc::clone(&morph);
    let notif_rx = surfaces::notifications::start_dbus_server();
    notifications.attach_receiver(notif_rx);
    for n in &notches {
        n.attach_notifications(&notifications);
    }
    morph.attach_notifications(&notifications);

    // Event-driven tray pump (replaces the old 200ms timeout poll that woke
    // the main loop 5x/s forever even with no SNI activity): the watcher
    // thread wakes the GLib main loop through a self-pipe after every batch,
    // so the loop sleeps (0% CPU) while idle. The pump body is armed once
    // tray_rx exists; the delegate slot lets the feeder be created first.
    let tray_pump_slot: crate::shell::event_pipe::PumpSlot = Rc::new(RefCell::new(None));
    let tray_slot_watch = Rc::clone(&tray_pump_slot);
    let tray_pipe = crate::shell::event_pipe::EventPipe::new(move || {
        if let Some(f) = tray_slot_watch.borrow_mut().as_mut() {
            f();
        }
    });
    let tray_rx = tray::start_sni_watcher(tray_pipe);
    let tray_rx_rc = Rc::new(RefCell::new(tray_rx));
    let sni_active = Rc::new(RefCell::new(false));
    let bar_tray = bars.clone();
    let sni_flag = Rc::clone(&sni_active);
    *tray_pump_slot.borrow_mut() = Some(Box::new(move || {
        while let Ok(items) = tray_rx_rc.borrow().try_recv() {
            if !items.is_empty() {
                *sni_flag.borrow_mut() = true;
            }
            for b in bar_tray.iter() {
                b.update_tray_items(&items);
            }
        }
    }));

    // Native Polkit AuthenticationAgent (replaces hyprpolkitagent).
    // Uses the shared system zbus connection and an EventPipe (0 Hz idle);
    // the modal dialog itself is strictly lazy (0 widgets until auth begins).
    let polkit_pump_slot: crate::shell::event_pipe::PumpSlot = Rc::new(RefCell::new(None));
    let polkit_slot_watch = Rc::clone(&polkit_pump_slot);
    let polkit_pipe = crate::shell::event_pipe::EventPipe::new(move || {
        if let Some(f) = polkit_slot_watch.borrow_mut().as_mut() {
            f();
        }
    });
    let (polkit_rx, polkit_ctrl) = crate::shell::polkit_agent::start_polkit_agent(polkit_pipe);
    let polkit_rx_rc = Rc::new(RefCell::new(polkit_rx));
    let polkit_host =
        crate::surfaces::polkit_dialog::PolkitDialogHost::new(app.clone(), polkit_ctrl);
    *polkit_pump_slot.borrow_mut() = Some(Box::new(move || {
        while let Ok(ev) = polkit_rx_rc.borrow().try_recv() {
            polkit_host.handle_event(ev);
        }
    }));

    // Show persistent surfaces (Backdrops map before Bars so they stay behind bar widgets; Dock keeps its edge hitbox active)
    for w in wallpapers.borrow().iter() {
        w.show();
    }
    // arranque (decodificación de wallpapers + construcción de superficies).
    // One-shot: no introduce Hz en reposo.
    crate::shell::memory::trim_heap_soon(std::time::Duration::from_secs(15));
    for b in bars.iter() {
        b.window.set_visible(true);
    }
    for n in notches.iter() {
        n.window.set_visible(true);
    }
    let frame_options = load_frame_options();
    for c in corners.iter() {
        c.window.set_visible(frame_options.should_be_visible());
    }

    // Initial hardware & clock sync
    for b in bars.iter() {
        b.update_metrics();
    }

    // Keep fullscreen frame restoration in sync with real pointer/revealer state.
    // The check only reads two GTK state properties and redraws on transitions.
    let frame_sources: Vec<_> = bars
        .iter()
        .zip(corners.iter())
        .map(|(bar, frame)| (Rc::clone(bar), Rc::clone(frame)))
        .collect();
    let docks_frame: Vec<_> = docks.iter().map(Rc::downgrade).collect();
    let reservations_frame: Vec<_> = reservations.iter().map(Rc::downgrade).collect();
    let notches_frame = notches.clone();
    let monitor_ws_flags: Rc<RefCell<Vec<(bool, bool)>>> =
        Rc::new(RefCell::new(vec![(false, false); notches.len()]));
    let monitor_ws_frame = Rc::clone(&monitor_ws_flags);
    let morph_frame = Rc::clone(&morph);
    let global_states_frame = Rc::clone(&global_states);
    let notch_hover_states: Vec<_> = notches
        .iter()
        .map(|notch| Rc::clone(&notch.hover_state))
        .collect();
    let sync_ui_context: Rc<dyn Fn()> = Rc::new(move || {
        let notch_open = morph_frame.is_open();
        let active_module = morph_frame.active_module();
        let (dashboard_current_tab, widgets_tab_current_index) = {
            let state = global_states_frame.state().borrow();
            (state.dashboard_current_tab, state.widgets_tab_current_index)
        };
        let ws_flags = monitor_ws_frame.borrow();
        let bars_res: Vec<_> = frame_sources
            .iter()
            .map(|(bar, _)| Rc::clone(bar))
            .collect();
        let docks_res: Vec<_> = docks_frame.iter().filter_map(|d| d.upgrade()).collect();
        let res_up: Vec<_> = reservations_frame
            .iter()
            .filter_map(|r| r.upgrade())
            .collect();
        sync_monitor_reservations(&bars_res, &docks_res, &res_up);
        for (index, (bar_s, frame)) in frame_sources.iter().enumerate() {
            let dock_revealed = docks_frame
                .get(index)
                .and_then(|d| d.upgrade())
                .is_some_and(|d| d.is_revealed());
            let notch_hovered = notch_hover_states
                .get(index)
                .map(|state| state.get())
                .unwrap_or(false);
            let bar_hovered = bar_s.hover_state.get() && bar_s.is_revealed();
            bar_s.set_notch_sync(notch_open, notch_hovered);
            bar_s.set_active_module(active_module.as_deref());
            if let Some(notch_s) = notches_frame.get(index) {
                let (has_win, is_fs) = ws_flags.get(index).copied().unwrap_or((false, false));
                notch_s.sync_content_context(surfaces::notch::NotchCompositorContext {
                    has_windows: has_win,
                    active_window_fullscreen: is_fs,
                    bar_pinned: bar_s.is_pinned(),
                    bar_hover_active: bar_hovered,
                    screen_notch_open: notch_open,
                    dashboard_visible: active_module.as_deref() == Some("dashboard"),
                    dashboard_current_tab,
                    widgets_tab_current_index,
                });
            }
            frame.set_restore_hover_edges(bar_hovered, dock_revealed, notch_open || notch_hovered);
        }
    });
    // Initial sync (event-driven thereafter via ws_pump instead of 80ms polling).
    sync_ui_context();

    // Non-blocking background Hyprland workspace snapshot worker
    let (tx_ws_snap, rx_ws_snap) = channel::<WorkspaceSnapshot>();
    let (tx_ws_trigger, rx_ws_trigger) = channel::<()>();

    // Event-driven workspace pump (replaces the old 32ms timeout poll): the
    // bg snapshot thread wakes the GLib main loop through a self-pipe after
    // every snapshot, so the main loop sleeps (0% CPU) while idle. The pump
    // body is armed further below, once its state (snap handles) exists; the
    // delegate slot lets the feeder be created first. Both ends run on the
    // main thread, so the Rc/RefCell indirection stays single-threaded.
    let ws_pump_slot: crate::shell::event_pipe::PumpSlot = Rc::new(RefCell::new(None));

    let has_niri_socket = std::env::var_os("NIRI_SOCKET").is_some();
    let has_sway_socket = std::env::var_os("SWAYSOCK").is_some();
    if ipc.borrow().is_some() || has_niri_socket || has_sway_socket {
        let tx_snap = tx_ws_snap.clone();
        let slot_watch = Rc::clone(&ws_pump_slot);
        let ws_pipe = crate::shell::event_pipe::EventPipe::new(move || {
            if let Some(f) = slot_watch.borrow_mut().as_mut() {
                f();
            }
        });
        thread::spawn(move || {
            let bg_ipc = HyprIpc::new();
            while rx_ws_trigger.recv().is_ok() {
                // Coalesce burst triggers from rapid compositor events.
                while rx_ws_trigger.try_recv().is_ok() {}
                let snap = fetch_workspace_snapshot(&bg_ipc);
                let _ = tx_snap.send(snap);
                ws_pipe.notify();
            }
        });
        if ipc.borrow().is_none()
            && let Some(niri) = crate::shared::niri_ipc::NiriIpc::new()
        {
            let tx_niri_ev = tx_ws_trigger.clone();
            let rx_niri = niri.subscribe_events();
            thread::spawn(move || {
                while rx_niri.recv().is_ok() {
                    if tx_niri_ev.send(()).is_err() {
                        break;
                    }
                }
            });
        } else if ipc.borrow().is_none()
            && let Some(sway) = crate::shared::sway_ipc::SwayIpc::new()
        {
            let tx_sway_ev = tx_ws_trigger.clone();
            let rx_sway = sway.subscribe_events();
            thread::spawn(move || {
                while rx_sway.recv().is_ok() {
                    if tx_sway_ev.send(()).is_err() {
                        break;
                    }
                }
            });
        }
        let _ = tx_ws_trigger.send(());
    }

    // Minute-aligned clock & battery refresh (1 wakeup/minute instead of 1 Hz).
    fn schedule_next_minute_tick(bar_timer: Vec<Rc<BarSurface>>) {
        use chrono::Timelike;
        let now = chrono::Local::now();
        let secs_left = u64::from(60u32.saturating_sub(now.second()));
        let wait_ms = secs_left.saturating_mul(1000).saturating_add(100);
        glib::timeout_add_local_once(Duration::from_millis(wait_ms), move || {
            for b in bar_timer.iter() {
                b.update_metrics();
            }
            schedule_next_minute_tick(bar_timer);
        });
    }
    schedule_next_minute_tick(bars.clone());

    // Apply workspace snapshots on GTK main loop without blocking
    let bar_snap = bars.clone();
    let notch_snap = notches.clone();
    let notch_conn_snap = notch_conn.clone();
    let monitor_ws_snap = Rc::clone(&monitor_ws_flags);
    let corners_snap = corners.clone();
    let sni_snap = Rc::clone(&sni_active);
    let gs_snap = Rc::clone(&global_states);
    let morph_snap = Rc::downgrade(&morph);
    let presets_snap = Rc::downgrade(&presets);
    let rx_ws_rc = Rc::new(RefCell::new(rx_ws_snap));
    let compositor_is_niri = std::env::var_os("NIRI_SOCKET").is_some();
    let mut compositor_config_applied = false;
    let mut prev_compositor_layout = String::new();
    // Workspace-change detection (user request): the focused monitor's active
    // workspace id. A change dismisses the dashboard (morph) and the tray
    // overflow popup, mirroring the monitor-focus close. `None` until the
    // first snapshot so shell start never closes anything spuriously.
    let mut prev_focused_ws_id: Option<i32> = None;
    let sync_ui_ws = Rc::clone(&sync_ui_context);
    *ws_pump_slot.borrow_mut() = Some(Box::new(move || {
        let rx = rx_ws_rc.borrow();
        let mut latest = None;
        while let Ok(snap) = rx.try_recv() {
            latest = Some(snap);
        }
        if let Some(snap) = latest {
            sync_ui_ws();
            let connected_screens: Vec<String> = snap
                .compositor
                .monitors
                .iter()
                .map(|m| m.name.clone())
                .collect();
            let focused_screen = snap
                .compositor
                .monitors
                .iter()
                .find(|m| m.focused)
                .map(|m| m.name.clone());
            // Active workspace id of the focused monitor (workspace-change close).
            let focused_ws_id = snap
                .compositor
                .monitors
                .iter()
                .find(|m| m.focused)
                .map(|m| m.active_workspace_id);
            // A workspace switch on the same monitor dismisses the dashboard +
            // tray popup (user request). First snapshot only seeds the value.
            let ws_changed = match prev_focused_ws_id {
                Some(prev) => focused_ws_id.is_some() && focused_ws_id != Some(prev),
                None => false,
            };
            prev_focused_ws_id = focused_ws_id;
            let should_close_active = {
                let mut gs = gs_snap.state().borrow_mut();
                gs.prune_disconnected_screens(&connected_screens);
                if !snap.compositor_layout.is_empty() {
                    gs.compositor_layout = snap.compositor_layout.clone();
                    gs.compositor_layout_ready = true;
                    if !compositor_config_applied {
                        compositor_config_applied = true;
                        backend::notify(
                            "compositor.apply",
                            serde_json::json!({ "layout": snap.compositor_layout }),
                        );
                    }
                    if prev_compositor_layout != snap.compositor_layout {
                        prev_compositor_layout = snap.compositor_layout.clone();
                        backend::notify(
                            "compositor.keybinds.apply",
                            serde_json::json!({ "layout": snap.compositor_layout }),
                        );
                    }
                }
                // monitor closes the active module (decided in
                // `GlobalStates::on_focused_monitor_changed`).
                gs.on_focused_monitor_changed(focused_screen.as_deref().unwrap_or_default())
            };
            if should_close_active || ws_changed {
                if let Some(m) = morph_snap.upgrade() {
                    m.close();
                }
                if let Some(p) = presets_snap.upgrade()
                    && p.window.is_visible()
                {
                    p.close();
                }
                // Tanda 3 (@27@, user request): a workspace/monitor switch (and
                // deskswap, which shifts focus) dismisses every open bar
                // dropdown — layout/controls/battery/clock/tray — not just the
                // tray overflow, matching the dashboard behaviour.
                for b in bar_snap.iter() {
                    b.close_all_popups();
                }
            }
            for b in bar_snap.iter() {
                b.update_workspaces_from_compositor(&snap.compositor, compositor_is_niri);
                b.update_integrated_dock(&snap.dock_clients, snap.active_window_address.as_deref());
                b.update_compositor_layout(&snap.compositor_layout);
                let is_fs = if b.connector.is_empty() {
                    snap.fullscreen
                } else {
                    snap.fullscreen_monitors.contains(&b.connector)
                };
                b.set_fullscreen(is_fs);
            }
            for (idx, n) in notch_snap.iter().enumerate() {
                let conn = notch_conn_snap.get(idx).map(String::as_str).unwrap_or("");
                let mon_focused = if conn.is_empty() {
                    true
                } else {
                    snap.compositor.is_monitor_focused(conn)
                };
                n.set_monitor_focused(mon_focused);
                let per_mon_title = if conn.is_empty() {
                    snap.active_title.clone()
                } else {
                    snap.compositor.active_window_title_for_monitor(
                        conn,
                        snap.active_window_address.as_deref(),
                    )
                };
                n.set_active_title(&per_mon_title);
                let has_win = if conn.is_empty() {
                    !snap.compositor.window_list.is_empty()
                } else {
                    snap.compositor.monitor_has_windows(conn)
                };
                let is_fs = if conn.is_empty() {
                    snap.fullscreen
                } else {
                    snap.fullscreen_monitors.contains(conn)
                };
                if let Some(slot) = monitor_ws_snap.borrow_mut().get_mut(idx) {
                    *slot = (has_win, is_fs);
                }
            }
            // No dynamic layer/opacity/visibility mutations on persistent chrome
            // here: with the chrome on `Layer::Top`, Hyprland draws real
            // fullscreen (mode 2) windows above it and ignores their exclusive
            // zone only then; maximize (mode 1) and tiled windows keep the
            // chrome and the reservation zones intact.
            for c in corners_snap.iter() {
                let is_fs = match c.connector.as_deref() {
                    Some(conn) => snap.fullscreen_monitors.contains(conn),
                    None => snap.fullscreen,
                };
                c.set_fullscreen(is_fs);
            }
            if !*sni_snap.borrow() {
                let fallback_tray = tray::build_entries(&[], &snap.running_classes);
                for b in bar_snap.iter() {
                    b.update_tray_items(&fallback_tray);
                }
            }
        }
    }));

    // 3. Hyprland event listener stream (real-time workspace sync trigger)
    if let Some(ref ipc_conn) = *ipc.borrow() {
        let event_client = ipc_conn.clone();
        let tx_trig = tx_ws_trigger.clone();
        thread::spawn(move || {
            let _ = event_client.listen_events(move |line| {
                if hypr_ipc::is_compositor_sync_event(line) {
                    let _ = tx_trig.send(());
                }
            });
        });
    }

    // 4. Shell IPC Server for keybindings & CLI triggers
    let (tx_ipc, rx_ipc) = channel::<String>();
    let tx_ipc_ui = tx_ipc.clone();
    // Event-driven IPC pump (replaces the old 16ms timeout poll): every
    // feeder (socket/compat-pipe server threads, daemon `ui` subscription)
    // wakes the GLib main loop through a self-pipe after queueing a command,
    // so the main loop sleeps (0% CPU) while idle. The pump body is armed
    // further below, once all the surfaces and subscription guards it drives
    // exist; the delegate slot lets the feeders be created first.
    let ipc_pump_slot: crate::shell::event_pipe::PumpSlot = Rc::new(RefCell::new(None));
    let slot_ipc_watch = Rc::clone(&ipc_pump_slot);
    let ipc_pipe = Arc::new(crate::shell::event_pipe::EventPipe::new(move || {
        if let Some(f) = slot_ipc_watch.borrow_mut().as_mut() {
            f();
        }
    }));
    let pipe_server = Arc::clone(&ipc_pipe);
    ipc_server::start_ipc_server(move |cmd| {
        let _ = tx_ipc.send(cmd);
        pipe_server.notify();
    });

    // "ui" service so `wiredos run X` / `wiredos toggle X` (external CLI →
    // daemon `ui.run`/`ui.toggle` → `ui.command`/`ui.toggle` broadcast) reach
    // the same dispatcher as the local socket/pipe. Without this the CLI path
    let app_vault = app.clone();
    let _vault_sub_guard =
        backend::add_subscription(vec!["vault.prompt".to_string()], move |svc, data| {
            if svc != "vault.prompt" {
                return;
            }
            let req_id = data.get("request_id").and_then(|v| v.as_u64()).unwrap_or(0);
            if req_id == 0 {
                return;
            }
            let exe = data
                .get("exe_path")
                .and_then(|v| v.as_str())
                .filter(|s| !s.is_empty())
                .or_else(|| data.get("app_id").and_then(|v| v.as_str()))
                .or_else(|| data.get("stable_id").and_then(|v| v.as_str()))
                .unwrap_or("Unknown application")
                .to_string();
            let app_name = std::path::Path::new(&exe)
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or(&exe)
                .to_string();
            let collection = data
                .get("collection")
                .and_then(|v| v.as_str())
                .unwrap_or("Passwords")
                .to_string();
            let item = data
                .get("item")
                .and_then(|v| v.as_str())
                .unwrap_or("*")
                .to_string();

            use gtk4_layer_shell::LayerShell;
            let win = gtk4::ApplicationWindow::new(&app_vault);
            win.init_layer_shell();
            win.set_layer(gtk4_layer_shell::Layer::Overlay);
            win.set_namespace(Some("wiredos-vault-prompt"));
            win.set_keyboard_mode(gtk4_layer_shell::KeyboardMode::Exclusive);
            win.set_resizable(false);
            win.set_default_size(420, -1);

            let card = Rc::new(components::StyledRect::new("bg"));
            card.set_radius(theme::styling_radius(8));
            let vbox = gtk4::Box::new(gtk4::Orientation::Vertical, 12);
            vbox.set_margin_start(18);
            vbox.set_margin_end(18);
            vbox.set_margin_top(16);
            vbox.set_margin_bottom(16);

            let title = gtk4::Label::new(Some(&format!("Secret Access Request — {app_name}")));
            title.set_xalign(0.0);
            title.add_css_class("dash-card-title");
            let body = gtk4::Label::new(Some(&format!(
                "Application: {exe}\nCollection: {collection}\nItem: {item}"
            )));
            body.set_xalign(0.0);
            body.set_wrap(true);
            body.add_css_class("dash-card-sub");

            let btn_row = gtk4::Box::new(gtk4::Orientation::Horizontal, 8);
            btn_row.set_halign(gtk4::Align::End);
            for (label, decision) in [
                ("Deny", "deny"),
                ("Allow once", "allow_once"),
                ("Allow and remember", "allow_and_remember"),
                ("Allow all and remember", "allow_all_and_remember"),
            ] {
                let b = gtk4::Button::with_label(label);
                b.add_css_class("dash-nav-btn");
                let w_weak = win.downgrade();
                b.connect_clicked(move |_| {
                    backend::async_call(
                        "vault.prompt.resolve",
                        serde_json::json!({ "request_id": req_id, "decision": decision }),
                        |_| {},
                    );
                    if let Some(w) = w_weak.upgrade() {
                        w.close();
                    }
                });
                btn_row.append(&b);
            }

            vbox.append(&title);
            vbox.append(&body);
            vbox.append(&btn_row);
            card.set_child(&vbox);
            win.set_child(Some(&card.overlay));
            win.present();
        });

    let pipe_ui = Arc::clone(&ipc_pipe);
    let _ui_sub_guard = backend::add_subscription(vec!["ui".to_string()], move |svc, data| {
        let Some(cmd) = data.as_str() else {
            return;
        };
        if svc == "ui.command" {
            let _ = tx_ipc_ui.send(cmd.to_string());
            pipe_ui.notify();
        } else if svc == "ui.toggle" {
            let _ = tx_ipc_ui.send(format!("toggle {cmd}"));
            pipe_ui.notify();
        }
    });

    let app_ipc = app.clone();
    let launcher_ipc = Rc::clone(&launcher);
    let bars_ipc = bars.clone();
    let gs_ipc = Rc::clone(&global_states);
    let _bar_pin_guard = bar_pin_cb;
    let desktops_ipc = desktops.clone();
    let docks_ipc = docks.clone();
    let osd_ipc = Rc::clone(&osd);
    let lockscreens_ipc = lockscreens.clone();
    let dashboard_ipc = Rc::clone(&dashboard);
    let sync_sleep_cmds = || {
        let idle_cfg = config::WiredConfig::load_idle_config();
        backend::notify(
            "sleep.setCommands",
            serde_json::json!({
                "before": idle_cfg.general.before_sleep_cmd,
                "after": idle_cfg.general.after_sleep_cmd,
                "lock": idle_cfg.general.lock_cmd,
            }),
        );
    };
    sync_sleep_cmds();
    let state_bars_weak: Vec<_> = bars.iter().map(Rc::downgrade).collect();
    backend::state_schedule_initial_load(move || {
        for weak in &state_bars_weak {
            if let Some(bar) = weak.upgrade() {
                bar.refresh_systray_hidden();
            }
        }
    });
    let sleep_lock_weaks: Vec<_> = lockscreens.iter().map(Rc::downgrade).collect();
    let presets_sub_weak = Rc::downgrade(&presets);
    let walls_sub_weak = Rc::downgrade(&wallpapers);
    let sleep_sub_guard = backend::add_subscription(
        vec![
            "sleep".to_string(),
            "preset".to_string(),
            "wallpaper".to_string(),
        ],
        move |svc, data| {
            if svc == "preset.load" {
                if let Some(name) = presets::parse_preset_load_name(&data)
                    && let Some(surface) = presets_sub_weak.upgrade()
                {
                    surface.load_preset(&name);
                }
                return;
            }
            if svc == "wallpaper.set" {
                if let Ok(payload) =
                    serde_json::from_value::<surfaces::wallpaper::WallpaperCommandPayload>(data)
                {
                    let Some(walls_rc) = walls_sub_weak.upgrade() else {
                        return;
                    };
                    let live_walls: Vec<_> = walls_rc.borrow().iter().cloned().collect();
                    let connected: Vec<String> = live_walls
                        .iter()
                        .filter_map(|w| w.monitor_name().map(str::to_owned))
                        .collect();
                    if surfaces::wallpaper::apply_wallpaper_command(&payload, &connected).is_ok() {
                        for w in &live_walls {
                            w.reload_wallpaper();
                        }
                        if !surfaces::wallpaper::persisted_wallpaper_needs_gl() {
                            spawn_or_reload_wl_shm_wallpaper();
                        }
                        if payload.oled.is_some() {
                            load_css();
                            theme::schedule_colors_generation();
                        }
                        // anterior; devolver esas páginas al kernel (one-shot).
                        crate::shell::memory::trim_heap_soon(std::time::Duration::from_millis(500));
                    }
                }
                return;
            }
            if svc != "sleep" {
                return;
            }
            let ev = data
                .get("event")
                .and_then(serde_json::Value::as_str)
                .unwrap_or("");
            match ev {
                "SUSPEND" => services::suspend_prepare(),
                "WAKE" => services::suspend_wake(),
                _ => {}
            }
            if (ev == "SUSPEND" || ev == "LOCK")
                && config::WiredConfig::load_idle_config()
                    .general
                    .uses_internal_sleep_lock()
            {
                for weak in &sleep_lock_weaks {
                    if let Some(ls) = weak.upgrade() {
                        ls.lock();
                    }
                }
                // also raises the lockscreen → lock the vault once.
                surfaces::lockscreen::vault_lock();
            }
        },
    );
    let notch_ipc = Rc::clone(&notch);
    let notches_ipc = notches.clone();
    let notifications_ipc = Rc::clone(&notifications);
    let presets_ipc = Rc::clone(&presets);
    let corners_ipc = corners.clone();
    let reservations_ipc = reservations.clone();
    let rx_ipc_rc = Rc::new(RefCell::new(rx_ipc));
    updates::start_update_service();
    let weather_bars_weak: Vec<_> = bars.iter().map(Rc::downgrade).collect();
    let weather_cb: Rc<dyn Fn(&weather::WeatherServiceState)> = Rc::new(move |ws| {
        let blend = ws.effective_time_blend();
        let view = surfaces::bar::ClockWeatherView {
            data_available: ws.data_available,
            symbol: ws.effective_weather_symbol().to_owned(),
            forecast: ws
                .forecast
                .iter()
                .map(|day| surfaces::bar::WeatherForecastDay {
                    day_name: day.day_name.clone(),
                    emoji: day.emoji.clone(),
                    max_temp: day.max_temp,
                    min_temp: day.min_temp,
                })
                .collect(),
            debug_mode: ws.debug_mode,
            debug_hour: ws.debug_hour,
            debug_code: ws.debug_weather_code,
            current_temp: ws.current_temp,
            unit: crate::shell::config::WiredConfig::qml_module_string("weather", "unit", "C"),
            blend_day: blend.day,
            blend_evening: blend.evening,
            blend_night: blend.night,
            weather_effect: ws.effective_weather_effect().to_owned(),
            weather_intensity: ws.effective_weather_intensity(),
            is_day: ws.effective_is_day(),
            sun_progress: ws.effective_sun_progress(),
            description: ws.effective_weather_description().to_owned(),
        };
        for weak in &weather_bars_weak {
            if let Some(bar) = weak.upgrade() {
                bar.update_weather_view(&view);
            }
        }
    });
    services::start_weather_service(&weather_cb);
    let colors_bars_w: Vec<_> = bars.iter().map(Rc::downgrade).collect();
    let colors_docks_w: Vec<_> = docks.iter().map(Rc::downgrade).collect();
    let colors_notches_w: Vec<_> = notches.iter().map(Rc::downgrade).collect();
    let colors_corners_w: Vec<_> = corners.iter().map(Rc::downgrade).collect();
    let colors_morph_w = Rc::downgrade(&morph);
    let colors_dashboard_w = Rc::downgrade(&dashboard);
    let colors_overview_w = Rc::downgrade(&overview);
    let colors_launcher_w = Rc::downgrade(&launcher);
    let colors_presets_w = Rc::downgrade(&presets);
    let colors_locks_w: Vec<_> = lockscreens.iter().map(Rc::downgrade).collect();
    let colors_cb: Rc<dyn Fn()> = Rc::new(move || {
        theme::bump_theme_epoch();
        load_css();
        let frame_options = load_frame_options();
        for c in &colors_corners_w {
            if let Some(c) = c.upgrade() {
                c.update_options(frame_options);
            }
        }
        // Recursively invalidate every Cairo DrawingArea across all surfaces
        // so zero widgets retain stale paint from the previous preset/theme
        // (e.g. Dashboard QuickControls/Calendar/Brightness/Volume/Mic).
        fn queue_draw_tree(w: &gtk4::Widget) {
            w.queue_draw();
            let mut child = w.first_child();
            while let Some(c) = child {
                queue_draw_tree(&c);
                child = c.next_sibling();
            }
        }
        for b in &colors_bars_w {
            if let Some(b) = b.upgrade() {
                b.refresh_bg();
                queue_draw_tree(b.window.upcast_ref());
            }
        }
        for d in &colors_docks_w {
            if let Some(d) = d.upgrade() {
                d.refresh();
                d.queue_draw_all();
            }
        }
        for n in &colors_notches_w {
            if let Some(n) = n.upgrade() {
                n.refresh();
                queue_draw_tree(n.window.upcast_ref());
            }
        }
        if let Some(m) = colors_morph_w.upgrade() {
            m.refresh_config();
            m.queue_draw_all();
        }
        // Superficies con CSS propio (dashboard/overview/settings/lockscreen):
        // regenerar con la paleta actual e invalidar todos sus DrawingAreas.
        surfaces::dashboard::refresh_dashboard_css();
        surfaces::overview::refresh_ov_css();
        surfaces::settings_window::refresh_settings_css();
        surfaces::lockscreen::refresh_lock_css();
        if let Some(dash) = colors_dashboard_w.upgrade() {
            queue_draw_tree(dash.window.upcast_ref());
        }
        if let Some(ov) = colors_overview_w.upgrade() {
            queue_draw_tree(ov.window.upcast_ref());
        }
        if let Some(la) = colors_launcher_w.upgrade() {
            queue_draw_tree(la.window.upcast_ref());
        }
        if let Some(p) = colors_presets_w.upgrade() {
            p.refresh_theme();
            queue_draw_tree(p.window.upcast_ref());
        }
        for ls in &colors_locks_w {
            if let Some(ls) = ls.upgrade() {
                ls.refresh_theme();
            }
        }
        crate::shell::memory::trim_heap_soon(Duration::from_millis(400));
    });
    theme::start_colors_watcher(&colors_cb);

    let popup_windows = [("presets", Rc::clone(&presets))];
    let pomodoro_ipc = Rc::clone(&pomodoro);
    // Mutual exclusion: opening one popup closes every other one (QS notch behaviour)
    let morph_close = Rc::clone(&morph);
    // Tanda 3 (@27@, user request): opening a module (e.g. the launchpad) also
    // dismisses every open bar dropdown, so no menu is left stranded on screen.
    let bars_close_weak: Vec<_> = bars.iter().map(Rc::downgrade).collect();
    let close_others = move |keep: &str| {
        if !matches!(
            keep,
            "launcher" | "dashboard" | "tools" | "powermenu" | "notes" | "overview"
        ) {
            morph_close.close();
        }
        for (name, p) in popup_windows.iter() {
            if *name != keep && p.window.is_visible() {
                p.close();
            }
        }
        for weak in &bars_close_weak {
            if let Some(bar) = weak.upgrade() {
                bar.close_all_popups();
            }
        }
    };

    // Arm the event-driven IPC pump (self-pipe created next to the IPC
    // channel): each socket/CLI/daemon-UI command wakes the main loop exactly
    // once instead of polling every 16ms.
    *ipc_pump_slot.borrow_mut() = Some(Box::new(move || {
        let _keep_sleep_sub = &sleep_sub_guard;
        let _keep_ui_sub = &_ui_sub_guard;
        let _keep_vault_sub = &_vault_sub_guard;
        let _keep_weather_cb = &weather_cb;
        let _keep_colors_cb = &colors_cb;
        let rx = rx_ipc_rc.borrow();
        while let Ok(cmd) = rx.try_recv() {
            println!("[WiredOS] Received IPC command: {}", cmd);
            // While locked, ignore shell-surface toggles (the original
            // `WlSessionLockSurface` relied on the compositor session lock).
            if lockscreens_ipc.iter().any(|ls| ls.window.is_visible())
                && crate::shell::ipc_server::surface_toggle_blocked_while_locked(&cmd)
            {
                println!("[WiredOS] Ignored '{}' (lockscreen visible)", cmd);
                continue;
            }
            match cmd.as_str() {
                "launcher" | "toggle launcher" | "ui.toggle launcher" => {
                    // `GlobalShortcuts.toggleLauncher` (:149-161): close only
                    // when already on the apps tab with an empty query;
                    // otherwise reset to the apps tab (prepare() clears the
                    // query, selection -1 and tab 0) and stay open.
                    let active = morph_ipc.active_module().as_deref() == Some("launcher");
                    if active && launcher_ipc.is_on_empty_apps_tab() {
                        close_others("");
                        morph_ipc.close();
                    } else if active {
                        let launcher = Rc::clone(&launcher_ipc);
                        glib::idle_add_local_once(move || launcher.prepare());
                    } else {
                        close_others("launcher");
                        morph_ipc.open("launcher");
                    }
                }
                // semantics from the "launcher" case above: when the launcher
                // is open it closes unconditionally (no apps-tab precondition);
                // when closed it opens. Both paths call
                // `GlobalStates.clearLauncherState()` first (query + selection,
                // tab untouched — `clear_launcher_state`, NOT `prepare()`),
                // then `Visibilities.setActiveModule("")` / `("launcher")`.
                "launcher button"
                | "toggle launcher button"
                | "ui.run launcher button"
                | "ui.toggle launcher button" => {
                    let active = morph_ipc.active_module().as_deref() == Some("launcher");
                    let launcher = Rc::clone(&launcher_ipc);
                    if active {
                        glib::idle_add_local_once(move || launcher.clear_launcher_state());
                        close_others("");
                        morph_ipc.close();
                    } else {
                        glib::idle_add_local_once(move || launcher.clear_launcher_state());
                        close_others("launcher");
                        morph_ipc.open("launcher");
                    }
                }
                "emoji" | "launcher emoji" | "ui.run emoji" | "run emoji" => {
                    close_others("launcher");
                    if !launcher_ipc.window.is_visible() {
                        morph_ipc.toggle("launcher");
                    }
                    let launcher = Rc::clone(&launcher_ipc);
                    glib::idle_add_local_once(move || launcher.prepare_emoji());
                }
                "tmux" | "launcher tmux" | "ui.run tmux" => {
                    // toggle off only when the tmux tab (3) is already active
                    // (tab 3 has no query, so the prefix clause is always met);
                    // otherwise open/switch to the tmux tab.
                    let active = morph_ipc.active_module().as_deref() == Some("launcher");
                    if active && launcher_ipc.current_tab() == 3 {
                        close_others("");
                        morph_ipc.close();
                    } else {
                        close_others("launcher");
                        if !active {
                            morph_ipc.open("launcher");
                        }
                        let launcher = Rc::clone(&launcher_ipc);
                        glib::idle_add_local_once(move || launcher.prepare_tmux());
                    }
                }
                "overview" | "toggle overview" | "ui.toggle overview" => {
                    close_others("overview");
                    morph_ipc.toggle("overview");
                }
                "powermenu" | "toggle powermenu" | "power" => {
                    close_others("powermenu");
                    morph_ipc.toggle("powermenu");
                }
                "tools" | "toggle tools" | "ui.toggle tools" => {
                    close_others("tools");
                    morph_ipc.toggle("tools");
                }
                "screenrecord"
                | "toggle screenrecord"
                | "ui.run screenrecord"
                | "ui.toggle screenrecord" => {
                    close_others("");
                    surfaces::capture::screenrecord::trigger_shortcut();
                }
                "mirror" | "toggle mirror" | "ui.run mirror" | "ui.toggle mirror" => {
                    surfaces::capture::mirror::toggle();
                }
                // "config" keybinds both call toggleSettings(); the target is
                "config"
                | "toggle config"
                | "ui.run config"
                | "ui.toggle config"
                | "dashboard-controls"
                | "toggle dashboard-controls"
                | "ui.run dashboard-controls"
                | "ui.toggle dashboard-controls" => {
                    surfaces::settings_window::toggle();
                }
                "region screenshot" | "region ocr" | "region qr" | "region lens" => {
                    close_others("");
                    let action = match cmd.as_str() {
                        "region screenshot" => {
                            surfaces::capture::region_select::RegionAction::Screenshot
                        }
                        "region ocr" => surfaces::capture::region_select::RegionAction::Ocr,
                        "region qr" => surfaces::capture::region_select::RegionAction::Barcode,
                        _ => surfaces::capture::region_select::RegionAction::Lens,
                    };
                    surfaces::capture::region_select::begin(action);
                }
                "media-play-pause" | "ui.run media-play-pause" => {
                    // (MprisService::play_pause applies the same guard).
                    services::MprisService::play_pause();
                }
                "media-next" | "ui.run media-next" => {
                    services::MprisService::next();
                }
                "media-prev" | "ui.run media-prev" => {
                    services::MprisService::previous();
                }
                "media-seek-backward" | "ui.run media-seek-backward" => {
                    ipc_media_seek(-1);
                }
                "media-seek-forward" | "ui.run media-seek-forward" => {
                    ipc_media_seek(1);
                }
                "brightness-up" | "ui.run brightness-up" => {
                    // (+0.05 per monitor). Rust brightness is global (DDC on
                    // external monitors, audited :133); daemon `brightness.adjust`
                    // applies the delta, broadcasts `brightness.changed` + OSD.
                    backend::async_call(
                        "brightness.adjust",
                        serde_json::json!({ "delta": 0.05 }),
                        |_| {},
                    );
                }
                "brightness-down" | "ui.run brightness-down" => {
                    backend::async_call(
                        "brightness.adjust",
                        serde_json::json!({ "delta": -0.05 }),
                        |_| {},
                    );
                }
                "clipboard" | "toggle clipboard" | "ui.toggle clipboard" => {
                    // close when already on the clipboard tab (1) with the
                    // prefix query or an empty query; otherwise open/switch to
                    // the launcher's clipboard tab (`ClipboardTabView`).
                    let active = morph_ipc.active_module().as_deref() == Some("launcher");
                    if active
                        && launcher_ipc.current_tab() == 1
                        && launcher_ipc.clipboard_search_is_closable()
                    {
                        close_others("");
                        morph_ipc.close();
                    } else {
                        close_others("launcher");
                        if !active {
                            morph_ipc.open("launcher");
                        }
                        let launcher = Rc::clone(&launcher_ipc);
                        glib::idle_add_local_once(move || launcher.prepare_clipboard());
                    }
                }
                "notes" | "toggle notes" | "ui.toggle notes" | "ui.run notes"
                | "launcher notes" => {
                    // close when already on the notes tab with an empty query;
                    // otherwise open/switch to the launcher's notes tab (`NotesTabView`).
                    let active = morph_ipc.active_module().as_deref() == Some("launcher");
                    if active
                        && launcher_ipc.current_tab() == 4
                        && launcher_ipc.notes_search_is_empty()
                    {
                        close_others("");
                        morph_ipc.close();
                    } else {
                        close_others("launcher");
                        if !active {
                            morph_ipc.open("launcher");
                        }
                        let launcher = Rc::clone(&launcher_ipc);
                        glib::idle_add_local_once(move || launcher.prepare_notes());
                    }
                }
                "dashboard"
                | "toggle dashboard"
                | "ui.toggle dashboard"
                | "wallpapers"
                | "dashboard-wallpapers"
                | "ui.run wallpapers"
                | "ui.toggle wallpapers"
                | "dashboard-widgets"
                | "ui.run dashboard-widgets"
                | "dashboard-kanban"
                | "ui.run dashboard-kanban" => {
                    // `GlobalShortcuts.toggleDashboardTab(tabIndex)`
                    // wallpapers/dashboard-wallpapers→1, dashboard-kanban→2.
                    let idx: usize = match cmd.as_str() {
                        "dashboard"
                        | "toggle dashboard"
                        | "ui.toggle dashboard"
                        | "dashboard-widgets"
                        | "ui.run dashboard-widgets" => 0,
                        "dashboard-kanban" | "ui.run dashboard-kanban" => 2,
                        _ => 1,
                    };
                    let active = morph_ipc.active_module().as_deref() == Some("dashboard");
                    let current = gs_ipc.state().borrow().dashboard_current_tab;
                    if idx == 0 {
                        // Widgets tab: closes only when already tab 0 with an
                        // empty launcher query; otherwise land on tab 0 and
                        let query_empty = gs_ipc.state().borrow().launcher_search_text.is_empty();
                        if active && current == 0 && query_empty {
                            close_others("");
                            morph_ipc.close();
                        } else {
                            close_others("dashboard");
                            {
                                let mut s = gs_ipc.state().borrow_mut();
                                s.dashboard_current_tab = 0;
                                s.launcher_search_text = String::new();
                                s.launcher_selected_index = -1;
                            }
                            dashboard_ipc.ipc_switch_tab(0);
                            if !active {
                                morph_ipc.open("dashboard");
                            }
                        }
                    } else if active && current == idx as i32 {
                        close_others("");
                        morph_ipc.close();
                    } else {
                        close_others("dashboard");
                        dashboard_ipc.ipc_switch_tab(idx);
                        if !active {
                            morph_ipc.open("dashboard");
                        }
                    }
                }
                "user cycle" | "ui.user cycle" => {
                    // module: dashboard → overview → launcher → closed.
                    let current = morph_ipc.active_module().unwrap_or_default();
                    let next = crate::shell::ipc_server::user_cycle_next(&current);
                    if next.is_empty() {
                        close_others("");
                    } else {
                        if next == "launcher" {
                            gs_ipc.state().borrow_mut().launcher_current_tab = 0;
                        } else if next == "dashboard" {
                            gs_ipc.state().borrow_mut().dashboard_current_tab = 0;
                        }
                        close_others(next);
                        morph_ipc.toggle(next);
                    }
                }
                "systray overflow" | "toggle systray overflow" | "ui.toggle systray overflow" => {
                    // Tanda 2 QA/UX: mirror the chevron click so the tray
                    // overflow popup can be toggled without pointer input.
                    // Target the bar on the focused monitor (the one the
                    // user is looking at), falling back to the first bar.
                    let focused = HyprIpc::new()
                        .and_then(|ipc| {
                            ipc.focused_monitor().ok().flatten().and_then(|m| {
                                m.get("name")
                                    .and_then(serde_json::Value::as_str)
                                    .map(str::to_owned)
                            })
                        })
                        .or_else(|| {
                            let niri = crate::shared::niri_ipc::NiriIpc::new()?;
                            let raw_o = niri.outputs();
                            let raw_w = niri.workspaces();
                            let norm_o =
                                crate::shared::niri_ipc::NiriIpc::normalize_outputs(&raw_o, &raw_w);
                            norm_o
                                .iter()
                                .find(|m| {
                                    m.get("focused")
                                        .and_then(serde_json::Value::as_bool)
                                        .unwrap_or(false)
                                })
                                .and_then(|m| m.get("name").and_then(serde_json::Value::as_str))
                                .map(str::to_owned)
                        });
                    let bar = focused
                        .as_deref()
                        .and_then(|name| {
                            bars_ipc
                                .iter()
                                .find(|b| b.monitor_connector().as_deref() == Some(name))
                        })
                        .or_else(|| bars_ipc.first());
                    if let Some(bar) = bar {
                        bar.toggle_systray_overflow();
                    }
                }
                "notifications" | "toggle notifications" | "ui.toggle notifications" => {
                    notifications_ipc.toggle();
                }
                "presets" | "toggle presets" | "ui.toggle presets" => {
                    close_others("presets");
                    presets_ipc.toggle();
                    let next_mod = if presets_ipc.window.is_visible() {
                        "presets"
                    } else {
                        ""
                    };
                    gs_ipc
                        .state()
                        .borrow_mut()
                        .set_active_module(next_mod, None, None, &[], None);
                }
                "notifications clear" => {
                    notifications_ipc.clear_all();
                }
                "corners on" | "corners off" => {
                    let enabled = cmd == "corners on";
                    let mut opts = load_frame_options();
                    opts.show_corners = enabled;
                    let show_surface = opts.should_be_visible();
                    for surface in corners_ipc.iter() {
                        surface.set_corners_enabled(enabled);
                        surface.window.set_visible(show_surface);
                    }
                    let _ = config::WiredConfig::set_qml_theme_value(
                        "enableCorners",
                        serde_json::Value::Bool(enabled),
                    );
                }
                "bar" | "toggle bar" | "ui.toggle bar" | "pin bar" | "ui.pin bar" => {
                    let _ = &_bar_pin_guard;
                    gs_ipc.emit_bar_pin_toggled();
                }
                "dock" | "toggle dock" | "ui.toggle dock" => {
                    for dock in docks_ipc.iter() {
                        dock.toggle();
                    }
                    sync_monitor_reservations(&bars_ipc, &docks_ipc, &reservations_ipc);
                }
                "notch-media" | "toggle notch-media" | "ui.toggle notch-media" => {
                    notch_ipc.toggle_media_drawer();
                }
                "lock" | "lockscreen" | "toggle lockscreen" | "ui.toggle lockscreen" => {
                    if lockscreens_ipc.iter().all(|ls| !ls.window.is_visible()) {
                        for ls in lockscreens_ipc.iter() {
                            ls.lock();
                        }
                        // → optional user vault lock hook. Fired once for the whole
                        // (multi-monitor) lock session.
                        surfaces::lockscreen::vault_lock();
                    }
                }
                "reload" => {
                    animation::refresh_settings();
                    theme::bump_theme_epoch();
                    surfaces::wallpaper::notify_wallpaper_changed();
                    load_css();
                    surfaces::dashboard::refresh_dashboard_css();
                    surfaces::overview::refresh_ov_css();
                    surfaces::settings_window::refresh_settings_css();
                    surfaces::lockscreen::refresh_lock_css();
                    for ls in lockscreens_ipc.iter() {
                        ls.refresh_theme();
                    }
                    theme::schedule_colors_generation();
                    backend::notify("compositor.apply", serde_json::json!({}));
                    backend::notify("compositor.keybinds.apply", serde_json::json!({}));
                    sync_sleep_cmds();
                    let options = load_frame_options();
                    for frame in corners_ipc.iter() {
                        frame.update_options(options);
                    }
                    for b in bars_ipc.iter() {
                        b.refresh_bg();
                    }
                    for dock in docks_ipc.iter() {
                        dock.refresh();
                    }
                    for desktop in desktops_ipc.iter() {
                        desktop.refresh();
                    }
                    for n in notches_ipc.iter() {
                        n.refresh();
                    }
                    sync_monitor_reservations(&bars_ipc, &docks_ipc, &reservations_ipc);
                    morph_ipc.refresh_config();
                }
                "reload-wallpaper" => {
                    for w in wallpapers.borrow().iter() {
                        w.reload_wallpaper();
                    }
                    if !surfaces::wallpaper::persisted_wallpaper_needs_gl() {
                        spawn_or_reload_wl_shm_wallpaper();
                    }
                    surfaces::wallpaper::notify_wallpaper_changed();
                    for n in notches_ipc.iter() {
                        n.refresh();
                    }
                    // páginas liberadas al kernel (one-shot).
                    crate::shell::memory::trim_heap_soon(std::time::Duration::from_millis(500));
                }
                "quit" => {
                    app_ipc.quit();
                }
                "pomodoro check" => {
                    pomodoro_ipc.ipc_check();
                }
                "pomodoro stop" => {
                    pomodoro_ipc.ipc_stop();
                }
                "suspend prepare" | "ui.run suspend prepare" => {
                    services::suspend_prepare();
                }
                "suspend wake" | "ui.run suspend wake" => {
                    services::suspend_wake();
                }
                c if c.starts_with("osd volume")
                    || c.starts_with("osd mic")
                    || c.starts_with("osd brightness") =>
                {
                    let parts: Vec<&str> = c.split_whitespace().collect();
                    let (indicator, muted) = if c.starts_with("osd mic") {
                        let m = parts
                            .get(3)
                            .is_some_and(|v| matches!(*v, "muted" | "mute" | "true" | "1"));
                        (surfaces::overlays::osd::OsdIndicator::Mic, m)
                    } else if c.starts_with("osd brightness") {
                        (surfaces::overlays::osd::OsdIndicator::Brightness, false)
                    } else {
                        let m = parts
                            .get(3)
                            .is_some_and(|v| matches!(*v, "muted" | "mute" | "true" | "1"));
                        (surfaces::overlays::osd::OsdIndicator::Volume, m)
                    };
                    let pct = parts
                        .get(2)
                        .and_then(|v| v.parse::<u8>().ok())
                        .unwrap_or(50);
                    let focused_notch = notches_ipc
                        .iter()
                        .find(|n| n.is_monitor_focused())
                        .or_else(|| notches_ipc.first());
                    let shown_in_notch =
                        focused_notch.is_some_and(|n| n.show_osd(indicator, pct, muted));
                    if shown_in_notch {
                        osd_ipc.hide();
                    } else {
                        osd_ipc.show(indicator, pct, muted);
                    }
                }
                other => {
                    println!("[WiredOS] Unhandled command: {}", other);
                }
            }
        }
    }));

    crate::shell::memory::trim_heap_soon(Duration::from_millis(1200));
    println!("[WiredOS] Shell surfaces successfully initialized and rendered.");
}
