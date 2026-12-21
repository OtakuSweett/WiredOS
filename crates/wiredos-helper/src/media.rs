//! Native media subcommands isolated inside `wiredos-helper` (zero GStreamer,
//! zero zbar): V4L2 webcam capture via pure Rust `ioctl`, NVDEC-first video
//! decoding, NVENC-first MP4 recording, and native `libpipewire-0.3` portal
//! capture.

#[path = "v4l2_cam.rs"]
mod v4l2_cam;

use image::{ImageBuffer, Rgba};
use std::ffi::{CString, c_char, c_int, c_void};
use std::io::{self, Write};
use std::path::Path;
use std::process::ExitCode;

type FrameCb =
    unsafe extern "C" fn(w: u32, h: u32, rgba: *const u8, len: usize, ctx: *mut c_void) -> c_int;

unsafe extern "C" {
    fn wiredos_video_thumb(
        path: *const c_char,
        max_dim: u32,
        cb: FrameCb,
        cb_ctx: *mut c_void,
    ) -> c_int;
    fn wiredos_video_stream(path: *const c_char, cb: FrameCb, cb_ctx: *mut c_void) -> c_int;
    fn wiredos_record_pipe(width: u32, height: u32, fps: u32, path: *const c_char) -> c_int;
    fn wiredos_record_portal(fd: c_int, node_id: u32, path: *const c_char) -> c_int;
}

fn write_frame(stdout: &mut io::StdoutLock<'_>, w: u32, h: u32, data: &[u8]) -> io::Result<()> {
    let mut hdr = [0u8; 12];
    hdr[0..4].copy_from_slice(&w.to_le_bytes());
    hdr[4..8].copy_from_slice(&h.to_le_bytes());
    hdr[8..12].copy_from_slice(&(data.len() as u32).to_le_bytes());
    stdout.write_all(&hdr)?;
    stdout.write_all(data)?;
    stdout.flush()
}

struct ThumbCtx {
    dest: String,
}

unsafe extern "C" fn save_thumb_cb(
    w: u32,
    h: u32,
    rgba: *const u8,
    len: usize,
    ctx: *mut c_void,
) -> c_int {
    if rgba.is_null() || ctx.is_null() || w == 0 || h == 0 {
        return -1;
    }
    let needed = (w as usize).saturating_mul(h as usize).saturating_mul(4);
    if len < needed {
        return -1;
    }
    let data = unsafe { std::slice::from_raw_parts(rgba, needed) };
    let thumb = unsafe { &*(ctx as *const ThumbCtx) };
    let Some(img) = ImageBuffer::<Rgba<u8>, Vec<u8>>::from_raw(w, h, data.to_vec()) else {
        return -1;
    };
    let tmp = format!("{}.tmp", thumb.dest);
    if img.save_with_format(&tmp, image::ImageFormat::Png).is_err() {
        let _ = std::fs::remove_file(&tmp);
        return -1;
    }
    if std::fs::rename(&tmp, &thumb.dest).is_err() {
        let _ = std::fs::remove_file(&tmp);
        return -1;
    }
    0
}

unsafe extern "C" fn stream_frame_cb(
    w: u32,
    h: u32,
    rgba: *const u8,
    len: usize,
    _ctx: *mut c_void,
) -> c_int {
    if rgba.is_null() || w == 0 || h == 0 || len == 0 {
        return 0;
    }
    let data = unsafe { std::slice::from_raw_parts(rgba, len) };
    let out = io::stdout();
    let mut lock = out.lock();
    if write_frame(&mut lock, w, h, data).is_err() {
        1
    } else {
        0
    }
}

/// Extracts a single video frame around t=1s (NVDEC-first, software fallback),
/// scales it down to `max_dim`, and writes a PNG atomically to `dest`.
pub fn run_video_thumb(src: &str, dest: &str, max_dim: u32) -> ExitCode {
    if !Path::new(src).is_file() {
        return ExitCode::FAILURE;
    }
    let dest_path = Path::new(dest);
    if let Some(parent) = dest_path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let Ok(csrc) = CString::new(src) else {
        return ExitCode::FAILURE;
    };
    let ctx = ThumbCtx {
        dest: dest.to_owned(),
    };
    let rc = unsafe {
        wiredos_video_thumb(
            csrc.as_ptr(),
            max_dim,
            save_thumb_cb,
            (&raw const ctx) as *mut c_void,
        )
    };
    if rc == 0 {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

/// Streams raw BGRx webcam frames (`[w:u32][h:u32][len:u32][data]`) to stdout
/// via native Linux V4L2 `ioctl` + `mmap`.
pub fn run_camera_feed() -> ExitCode {
    let res = v4l2_cam::run_camera_feed(|w, h, bgrx| {
        let out = io::stdout();
        let mut lock = out.lock();
        write_frame(&mut lock, w, h, bgrx)
    });
    match res {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("camera-feed: {e}");
            ExitCode::FAILURE
        }
    }
}

/// Streams decoded RGBA frames from a looping video wallpaper to stdout using
/// `[w:u32][h:u32][len:u32][RGBA]` (NVDEC-first, software fallback).
pub fn run_video_stream(path: &str) -> ExitCode {
    if !Path::new(path).is_file() {
        return ExitCode::FAILURE;
    }
    let Ok(cpath) = CString::new(path) else {
        return ExitCode::FAILURE;
    };
    let rc = unsafe { wiredos_video_stream(cpath.as_ptr(), stream_frame_cb, std::ptr::null_mut()) };
    if rc == 0 {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

/// Reads raw RGBA frames (`width * height * 4` bytes each) from stdin and
/// encodes them into an MP4 file (NVENC-first, libx264/libopenh264 fallback).
pub fn run_record_pipe(
    width: u32,
    height: u32,
    fps: u32,
    path: &str,
    _audio_out: bool,
    _audio_in: bool,
) -> ExitCode {
    if let Some(parent) = Path::new(path).parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let Ok(cpath) = CString::new(path) else {
        return ExitCode::FAILURE;
    };
    let rc = unsafe { wiredos_record_pipe(width, height, fps, cpath.as_ptr()) };
    if rc == 0 {
        ExitCode::SUCCESS
    } else {
        eprintln!("record-pipe failed");
        ExitCode::FAILURE
    }
}

/// Records from an inherited PipeWire fd + node id via `libpipewire-0.3`
/// directly into an MP4 container (NVENC-first, libx264/libopenh264 fallback).
pub fn run_record_portal(
    fd: i32,
    node_id: u32,
    path: &str,
    _audio_out: bool,
    _audio_in: bool,
) -> ExitCode {
    if let Some(parent) = Path::new(path).parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let Ok(cpath) = CString::new(path) else {
        return ExitCode::FAILURE;
    };
    let rc = unsafe { wiredos_record_portal(fd, node_id, cpath.as_ptr()) };
    if rc == 0 {
        ExitCode::SUCCESS
    } else {
        eprintln!("record-portal failed");
        ExitCode::FAILURE
    }
}
