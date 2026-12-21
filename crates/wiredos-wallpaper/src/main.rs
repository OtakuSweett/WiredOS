//! `wiredos-wallpaper` — pure `wl_shm` single-buffer Wayland wallpaper renderer.
//!
//! Zero GTK4, zero Glycin, zero Cairo, zero GPU/VRAM, true 0 Hz idle:
//! decodes the image once via `image`, writes `Xrgb8888` pixels directly into
//! an anonymous `memfd`, commits the `zwlr_layer_surface_v1` once, drops the
//! decoded `DynamicImage`, calls `libc::malloc_trim(0)`, and blocks in
//! `EventQueue::blocking_dispatch`.

use image::imageops::FilterType;
use std::collections::HashMap;
use std::fs;
use std::os::fd::{AsFd, AsRawFd, FromRawFd, OwnedFd};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::atomic::{AtomicBool, AtomicI32, Ordering};
use wayland_client::protocol::{
    wl_buffer, wl_compositor, wl_output, wl_registry, wl_shm, wl_shm_pool, wl_surface,
};
use wayland_client::{Connection, Dispatch, QueueHandle};
use wayland_protocols_wlr::layer_shell::v1::client::{zwlr_layer_shell_v1, zwlr_layer_surface_v1};

static RELOAD_FLAG: AtomicBool = AtomicBool::new(false);
static WAKE_WRITE_FD: AtomicI32 = AtomicI32::new(-1);

extern "C" fn on_sigusr1(_: libc::c_int) {
    RELOAD_FLAG.store(true, Ordering::Relaxed);
    let fd = WAKE_WRITE_FD.load(Ordering::Relaxed);
    if fd >= 0 {
        let byte: u8 = 1;
        // Async-signal-safe self-pipe wake so `poll()` breaks immediately
        // instead of blocking forever inside `blocking_dispatch`.
        unsafe {
            libc::write(fd, (&byte as *const u8).cast::<libc::c_void>(), 1);
        }
    }
}

/// `sigaction` requires the 3-argument `sa_sigaction` prototype; the 1-arg
/// handlers stay the single source of truth for the flags.
extern "C" fn on_term_sigaction(sig: libc::c_int, _: *mut libc::siginfo_t, _: *mut libc::c_void) {
    on_sigterm(sig);
}

extern "C" fn on_usr_sigaction(sig: libc::c_int, _: *mut libc::siginfo_t, _: *mut libc::c_void) {
    on_sigusr1(sig);
}

extern "C" fn on_sigterm(_: libc::c_int) {
    // Terminate immediately: the blocking Wayland dispatch retries EINTR
    // internally, so a flag-only handler was never observed — orphans outlived
    // both the crashing shell (PR_SET_PDEATHSIG) and kill_stale_wallpapers'
    // SIGTERM. `_exit` is async-signal-safe and the single-buffer renderer
    // holds no state worth flushing.
    unsafe { libc::_exit(0) };
}

struct OutputEntry {
    id: u32,
    wl_output: wl_output::WlOutput,
    name: Option<String>,
    mode_w: u32,
    mode_h: u32,
    surface: Option<wl_surface::WlSurface>,
    layer_surface: Option<zwlr_layer_surface_v1::ZwlrLayerSurfaceV1>,
    configured_w: u32,
    configured_h: u32,
    buffer: Option<wl_buffer::WlBuffer>,
    shm_fd: Option<OwnedFd>,
    committed_path: Option<PathBuf>,
}

struct AppState {
    compositor: Option<wl_compositor::WlCompositor>,
    shm: Option<wl_shm::WlShm>,
    layer_shell: Option<zwlr_layer_shell_v1::ZwlrLayerShellV1>,
    outputs: HashMap<u32, OutputEntry>,
    override_path: Option<PathBuf>,
}

