use image::DynamicImage;
use std::process::{Command, Stdio};
use zedbar::{Image, Scanner};

pub fn decode(image: &DynamicImage) -> String {
    let Ok(mut image) = Image::from_dynamic(image) else {
        return String::new();
    };
    Scanner::new()
        .scan(&mut image)
        .iter()
        .filter_map(|symbol| symbol.data_string())
        .collect::<Vec<_>>()
        .join("\n")
}

/// Validates that `payload` (after trimming) is a safe `http://` or `https://`
/// URL with a non-empty host and no embedded whitespace or control characters.
pub fn extract_openable_url(payload: &str) -> Option<&str> {
    let trimmed = payload.trim();
    if trimmed.is_empty() || trimmed.starts_with('-') {
        return None;
    }
    if trimmed.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return None;
    }
    let rest = if let Some(prefix) = trimmed.get(..7) {
        if prefix.eq_ignore_ascii_case("http://") {
            &trimmed[7..]
        } else if let Some(prefix8) = trimmed.get(..8) {
            if prefix8.eq_ignore_ascii_case("https://") {
                &trimmed[8..]
            } else {
                return None;
            }
        } else {
            return None;
        }
    } else {
        return None;
    };

    let authority_end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let host = &rest[..authority_end];
    if host.is_empty() {
        return None;
    }
    Some(trimmed)
}

/// Opens a validated `http://` / `https://` URL via `xdg-open` without
/// blocking the caller or spawning a shell.
pub fn open_url_in_browser(url: &str) -> Result<(), String> {
    let safe_url = extract_openable_url(url)
        .ok_or_else(|| "Refusing to open non-http(s) or invalid URL".to_string())?;
    let mut child = Command::new("xdg-open")
        .arg(safe_url)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("Failed to launch xdg-open: {e}"))?;
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(())
}

#[cfg(test)]
#[path = "../../test/barcode/tests.rs"]
mod tests;
