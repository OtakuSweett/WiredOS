//! fuente, fallback a glifo, pulso de opacidad y carga de imagen.

use super::*;

/// `smallAppIconScale: 0.4`, `radius: Styling.radius(-8)`).
#[derive(Debug, Clone, PartialEq)]
pub struct NotificationAppIconSpec {
    pub app_icon: String,
    pub app_name: String,
    pub summary: String,
    pub urgency: u8,
    pub image: String,
    pub scale: f64,
    pub app_icon_scale: f64,
    pub small_app_icon_scale: f64,
    pub border_radius_p4: bool,
}

impl Default for NotificationAppIconSpec {
    fn default() -> Self {
        Self {
            app_icon: String::new(),
            app_name: String::new(),
            summary: String::new(),
            urgency: 1,
            image: String::new(),
            scale: 1.0,
            app_icon_scale: 1.0,
            small_app_icon_scale: 0.4,
            border_radius_p4: false,
        }
    }
}

impl NotificationAppIconSpec {
    pub fn size_px(&self) -> i32 {
        (48.0 * self.scale).round().max(1.0) as i32
    }

    pub fn app_icon_size_px(&self) -> i32 {
        (f64::from(self.size_px()) * self.app_icon_scale)
            .round()
            .max(1.0) as i32
    }

    pub fn small_app_icon_size_px(&self) -> i32 {
        (f64::from(self.size_px()) * self.small_app_icon_scale)
            .round()
            .max(1.0) as i32
    }

    pub fn glyph_pixel_size(&self) -> i32 {
        (f64::from(self.size_px()) * 0.5).round().max(1.0) as i32
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NotificationImageSource {
    MemoryKey(String),
    FilePath(PathBuf),
    IconName(String),
}

pub fn notification_app_icon_normalize_source(raw: &str) -> Option<NotificationImageSource> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    if trimmed.starts_with("notif-mem://") {
        return Some(NotificationImageSource::MemoryKey(trimmed.to_string()));
    }
    if trimmed.starts_with("file://") {
        return gio::File::for_uri(trimmed)
            .path()
            .map(NotificationImageSource::FilePath);
    }
    if let Some(icon) = trimmed.strip_prefix("image://icon/") {
        if icon.is_empty() {
            return None;
        }
        return Some(NotificationImageSource::IconName(icon.to_string()));
    }
    if trimmed.starts_with('/') {
        return Some(NotificationImageSource::FilePath(PathBuf::from(trimmed)));
    }
    if Path::new(trimmed).is_file() {
        return Some(NotificationImageSource::FilePath(PathBuf::from(trimmed)));
    }
    Some(NotificationImageSource::IconName(trimmed.to_string()))
}

pub fn notification_app_icon_fallback_glyph(urgency: u8, app_name: &str) -> &'static str {
    if urgency == 2 {
        crate::shell::icons::ALERT
    } else if app_name == "Pomodoro" {
        crate::shell::icons::TIMER
    } else {
        crate::shell::icons::BELL
    }
}

pub fn notification_app_icon_pulse_opacity(elapsed_ms: f64) -> f64 {
    let cycle = elapsed_ms.rem_euclid(1600.0);
    if cycle < 800.0 {
        let p = cycle / 800.0;
        let eased = 0.5 * (1.0 - (std::f64::consts::PI * p).cos());
        1.0 - 0.5 * eased
    } else {
        let p = (cycle - 800.0) / 800.0;
        let eased = 0.5 * (1.0 - (std::f64::consts::PI * p).cos());
        0.5 + 0.5 * eased
    }
}

/// NO se proveyó `image` explícita. Si `image != ""` falla la carga (con o sin fallback a
pub fn notification_app_icon_glyph_fallback_applies(image: &str) -> bool {
    image.is_empty()
}

/// Bounded icon image: `Paintable` for theme icons (already capped by
/// `lookup_icon`) or a cover-scaled `MemoryTexture` (`<= 48×48` px, decoded via
/// pure-Rust `image` crate without `libglycin`/`GThreadPool`) cached in a 16-entry LRU.
pub enum NotificationIconImage {
    Paintable(gdk4::Paintable),
    Texture(gdk4::MemoryTexture),
}

