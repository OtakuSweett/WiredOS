//! Generators externos de temas + watcher de `colors.json`.
//! un timer coalescido de 100ms que ejecuta los generators nativos y avisa
//! al callback débil de reload del shell.

use std::fs;

use super::palette::{ThemePalette, colors_cache_path};

pub fn run_color_generators(palette: &ThemePalette) {
    super::theme_generators::run_all(palette);
}

thread_local! {
    static COLORS_WATCHER_MONITORS: std::cell::RefCell<Vec<gtk4::gio::FileMonitor>> =
        const { std::cell::RefCell::new(Vec::new()) };
    static COLORS_GEN_TIMER: std::cell::RefCell<Option<gtk4::glib::SourceId>> =
        const { std::cell::RefCell::new(None) };
    static COLORS_RELOAD_HOOK: std::cell::RefCell<Option<std::rc::Weak<dyn Fn()>>> =
        const { std::cell::RefCell::new(None) };
}

/// native generators and notifying the shell's weak reload callback.
pub fn schedule_colors_generation() {
    COLORS_GEN_TIMER.with(|slot| {
        if let Some(prev) = slot.borrow_mut().take() {
            crate::shell::animation::safe_remove_source(prev);
        }
        let id = gtk4::glib::timeout_add_local_once(std::time::Duration::from_millis(100), || {
            COLORS_GEN_TIMER.with(|s| {
                let _ = s.borrow_mut().take();
            });
            let palette = ThemePalette::load();
            run_color_generators(&palette);
            let cb = COLORS_RELOAD_HOOK.with(|h| h.borrow().as_ref().and_then(|w| w.upgrade()));
            if let Some(f) = cb {
                f();
            }
        });
        *slot.borrow_mut() = Some(id);
    });
}

/// `gio::FileMonitor` and invokes a weak reload callback after the 100ms debounce.
pub fn start_colors_watcher(on_reload: &std::rc::Rc<dyn Fn()>) {
    use gtk4::gio;
    use gtk4::gio::prelude::{FileExt, FileMonitorExt};

    COLORS_RELOAD_HOOK.with(|h| {
        *h.borrow_mut() = Some(std::rc::Rc::downgrade(on_reload));
    });

    let mut targets = vec![colors_cache_path()];
    if let Some(cfg_dir) = crate::shell::config::WiredConfig::qml_config_dir() {
        // Every JSON under config/ is a theme surface (theme/bar/notch/dock/
        // desktop/overview/...). Preset application and the theme editor write
        // several of them at once; watching only `theme.json` left notch/bar/
        // dock changes unapplied until the shell restarted. The directory
        // monitor itself catches entries added/removed/renamed under it.
        if let Ok(entries) = fs::read_dir(&cfg_dir) {
            for ent in entries.flatten() {
                let path = ent.path();
                if path.extension().is_some_and(|e| e == "json") {
                    targets.push(path);
                }
            }
        }
        targets.push(cfg_dir);
    }

    COLORS_WATCHER_MONITORS.with(|store| {
        let mut monitors = store.borrow_mut();
        monitors.clear();
        for path in targets {
            if let Some(parent) = path.parent() {
                let _ = fs::create_dir_all(parent);
            }
            let file = gio::File::for_path(&path);
            if let Ok(mon) = file.monitor_file(gio::FileMonitorFlags::NONE, gio::Cancellable::NONE)
            {
                mon.connect_changed(|_, _, _, event| {
                    if matches!(
                        event,
                        gio::FileMonitorEvent::Changed
                            | gio::FileMonitorEvent::Created
                            | gio::FileMonitorEvent::MovedIn
                            | gio::FileMonitorEvent::ChangesDoneHint
                    ) {
                        schedule_colors_generation();
                    }
                });
                monitors.push(mon);
            }
        }
    });
}
