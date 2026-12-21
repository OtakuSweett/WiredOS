//! High-performance preview classification and formatting for `ClipboardTabView`:
//! HTML, source code, binary hex dumps, links/YouTube embeds, GIFs, and video/audio.

use std::fmt::Write as _;
use std::io::Read as _;
use std::path::Path;

pub const MAX_PREVIEW_CHARS: usize = 8192;
pub const MAX_BINARY_DUMP_BYTES: usize = 256;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PreviewKind {
    Gif,
    Image,
    Video,
    Audio,
    Link,
    Html,
    Code(&'static str),
    Text,
}

const VIDEO_EXTS: &[&str] = &["mp4", "webm", "mkv", "mov", "avi", "m4v", "ogv"];
const AUDIO_EXTS: &[&str] = &["mp3", "ogg", "wav", "flac", "m4a", "opus", "aac"];
const IMAGE_EXTS: &[&str] = &["png", "jpg", "jpeg", "webp", "bmp", "svg", "ico", "avif"];

pub fn classify_path(path: &str) -> Option<PreviewKind> {
    let ext = Path::new(path)
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_ascii_lowercase())?;
    if ext == "gif" {
        return Some(PreviewKind::Gif);
    }
    if IMAGE_EXTS.contains(&ext.as_str()) {
        return Some(PreviewKind::Image);
    }
    if VIDEO_EXTS.contains(&ext.as_str()) {
        return Some(PreviewKind::Video);
    }
    if AUDIO_EXTS.contains(&ext.as_str()) {
        return Some(PreviewKind::Audio);
    }
    match ext.as_str() {
        "html" | "htm" | "xhtml" => Some(PreviewKind::Html),
        "rs" => Some(PreviewKind::Code("Rust")),
        "py" => Some(PreviewKind::Code("Python")),
        "js" | "mjs" | "cjs" => Some(PreviewKind::Code("JavaScript")),
        "ts" | "tsx" | "jsx" => Some(PreviewKind::Code("TypeScript")),
        "json" => Some(PreviewKind::Code("JSON")),
        "toml" => Some(PreviewKind::Code("TOML")),
        "yaml" | "yml" => Some(PreviewKind::Code("YAML")),
        "xml" | "svg" => Some(PreviewKind::Code("XML")),
        "css" | "scss" => Some(PreviewKind::Code("CSS")),
        "sh" | "bash" | "zsh" => Some(PreviewKind::Code("Shell")),
        "c" | "h" | "cpp" | "hpp" | "cc" => Some(PreviewKind::Code("C/C++")),
        "go" => Some(PreviewKind::Code("Go")),
        "java" => Some(PreviewKind::Code("Java")),
        "sql" => Some(PreviewKind::Code("SQL")),
        "qml" => Some(PreviewKind::Code("QML")),
        "md" => Some(PreviewKind::Code("Markdown")),
        _ => None,
    }
}

pub fn classify_text(content: &str, is_url: bool) -> PreviewKind {
    if is_url {
        return PreviewKind::Link;
    }
    let trimmed = content.trim_start();
    let lower_head: String = trimmed
        .chars()
        .take(64)
        .collect::<String>()
        .to_ascii_lowercase();
    if lower_head.starts_with("<!doctype html")
        || lower_head.starts_with("<html")
        || (lower_head.starts_with('<')
            && (lower_head.contains("<div")
                || lower_head.contains("<span")
                || lower_head.contains("<script")
                || lower_head.contains("<head")
                || lower_head.contains("<body")))
    {
        return PreviewKind::Html;
    }
    if (trimmed.starts_with('{') && trimmed.contains(':'))
        || (trimmed.starts_with('[') && trimmed.contains('{'))
    {
        return PreviewKind::Code("JSON");
    }
    if trimmed.starts_with("#!/") {
        return PreviewKind::Code("Shell");
    }
    if trimmed.contains("fn ") && (trimmed.contains("let ") || trimmed.contains("pub ")) {
        return PreviewKind::Code("Rust");
    }
    if trimmed.contains("def ") && trimmed.contains(':') {
        return PreviewKind::Code("Python");
    }
    if (trimmed.contains("function ") || trimmed.contains("const ") || trimmed.contains("import "))
        && (trimmed.contains("=>") || trimmed.contains(';'))
    {
        return PreviewKind::Code("JS/TS");
    }
    PreviewKind::Text
}

pub fn truncate_preview(text: &str) -> String {
    if text.len() <= MAX_PREVIEW_CHARS {
        return text.to_string();
    }
    let mut end = MAX_PREVIEW_CHARS;
    while end > 0 && !text.is_char_boundary(end) {
        end -= 1;
    }
    format!(
        "{}\n\n… [truncated {} bytes]",
        &text[..end],
        text.len() - end
    )
}