const ICON_CACHE_MAX_ENTRIES: usize = 16;
const ICON_MAX_RENDER_PX: i32 = 48;

thread_local! {
    static ICON_LRU: RefCell<std::collections::VecDeque<(String, gdk4::MemoryTexture)>> =
        const { RefCell::new(std::collections::VecDeque::new()) };
}

fn lru_get(key: &str) -> Option<gdk4::MemoryTexture> {
    ICON_LRU.with(|cache| {
        let mut q = cache.borrow_mut();
        let pos = q.iter().position(|(k, _)| k == key)?;
        let entry = q.remove(pos)?;
        let tex = entry.1.clone();
        q.push_back(entry);
        Some(tex)
    })
}

fn lru_put(key: String, tex: gdk4::MemoryTexture) {
    ICON_LRU.with(|cache| {
        let mut q = cache.borrow_mut();
        if let Some(pos) = q.iter().position(|(k, _)| k == &key) {
            q.remove(pos);
        }
        while q.len() >= ICON_CACHE_MAX_ENTRIES {
            q.pop_front();
        }
        q.push_back((key, tex));
    });
}

fn rgba_to_memory_texture(img: image::RgbaImage) -> gdk4::MemoryTexture {
    let w = img.width() as i32;
    let h = img.height() as i32;
    let stride = (w as usize) * 4;
    let bytes = glib::Bytes::from_owned(img.into_raw());
    gdk4::MemoryTexture::new(w, h, gdk4::MemoryFormat::R8g8b8a8, &bytes, stride)
}

fn cover_rgba_image(img: image::RgbaImage, box_px: u32) -> image::RgbaImage {
    let side = box_px.clamp(1, ICON_MAX_RENDER_PX as u32);
    if img.width() == side && img.height() == side {
        return img;
    }
    image::imageops::resize(&img, side, side, image::imageops::FilterType::Triangle)
}

/// Widget for an icon image with a fixed box and aspect-preserving cover crop.
pub(super) fn notification_icon_widget(
    img: NotificationIconImage,
    size_px: i32,
    circular: bool,
) -> gtk4::Widget {
    match img {
        NotificationIconImage::Paintable(p) => {
            let pic = Picture::for_paintable(&p);
            pic.set_content_fit(ContentFit::Cover);
            pic.set_can_shrink(true);
            pic.set_size_request(size_px, size_px);
            if circular {
                pic.add_css_class("notif-avatar-round");
                pic.set_overflow(gtk4::Overflow::Hidden);
            }
            pic.upcast()
        }
        NotificationIconImage::Texture(tex) => {
            let pic = Picture::for_paintable(&tex);
            pic.set_content_fit(ContentFit::Cover);
            pic.set_can_shrink(true);
            pic.set_size_request(size_px, size_px);
            if circular {
                pic.add_css_class("notif-avatar-round");
                pic.set_overflow(gtk4::Overflow::Hidden);
            }
            pic.upcast()
        }
    }
}

