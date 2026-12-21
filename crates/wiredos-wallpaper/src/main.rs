//! `wiredos-wallpaper` — pure `wl_shm` single-buffer Wayland wallpaper renderer.
//!
//! Zero GTK4, zero Glycin, zero Cairo, zero GPU/VRAM, true 0 Hz idle:
//! decodes the image once via `image`, writes `Xrgb8888` pixels directly into
//! an anonymous `memfd`, commits the `zwlr_layer_surface_v1` once, drops the
//! decoded `DynamicImage`, calls `libc::malloc_trim(0)`, and blocks in
//! `EventQueue::blocking_dispatch`.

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

type RenderKey = (PathBuf, u64, u64, u32, u32);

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
    committed_key: Option<RenderKey>,
}

struct AppState {
    compositor: Option<wl_compositor::WlCompositor>,
    shm: Option<wl_shm::WlShm>,
    layer_shell: Option<zwlr_layer_shell_v1::ZwlrLayerShellV1>,
    outputs: HashMap<u32, OutputEntry>,
    override_path: Option<PathBuf>,
}

fn file_render_key(path: &Path, w: u32, h: u32) -> RenderKey {
    let (mtime_ns, len) = fs::metadata(path)
        .map(|m| {
            let ns = m
                .modified()
                .ok()
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map_or(0, |d| d.as_nanos() as u64);
            (ns, m.len())
        })
        .unwrap_or((0, 0));
    (path.to_path_buf(), mtime_ns, len, w, h)
}

fn wallpaper_disk_cache_dir() -> Option<PathBuf> {
    let base = std::env::var_os("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .filter(|p| !p.as_os_str().is_empty())
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".cache")))?;
    Some(base.join("wiredos/wallpaper"))
}

fn cache_file_name(key: &RenderKey) -> String {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    key.hash(&mut hasher);
    format!("{:016x}_{}x{}.xrgb", hasher.finish(), key.3, key.4)
}

fn prune_disk_cache(dir: &Path, max_entries: usize) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    let mut files: Vec<(std::time::SystemTime, PathBuf)> = entries
        .flatten()
        .filter_map(|e| {
            let p = e.path();
            if p.extension().and_then(|s| s.to_str()) != Some("xrgb") {
                return None;
            }
            let mtime = e
                .metadata()
                .ok()
                .and_then(|m| m.modified().ok())
                .unwrap_or(std::time::UNIX_EPOCH);
            Some((mtime, p))
        })
        .collect();
    if files.len() <= max_entries {
        return;
    }
    files.sort_by_key(|(t, _)| *t);
    let remove_count = files.len().saturating_sub(max_entries);
    for (_, p) in files.into_iter().take(remove_count) {
        let _ = fs::remove_file(p);
    }
}

fn read_cached_xrgb_memfd(key: &RenderKey, expected_size: usize) -> Option<(OwnedFd, usize)> {
    let dir = wallpaper_disk_cache_dir()?;
    let cache_path = dir.join(cache_file_name(key));
    let meta = fs::metadata(&cache_path).ok()?;
    if meta.len() as usize != expected_size {
        return None;
    }
    let file = fs::File::open(&cache_path).ok()?;
    let (fd, ptr) = alloc_memfd(expected_size)?;
    let dst = unsafe { std::slice::from_raw_parts_mut(ptr.cast::<u8>(), expected_size) };
    let mut read_total = 0usize;
    let file_fd = file.as_raw_fd();
    while read_total < expected_size {
        let n = unsafe {
            libc::read(
                file_fd,
                dst[read_total..].as_mut_ptr().cast::<libc::c_void>(),
                expected_size - read_total,
            )
        };
        if n < 0 {
            if std::io::Error::last_os_error().kind() == std::io::ErrorKind::Interrupted {
                continue;
            }
            unsafe {
                libc::munmap(ptr, expected_size);
            }
            return None;
        }
        if n == 0 {
            unsafe {
                libc::munmap(ptr, expected_size);
            }
            return None;
        }
        read_total += n as usize;
    }
    unsafe {
        libc::munmap(ptr, expected_size);
    }
    Some((fd, expected_size))
}

fn write_cached_xrgb_bytes(key: &RenderKey, bytes: &[u8]) {
    let Some(dir) = wallpaper_disk_cache_dir() else {
        return;
    };
    if fs::create_dir_all(&dir).is_err() {
        return;
    }
    let final_path = dir.join(cache_file_name(key));
    let tmp_path = dir.join(format!("{}.tmp", cache_file_name(key)));
    if fs::write(&tmp_path, bytes).is_ok() {
        let _ = fs::rename(&tmp_path, &final_path);
        prune_disk_cache(&dir, 12);
    } else {
        let _ = fs::remove_file(&tmp_path);
    }
}

