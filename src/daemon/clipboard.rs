//! Almacén persistente de portapapeles en disco (`ClipboardStore`/`ClipboardItem`), copiado wl-clipboard y watcher de cambios.
//!
//! comportamiento); la raíz del binario conserva `main()`, el CLI, el
//! bucle IPC y el supervisor.

use crate::*;
use std::os::fd::AsRawFd;
use std::sync::mpsc::sync_channel;
use std::time::Instant;

/// Maximum bytes read from a Wayland offer pipe for text history.
const MAX_READ_TEXT_BYTES: usize = 1024 * 1024;
/// Maximum bytes read from a Wayland offer pipe for image history.
const MAX_READ_IMAGE_BYTES: usize = 8 * 1024 * 1024;
/// Short timeout for reading text from a Wayland/XWayland offer pipe.
const TEXT_READ_TIMEOUT: Duration = Duration::from_millis(500);
/// Bounded timeout for reading images from a Wayland/XWayland offer pipe.
const IMAGE_READ_TIMEOUT: Duration = Duration::from_millis(800);
/// Minimum debounce window for ignoring identical consecutive clipboard hashes.
const DEDUPE_DEBOUNCE: Duration = Duration::from_millis(400);

/// Text MIME types checked in priority order: UTF-8 plain text first, plain text fallback,
/// followed by legacy X11/XWayland atoms only if neither standard MIME is advertised.
const TEXT_MIME_PRIORITY: &[&str] = &[
    "text/plain;charset=utf-8",
    "text/plain",
    "UTF8_STRING",
    "STRING",
    "TEXT",
];

/// Stateful observer-only deduplicator so duplicate consecutive offers or
/// transient re-announcements of the same payload are ignored without ever
/// modifying or reclaiming the active Wayland clipboard.
#[derive(Default)]
struct ObserveDeduper {
    last_hash: Option<String>,
    last_at: Option<Instant>,
}

impl ObserveDeduper {
    fn should_record(&mut self, hash: &str, now: Instant) -> bool {
        if hash.is_empty() {
            return false;
        }
        if let Some(prev) = self.last_hash.as_deref()
            && prev == hash
        {
            // Ignore identical consecutive clipboard payloads (including
            // rapid transient re-offers within the debounce window).
            let _ = self
                .last_at
                .is_some_and(|t| now.duration_since(t) < DEDUPE_DEBOUNCE);
            return false;
        }
        self.last_hash = Some(hash.to_owned());
        self.last_at = Some(now);
        true
    }
}

fn should_skip_offer(mime_types: &[String]) -> bool {
    mime_types.is_empty()
        || mime_types
            .iter()
            .any(|m| m.eq_ignore_ascii_case("x-kde-passwordManagerHint"))
}

pub fn is_text_mime(mime: &str) -> bool {
    mime.starts_with("text/")
        || mime.eq_ignore_ascii_case("UTF8_STRING")
        || mime.eq_ignore_ascii_case("STRING")
        || mime.eq_ignore_ascii_case("TEXT")
}

/// Reads up to `max_bytes` from a Wayland offer pipe without stalling the
/// watcher loop indefinitely on slow or broken XWayland/Wine/Proton clients.
fn read_pipe_bounded(
    source: &mut (impl Read + AsRawFd),
    max_bytes: usize,
    timeout: Duration,
) -> Option<Vec<u8>> {
    let fd = source.as_raw_fd();
    // Set O_NONBLOCK so a stalled producer never hangs read().
    let flags = unsafe { nix::libc::fcntl(fd, nix::libc::F_GETFL) };
    if flags >= 0 {
        unsafe {
            nix::libc::fcntl(fd, nix::libc::F_SETFL, flags | nix::libc::O_NONBLOCK);
        }
    }

    let deadline = Instant::now() + timeout;
    let mut out = Vec::new();
    let mut buf = [0u8; 16384];

    loop {
        if out.len() > max_bytes {
            return None;
        }
        match source.read(&mut buf) {
            Ok(0) => return Some(out),
            Ok(n) => {
                if out.len().saturating_add(n) > max_bytes {
                    return None;
                }
                out.extend_from_slice(&buf[..n]);
            }
            Err(err) if err.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(err) if err.kind() == std::io::ErrorKind::WouldBlock => {
                let remaining = deadline.saturating_duration_since(Instant::now());
                if remaining.is_zero() {
                    return None;
                }
                let mut pfd = nix::libc::pollfd {
                    fd,
                    events: nix::libc::POLLIN,
                    revents: 0,
                };
                let wait_ms = remaining.as_millis().min(i32::MAX as u128) as i32;
                let rc = unsafe { nix::libc::poll(&mut pfd, 1, wait_ms) };
                if rc <= 0 {
                    return None;
                }
            }
            Err(err)
                if matches!(
                    err.kind(),
                    std::io::ErrorKind::BrokenPipe | std::io::ErrorKind::ConnectionReset
                ) =>
            {
                return None;
            }
            Err(_) => return None,
        }
    }
}

