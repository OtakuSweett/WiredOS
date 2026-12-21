//! Editor Markdown: preview, toggles de formato, links y headings.

use super::*;

/// Re-renders the preview TextView from the markdown editor's text.
pub(super) fn render_markdown_preview(ui: &Rc<NotesUi>) {
    let (Some(pv), Some(tags)) = (
        ui.md_preview.borrow().as_ref().cloned(),
        ui.md_tags.borrow().as_ref().cloned(),
    ) else {
        return;
    };
    let source = {
        let Some(tv) = ui.md_editor.borrow().as_ref().cloned() else {
            return;
        };
        let buffer = tv.buffer();
        let (start, end) = buffer.bounds();
        buffer.text(&start, &end, true).to_string()
    };

    let mut display_all = String::new();
    // (start, end, tag index): 0-5 = h1-h6, 6 = bold, 7 = italic, 8 = code,
    // 9 = link.
    let mut apps: Vec<(i32, i32, usize)> = Vec::new();
    let mut offset = 0i32;
    for line in source.split('\n') {
        let line_start = offset;
        let (display, runs, heading) = parse_markdown_line(line);
        let display_chars = display.chars().count() as i32;
        if heading > 0 {
            apps.push((
                line_start,
                line_start + display_chars,
                (heading - 1) as usize,
            ));
        }
        for (rs, re, bits) in runs {
            let abs_start = line_start + rs as i32;
            let abs_end = line_start + re as i32;
            if bits & 1 != 0 {
                apps.push((abs_start, abs_end, 6));
            }
            if bits & 2 != 0 {
                apps.push((abs_start, abs_end, 7));
            }
            if bits & 4 != 0 {
                apps.push((abs_start, abs_end, 8));
            }
            if bits & 8 != 0 {
                apps.push((abs_start, abs_end, 9));
            }
        }
        display_all.push_str(&display);
        offset += display_chars + 1;
    }

    let buffer = pv.buffer();
    buffer.set_text(&display_all);
    for (start, end, tag_idx) in apps {
        let s = buffer.iter_at_offset(start);
        let e = buffer.iter_at_offset(end);
        let tag = if tag_idx < 6 {
            tags.h[tag_idx].clone()
        } else {
            match tag_idx {
                6 => tags.bold.clone(),
                7 => tags.italic.clone(),
                8 => tags.code.clone(),
                _ => tags.link.clone(),
            }
        };
        buffer.apply_tag(&tag, &s, &e);
    }
}

pub(super) fn md_buffer_text(tv: &TextView) -> String {
    let buffer = tv.buffer();
    let (start, end) = buffer.bounds();
    buffer.text(&start, &end, true).to_string()
}

/// markers involved (documented deviation for non-ASCII sources).
pub(super) fn md_wrap_selection(ui: &Rc<NotesUi>, prefix: &str, suffix: &str) {
    let Some(tv) = ui.md_editor.borrow().as_ref().cloned() else {
        return;
    };
    let buffer = tv.buffer();
    let text = md_buffer_text(&tv);
    let chars: Vec<char> = text.chars().collect();
    let (start, end) = if let Some((s, e)) = buffer.selection_bounds() {
        (s.offset(), e.offset())
    } else {
        let pos = buffer.cursor_position();
        (pos, pos)
    };
    let prefix_len = prefix.chars().count();
    let suffix_len = suffix.chars().count();
    // Char-indexed views for string slicing (GTK offsets are char offsets).
    let (start_us, end_us) = (start as usize, end as usize);

    if start == end {
        // Insert markers, cursor between them.
        let mut new_text = String::new();
        new_text.extend(chars.iter().take(start_us).copied());
        new_text.push_str(prefix);
        new_text.push_str(suffix);
        new_text.extend(chars.iter().skip(end_us).copied());
        buffer.set_text(&new_text);
        let cursor = buffer.iter_at_offset(start + prefix_len as i32);
        buffer.place_cursor(&cursor);
    } else {
        let selected: String = chars[start_us..end_us].iter().collect();
        let before_start: String = chars
            .iter()
            .skip(start_us.saturating_sub(prefix_len))
            .take(prefix_len)
            .collect();
        let after_end: String = chars.iter().skip(end_us).take(suffix_len).collect();

        if before_start == prefix && after_end == suffix {
            // Already wrapped — unwrap.
            let mut new_text = String::new();
            new_text.extend(chars.iter().take(start_us - prefix_len).copied());
            new_text.push_str(&selected);
            new_text.extend(chars.iter().skip(end_us + suffix_len).copied());
            buffer.set_text(&new_text);
            let s = buffer.iter_at_offset(start - prefix_len as i32);
            let e = buffer.iter_at_offset(end - prefix_len as i32);
            buffer.select_range(&s, &e);
        } else if selected.starts_with(prefix) && selected.ends_with(suffix) {
            // Selection includes the markers — remove them.
            let unwrapped: String = chars
                .iter()
                .skip(prefix_len)
                .take(selected.chars().count() - prefix_len - suffix_len)
                .collect();
            let mut new_text = String::new();
            new_text.extend(chars.iter().take(start_us).copied());
            new_text.push_str(&unwrapped);
            new_text.extend(chars.iter().skip(end_us).copied());
            buffer.set_text(&new_text);
            let s = buffer.iter_at_offset(start);
            let e = buffer.iter_at_offset(start + unwrapped.chars().count() as i32);
            buffer.select_range(&s, &e);
        } else {
            // Wrap the selection.
            let mut new_text = String::new();
            new_text.extend(chars.iter().take(start_us).copied());
            new_text.push_str(prefix);
            new_text.push_str(&selected);
            new_text.push_str(suffix);
            new_text.extend(chars.iter().skip(end_us).copied());
            buffer.set_text(&new_text);
            let s = buffer.iter_at_offset(start + prefix_len as i32);
            let e = buffer.iter_at_offset(end + prefix_len as i32);
            buffer.select_range(&s, &e);
        }
    }
    tv.grab_focus();
}

