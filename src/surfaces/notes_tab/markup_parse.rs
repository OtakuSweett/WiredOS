use super::*;

/// `TextEdit.RichText`/`MarkdownText` heading rendering).
pub(super) const HEADING_FACTORS: [f64; 6] = [2.0, 1.5, 1.17, 1.0, 0.83, 0.67];

/// twin; bold / italic / underline / strikeout / size / alignment are tags).
pub(super) struct HtmlTags {
    pub(super) table: TextTagTable,
    /// Heading tags h1-h6 (size factor × theme font size, bold).
    pub(super) h: Vec<TextTag>,
    pub(super) bold: TextTag,
    pub(super) italic: TextTag,
    pub(super) underline: TextTag,
    pub(super) strike: TextTag,
    /// Cached explicit size tags (`nt-size-{px}`); `GtkTextTag:size` is in
    /// Pango units (1024 = 1pt, 1px = 768).
    pub(super) sizes: RefCell<std::collections::HashMap<i32, TextTag>>,
    /// Justification tags: left / center / right / fill.
    pub(super) justify: Vec<TextTag>,
}

/// Tag table for the markdown preview (headings, bold, italic, code, links —
/// toolbar inserts).
pub(super) struct MdTags {
    pub(super) table: TextTagTable,
    pub(super) h: Vec<TextTag>,
    pub(super) bold: TextTag,
    pub(super) italic: TextTag,
    pub(super) code: TextTag,
    pub(super) link: TextTag,
}

pub(super) fn build_html_tags() -> HtmlTags {
    let table = TextTagTable::new();
    let mut h = Vec::with_capacity(6);
    for level in 1..=6usize {
        let tag = TextTag::new(Some(&format!("nt-h{level}")));
        tag.set_size((font_size(0) as f64 * HEADING_FACTORS[level - 1] * 768.0) as i32);
        tag.set_weight(700);
        table.add(&tag);
        h.push(tag);
    }
    let bold = TextTag::new(Some("nt-bold"));
    bold.set_weight(700);
    table.add(&bold);
    let italic = TextTag::new(Some("nt-italic"));
    italic.set_style(pango::Style::Italic);
    table.add(&italic);
    let underline = TextTag::new(Some("nt-underline"));
    underline.set_underline(pango::Underline::Single);
    table.add(&underline);
    let strike = TextTag::new(Some("nt-strike"));
    strike.set_strikethrough(true);
    table.add(&strike);

    let mut justify = Vec::with_capacity(4);
    for (name, just) in [
        ("nt-just-left", Justification::Left),
        ("nt-just-center", Justification::Center),
        ("nt-just-right", Justification::Right),
        ("nt-just-fill", Justification::Fill),
    ] {
        let tag = TextTag::new(Some(name));
        tag.set_justification(just);
        table.add(&tag);
        justify.push(tag);
    }

    HtmlTags {
        table,
        h,
        bold,
        italic,
        underline,
        strike,
        sizes: RefCell::new(std::collections::HashMap::new()),
        justify,
    }
}

pub(super) fn build_md_tags() -> MdTags {
    let table = TextTagTable::new();
    let mut h = Vec::with_capacity(6);
    for level in 1..=6usize {
        let tag = TextTag::new(Some(&format!("nt-md-h{level}")));
        tag.set_size((font_size(0) as f64 * HEADING_FACTORS[level - 1] * 768.0) as i32);
        tag.set_weight(700);
        table.add(&tag);
        h.push(tag);
    }
    let bold = TextTag::new(Some("nt-md-bold"));
    bold.set_weight(700);
    table.add(&bold);
    let italic = TextTag::new(Some("nt-md-italic"));
    italic.set_style(pango::Style::Italic);
    table.add(&italic);
    let code = TextTag::new(Some("nt-md-code"));
    code.set_family(Some(&mono_font()));
    table.add(&code);
    let link = TextTag::new(Some("nt-md-link"));
    link.set_underline(pango::Underline::Single);
    link.set_foreground(Some(&theme_common::resolve_color("primary")));
    table.add(&link);

    MdTags {
        table,
        h,
        bold,
        italic,
        code,
        link,
    }
}

