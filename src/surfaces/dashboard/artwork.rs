//! Artwork MPRIS y blur compartido para `FullPlayer`/`Notch`
//! (`blur_mpris_background`, `load_pixbuf_any_format`,
use super::*;
/// Shared soft-blur parameters for MPRIS artwork backgrounds in both
/// `FullPlayer` and `Notch` so both surfaces render identical gentle blur.
pub const MPRIS_BG_BLUR_RADIUS: usize = 2;
pub const MPRIS_BG_BLUR_PASSES: usize = 1;

pub fn blur_mpris_background(src: &Pixbuf) -> Option<Pixbuf> {
    blur_pixbuf(src, MPRIS_BG_BLUR_RADIUS, MPRIS_BG_BLUR_PASSES)
}

/// Fast separable box blur on a small `Pixbuf` (e.g. 128×128) to approximate
/// Qt `MultiEffect { blurEnabled: true }` softly across `FullPlayer` and `Notch`.
pub fn blur_pixbuf(src: &Pixbuf, radius: usize, passes: usize) -> Option<Pixbuf> {
    let w = src.width().max(0) as usize;
    let h = src.height().max(0) as usize;
    let n_ch = src.n_channels().max(0) as usize;
    if w == 0 || h == 0 || (n_ch != 3 && n_ch != 4) || radius == 0 {
        return Some(src.clone());
    }
    let has_alpha = src.has_alpha();
    let rs = src.rowstride().max(0) as usize;
    let raw = unsafe { src.pixels() };
    let mut buf = vec![0u8; w * h * 4];
    for y in 0..h {
        let row_off = y * rs;
        for x in 0..w {
            let si = row_off + x * n_ch;
            let di = (y * w + x) * 4;
            buf[di] = raw[si];
            buf[di + 1] = raw[si + 1];
            buf[di + 2] = raw[si + 2];
            buf[di + 3] = if n_ch == 4 { raw[si + 3] } else { 255 };
        }
    }
    let mut tmp = vec![0u8; buf.len()];
    let div = (2 * radius + 1) as u32;
    for _ in 0..passes {
        // Horizontal pass
        for y in 0..h {
            for x in 0..w {
                let mut acc = [0u32; 4];
                for dx in -(radius as isize)..=(radius as isize) {
                    let sx = (x as isize + dx).clamp(0, w as isize - 1) as usize;
                    let si = (y * w + sx) * 4;
                    for c in 0..4 {
                        acc[c] += u32::from(buf[si + c]);
                    }
                }
                let di = (y * w + x) * 4;
                for c in 0..4 {
                    tmp[di + c] = (acc[c] / div) as u8;
                }
            }
        }
        // Vertical pass
        for y in 0..h {
            for x in 0..w {
                let mut acc = [0u32; 4];
                for dy in -(radius as isize)..=(radius as isize) {
                    let sy = (y as isize + dy).clamp(0, h as isize - 1) as usize;
                    let si = (sy * w + x) * 4;
                    for c in 0..4 {
                        acc[c] += u32::from(tmp[si + c]);
                    }
                }
                let di = (y * w + x) * 4;
                for c in 0..4 {
                    buf[di + c] = (acc[c] / div) as u8;
                }
            }
        }
    }
    let out = Pixbuf::new(
        gtk4::gdk_pixbuf::Colorspace::Rgb,
        has_alpha || n_ch == 4,
        8,
        w as i32,
        h as i32,
    )?;
    let out_ch = out.n_channels() as usize;
    let out_rs = out.rowstride() as usize;
    unsafe {
        let out_px = out.pixels();
        for y in 0..h {
            for x in 0..w {
                let si = (y * w + x) * 4;
                let di = y * out_rs + x * out_ch;
                out_px[di] = buf[si];
                out_px[di + 1] = buf[si + 1];
                out_px[di + 2] = buf[si + 2];
                if out_ch == 4 {
                    out_px[di + 3] = buf[si + 3];
                }
            }
        }
    }
    Some(out)
}