pub(super) fn load_notification_icon_image(
    source: &NotificationImageSource,
    target_px: i32,
) -> Option<NotificationIconImage> {
    let clamped_px = target_px.clamp(1, ICON_MAX_RENDER_PX);
    match source {
        NotificationImageSource::MemoryKey(key) => {
            let cache_key = format!("mem:{key}:{clamped_px}");
            if let Some(tex) = lru_get(&cache_key) {
                return Some(NotificationIconImage::Texture(tex));
            }
            let (w, h, raw) = mem_avatars().lock().ok()?.get(key)?.clone();
            let img = image::RgbaImage::from_raw(w as u32, h as u32, raw)?;
            let tex = rgba_to_memory_texture(cover_rgba_image(img, clamped_px as u32));
            lru_put(cache_key, tex.clone());
            Some(NotificationIconImage::Texture(tex))
        }
        NotificationImageSource::FilePath(path) => {
            let meta = std::fs::metadata(path).ok()?;
            if !meta.is_file() {
                return None;
            }
            let mtime_ns = meta
                .modified()
                .ok()
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map(|d| d.as_nanos())
                .unwrap_or(0);
            let cache_key = format!(
                "file:{}:{mtime_ns}:{}:{clamped_px}",
                path.display(),
                meta.len()
            );
            if let Some(tex) = lru_get(&cache_key) {
                return Some(NotificationIconImage::Texture(tex));
            }
            let decoded = image::open(path).ok()?.into_rgba8();
            let tex = rgba_to_memory_texture(cover_rgba_image(decoded, clamped_px as u32));
            lru_put(cache_key, tex.clone());
            Some(NotificationIconImage::Texture(tex))
        }
        NotificationImageSource::IconName(name) => gdk4::Display::default().and_then(|display| {
            let theme = gtk4::IconTheme::for_display(&display);
            if theme.has_icon(name) {
                Some(NotificationIconImage::Paintable(
                    theme
                        .lookup_icon(
                            name,
                            &[],
                            clamped_px,
                            1,
                            gtk4::TextDirection::None,
                            gtk4::IconLookupFlags::empty(),
                        )
                        .upcast::<gdk4::Paintable>(),
                ))
            } else {
                None
            }
        }),
    }
}

/// Resolve an app's own icon from its human-readable notification name via the
/// icon theme, as a last resort before the generic bell/alert glyph. Tries the
/// name as sent plus common normalizations (lowercase, dash-separated) so e.g.
/// "KeePassXC" can find `keepassxc`. Returns `None` when nothing matches, so
/// the caller still falls through to the glyph fallback (no regression).
pub(super) fn resolve_app_name_icon(app_name: &str, size_px: i32) -> Option<NotificationIconImage> {
    if app_name.trim().is_empty() {
        return None;
    }
    let display = gdk4::Display::default()?;
    let theme = gtk4::IconTheme::for_display(&display);
    let mut candidates: Vec<String> = vec![app_name.to_owned()];
    let lower = app_name.trim().to_lowercase();
    if lower != app_name {
        candidates.push(lower.clone());
    }
    let dashed = lower.replace([' ', '_'], "-");
    if !candidates.contains(&dashed) {
        candidates.push(dashed);
    }
    for cand in &candidates {
        if theme.has_icon(cand) {
            return Some(NotificationIconImage::Paintable(
                theme
                    .lookup_icon(
                        cand,
                        &[],
                        size_px.max(1),
                        1,
                        gtk4::TextDirection::None,
                        gtk4::IconLookupFlags::empty(),
                    )
                    .upcast::<gdk4::Paintable>(),
            ));
        }
    }
    None
}

