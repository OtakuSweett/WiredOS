//! Superficie de escritorio `WallpaperSurface`: ventana layer-shell con
//! imagen escalada o vídeo, y conmutación estático/vivo.

use super::config::{is_video, resolve_wallpaper_path_for_monitor};
use super::gl_ffi::gl_api;
use super::runtime::{effective_tint_enabled, restore_gl_vendor_env};
use super::tint::{TintState, tint_render};
use super::video::{TintVideo, VideoPlayer, stop_video};
use super::*;

pub struct WallpaperSurface {
    pub window: gtk4::ApplicationWindow,
    picture: Picture,
    gl_area: GLArea,
    tint: Rc<TintState>,
    tint_video: RefCell<Option<TintVideo>>,
    tint_poll: RefCell<Option<glib::SourceId>>,
    monitor_name: Option<String>,
    video_player: RefCell<Option<VideoPlayer>>,
}

impl WallpaperSurface {
    pub fn new(app: &gtk4::Application, monitor: Option<&gtk4::gdk::Monitor>) -> Self {
        let window = gtk4::ApplicationWindow::new(app);
        window.init_layer_shell();
        window.set_monitor(monitor);
        window.set_layer(Layer::Background);
        window.set_namespace(Some("wiredos-wallpaper"));
        window.set_keyboard_mode(KeyboardMode::None);
        window.set_exclusive_zone(-1);

        window.set_anchor(Edge::Top, true);
        window.set_anchor(Edge::Bottom, true);
        window.set_anchor(Edge::Left, true);
        window.set_anchor(Edge::Right, true);

        let picture = Picture::new();
        picture.set_content_fit(ContentFit::Cover);
        picture.set_can_shrink(true);
        picture.set_hexpand(true);
        picture.set_vexpand(true);

        // only when a new frame arrives (`auto_render = false` + the poll
        // started with the tint pipeline calls `queue_render`). `allowed-apis`
        // keeps its GTK default (GL first, GLES fallback).
        let gl_area = GLArea::new();
        gl_area.set_auto_render(false);
        gl_area.set_hexpand(true);
        gl_area.set_vexpand(true);
        gl_area.set_visible(false);

        let tint = Rc::new(TintState {
            gl: RefCell::new(None),
            failed: Cell::new(false),
            frame_slot: Arc::new(Mutex::new(None)),
            frame_gen: Arc::new(AtomicU64::new(0)),
            last_seen_gen: Cell::new(0),
        });
        {
            let st = Rc::clone(&tint);
            gl_area.connect_render(move |area, _ctx| {
                tint_render(area, &st);
                glib::Propagation::Proceed
            });
            let st = Rc::clone(&tint);
            gl_area.connect_unrealize(move |_| {
                // GL objects belong to the context GtkGLArea owns; dropping
                // the handles (no explicit delete) avoids calling GL without
                // a guaranteed-current context.
                *st.gl.borrow_mut() = None;
            });
        }

        let monitor_name = monitor
            .and_then(MonitorExt::connector)
            .map(|s| s.to_string());

        let root = Box::new(Orientation::Vertical, 0);
        root.append(&picture);
        root.append(&gl_area);
        window.set_child(Some(&root));
        window.set_visible(false);

        Self {
            window,
            picture,
            gl_area,
            tint,
            tint_video: RefCell::new(None),
            tint_poll: RefCell::new(None),
            monitor_name,
            video_player: RefCell::new(None),
        }
    }

    pub fn monitor_name(&self) -> Option<&str> {
        self.monitor_name.as_deref()
    }

    pub fn reload_wallpaper(&self) {
        let Some(path) = resolve_wallpaper_path_for_monitor(self.monitor_name.as_deref()) else {
            return;
        };
        if is_video(&path) {
            stop_video(&mut self.video_player.borrow_mut());
            self.stop_tint_video();
            // GPU palette-tint route (`palette.frag` port) when enabled and
            // GL symbols are available; otherwise the plain
            // `gtk4paintablesink` route.
            let mut tint_started = false;
            if effective_tint_enabled() {
                // Must run before the first EGL call (glvnd caches its vendor
                // list on init); harmless no-op when the var is already gone.
                restore_gl_vendor_env();
                if gl_api().is_some() {
                    // On error, fall through to the plain paintable-sink
                    // route (untinted video) — graceful degradation.
                    if let Ok(player) = TintVideo::start(
                        &path,
                        Arc::clone(&self.tint.frame_slot),
                        Arc::clone(&self.tint.frame_gen),
                    ) {
                        *self.tint_video.borrow_mut() = Some(player);
                        self.gl_area.set_visible(true);
                        self.picture.set_visible(false);
                        self.start_tint_poll();
                        tint_started = true;
                    }
                }
            }
            if tint_started {
                self.window.set_visible(true);
            } else if let Ok(player) = VideoPlayer::start(&path, &self.picture) {
                self.gl_area.set_visible(false);
                self.picture.set_visible(true);
                self.window.set_visible(true);
                *self.video_player.borrow_mut() = Some(player);
            } else {
                self.picture.set_visible(false);
                self.window.set_visible(false);
                crate::shell::backend::async_call(
                    "notification.send",
                    serde_json::json!({
                        "app": "WiredOS",
                        "summary": "Video wallpaper unavailable",
                        "body": "Failed to start wiredos-helper video-stream"
                    }),
                    |_| {},
                );
            }
        } else {
            stop_video(&mut self.video_player.borrow_mut());
            self.stop_tint_video();
            self.gl_area.set_visible(false);
            self.picture.set_paintable(None::<&gdk::Paintable>);
            // Decode through gdk-pixbuf scaled to the monitor's pixel size instead
            // of `Picture::set_filename`: the stock loader (glycin) decodes at
            // native resolution and retains a multi-MiB cache per wallpaper, while
            // the shell only ever displays the monitor-sized frame. Fall back to
            // the stock loader if the manual decode fails.
            match load_scaled_wallpaper_texture(&path, self.window.monitor().as_ref()) {
                Some(tex) => {
                    self.picture.set_filename(None::<&Path>);
                    self.picture.set_paintable(Some(&tex));
                }
                None => {
                    self.picture.set_filename(Some(&path));
                }
            }
            self.picture.set_visible(true);
            self.window.set_visible(true);
        }
    }