impl AppState {
    fn ensure_layer_surfaces(&mut self, qh: &QueueHandle<Self>) {
        let (Some(compositor), Some(layer_shell)) = (&self.compositor, &self.layer_shell) else {
            return;
        };
        for entry in self.outputs.values_mut() {
            if entry.layer_surface.is_some() {
                continue;
            }
            let surface = compositor.create_surface(qh, ());
            let layer_surface = layer_shell.get_layer_surface(
                &surface,
                Some(&entry.wl_output),
                zwlr_layer_shell_v1::Layer::Background,
                "wiredos-wallpaper".to_owned(),
                qh,
                entry.id,
            );
            layer_surface.set_anchor(
                zwlr_layer_surface_v1::Anchor::Top
                    | zwlr_layer_surface_v1::Anchor::Bottom
                    | zwlr_layer_surface_v1::Anchor::Left
                    | zwlr_layer_surface_v1::Anchor::Right,
            );
            layer_surface.set_exclusive_zone(-1);
            layer_surface
                .set_keyboard_interactivity(zwlr_layer_surface_v1::KeyboardInteractivity::None);
            surface.commit();
            entry.surface = Some(surface);
            entry.layer_surface = Some(layer_surface);
        }
    }

    fn render_output(&mut self, output_id: u32, qh: &QueueHandle<Self>, force: bool) {
        let Some(shm) = self.shm.clone() else {
            return;
        };
        let Some(entry) = self.outputs.get_mut(&output_id) else {
            return;
        };
        let w = if entry.configured_w > 0 {
            entry.configured_w
        } else {
            entry.mode_w
        };
        let h = if entry.configured_h > 0 {
            entry.configured_h
        } else {
            entry.mode_h
        };
        if w == 0 || h == 0 {
            return;
        }
        let Some(surface) = entry.surface.clone() else {
            return;
        };
        let path = self
            .override_path
            .clone()
            .or_else(|| resolve_wallpaper_path(entry.name.as_deref()));
        let Some(path) = path else {
            return;
        };
        if !force && entry.committed_path.as_deref() == Some(path.as_path()) {
            return;
        }

        let Some((fd, pool_size)) = create_xrgb_memfd(&path, w, h) else {
            return;
        };

        // Drop previous buffer/fd so only a single buffer per monitor exists.
        if let Some(old_buf) = entry.buffer.take() {
            old_buf.destroy();
        }
        entry.shm_fd = None;

        let stride = (w as i32) * 4;
        let pool = shm.create_pool(fd.as_fd(), pool_size as i32, qh, ());
        let buffer = pool.create_buffer(
            0,
            w as i32,
            h as i32,
            stride,
            wl_shm::Format::Xrgb8888,
            qh,
            (),
        );
        pool.destroy();

        surface.attach(Some(&buffer), 0, 0);
        surface.damage_buffer(0, 0, w as i32, h as i32);
        surface.commit();

        entry.buffer = Some(buffer);
        entry.shm_fd = Some(fd);
        entry.committed_path = Some(path);

        // Return freed image decoding heap pages directly to the OS.
        unsafe {
            libc::malloc_trim(0);
        }
    }

    fn reload_all(&mut self, qh: &QueueHandle<Self>) {
        let ids: Vec<u32> = self.outputs.keys().copied().collect();
        for id in ids {
            self.render_output(id, qh, true);
        }
    }
}

fn resolve_wallpaper_path(monitor: Option<&str>) -> Option<PathBuf> {
    let home = std::env::var_os("HOME").map(PathBuf::from)?;
    let cache_json = home.join(".cache/wiredos/wallpapers.json");
    if let Ok(raw) = fs::read_to_string(&cache_json)
        && let Ok(val) = serde_json::from_str::<serde_json::Value>(&raw)
    {
        if let Some(screen_path) =
            monitor.and_then(|screen| val.get("perScreenWallpapers")?.get(screen)?.as_str())
        {
            let p = PathBuf::from(screen_path);
            if p.is_file() && !is_video(&p) {
                return Some(p);
            }
        }
        if let Some(wall) = val.get("currentWall").and_then(|v| v.as_str()) {
            let p = PathBuf::from(wall);
            if p.is_file() && !is_video(&p) {
                return Some(p);
            }
        }
    }
    let wallpapers_dir = home.join(".local/share/wiredos/wallpapers");
    let default_lain = wallpapers_dir.join("lain_wired.jpg");
    if default_lain.is_file() {
        return Some(default_lain);
    }
    if let Ok(entries) = fs::read_dir(&wallpapers_dir) {
        let mut first: Option<PathBuf> = None;
        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_file() && !is_video(&p) && first.as_ref().is_none_or(|f| p < *f) {
                first = Some(p);
            }
        }
        return first;
    }
    None
}