pub fn load_pixbuf_any_format(path: &Path) -> Option<Pixbuf> {
    if !path.exists() {
        return None;
    }
    // Decode PNG/JPEG/WebP via pure-Rust `image` FIRST to avoid spawning
    // `libglycin` workers and retaining multi-MB `memfd:glycin-frame` buffers.
    if let Ok(reader) = image::ImageReader::open(path).and_then(|r| r.with_guessed_format())
        && let Ok(dyn_img) = reader.decode()
    {
        let rgba = dyn_img.to_rgba8();
        let (w, h) = rgba.dimensions();
        let bytes = glib::Bytes::from_owned(rgba.into_raw());
        return Some(Pixbuf::from_bytes(
            &bytes,
            gtk4::gdk_pixbuf::Colorspace::Rgb,
            true,
            8,
            w as i32,
            h as i32,
            (w * 4) as i32,
        ));
    }
    Pixbuf::from_file(path).ok()
}

pub fn load_circle_pixbuf(path: &Path, _size: i32) -> Option<Pixbuf> {
    load_pixbuf_any_format(path)
}

#[cfg(test)]
pub fn mpris_artwork_file(uri: &str) -> Option<gtk4::gio::File> {
    let file = if uri.starts_with('/') {
        gtk4::gio::File::for_path(uri)
    } else if uri.starts_with("file://")
        || uri.starts_with("http://")
        || uri.starts_with("https://")
    {
        gtk4::gio::File::for_uri(uri)
    } else {
        return None;
    };
    Some(file)
}

pub type HttpArtCache = std::sync::Mutex<std::collections::VecDeque<(String, Vec<u8>)>>;
pub static MPRIS_HTTP_ART_CACHE: std::sync::OnceLock<HttpArtCache> = std::sync::OnceLock::new();

pub fn mpris_http_cache() -> &'static HttpArtCache {
    MPRIS_HTTP_ART_CACHE.get_or_init(|| std::sync::Mutex::new(std::collections::VecDeque::new()))
}

