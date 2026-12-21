use image::{DynamicImage, Rgb, RgbImage, Rgba, RgbaImage};
use libwayshot::{OutputInfo, WayshotConnection};
use std::error::Error;
use std::path::Path;

/// Supported Wayland SHM pixel formats whose `X` / alpha byte must be flattened
/// to opaque `0xFF` when producing desktop captures.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ShmFormat {
    Xrgb8888,
    Xbgr8888,
    Argb8888,
    Abgr8888,
    Xrgb2101010,
    Xbgr2101010,
}

fn convert_10_to_8(channel: u32) -> u8 {
    ((channel >> 2) & 0xFF) as u8
}

/// Converts a raw little-endian Wayland SHM buffer into an opaque `RgbaImage`
/// (`alpha = 0xFF`) with exact `R, G, B` channel ordering.
pub fn shm_to_opaque_rgba(
    format: ShmFormat,
    data: &[u8],
    width: u32,
    height: u32,
) -> Option<RgbaImage> {
    let pixel_count = (width as usize).checked_mul(height as usize)?;
    let expected_len = pixel_count.checked_mul(4)?;
    if data.len() < expected_len {
        return None;
    }
    let mut out = Vec::with_capacity(expected_len);
    for chunk in data[..expected_len].chunks_exact(4) {
        let (r, g, b) = match format {
            ShmFormat::Xrgb8888 | ShmFormat::Argb8888 => (chunk[2], chunk[1], chunk[0]),
            ShmFormat::Xbgr8888 | ShmFormat::Abgr8888 => (chunk[0], chunk[1], chunk[2]),
            ShmFormat::Xrgb2101010 => {
                let px = u32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]);
                (
                    convert_10_to_8(px >> 20),
                    convert_10_to_8(px >> 10),
                    convert_10_to_8(px),
                )
            }
            ShmFormat::Xbgr2101010 => {
                let px = u32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]);
                (
                    convert_10_to_8(px),
                    convert_10_to_8(px >> 10),
                    convert_10_to_8(px >> 20),
                )
            }
        };
        out.extend_from_slice(&[r, g, b, 0xFF]);
    }
    RgbaImage::from_raw(width, height, out)
}

/// Forces every pixel in a desktop capture to be fully opaque (`alpha = 0xFF`).
/// `libwayshot` preserves raw `X` / alpha bytes for `XRGB8888` / `XBGR8888`
/// frames, which causes transparent PNGs and blank regions after `overlay`.
pub fn force_opaque_rgba(image: DynamicImage) -> DynamicImage {
    let mut rgba = image.into_rgba8();
    for pixel in rgba.pixels_mut() {
        pixel[3] = 0xFF;
    }
    DynamicImage::ImageRgba8(rgba)
}

/// Extracts an opaque 24-bit `RgbImage` (no alpha channel) without blending or
/// discarding RGB values when the source `X` / alpha byte was `0x00`.
pub fn to_opaque_rgb8(image: &DynamicImage) -> RgbImage {
    match image {
        DynamicImage::ImageRgb8(rgb) => rgb.clone(),
        other => {
            let rgba = other.to_rgba8();
            let (w, h) = rgba.dimensions();
            let mut rgb = RgbImage::new(w, h);
            for (src, dst) in rgba.pixels().zip(rgb.pixels_mut()) {
                *dst = Rgb([src[0], src[1], src[2]]);
            }
            rgb
        }
    }
}

pub fn checked_region(x: i64, y: i64, width: i64, height: i64) -> Option<(i32, i32, u32, u32)> {
    if width <= 0 || height <= 0 {
        return None;
    }
    Some((
        i32::try_from(x).ok()?,
        i32::try_from(y).ok()?,
        u32::try_from(width).ok()?,
        u32::try_from(height).ok()?,
    ))
}

pub fn crop_global_region(
    canvas: &DynamicImage,
    min_x: i32,
    min_y: i32,
    x: i32,
    y: i32,
    width: u32,
    height: u32,
) -> DynamicImage {
    let crop_x = x.saturating_sub(min_x).max(0) as u32;
    let crop_y = y.saturating_sub(min_y).max(0) as u32;
    let crop_width = width.min(canvas.width().saturating_sub(crop_x));
    let crop_height = height.min(canvas.height().saturating_sub(crop_y));
    canvas.crop_imm(crop_x, crop_y, crop_width, crop_height)
}

