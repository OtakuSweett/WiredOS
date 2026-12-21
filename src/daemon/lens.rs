//! Anotaciones PNG, handoff one-shot a Google Lens en el navegador del usuario y acciones de herramientas.
//!
//! anónimo por un handoff efímero `127.0.0.1:0` para que Zen Browser haga el
//! `POST multipart/form-data` con su propia sesión, cookies y TLS.

use crate::*;
use std::io::{ErrorKind, Read};
use std::net::{TcpListener, TcpStream};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

pub const MAX_ANNOTATION_B64_BYTES: usize = 16 * 1024 * 1024;
pub const MAX_ANNOTATION_PIXELS: u64 = 4_000_000;

pub fn decode_annotation_png(data: &str) -> Option<Vec<u8>> {
    use base64::Engine;

    let encoded = if let Some(payload) = data.strip_prefix("data:image/png;base64,") {
        payload
    } else if data.starts_with("data:") {
        return None;
    } else {
        data
    };
    if encoded.is_empty() || encoded.len() > MAX_ANNOTATION_B64_BYTES {
        return None;
    }
    let decoded = base64::engine::general_purpose::STANDARD
        .decode(encoded)
        .ok()?;
    if decoded.len() < 24 || !decoded.starts_with(b"\x89PNG\r\n\x1a\n") {
        return None;
    }
    let width = u32::from_be_bytes(decoded[16..20].try_into().ok()?);
    let height = u32::from_be_bytes(decoded[20..24].try_into().ok()?);
    if width == 0
        || height == 0
        || u64::from(width).checked_mul(u64::from(height))? > MAX_ANNOTATION_PIXELS
    {
        return None;
    }
    Some(decoded)
}

pub fn delete_screenshot_under(root: &Path, path: &Path) -> bool {
    let (Ok(root), Ok(target)) = (root.canonicalize(), path.canonicalize()) else {
        return false;
    };
    target.starts_with(root) && target.is_file() && fs::remove_file(path).is_ok()
}

/// Tanda 1: finalize a shell-encoded temp screenshot (written by the
/// `region_select` frozen-crop worker): move it into `Pictures/Screenshots`
/// under a timestamped name and copy it to the clipboard when requested.
/// Security: only canonical paths DIRECTLY under the system temp directory
/// with the `wiredos_shot_` prefix are accepted — never arbitrary paths.
pub fn finalize_shell_capture(path: &str, clipboard: bool) -> Result<serde_json::Value, String> {
    if path.is_empty() {
        return Err("No path provided".to_string());
    }
    let canonical = Path::new(path)
        .canonicalize()
        .map_err(|error| format!("Cannot access {path}: {error}"))?;
    let temp_root = std::env::temp_dir();
    let temp_root = temp_root.canonicalize().unwrap_or(temp_root);
    if canonical.parent() != Some(temp_root.as_path()) {
        return Err("Refusing to finalize a path outside the temp directory".to_string());
    }
    let file_name = canonical
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or_else(|| "Invalid temporary file name".to_string())?;
    if !file_name.starts_with("wiredos_shot_") {
        return Err("Refusing to finalize a file without the wiredos_shot_ prefix".to_string());
    }
    let dir = crate::shared::paths::home_dir().join("Pictures/Screenshots");
    fs::create_dir_all(&dir).map_err(|error| error.to_string())?;
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let dest = dir.join(format!("screenshot_{stamp}.png"));
    if fs::rename(&canonical, &dest).is_err() {
        fs::copy(&canonical, &dest).map_err(|error| error.to_string())?;
        let _ = fs::remove_file(&canonical);
    }
    let mut clipboard_copied = false;
    let mut clipboard_error: Option<String> = None;
    if clipboard {
        match fs::read(&dest)
            .map_err(|error| error.to_string())
            .and_then(|bytes| copy_clipboard(bytes, "image/png"))
        {
            Ok(()) => clipboard_copied = true,
            Err(error) => {
                eprintln!(
                    "[Screenshot] Saved {} but clipboard copy failed: {error}",
                    dest.display()
                );
                clipboard_error = Some(error);
            }
        }
    }
    Ok(serde_json::json!({
        "path": dest.to_string_lossy(),
        "clipboard_copied": clipboard_copied,
        "clipboard_error": clipboard_error,
    }))
}