enum HistoryJob {
    Text(String),
    Image { bytes: Vec<u8>, mime: String },
}

// Native Persistent Clipboard Store on Disk
#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub struct ClipboardItem {
    pub id: i64,
    pub preview: String,
    pub content: String,
    pub mime_type: String,
    pub is_image: i32,
    pub size: usize,
    pub created_at: i64,
    pub pinned: i32,
    pub alias: String,
    pub display_index: i32,
    pub content_hash: String,
}

pub struct ClipboardStore {
    pub file_path: PathBuf,
    pub items: Vec<ClipboardItem>,
    pub next_id: i64,
}

impl ClipboardStore {
    pub fn load(file_path: PathBuf) -> Self {
        let mut items = Vec::new();
        let mut next_id = 1;
        if let Ok(data) = fs::read_to_string(&file_path)
            && let Ok(loaded) = serde_json::from_str::<Vec<ClipboardItem>>(&data)
        {
            for item in loaded {
                if item.id >= next_id {
                    next_id = item.id + 1;
                }
                items.push(item);
            }
        }
        Self {
            file_path,
            items,
            next_id,
        }
    }

    pub fn save(&self) {
        if let Some(parent) = self.file_path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        if let Ok(json) = serde_json::to_string_pretty(&self.items) {
            let _ = fs::write(&self.file_path, json);
        }
    }

    pub fn add(&mut self, text: &str) -> bool {
        let trimmed = text.trim();
        if trimmed.is_empty() {
            return false;
        }

        if let Some(first) = self.items.first()
            && first.content == text
        {
            return false;
        }

        self.items.retain(|it| it.content != text);

        let preview = if text.chars().count() > 100 {
            format!("{}...", text.chars().take(100).collect::<String>())
        } else {
            text.to_string()
        };

        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis() as i64;

        let hash = simple_hash(text);
        let mime = if text.starts_with("file://") {
            "text/uri-list".to_string()
        } else {
            "text/plain".to_string()
        };

        let item = ClipboardItem {
            id: self.next_id,
            preview,
            content: text.to_string(),
            mime_type: mime,
            is_image: 0,
            size: text.len(),
            created_at: now,
            pinned: 0,
            alias: String::new(),
            display_index: 0,
            content_hash: hash,
        };
        self.next_id += 1;
        self.items.insert(0, item);

        if self.items.len() > 100 {
            let mut unpinned = 0;
            self.items.retain(|it| {
                if it.pinned == 1 {
                    true
                } else {
                    unpinned += 1;
                    unpinned <= 80
                }
            });
        }

        self.save();
        true
    }

    pub fn add_image(
        &mut self,
        image_path: &str,
        mime_type: &str,
        size: usize,
        hash: &str,
    ) -> bool {
        if let Some(first) = self.items.first()
            && first.content_hash == hash
        {
            return false;
        }

        self.items.retain(|it| it.content_hash != hash);

        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis() as i64;

        let item = ClipboardItem {
            id: self.next_id,
            preview: "[Image]".to_string(),
            content: image_path.to_string(),
            mime_type: mime_type.to_string(),
            is_image: 1,
            size,
            created_at: now,
            pinned: 0,
            alias: String::new(),
            display_index: 0,
            content_hash: hash.to_string(),
        };
        self.next_id += 1;
        self.items.insert(0, item);

        if self.items.len() > 100 {
            let mut unpinned = 0;
            self.items.retain(|it| {
                if it.pinned == 1 {
                    true
                } else {
                    unpinned += 1;
                    unpinned <= 80
                }
            });
        }

        self.save();
        true
    }

