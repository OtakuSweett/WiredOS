//! Video wallpaper players delegated to ephemeral `wiredos-helper video-stream`
//! so `wiredos-shell` links zero `libgstreamer` libraries.

use super::tint::TintFrame;
use super::*;
use std::io::Read;
use std::process::{Child, Command, Stdio};

fn spawn_video_stream(
    path: &Path,
    frame_slot: Arc<Mutex<Option<TintFrame>>>,
    frame_gen: Arc<AtomicU64>,
) -> Result<Child, String> {
    let mut child = Command::new(crate::shared::paths::helper_binary())
        .arg("video-stream")
        .arg(path)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| e.to_string())?;
    let mut stdout = child
        .stdout
        .take()
        .ok_or_else(|| "video-stream stdout missing".to_owned())?;
    std::thread::Builder::new()
        .name("wallpaper-video".to_owned())
        .spawn(move || {
            let mut hdr = [0u8; 12];
            while stdout.read_exact(&mut hdr).is_ok() {
                let w = u32::from_le_bytes([hdr[0], hdr[1], hdr[2], hdr[3]]) as i32;
                let h = u32::from_le_bytes([hdr[4], hdr[5], hdr[6], hdr[7]]) as i32;
                let len = u32::from_le_bytes([hdr[8], hdr[9], hdr[10], hdr[11]]) as usize;
                if w <= 0 || h <= 0 || len == 0 || len > 64 * 1024 * 1024 {
                    break;
                }
                let mut rgba = vec![0u8; len];
                if stdout.read_exact(&mut rgba).is_err() {
                    break;
                }
                if let Ok(mut guard) = frame_slot.lock() {
                    *guard = Some(TintFrame {
                        width: w,
                        height: h,
                        stride: w * 4,
                        rgba,
                    });
                }
                frame_gen.fetch_add(1, Ordering::Relaxed);
            }
        })
        .map_err(|e| e.to_string())?;
    Ok(child)
}

pub(super) struct VideoPlayer {
    child: Child,
    poll: Option<glib::SourceId>,
}

impl VideoPlayer {
    pub(super) fn start(path: &Path, picture: &Picture) -> Result<Self, String> {
        let frame_slot: Arc<Mutex<Option<TintFrame>>> = Arc::new(Mutex::new(None));
        let frame_gen = Arc::new(AtomicU64::new(0));
        let child = spawn_video_stream(path, Arc::clone(&frame_slot), Arc::clone(&frame_gen))?;
        let last_seen = Cell::new(0u64);
        let pic = picture.clone();
        let poll = glib::timeout_add_local(std::time::Duration::from_millis(16), move || {
            let cur = frame_gen.load(Ordering::Relaxed);
            if cur != last_seen.get() {
                last_seen.set(cur);
                let frame = frame_slot.lock().ok().and_then(|mut g| g.take());
                if let Some(f) = frame {
                    let bytes = glib::Bytes::from_owned(f.rgba);
                    let tex = gdk::MemoryTexture::new(
                        f.width,
                        f.height,
                        gdk::MemoryFormat::R8g8b8a8,
                        &bytes,
                        f.stride as usize,
                    );
                    pic.set_paintable(Some(&tex));
                }
            }
            glib::ControlFlow::Continue
        });
        Ok(Self {
            child,
            poll: Some(poll),
        })
    }

    fn stop(mut self) {
        if let Some(src) = self.poll.take() {
            src.remove();
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// Video wallpaper pipeline for the tint route: decoded frames arrive from
/// `wiredos-helper video-stream` instead of an in-process GStreamer pipeline.
pub(super) struct TintVideo {
    child: Child,
}

impl TintVideo {
    pub(super) fn start(
        path: &Path,
        frame_slot: Arc<Mutex<Option<TintFrame>>>,
        frame_gen: Arc<AtomicU64>,
    ) -> Result<Self, String> {
        let child = spawn_video_stream(path, frame_slot, frame_gen)?;
        Ok(Self { child })
    }

    pub(super) fn stop(mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

pub(super) fn stop_video(player: &mut Option<VideoPlayer>) {
    if let Some(p) = player.take() {
        p.stop();
    }
}
