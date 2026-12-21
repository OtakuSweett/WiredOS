//! `wiredos-greeter`: thin entrypoint reusing `LockScreenSurface` 1:1 via
//! `LockBackend::Greeter` (zero duplicated UI/CSS/drawing code).

#![allow(dead_code, unused_imports)]

mod components;
mod services;
mod shared;
mod shell;
mod surfaces;
mod theme;

pub(crate) fn load_css() {}

use crate::surfaces::lockscreen::{GreeterTransport, LockBackend, LockScreenSurface};
use gtk4::gdk;
use gtk4::prelude::*;
use std::cell::RefCell;
use std::os::fd::RawFd;
use std::rc::Rc;

struct GreeterArgs {
    dm_fd: Option<RawFd>,
    default_user: String,
    preview: bool,
}

fn parse_args() -> GreeterArgs {
    let mut dm_fd = std::env::var("WIREDOS_DM_FD")
        .ok()
        .and_then(|s| s.parse::<RawFd>().ok());
    let mut default_user = std::env::var("WIREDOS_DEFAULT_USER")
        .ok()
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| detect_default_user().unwrap_or_default());
    let mut preview = false;

    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--dm-fd" => {
                if let Some(v) = args.next() {
                    dm_fd = v.parse::<RawFd>().ok();
                }
            }
            "--default-user" => {
                if let Some(v) = args.next()
                    && !v.is_empty()
                {
                    default_user = v;
                }
            }
            "--preview" => {
                preview = true;
            }
            _ => {}
        }
    }

    GreeterArgs {
        dm_fd,
        default_user,
        preview,
    }
}

fn detect_default_user() -> Option<String> {
    let mut uid_min: u32 = 1000;
    let mut uid_max: u32 = 60000;
    if let Ok(defs) = std::fs::read_to_string("/etc/login.defs") {
        for raw in defs.lines() {
            let line = raw.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let mut parts = line.split_whitespace();
            let Some(key) = parts.next() else { continue };
            let Some(val) = parts.next() else { continue };
            if key == "UID_MIN"
                && let Ok(n) = val.parse::<u32>()
            {
                uid_min = n;
            } else if key == "UID_MAX"
                && let Ok(n) = val.parse::<u32>()
            {
                uid_max = n;
            }
        }
        if uid_min > uid_max {
            uid_min = 1000;
            uid_max = 60000;
        }
    }

    let contents = std::fs::read_to_string("/etc/passwd").ok()?;
    let mut users: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
    for line in contents.lines() {
        let mut parts = line.split(':');
        let Some(name) = parts.next() else { continue };
        let Some(_pw) = parts.next() else { continue };
        let Some(uid_str) = parts.next() else {
            continue;
        };
        let Ok(uid) = uid_str.parse::<u32>() else {
            continue;
        };
        let Some(_gid) = parts.next() else { continue };
        let Some(_gecos) = parts.next() else { continue };
        let Some(_home) = parts.next() else { continue };
        let Some(shell) = parts.next() else { continue };
        let shell = shell.trim();
        let blocked = ["/nologin", "/false", "/sync", "/halt", "/shutdown"]
            .iter()
            .any(|s| shell.ends_with(s));
        if uid >= uid_min && uid <= uid_max && name != "nobody" && !shell.is_empty() && !blocked {
            users.insert(name.to_string());
        }
    }

    if let Ok(last) = std::fs::read_to_string("/var/lib/wiredos-dm/last-user") {
        let trimmed = last.trim();
        if users.contains(trimmed) {
            return Some(trimmed.to_string());
        }
    }

    if users.len() == 1 {
        return users.into_iter().next();
    }
    None
}

fn launch_greeter(app: &gtk4::Application, args: GreeterArgs) {
    let transport = GreeterTransport::from_raw_fd(if args.preview { None } else { args.dm_fd });
    let app_quit = app.clone();
    let on_unlock: Rc<dyn Fn()> = Rc::new(move || {
        app_quit.quit();
    });

    let backend = LockBackend::Greeter {
        transport,
        default_user: args.default_user,
        preview: args.preview,
    };

    let mut surfaces: Vec<LockScreenSurface> = Vec::new();
    if let Some(display) = gdk::Display::default() {
        let monitors = display.monitors();
        for i in 0..monitors.n_items() {
            let mon = monitors
                .item(i)
                .and_then(|o| o.downcast::<gdk::Monitor>().ok());
            let surface = LockScreenSurface::new_for_monitor_with_backend(
                app,
                mon.as_ref(),
                Some(Rc::clone(&on_unlock)),
                backend.clone(),
            );
            surface.lock();
            surfaces.push(surface);
        }
    }
    if surfaces.is_empty() {
        let surface = LockScreenSurface::new_for_monitor_with_backend(
            app,
            None,
            Some(Rc::clone(&on_unlock)),
            backend,
        );
        surface.lock();
        surfaces.push(surface);
    }

    // Keep surfaces alive for the lifetime of the GTK main loop.
    std::mem::forget(surfaces);
}

fn main() {
    if std::env::var_os("GSK_RENDERER").is_none() {
        // SAFETY: single-threaded at process start before GTK initializes.
        unsafe {
            std::env::set_var("GSK_RENDERER", "cairo");
            std::env::set_var("MALLOC_ARENA_MAX", "2");
        }
    }
    let args = parse_args();
    let app = gtk4::Application::builder()
        .application_id("org.wiredos.greeter")
        .flags(gtk4::gio::ApplicationFlags::NON_UNIQUE)
        .build();
    let args_cell = RefCell::new(Some(args));
    app.connect_activate(move |application| {
        if let Some(a) = args_cell.borrow_mut().take() {
            launch_greeter(application, a);
        }
    });
    let empty: [&str; 0] = [];
    app.run_with_args(&empty);
}
