//! Utilidades nativas: hash FNV, base64, extracción de texto y metadatos de previsualización de enlaces.
//!
//! comportamiento); la raíz del binario conserva `main()`, el CLI, el
//! bucle IPC y el supervisor.

use crate::*;

pub fn simple_hash(data: &str) -> String {
    simple_bytes_hash(data.as_bytes())
}

pub fn simple_bytes_hash(data: &[u8]) -> String {
    let mut hash: u64 = 0xcbf29ce484222325;
    for byte in data {
        hash ^= *byte as u64;
        hash = hash.wrapping_mul(0x100000001b3);
    }
    format!("{:016x}", hash)
}

pub fn to_base64(data: &[u8]) -> String {
    const CHARSET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for chunk in data.chunks(3) {
        let b0 = chunk[0] as usize;
        let b1 = if chunk.len() > 1 {
            chunk[1] as usize
        } else {
            0
        };
        let b2 = if chunk.len() > 2 {
            chunk[2] as usize
        } else {
            0
        };
        out.push(CHARSET[b0 >> 2] as char);
        out.push(CHARSET[((b0 & 3) << 4) | (b1 >> 4)] as char);
        if chunk.len() > 1 {
            out.push(CHARSET[((b1 & 15) << 2) | (b2 >> 6)] as char);
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(CHARSET[b2 & 63] as char);
        } else {
            out.push('=');
        }
    }
    out
}

pub fn find_ascii_case_insensitive(haystack: &str, needle: &str) -> Option<usize> {
    let needle = needle.as_bytes();
    (!needle.is_empty()).then(|| {
        haystack
            .as_bytes()
            .windows(needle.len())
            .position(|window| window.eq_ignore_ascii_case(needle))
    })?
}

pub fn extract_between(haystack: &str, pat_start: &str, pat_end: &str) -> Option<String> {
    let start = find_ascii_case_insensitive(haystack, pat_start)? + pat_start.len();
    let end = find_ascii_case_insensitive(&haystack[start..], pat_end)? + start;
    let value = haystack.get(start..end)?.trim();
    (!value.is_empty()).then(|| value.to_owned())
}

pub fn fetch_link_preview_meta(url: &str, timeout_secs: u64) -> serde_json::Value {
    if !url.starts_with("http://") && !url.starts_with("https://") {
        return serde_json::json!({
            "error": "Invalid URL",
            "url": url
        });
    }

    let html = {
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(timeout_secs.max(1))))
            .build()
            .into();
        match agent
            .get(url)
            .header("User-Agent", "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/120.0.0.0 Safari/537.36")
            .call()
            .and_then(|mut response| {
                response
                    .body_mut()
                    .with_config()
                    .limit(2 * 1024 * 1024)
                    .read_to_string()
            })
        {
            Ok(html) => html,
            Err(_) => {
            return serde_json::json!({
                "error": "Failed to fetch",
                "url": url
            })
            }
        }
    };

    let title = extract_between(&html, "property=\"og:title\" content=\"", "\"")
        .or_else(|| extract_between(&html, "name=\"twitter:title\" content=\"", "\""))
        .or_else(|| extract_between(&html, "<title>", "</title>"))
        .unwrap_or_default();

    let description = extract_between(&html, "property=\"og:description\" content=\"", "\"")
        .or_else(|| extract_between(&html, "name=\"description\" content=\"", "\""))
        .or_else(|| extract_between(&html, "name=\"twitter:description\" content=\"", "\""))
        .unwrap_or_default();

    let image = extract_between(&html, "property=\"og:image\" content=\"", "\"")
        .or_else(|| extract_between(&html, "name=\"twitter:image\" content=\"", "\""))
        .unwrap_or_default();

    let site_name =
        extract_between(&html, "property=\"og:site_name\" content=\"", "\"").unwrap_or_default();

    let is_video = url.contains("youtube.com")
        || url.contains("youtu.be")
        || url.contains("vimeo.com")
        || html.contains("og:type\" content=\"video");

    let favicon = if let Some(fav) = extract_between(&html, "<link rel=\"icon\" href=\"", "\"") {
        if fav.starts_with("http") {
            fav
        } else if fav.starts_with("//") {
            format!("https:{}", fav)
        } else if fav.starts_with('/') {
            if let Some(pos) = url.find("://") {
                let rest = &url[pos + 3..];
                let host = if let Some(slash) = rest.find('/') {
                    &rest[..slash]
                } else {
                    rest
                };
                format!("{}://{}{}", &url[..pos], host, fav)
            } else {
                fav
            }
        } else {
            fav
        }
    } else {
        String::new()
    };

    serde_json::json!({
        "url": url,
        "request_url": url,
        "title": title,
        "description": description,
        "image": image,
        "site_name": site_name,
        "favicon": favicon,
        "type": if is_video { "video" } else { "website" }
    })
}