/// Gets or creates the cached size tag for `px` (Pango units = px × 768).
pub(super) fn size_tag(tags: &HtmlTags, px: i32) -> TextTag {
    if let Some(tag) = tags.sizes.borrow().get(&px) {
        return tag.clone();
    }
    let tag = TextTag::new(Some(&format!("nt-size-{px}")));
    tag.set_size(px * 768);
    tags.table.add(&tag);
    tags.sizes.borrow_mut().insert(px, tag.clone());
    tag
}

/// One line of the editor's rich-text document (parse target of the HTML
/// subset the editor produces).
#[derive(Clone, Debug)]
pub(super) struct ParsedLine {
    pub(super) text: String,
    /// Per-char format bits (one entry per char of `text`):
    /// 1=bold, 2=italic, 4=underline, 8=strikeout.
    pub(super) fmt: Vec<u8>,
    /// 0 = paragraph, 1-6 = h1-h6.
    pub(super) heading: u8,
}

pub(super) fn current_fmt_bits(depth: &[u32; 4]) -> u8 {
    let mut bits = 0u8;
    if depth[0] > 0 {
        bits |= 1;
    }
    if depth[1] > 0 {
        bits |= 2;
    }
    if depth[2] > 0 {
        bits |= 4;
    }
    if depth[3] > 0 {
        bits |= 8;
    }
    bits
}

/// Tokenizer for the `h1`-`h6` / `p` / `b` / `i` / `u` / `s` / `br` subset
/// (plus entities) that the rich-text editor round-trips. Alignment is NOT
/// persisted (documented deviation: alignment tags are session-only).
#[allow(unused_assignments)]
pub(super) fn parse_html_subset(html: &str) -> Vec<ParsedLine> {
    let mut lines: Vec<ParsedLine> = Vec::new();
    let mut text = String::new();
    let mut fmt: Vec<u8> = Vec::new();
    let mut heading: u8 = 0;
    let mut started = false;
    let mut block_open = false;
    let mut depth = [0u32; 4];

    macro_rules! flush {
        () => {{
            lines.push(ParsedLine {
                text: std::mem::take(&mut text),
                fmt: std::mem::take(&mut fmt),
                heading,
            });
            heading = 0;
            started = false;
            depth = [0u32; 4];
        }};
    }

    let chars: Vec<char> = html.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c == '<' {
            let Some(rel) = chars[i..].iter().position(|&ch| ch == '>') else {
                text.push(c);
                fmt.push(current_fmt_bits(&depth));
                started = true;
                i += 1;
                continue;
            };
            let tag_body: String = chars[i + 1..i + rel].iter().collect();
            i += rel + 1;
            let body = tag_body.trim();
            let is_close = body.starts_with('/');
            let name: String = body
                .trim_start_matches('/')
                .trim_end_matches('/')
                .to_lowercase()
                .split_whitespace()
                .next()
                .unwrap_or_default()
                .to_string();

            match name.as_str() {
                "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
                    let level = name[1..].parse::<u8>().unwrap_or(1);
                    if is_close {
                        flush!();
                        block_open = false;
                    } else {
                        if block_open {
                            flush!();
                        }
                        block_open = true;
                        heading = level;
                    }
                }
                "p" => {
                    if is_close {
                        flush!();
                        block_open = false;
                    } else {
                        if block_open {
                            flush!();
                        }
                        block_open = true;
                        heading = 0;
                    }
                }
                "br" => {
                    if started || block_open {
                        flush!();
                    }
                }
                "b" | "strong" => {
                    if is_close {
                        depth[0] = depth[0].saturating_sub(1);
                    } else {
                        depth[0] += 1;
                    }
                }
                "i" | "em" => {
                    if is_close {
                        depth[1] = depth[1].saturating_sub(1);
                    } else {
                        depth[1] += 1;
                    }
                }
                "u" => {
                    if is_close {
                        depth[2] = depth[2].saturating_sub(1);
                    } else {
                        depth[2] += 1;
                    }
                }
                "s" | "strike" | "del" => {
                    if is_close {
                        depth[3] = depth[3].saturating_sub(1);
                    } else {
                        depth[3] += 1;
                    }
                }
                _ => {}
            }
            continue;
        }
        if c == '&' {
            if let Some(rel) = chars[i..].iter().position(|&ch| ch == ';') {
                let entity: String = chars[i + 1..i + rel].iter().collect();
                let decoded = match entity.as_str() {
                    "amp" => Some("&"),
                    "lt" => Some("<"),
                    "gt" => Some(">"),
                    "quot" => Some("\""),
                    "apos" | "#39" | "#x27" => Some("'"),
                    _ => None,
                };
                if let Some(decoded) = decoded {
                    text.push_str(decoded);
                    fmt.push(current_fmt_bits(&depth));
                    started = true;
                    i += rel + 1;
                    continue;
                }
            }
            text.push(c);
            fmt.push(current_fmt_bits(&depth));
            started = true;
            i += 1;
            continue;
        }
        text.push(c);
        fmt.push(current_fmt_bits(&depth));
        started = true;
        i += 1;
    }

    if block_open || started {
        flush!();
    }
    lines
}