pub fn decode_file_uri_path(uri: &str) -> String {
    let raw = uri.strip_prefix("file://").unwrap_or(uri);
    let mut out = Vec::with_capacity(raw.len());
    let bytes = raw.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && let Ok(hex) = std::str::from_utf8(&bytes[i + 1..i + 3])
            && let Ok(v) = u8::from_str_radix(hex, 16)
        {
            out.push(v);
            i += 3;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Decodes a `data:image/...;base64,...` URI into raw image bytes without
/// external dependencies.
pub fn decode_data_image_uri(uri: &str) -> Option<Vec<u8>> {
    let rest = uri.strip_prefix("data:image/")?;
    let (meta, payload) = rest.split_once(',')?;
    if !meta.contains(";base64") {
        return None;
    }
    let mut out = Vec::with_capacity(payload.len() * 3 / 4);
    let mut buf = 0u32;
    let mut bits = 0u8;
    for b in payload.bytes() {
        let val = match b {
            b'A'..=b'Z' => b - b'A',
            b'a'..=b'z' => b - b'a' + 26,
            b'0'..=b'9' => b - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            b'=' => break,
            b'\r' | b'\n' | b' ' | b'\t' => continue,
            _ => return None,
        };
        buf = (buf << 6) | u32::from(val);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((buf >> bits) as u8);
            buf &= (1u32 << bits) - 1;
        }
    }
    (!out.is_empty()).then_some(out)
}

/// Decodes PNG/JPEG/WebP artwork bytes into RGBA8 pixels using the Rust `image`
/// crate so WebP covers from browsers (YouTube/Navidrome/Firefox/Zen) never fail
/// silently in `gdk-pixbuf`.
pub fn decode_artwork_bytes_to_rgba(bytes: &[u8]) -> Option<(Vec<u8>, u32, u32)> {
    let reader = image::ImageReader::new(std::io::Cursor::new(bytes))
        .with_guessed_format()
        .ok()?;
    let dyn_img = reader.decode().ok()?;
    let rgba = dyn_img.to_rgba8();
    let (w, h) = rgba.dimensions();
    if w == 0 || h == 0 {
        return None;
    }
    Some((rgba.into_raw(), w, h))
}

pub fn decode_artwork_bytes_to_pixbuf(bytes: &[u8]) -> Option<Pixbuf> {
    let (raw, w, h) = decode_artwork_bytes_to_rgba(bytes)?;
    let glib_bytes = glib::Bytes::from_owned(raw);
    Some(Pixbuf::from_bytes(
        &glib_bytes,
        gtk4::gdk_pixbuf::Colorspace::Rgb,
        true,
        8,
        w as i32,
        h as i32,
        (w * 4) as i32,
    ))
}

/// Computes a cache key for an MPRIS `artUrl`. For local `file://` or absolute
/// paths, includes `(mtime, len)` because Firefox/Zen often overwrite the same
/// temporary file path in `/tmp/firefox-mpris/` when tracks change.
pub fn artwork_cache_key(uri: &str) -> String {
    let trimmed = uri.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    if trimmed.starts_with('/') || trimmed.starts_with("file://") {
        let path = decode_file_uri_path(trimmed);
        if let Ok(meta) = std::fs::metadata(&path) {
            let mtime = meta
                .modified()
                .ok()
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map(|d| d.as_nanos())
                .unwrap_or(0);
            return format!("{trimmed}#{mtime}:{}", meta.len());
        }
    }
    trimmed.to_string()
}

pub fn fetch_http_art_bytes(uri: &str) -> Option<Vec<u8>> {
    if let Ok(guard) = mpris_http_cache().lock()
        && let Some((_, bytes)) = guard.iter().find(|(u, _)| u == uri)
    {
        return Some(bytes.clone());
    }
    let config = ureq::Agent::config_builder()
        .timeout_global(Some(std::time::Duration::from_secs(5)))
        .build();
    let agent: ureq::Agent = config.into();
    let resp = agent
        .get(uri)
        .header(
            "User-Agent",
            "Mozilla/5.0 (X11; Linux x86_64; rv:133.0) Gecko/20100101 Firefox/133.0",
        )
        .call()
        .ok()?;
    let mut buf = Vec::new();
    use std::io::Read;
    resp.into_body()
        .into_reader()
        .take(8 * 1024 * 1024)
        .read_to_end(&mut buf)
        .ok()?;
    if buf.is_empty() {
        return None;
    }
    if let Ok(mut guard) = mpris_http_cache().lock() {
        if guard.len() >= 8 {
            guard.pop_front();
        }
        guard.push_back((uri.to_string(), buf.clone()));
    }
    Some(buf)
}

pub async fn load_mpris_artwork(uri: &str, size: i32) -> Option<Pixbuf> {
    let pb = load_mpris_artwork_preserve_aspect(uri).await?;
    let w = pb.width();
    let h = pb.height();
    if w <= 0 || h <= 0 || size <= 0 {
        return Some(pb);
    }
    // Scale proportionally so the shorter side matches `size` (never squashing!).
    let min_side = w.min(h);
    if min_side <= size {
        return Some(pb);
    }
    let scale = f64::from(size) / f64::from(min_side);
    let nw = (f64::from(w) * scale).round().max(1.0) as i32;
    let nh = (f64::from(h) * scale).round().max(1.0) as i32;
    pb.scale_simple(nw, nh, gtk4::gdk_pixbuf::InterpType::Bilinear)
}

pub async fn load_mpris_artwork_preserve_aspect(uri: &str) -> Option<Pixbuf> {
    if uri.starts_with("data:image/") {
        let bytes = decode_data_image_uri(uri)?;
        if let Some(pb) = decode_artwork_bytes_to_pixbuf(&bytes) {
            return Some(pb);
        }
        let stream = gtk4::gio::MemoryInputStream::from_bytes(&glib::Bytes::from_owned(bytes));
        return Pixbuf::from_stream_future(&stream).await.ok();
    }
    if uri.starts_with("http://") || uri.starts_with("https://") {
        let uri_s = uri.to_string();
        let (tx, rx) = tokio::sync::oneshot::channel();
        std::thread::spawn(move || {
            let _ = tx.send(fetch_http_art_bytes(&uri_s));
        });
        let bytes = rx.await.ok()??;
        if let Some(pb) = decode_artwork_bytes_to_pixbuf(&bytes) {
            return Some(pb);
        }
        let stream = gtk4::gio::MemoryInputStream::from_bytes(&glib::Bytes::from_owned(bytes));
        return Pixbuf::from_stream_future(&stream).await.ok();
    }
    if uri.starts_with('/') || uri.starts_with("file://") {
        let path = decode_file_uri_path(uri);
        if let Ok(bytes) = std::fs::read(&path)
            && let Some(pb) = decode_artwork_bytes_to_pixbuf(&bytes)
        {
            return Some(pb);
        }
        let file = gtk4::gio::File::for_path(&path);
        let stream = file.read_future(glib::Priority::DEFAULT).await.ok()?;
        return Pixbuf::from_stream_future(&stream).await.ok();
    }
    None
}
