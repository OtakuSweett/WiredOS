//! BarSurface — clúster systray: entrada de items del backend, toggle
//! del overflow, cierre de popups y resolución de iconos (theme,
//! comportamiento.

use super::*;

impl BarSurface {
    pub fn update_tray_items(&self, raw_items: &[crate::shell::tray::TrayEntry]) {
        let deduped = crate::shell::tray::dedup_tray_entries(raw_items);
        let unchanged = *self.state.systray.items.borrow() == deduped;
        if unchanged {
            return;
        }
        *self.state.systray.items.borrow_mut() = deduped;
        Self::render_systray_items(&self.state);
    }

    pub fn refresh_systray_hidden(&self) {
        let latest = crate::shell::backend::systray_hidden();
        let unchanged = *self.state.systray.hidden_ids.borrow() == latest;
        if unchanged {
            return;
        }
        *self.state.systray.hidden_ids.borrow_mut() = latest;
        Self::render_systray_items(&self.state);
    }

    /// Connector name of the monitor this bar lives on; lets IPC target the
    /// bar the user is actually looking at (focused monitor).
    pub fn monitor_connector(&self) -> Option<String> {
        self.state
            .monitor
            .borrow()
            .as_ref()
            .and_then(|m| m.connector().map(|c| c.to_string()))
    }

    /// IPC/QA entry point (`systray overflow`): toggles the tray overflow
    /// popup without pointer input, mirroring the chevron click.
    pub fn toggle_systray_overflow(&self) {
        Self::toggle_systray_overflow_state(&self.state);
    }

    /// Close-only variant of `toggle_systray_overflow` (no-op when already
    /// closed). Used by the workspace/monitor change handler so the tray
    /// overflow popup dismisses like the dashboard does (user request).
    pub fn close_systray_overflow(&self) {
        if self.state.systray.popup_open.get() {
            Self::toggle_systray_overflow_state(&self.state);
        }
    }

    /// Tanda 3 (@27@, user request): dismiss every open bar dropdown at once —
    /// layout, controls, battery, clock, the tray overflow, and any tray item
    /// menu opened from an icon — resetting each trigger button. Wired into the
    /// workspace/monitor change handler (deskswap shifts focus too) and to
    /// `close_others`, so opening another module (e.g. the launchpad) leaves no
    /// menu stranded on screen.
    pub fn close_all_popups(&self) {
        // Systray overflow + its child item menu first: `close_systray_overflow`
        // also syncs the pill/chevron animation, which a bare popup close skips.
        self.close_systray_overflow();
        // Everything else — the layout/controls/battery/clock popups and any
        // tray item menu opened from a visible icon — through the group registry,
        // firing each popup's `on_closed_externally` so its trigger button resets.
        crate::components::close_all_open_bar_popups();
    }

    /// `onIsOpenChanged` (:295-302) resets the state on every close, so
    /// programmatic closes mirror that inline. Also reachable via IPC
    /// (`systray overflow`) for keybinds and QA without pointer input.
    pub(super) fn toggle_systray_overflow_state(state: &Rc<BarShellState>) {
        if state.systray.popup_open.get() {
            state.systray.popup_open.set(false);
            state.systray.overflow_pop.close();
            if let Some(child) = state.systray.active_child_menu.borrow_mut().take() {
                child.close();
            }
            Self::sync_systray_anim(state);
        } else {
            state.systray.popup_open.set(true);
            Self::sync_systray_anim(state);
            state.systray.overflow_pop.open();
        }
    }

    /// Scale `pb` down so it fits inside `px`×`px` preserving the aspect ratio
    /// (downscale only — smaller icons keep their natural size) and wrap the
    /// result in a `MemoryTexture`. A `Pixbuf` is not a `Paintable` in this
    /// gtk4-rs version, so — mirroring `TintedImage::refresh` — the pixels are
    /// handed to a texture via `read_pixel_bytes()`/`rowstride()`.
    pub(super) fn scaled_pixbuf_texture(
        pb: &gtk4::gdk_pixbuf::Pixbuf,
        px: i32,
    ) -> Option<gdk::MemoryTexture> {
        let (w, h) = (pb.width(), pb.height());
        let scaled = if w <= px && h <= px {
            None
        } else {
            let scale = (px as f64 / w.max(1) as f64).min(px as f64 / h.max(1) as f64);
            let nw = ((w as f64) * scale).round().max(1.0) as i32;
            let nh = ((h as f64) * scale).round().max(1.0) as i32;
            Some(pb.scale_simple(nw, nh, gtk4::gdk_pixbuf::InterpType::Bilinear)?)
        };
        let target = scaled.as_ref().unwrap_or(pb);
        Some(gdk::MemoryTexture::new(
            target.width(),
            target.height(),
            if target.has_alpha() {
                gdk::MemoryFormat::R8g8b8a8
            } else {
                gdk::MemoryFormat::R8g8b8
            },
            &target.read_pixel_bytes(),
            target.rowstride() as usize,
        ))
    }