pub(super) fn escape_html_text(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            _ => out.push(c),
        }
    }
    out
}

/// Serializes one run of uniformly formatted text into nested inline tags
/// (fixed order `b` > `i` > `u` > `s`).
pub(super) fn serialize_html_run(fmt: u8, text: &str) -> String {
    if text.is_empty() {
        return String::new();
    }
    let mut open = String::new();
    let mut close = String::new();
    if fmt & 1 != 0 {
        open.push_str("<b>");
        close.insert_str(0, "</b>");
    }
    if fmt & 2 != 0 {
        open.push_str("<i>");
        close.insert_str(0, "</i>");
    }
    if fmt & 4 != 0 {
        open.push_str("<u>");
        close.insert_str(0, "</u>");
    }
    if fmt & 8 != 0 {
        open.push_str("<s>");
        close.insert_str(0, "</s>");
    }
    format!("{open}{}{close}", escape_html_text(text))
}

/// Serializes the rich-text editor buffer back to the HTML subset
/// (inverse of `parse_html_subset`; empty buffer → `""`).
pub(super) fn serialize_html_editor(ui: &Rc<NotesUi>, tv: &TextView) -> String {
    let Some(tags) = ui.html_tags.borrow().as_ref().cloned() else {
        return String::new();
    };
    let buffer = tv.buffer();
    let (start, end) = buffer.bounds();
    let full = buffer.text(&start, &end, true).to_string();
    if full.is_empty() {
        return String::new();
    }

    let mut out = String::new();
    let mut offset = 0i32;
    for line in full.split('\n') {
        let line_start = offset;
        let mut line_out = String::new();
        let mut run_fmt = 0u8;
        let mut run_text = String::new();
        let mut iter = buffer.iter_at_offset(line_start);
        for ch in line.chars() {
            let mut fmt = 0u8;
            if iter.has_tag(&tags.bold) {
                fmt |= 1;
            }
            if iter.has_tag(&tags.italic) {
                fmt |= 2;
            }
            if iter.has_tag(&tags.underline) {
                fmt |= 4;
            }
            if iter.has_tag(&tags.strike) {
                fmt |= 8;
            }
            if fmt != run_fmt {
                line_out.push_str(&serialize_html_run(run_fmt, &run_text));
                run_fmt = fmt;
                run_text.clear();
            }
            run_text.push(ch);
            iter.forward_char();
        }
        line_out.push_str(&serialize_html_run(run_fmt, &run_text));

        let head_iter = buffer.iter_at_offset(line_start);
        let heading = (1..=6u8).find(|&n| head_iter.has_tag(&tags.h[(n - 1) as usize]));
        match heading {
            Some(n) => out.push_str(&format!("<h{n}>{line_out}</h{n}>")),
            None => out.push_str(&format!("<p>{line_out}</p>")),
        }
        offset += line.chars().count() as i32 + 1;
    }
    out
}