    pub fn set_alias(&mut self, item_id: &str, alias: &str) -> bool {
        if let Some(it) = self.items.iter_mut().find(|i| i.id.to_string() == item_id) {
            it.alias = alias.to_string();
            self.save();
            true
        } else {
            false
        }
    }

    /// Moves the item to `new_index` in the store order (remove + insert);
    /// out-of-range indices clamp to the end.
    pub fn reorder(&mut self, item_id: &str, new_index: usize) -> bool {
        let Some(pos) = self.items.iter().position(|i| i.id.to_string() == item_id) else {
            return false;
        };
        let item = self.items.remove(pos);
        let insert_at = new_index.min(self.items.len());
        self.items.insert(insert_at, item);
        self.save();
        true
    }

    /// (backs `moveItemUp`/`moveItemDown`, which swap adjacent entries of
    /// the displayed list order).
    pub fn swap_positions(&mut self, id1: &str, id2: &str) -> bool {
        let (Some(p1), Some(p2)) = (
            self.items.iter().position(|i| i.id.to_string() == id1),
            self.items.iter().position(|i| i.id.to_string() == id2),
        ) else {
            return false;
        };
        if p1 == p2 {
            return false;
        }
        self.items.swap(p1, p2);
        self.save();
        true
    }
}

pub fn select_clipboard_mime(offered: &[String], text: bool) -> Option<&str> {
    if text {
        TEXT_MIME_PRIORITY.iter().find_map(|preferred| {
            offered
                .iter()
                .find(|mime| mime.eq_ignore_ascii_case(preferred))
                .map(String::as_str)
        })
    } else {
        ["image/png", "image/jpeg", "image/webp"]
            .iter()
            .find_map(|preferred| {
                offered
                    .iter()
                    .find(|mime| mime.eq_ignore_ascii_case(preferred))
                    .map(String::as_str)
            })
    }
}

pub fn image_extension(mime: &str) -> Option<&'static str> {
    match mime {
        "image/png" => Some("png"),
        "image/jpeg" => Some("jpg"),
        "image/webp" => Some("webp"),
        _ => None,
    }
}

fn copy_clipboard_with_target(
    bytes: Vec<u8>,
    mime: &str,
    target: CopyClipboardType,
) -> Result<(), String> {
    // Treating UTF8_STRING/STRING/TEXT identically to text/* ensures
    // wl-clipboard-rs always advertises all 5 standard text MIME types
    // (text/plain;charset=utf-8, text/plain, UTF8_STRING, STRING, TEXT)
    // for full Wayland + XWayland + Proton/Wine + Minecraft Java compatibility.
    let mime_type = if is_text_mime(mime) {
        CopyMimeType::Text
    } else {
        CopyMimeType::Specific(mime.to_owned())
    };
    let mut opts = CopyOptions::new();
    // `foreground(false)` returns once the selection is set and keeps serving
    // the data on a background thread (same as `wl-copy` without
    // `--foreground`).
    opts.clipboard(target).seat(CopySeat::All).foreground(false);
    opts.copy(CopySource::Bytes(bytes.into_boxed_slice()), mime_type)
        .map_err(|error| error.to_string())
}

pub fn copy_clipboard(bytes: Vec<u8>, mime: &str) -> Result<(), String> {
    // Only write to the standard Wayland clipboard; never mix with primary_selection.
    copy_clipboard_with_target(bytes, mime, CopyClipboardType::Regular)
}

pub fn copy_clipboard_text(text: &str) -> Result<(), String> {
    copy_clipboard(text.as_bytes().to_vec(), "text/plain;charset=utf-8")
}

pub fn clipboard_matches_hash(bytes: &[u8], expected_hash: &str) -> bool {
    !expected_hash.is_empty() && simple_bytes_hash(bytes) == expected_hash
}