/// Maps a logical point within an output to physical pixel coordinates (handles fractional scaling).
pub fn map_logical_to_physical(
    local_x: f64,
    local_y: f64,
    logical_w: u32,
    logical_h: u32,
    phys_w: u32,
    phys_h: u32,
) -> (u32, u32) {
    if logical_w == 0 || logical_h == 0 || phys_w == 0 || phys_h == 0 {
        return (0, 0);
    }
    let px = ((local_x / f64::from(logical_w)) * f64::from(phys_w))
        .floor()
        .clamp(0.0, f64::from(phys_w.saturating_sub(1))) as u32;
    let py = ((local_y / f64::from(logical_h)) * f64::from(phys_h))
        .floor()
        .clamp(0.0, f64::from(phys_h.saturating_sub(1))) as u32;
    (px, py)
}

fn capture_raw_output(
    connection: &WayshotConnection,
    output: &OutputInfo,
) -> Result<DynamicImage, Box<dyn Error>> {
    let mut image = force_opaque_rgba(connection.screenshot_single_output(output, false)?);
    let logical_width = output.logical_region.inner.size.width;
    let logical_height = output.logical_region.inner.size.height;
    if logical_width > 0
        && logical_height > 0
        && (image.width() > image.height()) != (logical_width > logical_height)
    {
        image = match format!("{:?}", output.transform).as_str() {
            "_90" => image::imageops::rotate90(&image).into(),
            "_270" => image::imageops::rotate270(&image).into(),
            "Flipped90" => {
                let flipped = image::imageops::flip_horizontal(&image);
                image::imageops::rotate90(&flipped).into()
            }
            "Flipped270" => {
                let flipped = image::imageops::flip_horizontal(&image);
                image::imageops::rotate270(&flipped).into()
            }
            _ => image,
        };
    }
    Ok(image)
}

fn capture_output(
    connection: &WayshotConnection,
    output: &OutputInfo,
) -> Result<DynamicImage, Box<dyn Error>> {
    let mut image = capture_raw_output(connection, output)?;
    let logical_width = output.logical_region.inner.size.width;
    let logical_height = output.logical_region.inner.size.height;
    if logical_width > 0
        && logical_height > 0
        && (image.width() != logical_width || image.height() != logical_height)
    {
        image = image::imageops::resize(
            &image,
            logical_width,
            logical_height,
            image::imageops::FilterType::Lanczos3,
        )
        .into();
    }
    Ok(image)
}

/// Captures a single output at native physical resolution (no downscale), or all outputs.
pub fn capture_frame_raw(output_name: Option<&str>) -> Result<DynamicImage, Box<dyn Error>> {
    let connection = WayshotConnection::new()?;
    if let Some(name) = output_name.filter(|n| !n.is_empty()) {
        let output = connection
            .get_all_outputs()
            .iter()
            .find(|o| o.name == name)
            .ok_or_else(|| format!("Wayland output not found: {name}"))?;
        capture_raw_output(&connection, output)
    } else {
        Ok(capture_all(&connection)?.0)
    }
}

/// Picks one unscaled physical pixel from the output containing logical global `(x, y)`.
pub fn pick_pixel(x: i64, y: i64) -> Result<(u8, u8, u8), Box<dyn Error>> {
    let connection = WayshotConnection::new()?;
    let output = connection
        .get_all_outputs()
        .iter()
        .find(|o| {
            let r = o.logical_region.inner;
            let ox = i64::from(r.position.x);
            let oy = i64::from(r.position.y);
            let ow = i64::from(r.size.width);
            let oh = i64::from(r.size.height);
            x >= ox && x < ox + ow && y >= oy && y < oy + oh
        })
        .ok_or("pixel is outside every output")?;
    let r = output.logical_region.inner;
    let image = capture_raw_output(&connection, output)?.to_rgba8();
    let (px, py) = map_logical_to_physical(
        (x - i64::from(r.position.x)) as f64,
        (y - i64::from(r.position.y)) as f64,
        r.size.width,
        r.size.height,
        image.width(),
        image.height(),
    );
    let [red, green, blue, _] = image
        .get_pixel_checked(px, py)
        .ok_or("mapped pixel out of bounds")?
        .0;
    Ok((red, green, blue))
}