/// clipped rounded `size × size` box (`Styling.radius(-8)`), `image` with fallback to `appIcon`
/// (`usingAppIconFallback`), critical/Pomodoro/bell fallback container + 800ms `InOutSine` critical
/// and optional bottom-right small `appIcon` badge (`0.4 * size`) when an explicit `image` rendered.
pub fn build_notification_app_icon(spec: &NotificationAppIconSpec) -> Overlay {
    let size_px = spec.size_px();
    let app_px = spec.app_icon_size_px();
    let root = Overlay::new();
    root.add_css_class("notif-app-icon");
    if spec.border_radius_p4 {
        root.add_css_class("r4");
    }
    root.set_size_request(size_px, size_px);
    root.set_halign(Align::Start);
    root.set_valign(Align::Start);
    root.set_overflow(gtk4::Overflow::Hidden);

    let main_image = notification_app_icon_normalize_source(&spec.image)
        .and_then(|src| load_notification_icon_image(&src, size_px));
    let has_explicit_image = main_image.is_some();

    let mut using_app_icon_fallback = false;
    let main_img = if main_image.is_some() {
        main_image
    } else if !spec.image.is_empty() && !spec.app_icon.is_empty() {
        let fallback = notification_app_icon_normalize_source(&spec.app_icon)
            .and_then(|src| load_notification_icon_image(&src, app_px));
        if fallback.is_some() {
            using_app_icon_fallback = true;
        }
        fallback
    } else if !spec.app_icon.is_empty() {
        notification_app_icon_normalize_source(&spec.app_icon)
            .and_then(|src| load_notification_icon_image(&src, app_px))
    } else {
        None
    };
    // Last resort before the generic glyph: the app's own theme icon by name
    // (user request: real app icons instead of the generic bell/(i)).
    let main_img = main_img.or_else(|| resolve_app_name_icon(&spec.app_name, size_px));

    if let Some(img) = main_img {
        root.set_child(Some(&notification_icon_widget(
            img,
            size_px,
            !spec.border_radius_p4,
        )));
    } else if notification_app_icon_glyph_fallback_applies(&spec.image) {
        let fallback_box = GtkBox::new(Orientation::Vertical, 0);
        fallback_box.set_size_request(size_px, size_px);
        fallback_box.add_css_class("notif-app-icon-fallback");
        if spec.border_radius_p4 {
            fallback_box.add_css_class("r4");
        }
        if spec.urgency == 2 {
            fallback_box.add_css_class("critical");
        }

        let glyph = Label::new(Some(notification_app_icon_fallback_glyph(
            spec.urgency,
            &spec.app_name,
        )));
        glyph.add_css_class("notif-app-icon-glyph");
        if spec.urgency == 2 {
            glyph.add_css_class("critical");
        }
        glyph.set_hexpand(true);
        glyph.set_vexpand(true);
        glyph.set_halign(Align::Center);
        glyph.set_valign(Align::Center);

        let attrs = pango::AttrList::new();
        let mut font_desc = pango::FontDescription::new();
        font_desc.set_family(crate::shell::icons::FONT);
        font_desc.set_absolute_size(f64::from(spec.glyph_pixel_size() * pango::SCALE));
        attrs.insert(pango::AttrFontDesc::new(&font_desc));
        glyph.set_attributes(Some(&attrs));

        if spec.urgency == 2 {
            let start_us = glib::monotonic_time();
            let timer_id: Rc<RefCell<Option<glib::SourceId>>> = Rc::new(RefCell::new(None));
            let timer_map = Rc::clone(&timer_id);
            let glyph_map = glyph.downgrade();
            glyph.connect_map(move |_| {
                if timer_map.borrow().is_some() {
                    return;
                }
                let glyph_w = glyph_map.clone();
                let timer_clear = Rc::clone(&timer_map);
                let id = glib::timeout_add_local(Duration::from_millis(33), move || {
                    let Some(lbl) = glyph_w.upgrade() else {
                        *timer_clear.borrow_mut() = None;
                        return glib::ControlFlow::Break;
                    };
                    if !lbl.is_mapped() {
                        *timer_clear.borrow_mut() = None;
                        return glib::ControlFlow::Break;
                    }
                    let elapsed_ms = (glib::monotonic_time() - start_us).max(0) as f64 / 1000.0;
                    lbl.set_opacity(notification_app_icon_pulse_opacity(elapsed_ms));
                    glib::ControlFlow::Continue
                });
                *timer_map.borrow_mut() = Some(id);
            });
            let timer_unmap = Rc::clone(&timer_id);
            glyph.connect_unmap(move |_| {
                if let Some(id) = timer_unmap.borrow_mut().take() {
                    crate::shell::animation::safe_remove_source(id);
                }
            });
            let timer_destroy = Rc::clone(&timer_id);
            glyph.connect_destroy(move |_| {
                if let Some(id) = timer_destroy.borrow_mut().take() {
                    crate::shell::animation::safe_remove_source(id);
                }
            });
        }

        fallback_box.append(&glyph);
        root.set_child(Some(&fallback_box));
    }

    if has_explicit_image && !spec.app_icon.is_empty() && !using_app_icon_fallback {
        let small_px = spec.small_app_icon_size_px();
        if let Some(badge_img) = notification_app_icon_normalize_source(&spec.app_icon)
            .and_then(|src| load_notification_icon_image(&src, small_px))
        {
            let badge = notification_icon_widget(badge_img, small_px, true);
            badge.set_halign(Align::End);
            badge.set_valign(Align::End);
            root.add_overlay(&badge);
        }
    }

    root
}