    /// Load `path`, scale it into the `px`×`px` tray slot and return it as a
    /// paintable `Image`. Tray icons must never exceed the 20×20 slot: a plain
    /// `Image::from_file` + `set_pixel_size` renders the PNG at its *intrinsic*
    /// size (`pixel_size` only affects icon-theme lookups), so a large icon such
    /// as KeePassXC's overflows the row and breaks the uniform icon line.
    /// Returns `None` when the file cannot be decoded so the caller falls
    /// through to the next source.
    pub(super) fn systray_file_icon_image(path: &std::path::Path, px: i32) -> Option<Image> {
        let side = px.max(1) as u32;
        // Prefer pure-Rust `image` decode for raster icons to avoid `libglycin` memfds.
        if let Ok(reader) = image::ImageReader::open(path).and_then(|r| r.with_guessed_format())
            && let Ok(img) = reader.decode()
        {
            let resized =
                image::imageops::resize(&img, side, side, image::imageops::FilterType::Triangle);
            let w = resized.width() as i32;
            let h = resized.height() as i32;
            let stride = (w as usize) * 4;
            let bytes = glib::Bytes::from_owned(resized.into_raw());
            let tex = gdk::MemoryTexture::new(w, h, gdk::MemoryFormat::R8g8b8a8, &bytes, stride);
            return Some(Image::from_paintable(Some(&tex)));
        }
        let max_decode = px.max(1).saturating_mul(4);
        let pb = gtk4::gdk_pixbuf::Pixbuf::from_file_at_size(path, max_decode, max_decode).ok()?;
        let tex = Self::scaled_pixbuf_texture(&pb, px)?;
        Some(Image::from_paintable(Some(&tex)))
    }

    pub(super) fn resolve_systray_item_image(item: &crate::shell::tray::TrayEntry) -> Image {
        const SLOT: i32 = 20;
        let resolved = crate::shell::tray::resolve_tray_icon_name(&item.icon_name);
        if !resolved.is_empty() {
            let p = std::path::Path::new(&resolved);
            if p.is_file()
                && let Some(img) = Self::systray_file_icon_image(p, SLOT)
            {
                return img;
            }
            if !item.icon_theme_path.is_empty() {
                let themed = std::path::Path::new(&item.icon_theme_path).join(&resolved);
                if themed.is_file()
                    && let Some(img) = Self::systray_file_icon_image(&themed, SLOT)
                {
                    return img;
                }
            }
        }
        if let Some(ref pix) = item.icon_pixmap
            && pix.width > 0
            && pix.height > 0
            && !pix.rgba.is_empty()
        {
            // Same pixbuf construction as `systray_tinted_icon` (RGBA bytes,
            // rowstride = width*4), scaled into the slot.
            let pb = gtk4::gdk_pixbuf::Pixbuf::from_bytes(
                &glib::Bytes::from(&pix.rgba),
                gtk4::gdk_pixbuf::Colorspace::Rgb,
                true,
                8,
                pix.width,
                pix.height,
                pix.width * 4,
            );
            if let Some(tex) = Self::scaled_pixbuf_texture(&pb, SLOT) {
                return Image::from_paintable(Some(&tex));
            }
        }
        let img = Image::from_icon_name(&resolved);
        img.set_pixel_size(SLOT);
        img
    }

    /// on, the tray icon is tinted through the shared `TintedImage` Cairo
    /// approximation (same pattern as `dock_icon_widget`). Resolution chain
    /// mirrors `resolve_systray_item_image`; returns `None` when no pixbuf
    /// can be built so the caller falls back to the plain image.
    pub(super) fn systray_tinted_icon(item: &crate::shell::tray::TrayEntry) -> Option<Image> {
        let icon_px = 20i32;
        let resolved = crate::shell::tray::resolve_tray_icon_name(&item.icon_name);
        let pb = if !resolved.is_empty() {
            let p = std::path::Path::new(&resolved);
            if p.is_file() {
                gtk4::gdk_pixbuf::Pixbuf::from_file_at_scale(p, icon_px, icon_px, true).ok()
            } else if !item.icon_theme_path.is_empty() {
                let themed = std::path::Path::new(&item.icon_theme_path).join(&resolved);
                if themed.is_file() {
                    gtk4::gdk_pixbuf::Pixbuf::from_file_at_scale(&themed, icon_px, icon_px, true)
                        .ok()
                } else {
                    Self::systray_theme_icon_pixbuf(&resolved, icon_px)
                }
            } else {
                Self::systray_theme_icon_pixbuf(&resolved, icon_px)
            }
        } else {
            None
        };
        let pb = pb.or_else(|| {
            let pix = item.icon_pixmap.as_ref()?;
            if pix.width <= 0 || pix.height <= 0 || pix.rgba.is_empty() {
                return None;
            }
            Some(gtk4::gdk_pixbuf::Pixbuf::from_bytes(
                &glib::Bytes::from(&pix.rgba),
                gtk4::gdk_pixbuf::Colorspace::Rgb,
                true,
                8,
                pix.width,
                pix.height,
                pix.width * 4,
            ))
        });
        let pb = pb?;
        let tinted = TintedImage::new(TintedConfig {
            active: true,
            full_tint: false,
        });
        tinted.set_pixbuf(Some(&pb));
        Some(tinted.image)
    }

    pub(super) fn systray_theme_icon_pixbuf(
        icon_name: &str,
        px: i32,
    ) -> Option<gtk4::gdk_pixbuf::Pixbuf> {
        let display = gdk::Display::default()?;
        let theme = gtk4::IconTheme::for_display(&display);
        if !theme.has_icon(icon_name) {
            return None;
        }
        let paintable = theme.lookup_icon(
            icon_name,
            &[],
            px,
            1,
            gtk4::TextDirection::None,
            gtk4::IconLookupFlags::empty(),
        );
        paintable
            .file()
            .and_then(|f| f.path())
            .and_then(|p| gtk4::gdk_pixbuf::Pixbuf::from_file_at_scale(&p, px, px, true).ok())
    }
}