pub(super) fn md_toggle_bold(ui: &Rc<NotesUi>) {
    md_wrap_selection(ui, "**", "**");
}

pub(super) fn md_toggle_italic(ui: &Rc<NotesUi>) {
    md_wrap_selection(ui, "*", "*");
}

pub(super) fn md_toggle_underline(ui: &Rc<NotesUi>) {
    md_wrap_selection(ui, "__", "__");
}

pub(super) fn md_toggle_strikethrough(ui: &Rc<NotesUi>) {
    md_wrap_selection(ui, "~~", "~~");
}

pub(super) fn md_toggle_code(ui: &Rc<NotesUi>) {
    md_wrap_selection(ui, "`", "`");
}

pub(super) fn md_insert_link(ui: &Rc<NotesUi>) {
    let Some(tv) = ui.md_editor.borrow().as_ref().cloned() else {
        return;
    };
    let buffer = tv.buffer();
    let text = md_buffer_text(&tv);
    let chars: Vec<char> = text.chars().collect();
    let (start, end) = if let Some((s, e)) = buffer.selection_bounds() {
        (s.offset(), e.offset())
    } else {
        let pos = buffer.cursor_position();
        (pos, pos)
    };
    let (start_us, end_us) = (start as usize, end as usize);

    if start == end {
        let mut new_text = String::new();
        new_text.extend(chars.iter().take(start_us).copied());
        new_text.push_str("[text](url)");
        new_text.extend(chars.iter().skip(end_us).copied());
        buffer.set_text(&new_text);
        // Select "text" for easy replacement.
        let s = buffer.iter_at_offset(start + 1);
        let e = buffer.iter_at_offset(start + 5);
        buffer.select_range(&s, &e);
    } else {
        let selected_len = end - start;
        let mut new_text = String::new();
        new_text.extend(chars.iter().take(start_us).copied());
        new_text.push_str(&format!("[{}](url)", &text[start_us..end_us]));
        new_text.extend(chars.iter().skip(end_us).copied());
        buffer.set_text(&new_text);
        // Select "url" for easy replacement.
        let s = buffer.iter_at_offset(start + selected_len + 3);
        let e = buffer.iter_at_offset(start + selected_len + 6);
        buffer.select_range(&s, &e);
    }
    tv.grab_focus();
}

pub(super) fn md_get_current_line(ui: &Rc<NotesUi>) -> (usize, usize, String) {
    let Some(tv) = ui.md_editor.borrow().as_ref().cloned() else {
        return (0, 0, String::new());
    };
    let buffer = tv.buffer();
    let text = md_buffer_text(&tv);
    let chars: Vec<char> = text.chars().collect();
    let pos = buffer.cursor_position().max(0) as usize;
    let pos = pos.min(chars.len());

    let mut line_start = pos;
    while line_start > 0 && chars[line_start - 1] != '\n' {
        line_start -= 1;
    }
    let mut line_end = pos;
    while line_end < chars.len() && chars[line_end] != '\n' {
        line_end += 1;
    }
    (
        line_start,
        line_end,
        chars[line_start..line_end].iter().collect(),
    )
}

