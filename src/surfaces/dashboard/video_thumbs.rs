//! Miniaturas de vídeo de la pestaña de fondos (caché determinista,
use super::*;
#[cfg_attr(not(test), allow(dead_code))]
pub fn format_pomodoro_secs(secs: u32) -> String {
    format!("{:02}:{:02}", secs / 60, secs % 60)
}

pub fn video_thumbnail_cache_path(video_path: &Path) -> Option<PathBuf> {
    let home = std::env::var_os("HOME")?;
    let dir = PathBuf::from(home).join(".cache/wiredos/desktop_thumbnails");
    let stem = video_path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("video");
    let mut hash: u64 = 0xcbf29ce484222325;
    for b in video_path.to_string_lossy().as_bytes() {
        hash ^= u64::from(*b);
        hash = hash.wrapping_mul(0x100000001b3);
    }
    Some(dir.join(format!("{stem}_{hash:016x}.png")))
}

pub fn find_existing_video_thumbnail(video_path: &Path) -> Option<PathBuf> {
    if let Some(hashed) = video_thumbnail_cache_path(video_path)
        && hashed.exists()
    {
        return Some(hashed);
    }
    let home = std::env::var_os("HOME")?;
    let dir = PathBuf::from(home).join(".cache/wiredos/desktop_thumbnails");
    let stem = video_path.file_stem().and_then(|s| s.to_str())?;
    for ext in ["png", "jpg"] {
        let cand = dir.join(format!("{stem}.{ext}"));
        if cand.exists() {
            return Some(cand);
        }
    }
    None
}

pub struct VideoThumbJob {
    pub video_path: PathBuf,
    pub cache_path: PathBuf,
    pub done_tx: std::sync::mpsc::Sender<bool>,
}

pub fn enqueue_video_thumbnail(
    video_path: PathBuf,
    cache_path: PathBuf,
    pic_w: glib::WeakRef<Picture>,
    badge_w: glib::WeakRef<Label>,
    btn_w: glib::WeakRef<Button>,
) {
    static WORKER: std::sync::OnceLock<std::sync::mpsc::Sender<VideoThumbJob>> =
        std::sync::OnceLock::new();
    let tx = WORKER.get_or_init(|| {
        let (tx, rx) = std::sync::mpsc::channel::<VideoThumbJob>();
        // If the spawn ever fails, `rx` is dropped with the failed closure,
        // so `tx.send` below fails and callers bail out immediately — no
        // thumbnail, but no hang either.
        if std::thread::Builder::new()
            .name("wiredos-video-thumb".to_string())
            .spawn(move || {
                while let Ok(job) = rx.recv() {
                    let ok = if job.cache_path.exists() {
                        true
                    } else {
                        extract_video_thumbnail_to_cache(&job.video_path, &job.cache_path, 160)
                    };
                    let _ = job.done_tx.send(ok && job.cache_path.exists());
                }
            })
            .is_err()
        {
            eprintln!("[wiredos] Failed to spawn video thumbnail worker; thumbnails disabled.");
        }
        tx
    });
    let (done_tx, done_rx) = std::sync::mpsc::channel::<bool>();
    if tx
        .send(VideoThumbJob {
            video_path,
            cache_path: cache_path.clone(),
            done_tx,
        })
        .is_err()
    {
        return;
    }
    glib::timeout_add_local(Duration::from_millis(60), move || {
        match done_rx.try_recv() {
            Ok(true) => {
                if let Ok(pb) = Pixbuf::from_file_at_scale(&cache_path, 160, 160, true) {
                    if let Some(pic) = pic_w.upgrade() {
                        let tex = gdk::Texture::for_pixbuf(&pb);
                        pic.set_paintable(Some(&tex));
                    }
                    if let Some(badge) = badge_w.upgrade() {
                        badge.set_visible(false);
                    }
                    if let Some(btn) = btn_w.upgrade() {
                        btn.remove_css_class("dash-wall-video-placeholder");
                    }
                }
                glib::ControlFlow::Break
            }
            Ok(false) | Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                glib::ControlFlow::Break
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => glib::ControlFlow::Continue,
        }
    });
}

pub fn extract_video_thumbnail_to_cache(
    video_path: &Path,
    cache_path: &Path,
    max_dim: i32,
) -> bool {
    if !video_path.is_file() {
        return false;
    }
    let Some(parent) = cache_path.parent() else {
        return false;
    };
    if std::fs::create_dir_all(parent).is_err() {
        return false;
    }
    std::process::Command::new(crate::shared::paths::helper_binary())
        .arg("video-thumb")
        .arg(video_path)
        .arg(cache_path)
        .arg(max_dim.max(0).to_string())
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
        && cache_path.is_file()
}