fn is_video(path: &Path) -> bool {
    matches!(
        path.extension()
            .and_then(|e| e.to_str())
            .map(|s| s.to_ascii_lowercase())
            .as_deref(),
        Some("mp4" | "webm" | "mkv" | "mov" | "avi" | "gif")
    )
}

/// Decodes `path`, cover-scales to `(target_w, target_h)`, writes `Xrgb8888`
/// directly into an anonymous `memfd`, unmaps, and immediately drops the
/// decoded `DynamicImage`.
fn create_xrgb_memfd(path: &Path, target_w: u32, target_h: u32) -> Option<(OwnedFd, usize)> {
    let dyn_img = match image::open(path) {
        Ok(img) => img,
        Err(err) => {
            eprintln!(
                "[wiredos-wallpaper] failed to decode {}: {err}",
                path.display()
            );
            return None;
        }
    };
    let (src_w, src_h) = (dyn_img.width(), dyn_img.height());
    if src_w == 0 || src_h == 0 {
        return None;
    }

    // Cover-scale without stretching.
    let scale = (target_w as f64 / src_w as f64).max(target_h as f64 / src_h as f64);
    let scaled_w = ((src_w as f64 * scale).round() as u32).max(target_w);
    let scaled_h = ((src_h as f64 * scale).round() as u32).max(target_h);
    let resized = if scaled_w == src_w && scaled_h == src_h {
        dyn_img.to_rgba8()
    } else {
        let tmp = dyn_img.resize_exact(scaled_w, scaled_h, FilterType::Triangle);
        drop(dyn_img);
        tmp.to_rgba8()
    };

    let crop_x = (scaled_w.saturating_sub(target_w)) / 2;
    let crop_y = (scaled_h.saturating_sub(target_h)) / 2;
    let size = (target_w as usize)
        .checked_mul(target_h as usize)?
        .checked_mul(4)?;

    let raw_fd = unsafe {
        libc::memfd_create(
            c"wiredos-wallpaper".as_ptr(),
            libc::MFD_CLOEXEC | libc::MFD_ALLOW_SEALING,
        )
    };
    if raw_fd < 0 {
        return None;
    }
    let fd = unsafe { OwnedFd::from_raw_fd(raw_fd) };
    if unsafe { libc::ftruncate(raw_fd, size as libc::off_t) } != 0 {
        return None;
    }
    let ptr = unsafe {
        libc::mmap(
            std::ptr::null_mut(),
            size,
            libc::PROT_READ | libc::PROT_WRITE,
            libc::MAP_SHARED,
            raw_fd,
            0,
        )
    };
    if ptr == libc::MAP_FAILED {
        return None;
    }

    let dst = unsafe { std::slice::from_raw_parts_mut(ptr.cast::<u8>(), size) };
    let src_raw = resized.as_raw();
    let src_stride = (resized.width() as usize) * 4;
    let dst_stride = (target_w as usize) * 4;
    for y in 0..(target_h as usize) {
        let sy = crop_y as usize + y;
        let sx = crop_x as usize;
        let srow =
            &src_raw[sy * src_stride + sx * 4..sy * src_stride + (sx + target_w as usize) * 4];
        let drow = &mut dst[y * dst_stride..(y + 1) * dst_stride];
        for (sp, dp) in srow.chunks_exact(4).zip(drow.chunks_exact_mut(4)) {
            // Wayland Xrgb8888 little-endian byte order: [B, G, R, 0xFF]
            dp[0] = sp[2];
            dp[1] = sp[1];
            dp[2] = sp[0];
            dp[3] = 0xFF;
        }
    }

    unsafe {
        libc::munmap(ptr, size);
    }
    drop(resized);

    Some((fd, size))
}