    pub fn show(&self) {
        self.reload_wallpaper();
    }

    /// Main-thread poll that wakes the GLArea when the decoder produced a new
    /// frame (GTK widgets are not Send, so the streaming thread cannot call
    /// `queue_render` directly — same pattern as `mirror.rs`).
    fn start_tint_poll(&self) {
        if self.tint_poll.borrow().is_some() {
            return;
        }
        let st = Rc::clone(&self.tint);
        let area = self.gl_area.clone();
        let source = glib::timeout_add_local(std::time::Duration::from_millis(8), move || {
            let r#gen = st.frame_gen.load(Ordering::Relaxed);
            if r#gen != st.last_seen_gen.get() {
                st.last_seen_gen.set(r#gen);
                area.queue_render();
            }
            glib::ControlFlow::Continue
        });
        *self.tint_poll.borrow_mut() = Some(source);
    }

    fn stop_tint_video(&self) {
        self.stop_tint_poll();
        if let Some(tv) = self.tint_video.borrow_mut().take() {
            tv.stop();
        }
        if let Ok(mut slot) = self.tint.frame_slot.lock() {
            *slot = None;
        }
    }

    fn stop_tint_poll(&self) {
        if let Some(source) = self.tint_poll.borrow_mut().take() {
            source.remove();
        }
    }
}

impl Drop for WallpaperSurface {
    fn drop(&mut self) {
        stop_video(self.video_player.get_mut());
        self.stop_tint_video();
    }
}

/// Decode `path` and scale it down to cover the monitor's pixel size, returning
/// a texture that retains only the pixels actually displayed. La decodificación
/// pasa por el crate `image` (`decode::decode_cover`): el loader stock glycin
/// retiene frames a resolución nativa en memfds residentes (medido: ~12 MiB por
/// decodificación de un wallpaper 2548×1596), algo que esta ruta evita. Formatos
/// no soportados (tif/gif) devuelven `None` → el llamador cae a la ruta stock
/// `Picture::set_filename`. Images smaller than the target keep their native
/// size; `ContentFit::Cover` upscales.
///
/// texture cache keyed by `(path, mtime, tint, target)` — monitors sharing the
/// same wallpaper reuse one decoded texture instead of decoding natively per
/// surface. Unknown-monitor deploys keep the uncached path.
fn load_scaled_wallpaper_texture(
    path: &Path,
    monitor: Option<&gdk::Monitor>,
) -> Option<gdk::MemoryTexture> {
    let tint_on = effective_tint_enabled();
    let target = monitor.map(|m| {
        let geo = m.geometry();
        let scale = m.scale_factor().max(1) as f64;
        (
            (geo.width() as f64 * scale).round() as i32,
            (geo.height() as f64 * scale).round() as i32,
        )
    });
    if let Some((tw, th)) = target
        && (tw <= 0 || th <= 0)
    {
        return None;
    }
    let cache_key = target.and_then(|(tw, th)| super::cache::texture_key(path, tint_on, tw, th));
    if let Some(key) = &cache_key
        && let Some(tex) = super::cache::cached_texture(key)
    {
        return Some(tex);
    }

    // Decodificación pura con el crate `image`: a diferencia del loader glycin
    // stock, no retiene frames nativos en memfds residentes (medido: 2 × ~12 MiB
    // para un wallpaper 2548×1596: uno por decodificación nativa, superficie de
    // wallpaper + thumbnail del notch).
    let (bytes, w, h, has_alpha) = super::decode::decode_cover(path, target)?;
    let tex = if tint_on {
        // ShaderEffect tint when `tintEnabled` is on. Replicate it on the CPU with
        // the same palette.frag Gaussian quantization over the 26-color optimized
        // palette; `components::tint_pixbuf` is the 1:1 port of palette.frag and
        let palette = crate::theme::ThemePalette::load();
        let channels = if has_alpha { 4 } else { 3 };
        let src = gtk4::gdk_pixbuf::Pixbuf::from_bytes(
            &glib::Bytes::from_owned(bytes),
            gtk4::gdk_pixbuf::Colorspace::Rgb,
            has_alpha,
            8,
            w,
            h,
            w * channels,
        );
        let tinted = crate::components::tint_pixbuf(
            &src,
            crate::components::TintedConfig {
                active: true,
                full_tint: false,
            },
            &palette,
        );
        let tinted_bytes = tinted.pixel_bytes()?;
        let format = if tinted.has_alpha() {
            gdk::MemoryFormat::R8g8b8a8
        } else {
            gdk::MemoryFormat::R8g8b8
        };
        gdk::MemoryTexture::new(
            tinted.width(),
            tinted.height(),
            format,
            &tinted_bytes,
            tinted.rowstride() as usize,
        )
    } else {
        let format = if has_alpha {
            gdk::MemoryFormat::R8g8b8a8
        } else {
            gdk::MemoryFormat::R8g8b8
        };
        let stride = w as usize * if has_alpha { 4 } else { 3 };
        gdk::MemoryTexture::new(w, h, format, &glib::Bytes::from_owned(bytes), stride)
    };
    if let Some(key) = cache_key {
        super::cache::store_texture(key, tex.clone());
    }
    Some(tex)
}