/// Loads `current_note_content` (HTML subset) into the editor: plain text
/// into the buffer + per-line heading / per-char inline tags. Pre-format is
/// loads and re-apply it to the last loaded character).
pub(super) fn load_html_into_editor(ui: &Rc<NotesUi>, tv: &TextView) {
    reset_preformat(ui);
    let html = ui.current_note_content.borrow().clone();
    let lines = parse_html_subset(&html);
    let buffer = tv.buffer();
    let plain: String = lines
        .iter()
        .map(|l| l.text.as_str())
        .collect::<Vec<_>>()
        .join("\n");
    buffer.set_text(&plain);

    let Some(tags) = ui.html_tags.borrow().as_ref().cloned() else {
        return;
    };
    let mut offset = 0i32;
    for line in &lines {
        let start = offset;
        let char_count = line.text.chars().count() as i32;
        if line.heading > 0 {
            let s = buffer.iter_at_offset(start);
            let e = buffer.iter_at_offset(start + char_count);
            buffer.apply_tag(&tags.h[(line.heading - 1) as usize], &s, &e);
        }
        for (ci, &fmt) in line.fmt.iter().enumerate() {
            let s = buffer.iter_at_offset(start + ci as i32);
            let mut e = s;
            e.forward_char();
            if fmt & 1 != 0 {
                buffer.apply_tag(&tags.bold, &s, &e);
            }
            if fmt & 2 != 0 {
                buffer.apply_tag(&tags.italic, &s, &e);
            }
            if fmt & 4 != 0 {
                buffer.apply_tag(&tags.underline, &s, &e);
            }
            if fmt & 8 != 0 {
                buffer.apply_tag(&tags.strike, &s, &e);
            }
        }
        offset += char_count + 1;
    }
    update_editor_placeholders(ui);
}

/// Finds the first occurrence of `pattern` in `chars` at or after `from`.
pub(super) fn find_char_pattern(chars: &[char], from: usize, pattern: &str) -> Option<usize> {
    let pat: Vec<char> = pattern.chars().collect();
    if pat.is_empty() || from + pat.len() > chars.len() {
        return None;
    }
    chars[from..]
        .windows(pat.len())
        .position(|w| *w == pat)
        .map(|p| from + p)
}

/// Renders one markdown source line into its preview display text (markers
/// removed) + inline runs as display char ranges. Preview format bits:
/// 1=bold, 2=italic, 4=code, 8=link.
pub(super) fn parse_markdown_line(line: &str) -> (String, Vec<(usize, usize, u8)>, u8) {
    let heading = md_get_heading_level(line);
    let content: &str = if heading > 0 {
        strip_heading_prefix(line)
    } else {
        line
    };
    let chars: Vec<char> = content.chars().collect();
    let mut display = String::new();
    let mut runs: Vec<(usize, usize, u8)> = Vec::new();
    let mut i = 0;

    while i < chars.len() {
        // **bold**
        if chars[i] == '*'
            && chars.get(i + 1) == Some(&'*')
            && let Some(close) = find_char_pattern(&chars, i + 2, "**")
        {
            let start = display.chars().count();
            display.extend(chars[i + 2..close].iter().copied());
            runs.push((start, display.chars().count(), 1));
            i = close + 2;
            continue;
        }
        // *italic*
        if chars[i] == '*'
            && let Some(close) = find_char_pattern(&chars, i + 1, "*")
        {
            let start = display.chars().count();
            display.extend(chars[i + 1..close].iter().copied());
            runs.push((start, display.chars().count(), 2));
            i = close + 1;
            continue;
        }
        // `code`
        if chars[i] == '`'
            && let Some(rel) = chars[i + 1..].iter().position(|&c| c == '`')
        {
            let close = i + 1 + rel;
            let start = display.chars().count();
            display.extend(chars[i + 1..close].iter().copied());
            runs.push((start, display.chars().count(), 4));
            i = close + 1;
            continue;
        }
        // [text](url) — preview shows the link text only (MarkdownText).
        if chars[i] == '['
            && let Some(rel) = chars[i + 1..].iter().position(|&c| c == ']')
        {
            let close = i + 1 + rel;
            if chars.get(close + 1) == Some(&'(')
                && let Some(rel2) = chars[close + 2..].iter().position(|&c| c == ')')
            {
                let url_end = close + 2 + rel2;
                let start = display.chars().count();
                display.extend(chars[i + 1..close].iter().copied());
                runs.push((start, display.chars().count(), 8));
                i = url_end + 1;
                continue;
            }
        }
        display.push(chars[i]);
        i += 1;
    }
    (display, runs, heading)
}
