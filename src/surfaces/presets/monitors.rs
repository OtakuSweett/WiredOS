//! Monitores de archivo — `attach_dir_monitor` + `sync_file_monitors` (recarga en vivo de presets).

use super::*;

impl PresetsSurface {
    pub(super) fn attach_dir_monitor(
        monitors: &mut Vec<gtk4::gio::FileMonitor>,
        dir: &std::path::Path,
        inner: &Rc<RefCell<PresetsInner>>,
    ) {
        let gfile = gtk4::gio::File::for_path(dir);
        let Ok(mon) = gfile.monitor_directory(
            gtk4::gio::FileMonitorFlags::NONE,
            gtk4::gio::Cancellable::NONE,
        ) else {
            return;
        };
        let weak = Rc::downgrade(inner);
        mon.connect_changed(move |_, _, _, event| {
            if !matches!(
                event,
                gtk4::gio::FileMonitorEvent::Created
                    | gtk4::gio::FileMonitorEvent::Deleted
                    | gtk4::gio::FileMonitorEvent::Changed
                    | gtk4::gio::FileMonitorEvent::Renamed
                    | gtk4::gio::FileMonitorEvent::MovedIn
                    | gtk4::gio::FileMonitorEvent::MovedOut
            ) {
                return;
            }
            let Some(inner) = weak.upgrade() else {
                return;
            };
            {
                let mut s = inner.borrow_mut();
                if s.watcher_rescan_queued {
                    return;
                }
                s.watcher_rescan_queued = true;
            }
            let weak_idle = Rc::downgrade(&inner);
            glib::idle_add_local_once(move || {
                let Some(inner) = weak_idle.upgrade() else {
                    return;
                };
                inner.borrow_mut().watcher_rescan_queued = false;
                Self::rebuild_list(&inner);
                Self::sync_file_monitors(&inner);
            });
        });
        monitors.push(mon);
    }

    pub(super) fn sync_file_monitors(inner: &Rc<RefCell<PresetsInner>>) {
        let (root_dir, child_dirs) = {
            let s = inner.borrow();
            let root = s.service.presets_dir().to_path_buf();
            let children: Vec<_> = s.service.list().into_iter().map(|p| p.path).collect();
            (root, children)
        };
        let mut new_monitors = Vec::with_capacity(1 + child_dirs.len());
        Self::attach_dir_monitor(&mut new_monitors, &root_dir, inner);
        for child in child_dirs {
            Self::attach_dir_monitor(&mut new_monitors, &child, inner);
        }
        inner.borrow_mut().file_monitors = new_monitors;
    }
}