pub(super) fn md_get_heading_level(line_text: &str) -> u8 {
    let mut count = 0usize;
    for ch in line_text.chars() {
        if ch == '#' && count < 6 {
            count += 1;
        } else {
            break;
        }
    }
    if count > 0 {
        let rest: String = line_text.chars().skip(count).take(1).collect();
        if let Some(c) = rest.chars().next()
            && c.is_whitespace()
        {
            return count as u8;
        }
    }
    0
}

/// `line.text.replace(/^#{1,6}\s*/, '')`).
pub(super) fn strip_heading_prefix(line_text: &str) -> &str {
    let chars: Vec<char> = line_text.chars().collect();
    let mut hashes = 0usize;
    while hashes < 6 && hashes < chars.len() && chars[hashes] == '#' {
        hashes += 1;
    }
    let mut end = hashes;
    while end < chars.len() && chars[end].is_whitespace() {
        end += 1;
    }
    let byte_len: usize = chars.iter().take(end).map(|c| c.len_utf8()).sum();
    &line_text[byte_len..]
}

pub(super) fn md_update_heading_display(ui: &Rc<NotesUi>) {
    let (_, _, line_text) = md_get_current_line(ui);
    let level = md_get_heading_level(&line_text);
    let display = if level > 0 {
        format!("H{level}")
    } else {
        "P".to_string()
    };
    *ui.md_current_heading.borrow_mut() = display.clone();
    if let Some(label) = ui.md_heading_label.borrow().as_ref() {
        label.set_text(&display);
    }
}

pub(super) fn md_set_heading_level(ui: &Rc<NotesUi>, level: u8) {
    let Some(tv) = ui.md_editor.borrow().as_ref().cloned() else {
        return;
    };
    let (line_start, line_end, line_text) = md_get_current_line(ui);
    let text = md_buffer_text(&tv);
    let chars: Vec<char> = text.chars().collect();

    let line_content = strip_heading_prefix(&line_text).to_string();
    let new_line = if level == 0 {
        line_content.clone()
    } else {
        format!("{} {line_content}", "#".repeat(level as usize))
    };

    let mut new_text = String::new();
    new_text.extend(chars.iter().take(line_start).copied());
    new_text.push_str(&new_line);
    new_text.extend(chars.iter().skip(line_end).copied());
    let buffer = tv.buffer();
    buffer.set_text(&new_text);
    let cursor_offset = if level > 0 {
        (level as usize + 1) as i32
    } else {
        0
    };
    let cursor = buffer
        .iter_at_offset(line_start as i32 + cursor_offset + line_content.chars().count() as i32);
    buffer.place_cursor(&cursor);
    md_update_heading_display(ui);
    tv.grab_focus();
}

pub(super) fn md_increase_heading(ui: &Rc<NotesUi>) {
    let (_, _, line_text) = md_get_current_line(ui);
    let current_level = md_get_heading_level(&line_text);
    if current_level < 6 {
        md_set_heading_level(ui, current_level + 1);
    }
}

pub(super) fn md_decrease_heading(ui: &Rc<NotesUi>) {
    let (_, _, line_text) = md_get_current_line(ui);
    let current_level = md_get_heading_level(&line_text);
    if current_level > 0 {
        md_set_heading_level(ui, current_level - 1);
    }
}

pub(super) fn tag_for_bit(tags: &HtmlTags, bit: u8) -> TextTag {
    match bit {
        1 => tags.bold.clone(),
        2 => tags.italic.clone(),
        4 => tags.underline.clone(),
        _ => tags.strike.clone(),
    }
}

/// Applies `tag` to every char in `[start, end)` (char offsets).
pub(super) fn apply_tag_range(buffer: &TextBuffer, tag: &TextTag, start: i32, end: i32) {
    let mut offset = start;
    while offset < end {
        let s = buffer.iter_at_offset(offset);
        let mut e = s;
        e.forward_char();
        buffer.apply_tag(tag, &s, &e);
        offset += 1;
    }
}

/// Removes `tag` from every char in `[start, end)`.
pub(super) fn remove_tag_range(buffer: &TextBuffer, tag: &TextTag, start: i32, end: i32) {
    let mut offset = start;
    while offset < end {
        let s = buffer.iter_at_offset(offset);
        let mut e = s;
        e.forward_char();
        if s.has_tag(tag) {
            buffer.remove_tag(tag, &s, &e);
        }
        offset += 1;
    }
}