impl Dispatch<wl_registry::WlRegistry, ()> for AppState {
    fn event(
        state: &mut Self,
        registry: &wl_registry::WlRegistry,
        event: wl_registry::Event,
        _: &(),
        _: &Connection,
        qh: &QueueHandle<Self>,
    ) {
        match event {
            wl_registry::Event::Global {
                name,
                interface,
                version,
            } => match interface.as_str() {
                "wl_compositor" => {
                    state.compositor = Some(registry.bind::<wl_compositor::WlCompositor, _, _>(
                        name,
                        version.min(4),
                        qh,
                        (),
                    ));
                }
                "wl_shm" => {
                    state.shm =
                        Some(registry.bind::<wl_shm::WlShm, _, _>(name, version.min(1), qh, ()));
                }
                "zwlr_layer_shell_v1" => {
                    state.layer_shell = Some(
                        registry.bind::<zwlr_layer_shell_v1::ZwlrLayerShellV1, _, _>(
                            name,
                            version.min(4),
                            qh,
                            (),
                        ),
                    );
                }
                "wl_output" => {
                    let out =
                        registry.bind::<wl_output::WlOutput, _, _>(name, version.min(4), qh, name);
                    state.outputs.insert(
                        name,
                        OutputEntry {
                            id: name,
                            wl_output: out,
                            name: None,
                            mode_w: 0,
                            mode_h: 0,
                            surface: None,
                            layer_surface: None,
                            configured_w: 0,
                            configured_h: 0,
                            buffer: None,
                            shm_fd: None,
                            committed_path: None,
                        },
                    );
                }
                _ => {}
            },
            wl_registry::Event::GlobalRemove { name } => {
                if let Some(entry) = state.outputs.remove(&name) {
                    if let Some(b) = entry.buffer {
                        b.destroy();
                    }
                    if let Some(ls) = entry.layer_surface {
                        ls.destroy();
                    }
                    if let Some(s) = entry.surface {
                        s.destroy();
                    }
                    entry.wl_output.release();
                }
            }
            _ => {}
        }
    }
}

impl Dispatch<wl_output::WlOutput, u32> for AppState {
    fn event(
        state: &mut Self,
        _: &wl_output::WlOutput,
        event: wl_output::Event,
        id: &u32,
        _: &Connection,
        qh: &QueueHandle<Self>,
    ) {
        match event {
            wl_output::Event::Name { name } => {
                if let Some(entry) = state.outputs.get_mut(id) {
                    entry.name = Some(name);
                }
            }
            wl_output::Event::Mode { width, height, .. } => {
                if let Some(entry) = state.outputs.get_mut(id) {
                    entry.mode_w = width.max(0) as u32;
                    entry.mode_h = height.max(0) as u32;
                }
            }
            wl_output::Event::Done => {
                state.ensure_layer_surfaces(qh);
            }
            _ => {}
        }
    }
}

impl Dispatch<zwlr_layer_surface_v1::ZwlrLayerSurfaceV1, u32> for AppState {
    fn event(
        state: &mut Self,
        layer_surface: &zwlr_layer_surface_v1::ZwlrLayerSurfaceV1,
        event: zwlr_layer_surface_v1::Event,
        id: &u32,
        _: &Connection,
        qh: &QueueHandle<Self>,
    ) {
        match event {
            zwlr_layer_surface_v1::Event::Configure {
                serial,
                width,
                height,
            } => {
                layer_surface.ack_configure(serial);
                if let Some(entry) = state.outputs.get_mut(id) {
                    entry.configured_w = width;
                    entry.configured_h = height;
                }
                state.render_output(*id, qh, false);
            }
            zwlr_layer_surface_v1::Event::Closed => {
                state.outputs.remove(id);
            }
            _ => {}
        }
    }
}

