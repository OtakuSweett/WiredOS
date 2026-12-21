//! Conversión HTML → markup Pango (`notification_utils.js`): escapes,
//! entidades, atributos y etiquetas.

/// Exact port of `notification_utils.js:48-70` (`processNotificationBody`).
/// Escape the three characters Pango markup treats specially so arbitrary text
/// can be embedded safely inside markup.
pub(super) fn escape_pango_text(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            _ => out.push(ch),
        }
    }
    out
}

/// Escape a value destined for a Pango attribute (e.g. `<a href="...">`).
pub(super) fn escape_html_attr_value(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '"' => out.push_str("&quot;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            _ => out.push(ch),
        }
    }
    out
}

/// Decode the HTML entities notification senders commonly emit. Unknown or
/// malformed entities are returned unchanged (the caller escapes the result).
pub(super) fn decode_html_entity(entity: &str) -> String {
    match entity {
        "&amp;" => "&".to_owned(),
        "&lt;" => "<".to_owned(),
        "&gt;" => ">".to_owned(),
        "&quot;" => "\"".to_owned(),
        "&apos;" | "&#39;" => "'".to_owned(),
        "&nbsp;" => "\u{a0}".to_owned(),
        _ => {
            if let Some(num) = entity.strip_prefix("&#").and_then(|n| n.strip_suffix(';')) {
                let cp = match num.strip_prefix(['x', 'X']) {
                    Some(hex) => u32::from_str_radix(hex, 16).ok(),
                    None => num.parse::<u32>().ok(),
                };
                if let Some(cp) = cp.and_then(char::from_u32) {
                    return cp.to_string();
                }
            }
            entity.to_owned()
        }
    }
}

/// Extract the value of `name` from a tag's attribute string (`name="value"`,
/// `name='value'`, or unquoted). Returns `None` when absent.
pub(super) fn extract_html_attr(attrs: &str, name: &str) -> Option<String> {
    let lower = attrs.to_ascii_lowercase();
    let idx = lower.find(name)?;
    // Must be a whole attribute name (start of string or after whitespace).
    if idx != 0 {
        let prev = attrs.as_bytes()[idx - 1];
        if !matches!(prev, b' ' | b'\t') {
            return None;
        }
    }
    let rest = attrs[idx + name.len()..].trim_start();
    let rest = rest.strip_prefix('=')?.trim_start();
    match rest.chars().next() {
        Some(q @ ('"' | '\'')) => {
            let end = rest[1..].find(q)?;
            Some(rest[1..1 + end].to_owned())
        }
        Some(_) => {
            let end = rest.find(char::is_whitespace).unwrap_or(rest.len());
            Some(rest[..end].to_owned())
        }
        None => None,
    }
}

/// Map an HTML tag name to its Pango equivalent, or `None` to drop the tag
/// (keeping its inner text).
pub(super) fn html_tag_to_pango(name: &str) -> Option<&'static str> {
    match name.to_ascii_lowercase().as_str() {
        "b" | "strong" => Some("b"),
        "i" | "em" => Some("i"),
        "u" | "ins" => Some("u"),
        "s" | "strike" | "del" => Some("s"),
        "a" => Some("a"),
        _ => None,
    }
}

/// Handle one `<...>` tag body: emit the Pango equivalent, a `<br>` newline,
/// or drop it. Maintains `open` (currently-opened Pango tags) for balancing.
pub(super) fn emit_html_tag(inner: &str, out: &mut String, open: &mut Vec<&'static str>) {
    let inner = inner.trim();
    if inner.is_empty() {
        return;
    }
    if let Some(name) = inner.strip_prefix('/') {
        // Closing tag: emit only when it matches an open tag (keeps balance).
        if let Some(p) = html_tag_to_pango(name.trim())
            && let Some(idx) = open.iter().rposition(|t| *t == p)
        {
            open.remove(idx);
            out.push_str("</");
            out.push_str(p);
            out.push('>');
        }
        return;
    }
    if inner.eq_ignore_ascii_case("br") || inner.eq_ignore_ascii_case("br/") {
        out.push('\n');
        return;
    }
    let name_end = inner
        .find(|c: char| c.is_whitespace() || c == '/')
        .unwrap_or(inner.len());
    let name = &inner[..name_end];
    let attrs = &inner[name_end..];
    if name.eq_ignore_ascii_case("br") {
        out.push('\n');
        return;
    }
    match html_tag_to_pango(name) {
        Some("a") => {
            if let Some(href) = extract_html_attr(attrs, "href") {
                out.push_str("<a href=\"");
                out.push_str(&escape_html_attr_value(&href));
                out.push_str("\">");
                open.push("a");
            }
            // No href: drop the tag, keep the text.
        }
        Some(p) => {
            out.push('<');
            out.push_str(p);
            out.push('>');
            open.push(p);
        }
        None => {} // Unknown tag: drop it, keep the inner text.
    }
}

/// Convert an HTML notification body to valid Pango markup so senders'
/// formatting (`<b>`, `<i>`, `<u>`, links, `<br>`) renders instead of showing
/// a whitelist of Pango-safe tags is emitted; unknown tags are dropped (their
/// text kept). Text is entity-decoded then Pango-escaped, and every opened tag
/// is closed at the end, so the output is always safe for `Label::set_markup`.
pub(super) fn html_to_pango(body: &str) -> String {
    let mut out = String::with_capacity(body.len());
    let mut open: Vec<&'static str> = Vec::new();
    let bytes = body.as_bytes();
    let mut pos = 0;
    while pos < body.len() {
        match bytes[pos] {
            b'<' => match body[pos + 1..].find('>') {
                Some(rel) => {
                    let inner = &body[pos + 1..pos + 1 + rel];
                    emit_html_tag(inner, &mut out, &mut open);
                    pos += rel + 2;
                }
                None => {
                    out.push_str("&lt;");
                    pos += 1;
                }
            },
            b'&' => match body[pos..].find(';') {
                Some(rel) if rel <= 32 => {
                    let decoded = decode_html_entity(&body[pos..pos + rel + 1]);
                    out.push_str(&escape_pango_text(&decoded));
                    pos += rel + 1;
                }
                _ => {
                    out.push_str("&amp;");
                    pos += 1;
                }
            },
            _ => {
                let start = pos;
                while pos < body.len() && !matches!(bytes[pos], b'<' | b'&') {
                    pos += 1;
                }
                out.push_str(&escape_pango_text(&body[start..pos]));
            }
        }
    }
    // Close any tags left open so the markup stays balanced.
    while let Some(tag) = open.pop() {
        out.push_str("</");
        out.push_str(tag);
        out.push('>');
    }
    out
}

pub fn process_notification_body(body: &str, app_name: &str, collapsed: bool) -> String {
    if body.is_empty() {
        return String::new();
    }
    let mut processed = body.to_owned();
    let lower_app = app_name.to_lowercase();
    let chromium = [
        "brave",
        "chrome",
        "chromium",
        "vivaldi",
        "opera",
        "microsoft edge",
    ];
    if !lower_app.is_empty() && chromium.iter().any(|name| lower_app.contains(name)) {
        let parts: Vec<&str> = body.split("\n\n").collect();
        if parts.len() > 1 && parts[0].starts_with("<a") {
            processed = parts[1..].join("\n\n");
        }
    }
    // Parse HTML into safe Pango markup (user request: render formatting,
    // never show raw tags like `<b>`).
    let processed = html_to_pango(&processed);
    if collapsed {
        processed.replace('\n', " ")
    } else {
        processed
    }
}