fn alloc_memfd(size: usize) -> Option<(OwnedFd, *mut libc::c_void)> {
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
    Some((fd, ptr))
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

    fn render_output(
        &mut self,
        output_id: u32,
        qh: &QueueHandle<Self>,
        force: bool,
        batch_cache: &mut HashMap<RenderKey, (OwnedFd, usize)>,
    ) -> bool {
        let Some(shm) = self.shm.clone() else {
            return false;
        };
        let Some(entry) = self.outputs.get_mut(&output_id) else {
            return false;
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
            return false;
        }
        let Some(surface) = entry.surface.clone() else {
            return false;
        };
        let path = self
            .override_path
            .clone()
            .or_else(|| resolve_wallpaper_path(entry.name.as_deref()));
        let Some(path) = path else {
            return false;
        };
        let key = file_render_key(&path, w, h);
        if !force && entry.committed_key.as_ref() == Some(&key) {
            return false;
        }

        let (fd, pool_size) = if let Some((cached_fd, cached_sz)) = batch_cache.get(&key) {
            let Ok(dup_fd) = cached_fd.try_clone() else {
                return false;
            };
            (dup_fd, *cached_sz)
        } else {
            let Some((new_fd, new_sz)) = create_xrgb_memfd_cached(&key) else {
                return false;
            };
            if let Ok(dup_fd) = new_fd.try_clone() {
                batch_cache.insert(key.clone(), (dup_fd, new_sz));
            }
            (new_fd, new_sz)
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
        entry.committed_key = Some(key);
        true
    }

    fn reload_all(&mut self, conn: &Connection, qh: &QueueHandle<Self>) {
        let ids: Vec<u32> = self.outputs.keys().copied().collect();
        let mut batch_cache: HashMap<RenderKey, (OwnedFd, usize)> = HashMap::new();
        let mut any_rendered = false;
        for id in ids {
            if self.render_output(id, qh, false, &mut batch_cache) {
                any_rendered = true;
                let _ = conn.flush();
            }
        }
        drop(batch_cache);
        if any_rendered {
            // Return freed image decoding heap pages directly to the OS.
            unsafe {
                libc::malloc_trim(0);
            }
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

/// Fast direct cover-crop integer bilinear resample into Wayland `Xrgb8888`
/// (`[B, G, R, 0xFF]` little-endian). Avoids allocating an intermediate
/// full-size `DynamicImage` / `RgbaImage` from `imageops::resize_exact`.
fn write_xrgb_bilinear(
    src: &[u8],
    src_w: usize,
    src_h: usize,
    channels: usize,
    dst: &mut [u8],
    target_w: usize,
    target_h: usize,
) {
    let scale = (target_w as f64 / src_w as f64).max(target_h as f64 / src_h as f64);
    let inv_scale = 1.0 / scale;
    let crop_w = target_w as f64 * inv_scale;
    let crop_h = target_h as f64 * inv_scale;
    let offset_x = ((src_w as f64 - crop_w) * 0.5).max(0.0);
    let offset_y = ((src_h as f64 - crop_h) * 0.5).max(0.0);
    let max_x = src_w.saturating_sub(1);
    let max_y = src_h.saturating_sub(1);
    let src_stride = src_w * channels;
    let dst_stride = target_w * 4;

    // Precompute X fixed-point coordinates (16.16) once instead of per pixel.
    let mut x0_tab = Vec::with_capacity(target_w);
    let mut x1_tab = Vec::with_capacity(target_w);
    let mut fx_tab = Vec::with_capacity(target_w);
    for x in 0..target_w {
        let sx = (offset_x + (x as f64 + 0.5) * inv_scale - 0.5).clamp(0.0, max_x as f64);
        let x0 = sx.floor() as usize;
        let x1 = (x0 + 1).min(max_x);
        let fx = ((sx - x0 as f64) * 256.0).round() as u32;
        x0_tab.push(x0 * channels);
        x1_tab.push(x1 * channels);
        fx_tab.push(fx);
    }

    for y in 0..target_h {
        let sy = (offset_y + (y as f64 + 0.5) * inv_scale - 0.5).clamp(0.0, max_y as f64);
        let y0 = sy.floor() as usize;
        let y1 = (y0 + 1).min(max_y);
        let fy = ((sy - y0 as f64) * 256.0).round() as u32;
        let iy = 256 - fy;
        let r0 = &src[y0 * src_stride..(y0 + 1) * src_stride];
        let r1 = &src[y1 * src_stride..(y1 + 1) * src_stride];
        let drow = &mut dst[y * dst_stride..(y + 1) * dst_stride];
        for (x, dp) in drow.chunks_exact_mut(4).enumerate() {
            let c0 = x0_tab[x];
            let c1 = x1_tab[x];
            let fx = fx_tab[x];
            let ix = 256 - fx;

            let w00 = ix * iy;
            let w10 = fx * iy;
            let w01 = ix * fy;
            let w11 = fx * fy;

            let b = (u32::from(r0[c0 + 2]) * w00
                + u32::from(r0[c1 + 2]) * w10
                + u32::from(r1[c0 + 2]) * w01
                + u32::from(r1[c1 + 2]) * w11
                + 32768)
                >> 16;
            let g = (u32::from(r0[c0 + 1]) * w00
                + u32::from(r0[c1 + 1]) * w10
                + u32::from(r1[c0 + 1]) * w01
                + u32::from(r1[c1 + 1]) * w11
                + 32768)
                >> 16;
            let r = (u32::from(r0[c0]) * w00
                + u32::from(r0[c1]) * w10
                + u32::from(r1[c0]) * w01
                + u32::from(r1[c1]) * w11
                + 32768)
                >> 16;

            dp[0] = b as u8;
            dp[1] = g as u8;
            dp[2] = r as u8;
            dp[3] = 0xFF;
        }
    }
}

/// Decodes `path`, cover-scales to `(target_w, target_h)`, writes `Xrgb8888`
/// directly into an anonymous `memfd`, unmaps, and immediately drops the
/// decoded `DynamicImage`. Uses the bounded disk cache on repeat applies.
fn create_xrgb_memfd_cached(key: &RenderKey) -> Option<(OwnedFd, usize)> {
    let (path, target_w, target_h) = (&key.0, key.3, key.4);
    let size = (target_w as usize)
        .checked_mul(target_h as usize)?
        .checked_mul(4)?;
    if let Some(hit) = read_cached_xrgb_memfd(key, size) {
        return Some(hit);
    }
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
    let (src_w, src_h) = (dyn_img.width() as usize, dyn_img.height() as usize);
    if src_w == 0 || src_h == 0 {
        return None;
    }

    let (fd, ptr) = alloc_memfd(size)?;
    let dst = unsafe { std::slice::from_raw_parts_mut(ptr.cast::<u8>(), size) };

    if dyn_img.color().has_alpha() {
        let rgba = dyn_img.into_rgba8();
        write_xrgb_bilinear(
            rgba.as_raw(),
            src_w,
            src_h,
            4,
            dst,
            target_w as usize,
            target_h as usize,
        );
    } else {
        let rgb = dyn_img.into_rgb8();
        write_xrgb_bilinear(
            rgb.as_raw(),
            src_w,
            src_h,
            3,
            dst,
            target_w as usize,
            target_h as usize,
        );
    }

    write_cached_xrgb_bytes(key, dst);
    unsafe {
        libc::munmap(ptr, size);
    }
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
                            committed_key: None,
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
                let mut batch_cache = HashMap::new();
                state.render_output(*id, qh, false, &mut batch_cache);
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
            state.reload_all(&conn, &qh);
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
    fn bilinear_xrgb_writes_bgrx_opaque_and_matches_solid_color() {
        // 4x4 solid RGB image (R=10, G=20, B=30) -> 2x2 Xrgb8888 ([B, G, R, 0xFF]).
        let mut src = Vec::with_capacity(4 * 4 * 3);
        for _ in 0..16 {
            src.extend_from_slice(&[10, 20, 30]);
        }
        let mut dst = vec![0u8; 2 * 2 * 4];
        write_xrgb_bilinear(&src, 4, 4, 3, &mut dst, 2, 2);
        for px in dst.chunks_exact(4) {
            assert_eq!(px, &[30, 20, 10, 0xFF]);
        }
    }

    #[test]
    fn disk_cache_key_changes_with_dimensions_and_prunes_oldest() {
        let base =
            std::env::temp_dir().join(format!("wiredos-wp-cache-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        fs::create_dir_all(&base).unwrap();

        let k1: RenderKey = (PathBuf::from("/tmp/a.jpg"), 100, 200, 1920, 1080);
        let k2: RenderKey = (PathBuf::from("/tmp/a.jpg"), 100, 200, 1280, 720);
        let k3: RenderKey = (PathBuf::from("/tmp/a.jpg"), 101, 200, 1920, 1080);
        assert_ne!(cache_file_name(&k1), cache_file_name(&k2));
        assert_ne!(cache_file_name(&k1), cache_file_name(&k3));

        for i in 0..5u8 {
            let p = base.join(format!("item_{i}.xrgb"));
            fs::write(&p, [i; 16]).unwrap();
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        prune_disk_cache(&base, 2);
        let remaining = fs::read_dir(&base).unwrap().count();
        assert_eq!(remaining, 2);
        let _ = fs::remove_dir_all(&base);
    }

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