fn capture_all(connection: &WayshotConnection) -> Result<(DynamicImage, i32, i32), Box<dyn Error>> {
    let outputs = connection.get_all_outputs();
    if outputs.is_empty() {
        return Err("No Wayland outputs available".into());
    }

    let (mut min_x, mut min_y) = (i32::MAX, i32::MAX);
    let (mut max_x, mut max_y) = (i32::MIN, i32::MIN);
    for output in outputs {
        let region = output.logical_region.inner;
        min_x = min_x.min(region.position.x);
        min_y = min_y.min(region.position.y);
        max_x = max_x.max(region.position.x.saturating_add(region.size.width as i32));
        max_y = max_y.max(region.position.y.saturating_add(region.size.height as i32));
    }

    let width = max_x.saturating_sub(min_x).max(1) as u32;
    let height = max_y.saturating_sub(min_y).max(1) as u32;
    let mut canvas =
        DynamicImage::ImageRgba8(RgbaImage::from_pixel(width, height, Rgba([0, 0, 0, 0xFF])));
    for output in outputs {
        let image = capture_output(connection, output)?;
        let position = output.logical_region.inner.position;
        image::imageops::replace(
            &mut canvas,
            &image,
            i64::from(position.x.saturating_sub(min_x)),
            i64::from(position.y.saturating_sub(min_y)),
        );
    }
    Ok((canvas, min_x, min_y))
}

pub fn capture(
    output_name: Option<&str>,
    region: Option<(i32, i32, u32, u32)>,
) -> Result<DynamicImage, Box<dyn Error>> {
    capture_with(&WayshotConnection::new()?, output_name, region)
}

/// Same as [`capture`] but reuses an open connection (screen recording hot path).
pub fn capture_with(
    connection: &WayshotConnection,
    output_name: Option<&str>,
    region: Option<(i32, i32, u32, u32)>,
) -> Result<DynamicImage, Box<dyn Error>> {
    if output_name.is_none_or(str::is_empty)
        && let Some((rx, ry, rw, rh)) = region
    {
        let rx0 = i64::from(rx);
        let ry0 = i64::from(ry);
        let rx1 = rx0.saturating_add(i64::from(rw));
        let ry1 = ry0.saturating_add(i64::from(rh));
        if let Some(output) = connection.get_all_outputs().iter().find(|o| {
            let r = o.logical_region.inner;
            let mx0 = i64::from(r.position.x);
            let my0 = i64::from(r.position.y);
            let mx1 = mx0.saturating_add(i64::from(r.size.width));
            let my1 = my0.saturating_add(i64::from(r.size.height));
            rx0 >= mx0 && ry0 >= my0 && rx1 <= mx1 && ry1 <= my1
        }) {
            let r = output.logical_region.inner;
            let raw = capture_raw_output(connection, output)?;
            let mon = (
                r.position.x,
                r.position.y,
                r.size.width as i32,
                r.size.height as i32,
            );
            if let Some((cx, cy, cw, ch)) =
                physical_crop_rect((rx, ry, rw, rh), mon, (raw.width(), raw.height()))
            {
                return Ok(raw.crop_imm(cx, cy, cw, ch));
            }
        }
    }

    let (mut canvas, min_x, min_y) = if let Some(name) = output_name.filter(|name| !name.is_empty())
    {
        let output = connection
            .get_all_outputs()
            .iter()
            .find(|output| output.name == name)
            .ok_or_else(|| format!("Wayland output not found: {name}"))?;
        let image = capture_output(connection, output)?;
        (
            image,
            output.logical_region.inner.position.x,
            output.logical_region.inner.position.y,
        )
    } else {
        capture_all(connection)?
    };

    if let Some((x, y, width, height)) = region {
        canvas = crop_global_region(&canvas, min_x, min_y, x, y, width, height);
        if canvas.width() == 0 || canvas.height() == 0 {
            return Err("Screenshot region is outside every output".into());
        }
    }
    Ok(canvas)
}