/// Fast single-pass Pango markup highlighter for HTML & source code.
/// Escapes `&`, `<`, `>` safely so `Label::set_markup` never fails.
pub fn highlight_code_pango(raw: &str, is_html: bool) -> String {
    let clipped = truncate_preview(raw);
    let mut out = String::with_capacity(clipped.len() + 256);
    let bytes = clipped.as_bytes();
    let mut i = 0;

    while i < bytes.len() {
        let b = bytes[i];
        // Line comments // or #
        if !is_html
            && ((b == b'/' && i + 1 < bytes.len() && bytes[i + 1] == b'/')
                || (b == b'#' && (i == 0 || bytes[i - 1] == b'\n' || bytes[i - 1] == b' ')))
        {
            let start = i;
            while i < bytes.len() && bytes[i] != b'\n' {
                i += 1;
            }
            out.push_str("<span foreground=\"#7f849c\">");
            push_escaped(&mut out, &clipped[start..i]);
            out.push_str("</span>");
            continue;
        }
        // HTML tags
        if is_html && b == b'<' {
            let start = i;
            while i < bytes.len() && bytes[i] != b'>' {
                i += 1;
            }
            if i < bytes.len() {
                i += 1;
            }
            out.push_str("<span foreground=\"#cba6f7\">");
            push_escaped(&mut out, &clipped[start..i]);
            out.push_str("</span>");
            continue;
        }
        // Quoted strings
        if b == b'"' || b == b'\'' {
            let quote = b;
            let start = i;
            i += 1;
            while i < bytes.len() {
                if bytes[i] == b'\\' && i + 1 < bytes.len() {
                    i += 2;
                    continue;
                }
                if bytes[i] == quote {
                    i += 1;
                    break;
                }
                if bytes[i] == b'\n' {
                    break;
                }
                i += 1;
            }
            out.push_str("<span foreground=\"#a6e3a1\">");
            push_escaped(&mut out, &clipped[start..i]);
            out.push_str("</span>");
            continue;
        }
        // Identifiers / keywords
        if b.is_ascii_alphabetic() || b == b'_' {
            let start = i;
            while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                i += 1;
            }
            let word = &clipped[start..i];
            if is_keyword(word) {
                out.push_str("<span foreground=\"#cba6f7\" weight=\"bold\">");
                out.push_str(word);
                out.push_str("</span>");
            } else {
                out.push_str(word);
            }
            continue;
        }
        // Copy UTF-8 char
        let ch = clipped[i..].chars().next().unwrap_or(' ');
        push_escaped_char(&mut out, ch);
        i += ch.len_utf8();
    }
    out
}

fn push_escaped(out: &mut String, s: &str) {
    for ch in s.chars() {
        push_escaped_char(out, ch);
    }
}

fn push_escaped_char(out: &mut String, ch: char) {
    match ch {
        '&' => out.push_str("&amp;"),
        '<' => out.push_str("&lt;"),
        '>' => out.push_str("&gt;"),
        _ => out.push(ch),
    }
}

fn is_keyword(w: &str) -> bool {
    matches!(
        w,
        "fn" | "let"
            | "mut"
            | "pub"
            | "struct"
            | "enum"
            | "impl"
            | "match"
            | "if"
            | "else"
            | "for"
            | "while"
            | "return"
            | "use"
            | "mod"
            | "const"
            | "async"
            | "await"
            | "def"
            | "class"
            | "import"
            | "from"
            | "function"
            | "var"
            | "export"
            | "true"
            | "false"
            | "null"
            | "None"
            | "Some"
            | "Ok"
            | "Err"
            | "SELECT"
            | "FROM"
            | "WHERE"
    )
}

/// Read up to `MAX_PREVIEW_CHARS` from a file; if binary, return `Err(hex_dump)`.
pub fn read_file_preview(path: &str) -> Result<String, String> {
    let mut file = std::fs::File::open(path).map_err(|e| format!("Cannot open file: {e}"))?;
    let mut buf = vec![0u8; MAX_PREVIEW_CHARS];
    let n = file
        .read(&mut buf)
        .map_err(|e| format!("Cannot read file: {e}"))?;
    buf.truncate(n);
    if buf.contains(&0) {
        return Err(format_hex_dump(&buf[..n.min(MAX_BINARY_DUMP_BYTES)]));
    }
    match String::from_utf8(buf) {
        Ok(text) => Ok(text),
        Err(e) => {
            let bytes = e.into_bytes();
            Err(format_hex_dump(
                &bytes[..bytes.len().min(MAX_BINARY_DUMP_BYTES)],
            ))
        }
    }
}

pub fn format_hex_dump(bytes: &[u8]) -> String {
    let mut out = String::new();
    for (row_idx, chunk) in bytes.chunks(16).enumerate() {
        let _ = write!(out, "{:04x}: ", row_idx * 16);
        for i in 0..16 {
            if let Some(b) = chunk.get(i) {
                let _ = write!(out, "{b:02x} ");
            } else {
                out.push_str("   ");
            }
        }
        out.push(' ');
        for &b in chunk {
            let c = if b.is_ascii_graphic() || b == b' ' {
                b as char
            } else {
                '.'
            };
            out.push(c);
        }
        out.push('\n');
    }
    out
}

#[cfg(test)]
#[path = "../../../test/surfaces/clipboard_tab/preview_data/tests.rs"]
mod tests;