pub fn clear_clipboard_if_matches(expected_hash: &str) -> bool {
    let Ok((mut contents, _mime)) = wl_clipboard_rs::paste::get_contents(
        wl_clipboard_rs::paste::ClipboardType::Regular,
        wl_clipboard_rs::paste::Seat::Unspecified,
        wl_clipboard_rs::paste::MimeType::Any,
    ) else {
        return false;
    };
    let mut bytes = Vec::new();
    if contents.read_to_end(&mut bytes).is_err() || !clipboard_matches_hash(&bytes, expected_hash) {
        return false;
    }
    wl_clipboard_rs::copy::clear(CopyClipboardType::Regular, CopySeat::All).is_ok()
}

pub fn publish_clipboard_refresh(subscribers: &Arc<Mutex<Vec<UnixStream>>>) {
    let message = serde_json::json!({
        "id": 1,
        "result": { "service": "clipboard.refresh", "data": {} }
    })
    .to_string()
        + "\n";
    if let Ok(mut subscribers) = subscribers.lock() {
        subscribers.retain_mut(|stream| stream.write_all(message.as_bytes()).is_ok());
    }
}

pub fn start_clipboard_watcher(
    clipboard_store: Arc<Mutex<ClipboardStore>>,
    subscribers: Arc<Mutex<Vec<UnixStream>>>,
) {
    // Dedicated bounded worker so disk I/O (image writes, JSON history saves)
    // and subscriber broadcasts never stall the Wayland watcher thread.
    let (job_tx, job_rx) = sync_channel::<HistoryJob>(8);
    let worker_store = Arc::clone(&clipboard_store);
    let worker_subs = Arc::clone(&subscribers);
    let _ = thread::Builder::new()
        .name("clip-history".to_owned())
        .spawn(move || {
            for job in job_rx {
                match job {
                    HistoryJob::Text(text) => {
                        if worker_store.lock().is_ok_and(|mut store| store.add(&text)) {
                            publish_clipboard_refresh(&worker_subs);
                        }
                    }
                    HistoryJob::Image { bytes, mime } => {
                        let Some(extension) = image_extension(&mime) else {
                            continue;
                        };
                        let hash = simple_bytes_hash(&bytes);
                        let image_dir = get_data_dir().join("clipboard_images");
                        if fs::create_dir_all(&image_dir).is_err() {
                            continue;
                        }
                        let path = image_dir.join(format!("{hash}.{extension}"));
                        if !path.exists() && fs::write(&path, &bytes).is_err() {
                            continue;
                        }
                        if worker_store.lock().is_ok_and(|mut store| {
                            store.add_image(&path.to_string_lossy(), &mime, bytes.len(), &hash)
                        }) {
                            publish_clipboard_refresh(&worker_subs);
                        }
                    }
                }
            }
        });

    let _ = thread::Builder::new()
        .name("clip-watcher".to_owned())
        .spawn(move || {
            let mut deduper = ObserveDeduper::default();

            loop {
                let mut watcher = match Watcher::new(
                    WatchClipboardType::Regular,
                    wl_clipboard_rs::paste::Seat::Unspecified,
                ) {
                    Ok(watcher) => watcher,
                    Err(error) => {
                        eprintln!("[WiredOS] Wayland clipboard watcher unavailable: {error}");
                        thread::sleep(Duration::from_secs(1));
                        continue;
                    }
                };

                loop {
                    match watcher.next_event() {
                        Ok(Some(ClipboardEvent::Changed {
                            mime_types,
                            mut offer,
                            ..
                        })) => {
                            // Observer-only: ignore empty or password-manager offers
                            // without touching or clearing the active clipboard.
                            if should_skip_offer(&mime_types) {
                                drop(offer);
                                continue;
                            }

                            let mut captured_text = false;
                            if let Some(mime) = select_clipboard_mime(&mime_types, true)
                                && let Ok(mut source) = offer.receive(mime)
                                && let Some(bytes) = read_pipe_bounded(
                                    &mut source,
                                    MAX_READ_TEXT_BYTES,
                                    TEXT_READ_TIMEOUT,
                                )
                                && !bytes.is_empty()
                                && let Ok(text) = String::from_utf8(bytes)
                                && !text.trim().is_empty()
                            {
                                let hash = simple_hash(&text);
                                if deduper.should_record(&hash, Instant::now()) {
                                    let _ = job_tx.try_send(HistoryJob::Text(text));
                                }
                                captured_text = true;
                            }

                            // Only read image payload if this offer didn't already yield text
                            // (avoids stalling text copies in apps that also attach an image preview).
                            if !captured_text
                                && let Some(mime) = select_clipboard_mime(&mime_types, false)
                                && let Ok(mut source) = offer.receive(mime)
                                && let Some(bytes) = read_pipe_bounded(
                                    &mut source,
                                    MAX_READ_IMAGE_BYTES,
                                    IMAGE_READ_TIMEOUT,
                                )
                                && bytes.len() > 16
                            {
                                let hash = simple_bytes_hash(&bytes);
                                if deduper.should_record(&hash, Instant::now()) {
                                    let _ = job_tx.try_send(HistoryJob::Image {
                                        bytes,
                                        mime: mime.to_owned(),
                                    });
                                }
                            }

                            // Release data_offer strictly after pipe reads finish so we never
                            // cancel an in-flight copy from browsers or other Wayland clients.
                            drop(offer);
                        }
                        Ok(Some(ClipboardEvent::Cleared { .. })) => {
                            // Strictly observer-only: never call set_selection or reclaim the
                            // seat when an app clears selection before publishing a new copy.
                        }
                        Ok(None) => return,
                        Err(error) => {
                            eprintln!("[WiredOS] Wayland clipboard watcher disconnected: {error}");
                            break;
                        }
                    }
                }
                thread::sleep(Duration::from_secs(1));
            }
        });
}