/// Antialiased corner-radius alpha mask, ported 1:1 from the daemon's inline
/// radius loop in the `screenshot.capture` handler (0.5px feather band).
/// Shared between the daemon fallback path and the shell worker that encodes
/// frozen-buffer crops (Tanda 1), so both routes produce identical pixels.
pub fn apply_corner_radius(rgba: &mut image::RgbaImage, radius: u32) {
    let (iw, ih) = rgba.dimensions();
    let r = radius.min(iw / 2).min(ih / 2) as f32;
    if r <= 0.0 {
        return;
    }
    for py in 0..ih {
        for px in 0..iw {
            let dx = if (px as f32) < r {
                r - px as f32 - 0.5
            } else if (px as f32) >= iw as f32 - r {
                px as f32 - (iw as f32 - r) + 0.5
            } else {
                0.0
            };
            let dy = if (py as f32) < r {
                r - py as f32 - 0.5
            } else if (py as f32) >= ih as f32 - r {
                py as f32 - (ih as f32 - r) + 0.5
            } else {
                0.0
            };
            if dx > 0.0 && dy > 0.0 {
                let dist = (dx * dx + dy * dy).sqrt();
                if dist > r + 0.5 {
                    rgba.get_pixel_mut(px, py)[3] = 0;
                } else if dist > r - 0.5 {
                    let alpha = ((r + 0.5 - dist) * 255.0).clamp(0.0, 255.0) as u8;
                    let p = rgba.get_pixel_mut(px, py);
                    p[3] = ((p[3] as u16 * alpha as u16) / 255) as u8;
                }
            }
        }
    }
}

/// Physical-pixel crop rectangle of a global-logical `region` inside one
/// monitor whose logical rect is (`mon_x`, `mon_y`, `mon_w`, `mon_h`) and
/// whose frozen screencopy buffer is `buf_w`×`buf_h` physical pixels.
/// Fractional-scale aware (buffer/logical ratio). Returns `None` when the
/// region does not intersect the monitor or the geometry is degenerate.
// Used by the shell's frozen-crop worker; unused inside the daemon binary.
pub fn physical_crop_rect(
    region: (i32, i32, u32, u32),
    mon: (i32, i32, i32, i32),
    buf: (u32, u32),
) -> Option<(u32, u32, u32, u32)> {
    let (rx, ry, rw, rh) = region;
    let (mx, my, mw, mh) = mon;
    if mw <= 0 || mh <= 0 || buf.0 == 0 || buf.1 == 0 || rw == 0 || rh == 0 {
        return None;
    }
    let rx0 = i64::from(rx);
    let rx1 = rx0.saturating_add(i64::from(rw));
    let ry0 = i64::from(ry);
    let ry1 = ry0.saturating_add(i64::from(rh));
    let mx0 = i64::from(mx);
    let mx1 = mx0.saturating_add(i64::from(mw));
    let my0 = i64::from(my);
    let my1 = my0.saturating_add(i64::from(mh));
    let ix0 = rx0.max(mx0);
    let iy0 = ry0.max(my0);
    let ix1 = rx1.min(mx1);
    let iy1 = ry1.min(my1);
    if ix1 <= ix0 || iy1 <= iy0 {
        return None;
    }
    let sx = f64::from(buf.0) / f64::from(mw);
    let sy = f64::from(buf.1) / f64::from(mh);
    let px0 = ((f64::from((ix0 - mx0) as i32)) * sx)
        .floor()
        .clamp(0.0, f64::from(buf.0 - 1)) as u32;
    let py0 = ((f64::from((iy0 - my0) as i32)) * sy)
        .floor()
        .clamp(0.0, f64::from(buf.1 - 1)) as u32;
    let px1 = ((f64::from((ix1 - mx0) as i32)) * sx)
        .ceil()
        .min(f64::from(buf.0)) as u32;
    let py1 = ((f64::from((iy1 - my0) as i32)) * sy)
        .ceil()
        .min(f64::from(buf.1)) as u32;
    if px1 <= px0 || py1 <= py0 {
        return None;
    }
    Some((px0, py0, px1 - px0, py1 - py0))
}

pub fn release_frames(directory: &Path, daemon_pid: u32) -> usize {
    let prefix = format!("wiredos_frame_{daemon_pid}_");
    std::fs::read_dir(directory)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|entry| {
            let path = entry.path();
            entry.file_name().to_string_lossy().starts_with(&prefix)
                && path.extension().is_some_and(|extension| extension == "png")
        })
        .filter(|entry| std::fs::remove_file(entry.path()).is_ok())
        .count()
}

#[cfg(test)]
#[path = "../../test/wayland_screenshot/tests.rs"]
mod tests;