impl Dispatch<wl_compositor::WlCompositor, ()> for AppState {
    fn event(
        _: &mut Self,
        _: &wl_compositor::WlCompositor,
        _: wl_compositor::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<wl_shm::WlShm, ()> for AppState {
    fn event(
        _: &mut Self,
        _: &wl_shm::WlShm,
        _: wl_shm::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<wl_shm_pool::WlShmPool, ()> for AppState {
    fn event(
        _: &mut Self,
        _: &wl_shm_pool::WlShmPool,
        _: wl_shm_pool::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<wl_buffer::WlBuffer, ()> for AppState {
    fn event(
        _: &mut Self,
        _: &wl_buffer::WlBuffer,
        _: wl_buffer::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<wl_surface::WlSurface, ()> for AppState {
    fn event(
        _: &mut Self,
        _: &wl_surface::WlSurface,
        _: wl_surface::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<zwlr_layer_shell_v1::ZwlrLayerShellV1, ()> for AppState {
    fn event(
        _: &mut Self,
        _: &zwlr_layer_shell_v1::ZwlrLayerShellV1,
        _: zwlr_layer_shell_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

fn create_wake_pipe() -> Option<(OwnedFd, OwnedFd)> {
    let mut fds = [0 as libc::c_int; 2];
    if unsafe { libc::pipe2(fds.as_mut_ptr(), libc::O_CLOEXEC | libc::O_NONBLOCK) } != 0 {
        return None;
    }
    Some(unsafe { (OwnedFd::from_raw_fd(fds[0]), OwnedFd::from_raw_fd(fds[1])) })
}

fn drain_wake_pipe(fd: libc::c_int) {
    let mut buf = [0u8; 64];
    loop {
        let n = unsafe { libc::read(fd, buf.as_mut_ptr().cast::<libc::c_void>(), buf.len()) };
        if n <= 0 {
            break;
        }
    }
}

fn main() -> ExitCode {
    let Some((wake_read, wake_write)) = create_wake_pipe() else {
        eprintln!("[wiredos-wallpaper] failed to create signal wake pipe");
        return ExitCode::FAILURE;
    };
    WAKE_WRITE_FD.store(wake_write.as_raw_fd(), Ordering::Relaxed);

    unsafe {
        // sigaction WITHOUT SA_RESTART: glibc's signal() restarts blocking
        // syscalls. Combined with the self-pipe above, SIGUSR1 always wakes
        // `poll()` immediately even when Wayland itself is completely idle.
        let mut act_term: libc::sigaction = std::mem::zeroed();
        act_term.sa_sigaction = on_term_sigaction as *const () as usize;
        libc::sigaction(libc::SIGTERM, &act_term, std::ptr::null_mut());
        libc::sigaction(libc::SIGINT, &act_term, std::ptr::null_mut());
        let mut act_usr: libc::sigaction = std::mem::zeroed();
        act_usr.sa_sigaction = on_usr_sigaction as *const () as usize;
        libc::sigaction(libc::SIGUSR1, &act_usr, std::ptr::null_mut());
        // Die with the shell: PR_SET_PDEATHSIG delivers SIGTERM when the parent
        // thread exits (including on a crash). The getppid() check below closes
        // the race where the shell dies between fork and prctl — an orphan
        // would otherwise linger forever (one per crashed shell instance).
        libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGTERM, 0, 0, 0);
    }
    if let Ok(expected) = std::env::var("WIREDOS_SHELL_PID")
        && let Ok(expected_pid) = expected.trim().parse::<i32>()
        && expected_pid > 0
        && unsafe { libc::getppid() } != expected_pid
    {
        return ExitCode::SUCCESS;
    }

    let mut override_path: Option<PathBuf> = None;
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        if arg == "--path" {
            override_path = args.next().map(PathBuf::from);
        }
    }

    let Ok(conn) = Connection::connect_to_env() else {
        eprintln!("[wiredos-wallpaper] failed to connect to Wayland display");
        return ExitCode::FAILURE;
    };
    let display = conn.display();
    let mut event_queue = conn.new_event_queue();
    let qh = event_queue.handle();
    let _registry = display.get_registry(&qh, ());

    let mut state = AppState {
        compositor: None,
        shm: None,
        layer_shell: None,
        outputs: HashMap::new(),
        override_path,
    };

    if event_queue.roundtrip(&mut state).is_err() {
        return ExitCode::FAILURE;
    }
    state.ensure_layer_surfaces(&qh);
    if event_queue.roundtrip(&mut state).is_err() {
        return ExitCode::FAILURE;
    }

    // Event loop: true 0 Hz CPU while idle, waking immediately on either a
    // Wayland event or a SIGUSR1 byte in the self-pipe.
    let wake_fd = wake_read.as_raw_fd();
    loop {
        if RELOAD_FLAG.swap(false, Ordering::Relaxed) {
            drain_wake_pipe(wake_fd);
            state.reload_all(&qh);
        }
        if conn.flush().is_err() {
            break;
        }
        let guard = match event_queue.prepare_read() {
            Some(g) => g,
            None => {
                if event_queue.dispatch_pending(&mut state).is_err() {
                    break;
                }
                continue;
            }
        };
        let wayland_fd = guard.connection_fd().as_raw_fd();
        let mut pfds = [
            libc::pollfd {
                fd: wayland_fd,
                events: libc::POLLIN,
                revents: 0,
            },
            libc::pollfd {
                fd: wake_fd,
                events: libc::POLLIN,
                revents: 0,
            },
        ];
        let rc = unsafe { libc::poll(pfds.as_mut_ptr(), pfds.len() as libc::nfds_t, -1) };
        if rc < 0 {
            let err = std::io::Error::last_os_error();
            drop(guard);
            if err.kind() == std::io::ErrorKind::Interrupted {
                continue;
            }
            break;
        }
        if (pfds[0].revents & libc::POLLIN) != 0 {
            if let Err(err) = guard.read()
                && !matches!(
                    err,
                    wayland_client::backend::WaylandError::Io(ref io)
                        if io.kind() == std::io::ErrorKind::WouldBlock
                )
            {
                break;
            }
            if event_queue.dispatch_pending(&mut state).is_err() {
                break;
            }
        } else {
            drop(guard);
        }
        if (pfds[1].revents & libc::POLLIN) != 0 {
            drain_wake_pipe(wake_fd);
            RELOAD_FLAG.store(true, Ordering::Relaxed);
        }
    }

    WAKE_WRITE_FD.store(-1, Ordering::Relaxed);
    ExitCode::SUCCESS
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wake_pipe_delivers_and_drains_signal_byte() {
        let Some((r, w)) = create_wake_pipe() else {
            panic!("failed to create wake pipe");
        };
        WAKE_WRITE_FD.store(w.as_raw_fd(), Ordering::Relaxed);
        on_sigusr1(libc::SIGUSR1);
        assert!(RELOAD_FLAG.swap(false, Ordering::Relaxed));

        let mut pfd = libc::pollfd {
            fd: r.as_raw_fd(),
            events: libc::POLLIN,
            revents: 0,
        };
        let rc = unsafe { libc::poll(&mut pfd, 1, 100) };
        assert_eq!(rc, 1);
        assert_ne!(pfd.revents & libc::POLLIN, 0);

        drain_wake_pipe(r.as_raw_fd());
        let mut pfd_after = libc::pollfd {
            fd: r.as_raw_fd(),
            events: libc::POLLIN,
            revents: 0,
        };
        let rc_after = unsafe { libc::poll(&mut pfd_after, 1, 0) };
        assert_eq!(rc_after, 0);
        WAKE_WRITE_FD.store(-1, Ordering::Relaxed);
    }
}