#[cfg(test)]
mod persist_tests {
    use super::*;

    #[test]
    fn skips_empty_and_password_manager_offers() {
        assert!(should_skip_offer(&[]));
        let mimes = vec![
            "text/plain;charset=utf-8".to_string(),
            "x-kde-passwordManagerHint".to_string(),
        ];
        assert!(should_skip_offer(&mimes));
        assert!(!should_skip_offer(&["text/plain".to_string()]));
    }

    #[test]
    fn dedupes_identical_consecutive_hashes_and_accepts_changes() {
        let mut deduper = ObserveDeduper::default();
        let t0 = Instant::now();
        let h_a = simple_hash("first copy");
        let h_b = simple_hash("second copy");

        assert!(deduper.should_record(&h_a, t0));
        // Immediate duplicate or delayed duplicate of the same active copy is ignored.
        assert!(!deduper.should_record(&h_a, t0 + Duration::from_millis(50)));
        assert!(!deduper.should_record(&h_a, t0 + Duration::from_secs(2)));
        // Empty hash is always ignored.
        assert!(!deduper.should_record("", t0 + Duration::from_secs(3)));
        // Distinct copy is recorded immediately on the first try.
        assert!(deduper.should_record(&h_b, t0 + Duration::from_millis(10)));
        // Copying A again after B is recorded as a new event.
        assert!(deduper.should_record(&h_a, t0 + Duration::from_millis(20)));
    }

    #[test]
    fn selects_preferred_utf8_then_plain_then_legacy_mimes() {
        assert_eq!(select_clipboard_mime(&[], true), None);
        assert_eq!(
            select_clipboard_mime(
                &[
                    "text/plain".to_string(),
                    "text/plain;charset=utf-8".to_string(),
                ],
                true
            ),
            Some("text/plain;charset=utf-8")
        );
        assert_eq!(
            select_clipboard_mime(&["UTF8_STRING".to_string(), "text/plain".to_string()], true),
            Some("text/plain")
        );
        assert_eq!(
            select_clipboard_mime(&["STRING".to_string()], true),
            Some("STRING")
        );
        assert_eq!(
            select_clipboard_mime(&["TEXT".to_string()], true),
            Some("TEXT")
        );
        assert_eq!(
            select_clipboard_mime(&["image/webp".to_string(), "image/png".to_string()], false),
            Some("image/png")
        );
        assert!(is_text_mime("text/plain;charset=utf-8"));
        assert!(!is_text_mime("image/png"));
    }
}