pub const LENS_UPLOAD_ACTION: &str = "https://www.google.com/searchbyimage/upload";
pub const LENS_HANDOFF_TIMEOUT: Duration = Duration::from_secs(15);

fn sanitize_upload_attr(value: &str) -> String {
    value
        .chars()
        .filter(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '.' | '-' | '_' | '/'))
        .collect()
}

fn generate_handoff_token() -> std::io::Result<String> {
    use std::fmt::Write as _;

    let mut bytes = [0u8; 16];
    let mut urandom = fs::File::open("/dev/urandom")?;
    urandom.read_exact(&mut bytes)?;
    let mut hex = String::with_capacity(32);
    for b in bytes {
        let _ = write!(hex, "{b:02x}");
    }
    Ok(hex)
}

/// Builds a minimal dark-mode HTML page that constructs a `File` from the
/// embedded opaque image bytes and auto-submits a `multipart/form-data` POST
/// directly to Google Lens using the browser's own session cookies and TLS.
pub fn build_lens_handoff_html(
    image_bytes: &[u8],
    filename: &str,
    mime: &str,
    epoch_ms: u128,
    viewport_w: u32,
    viewport_h: u32,
) -> String {
    use base64::Engine;

    let b64 = base64::engine::general_purpose::STANDARD.encode(image_bytes);
    let safe_filename = sanitize_upload_attr(filename);
    let safe_mime = sanitize_upload_attr(mime);
    let _ = (epoch_ms, viewport_w, viewport_h);
    let action_url = LENS_UPLOAD_ACTION;
    format!(
        r#"<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="color-scheme" content="dark">
<meta name="referrer" content="no-referrer">
<title>Google Lens</title>
<style>
html,body{{margin:0;height:100%;background:#111115;color:#e5e5ea;font-family:system-ui,sans-serif;display:grid;place-items:center}}
.card{{display:flex;flex-direction:column;align-items:center;gap:14px;padding:24px 32px;border-radius:14px;background:#1a1a21;border:1px solid #2b2b36}}
.spinner{{width:28px;height:28px;border:3px solid #2f2f3d;border-top-color:#7aa2f7;border-radius:50%;animation:s .8s linear infinite}}
@keyframes s{{to{{transform:rotate(360deg)}}}}
button{{background:#2f334d;color:#e5e5ea;border:1px solid #414868;border-radius:8px;padding:8px 14px;cursor:pointer;font-size:13px}}
input[type=file]{{display:none}}
</style>
</head>
<body>
<div class="card">
  <div class="spinner"></div>
  <div>Sending capture to Google Lens…</div>
  <form id="lens-form" method="POST" enctype="multipart/form-data" action="{action_url}">
    <input id="lens-file" type="file" name="encoded_image" accept="{safe_mime}">
    <button type="submit">Open Google Lens</button>
  </form>
</div>
<script>
document.addEventListener("DOMContentLoaded", () => {{
  try {{
    const raw = atob("{b64}");
    const bytes = new Uint8Array(raw.length);
    for (let i = 0; i < raw.length; i++) bytes[i] = raw.charCodeAt(i);
    const file = new File([bytes], "{safe_filename}", {{ type: "{safe_mime}" }});
    const dt = new DataTransfer();
    dt.items.add(file);
    document.getElementById("lens-file").files = dt.files;
    document.getElementById("lens-form").submit();
  }} catch (err) {{
    console.error("Lens handoff failed:", err);
  }}
}});
</script>
</body>
</html>
"#
    )
}

fn parse_http_request_target(req: &str) -> Option<(&str, &str)> {
    let first_line = req.lines().next()?;
    let mut parts = first_line.split_whitespace();
    let method = parts.next()?;
    let target = parts.next()?;
    let path = target.split('?').next().unwrap_or(target);
    Some((method, path))
}

fn write_http_response(
    stream: &mut TcpStream,
    status: &str,
    content_type: &str,
    body: &[u8],
) -> std::io::Result<()> {
    let header = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n",
        body.len()
    );
    stream.write_all(header.as_bytes())?;
    if !body.is_empty() {
        stream.write_all(body)?;
    }
    stream.flush()
}

fn serve_one_shot_handoff(
    listener: TcpListener,
    expected_path: String,
    html: Vec<u8>,
    timeout: Duration,
) {
    let _ = listener.set_nonblocking(true);
    let deadline = Instant::now() + timeout;
    while Instant::now() < deadline {
        match listener.accept() {
            Ok((mut stream, _)) => {
                let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
                let _ = stream.set_write_timeout(Some(Duration::from_secs(2)));
                let mut buf = [0u8; 4096];
                let Ok(n) = stream.read(&mut buf) else {
                    continue;
                };
                if n == 0 {
                    continue;
                }
                let req = String::from_utf8_lossy(&buf[..n]);
                let Some((method, path)) = parse_http_request_target(&req) else {
                    let _ = write_http_response(
                        &mut stream,
                        "400 Bad Request",
                        "text/plain; charset=utf-8",
                        b"Bad request",
                    );
                    continue;
                };
                if method == "GET" && path == expected_path {
                    let _ = write_http_response(
                        &mut stream,
                        "200 OK",
                        "text/html; charset=utf-8",
                        &html,
                    );
                    // One-shot: close the listener immediately after serving the handoff.
                    break;
                } else if method == "GET" && path == "/favicon.ico" {
                    let _ = write_http_response(
                        &mut stream,
                        "204 No Content",
                        "text/plain; charset=utf-8",
                        b"",
                    );
                } else {
                    let _ = write_http_response(
                        &mut stream,
                        "404 Not Found",
                        "text/plain; charset=utf-8",
                        b"Not found",
                    );
                }
            }
            Err(err) if err.kind() == ErrorKind::WouldBlock => {
                std::thread::sleep(Duration::from_millis(25));
            }
            Err(_) => break,
        }
    }
}

/// Starts a one-shot loopback handoff server bound to `127.0.0.1:0` with a
/// 128-bit random token and returns `(url, server_thread)`.
pub fn start_lens_handoff_server(
    image_bytes: &[u8],
    filename: &str,
    mime: &str,
    timeout: Duration,
) -> std::io::Result<(String, std::thread::JoinHandle<()>)> {
    let listener = TcpListener::bind(("127.0.0.1", 0))?;
    let port = listener.local_addr()?.port();
    let token = generate_handoff_token()?;
    let expected_path = format!("/{token}");
    let epoch_ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis();
    let html =
        build_lens_handoff_html(image_bytes, filename, mime, epoch_ms, 1920, 1080).into_bytes();
    let url = format!("http://127.0.0.1:{port}{expected_path}");
    let handle = std::thread::spawn(move || {
        serve_one_shot_handoff(listener, expected_path, html, timeout);
    });
    Ok((url, handle))
}

pub fn lens_result_notification(result: &std::io::Result<String>) -> (&'static str, String) {
    match result {
        Ok(url) => ("Analysis opened in browser", url.clone()),
        Err(err) => (
            "Upload failed",
            format!("Could not open Google Lens: {err}"),
        ),
    }
}

pub fn finish_lens_upload(result: std::io::Result<String>) {
    let resolved = result.and_then(|url| {
        DesktopManager::open_uri(&url)?;
        Ok(url)
    });
    let urgency = if resolved.is_ok() { 1 } else { 2 };
    let (summary, body) = lens_result_notification(&resolved);
    send_notification("Google Lens", "", summary, &body, urgency);
}

pub fn run_lens_bytes(bytes: Vec<u8>, filename: String, mime: String) {
    match start_lens_handoff_server(&bytes, &filename, &mime, LENS_HANDOFF_TIMEOUT) {
        Ok((url, _handle)) => finish_lens_upload(Ok(url)),
        Err(err) => finish_lens_upload(Err(err)),
    }
}

pub fn run_lens(custom_file: Option<&str>) -> std::io::Result<()> {
    let Some(target_file) = custom_file else {
        return request_shell_region_selection("lens");
    };

    let image = image::open(Path::new(target_file))
        .map_err(|e| std::io::Error::other(format!("Failed to open image: {e}")))?;
    validate_lens_image(&image)?;
    let jpeg_bytes = encode_lens_jpeg(&image)?;
    run_lens_bytes(
        jpeg_bytes,
        "capture.jpg".to_string(),
        "image/jpeg".to_string(),
    );
    Ok(())
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ToolAction {
    Ocr,
    Barcode,
    Lens,
}

pub fn parse_tool_action(value: &str) -> Option<ToolAction> {
    match value {
        "ocr" => Some(ToolAction::Ocr),
        "qr" => Some(ToolAction::Barcode),
        "lens" => Some(ToolAction::Lens),
        _ => None,
    }
}

pub fn run_tool_action(action: ToolAction) {
    let action = match action {
        ToolAction::Ocr => "ocr",
        ToolAction::Barcode => "qr",
        ToolAction::Lens => "lens",
    };
    let _ = request_shell_region_selection(action);
}

pub fn validate_lens_image(image: &image::DynamicImage) -> std::io::Result<()> {
    if image.width() == 0 || image.height() == 0 {
        return Err(std::io::Error::other(
            "Captured Lens image has empty dimensions",
        ));
    }
    if image.color().has_alpha() {
        let rgba = image.to_rgba8();
        let has_opaque_pixel = rgba.pixels().any(|p| p[3] > 0);
        if !has_opaque_pixel {
            return Err(std::io::Error::other(
                "Captured Lens image is 100% transparent",
            ));
        }
    }
    Ok(())
}

/// Encodes an image as an opaque 24-bit JPEG (quality 90, no alpha channel)
/// for fast, reliable browser handoff to Google Lens.
pub fn encode_lens_jpeg(image: &image::DynamicImage) -> std::io::Result<Vec<u8>> {
    if image.width() == 0 || image.height() == 0 {
        return Err(std::io::Error::other(
            "Cannot encode empty Lens image to JPEG",
        ));
    }
    let rgb = wayland_screenshot::to_opaque_rgb8(image);
    let (width, height) = rgb.dimensions();
    let mut jpeg_bytes = Vec::new();
    let encoder = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpeg_bytes, 90);
    image::ImageEncoder::write_image(
        encoder,
        rgb.as_raw(),
        width,
        height,
        image::ExtendedColorType::Rgb8,
    )
    .map_err(std::io::Error::other)?;
    Ok(jpeg_bytes)
}

pub fn start_lens_upload_region(x: i64, y: i64, width: i64, height: i64) -> bool {
    let Some(region) = wayland_screenshot::checked_region(x, y, width, height) else {
        return false;
    };
    std::thread::spawn(move || {
        match wayland_screenshot::capture(None, Some(region))
            .map_err(|e| std::io::Error::other(e.to_string()))
            .and_then(|image| {
                validate_lens_image(&image)?;
                encode_lens_jpeg(&image)
            }) {
            Ok(jpeg_bytes) => {
                run_lens_bytes(
                    jpeg_bytes,
                    "capture.jpg".to_string(),
                    "image/jpeg".to_string(),
                );
            }
            Err(err) => finish_lens_upload(Err(err)),
        }
    });
    true
}

#[cfg(test)]
#[path = "../../test/daemon/lens/finalize_shell_capture_tests.rs"]
mod finalize_shell_capture_tests;
#[cfg(test)]
#[path = "../../test/daemon/lens/http_transfer_tests.rs"]
mod http_transfer_tests;
