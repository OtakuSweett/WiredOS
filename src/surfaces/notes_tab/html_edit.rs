//! Editor HTML WYSIWYG: formato activo, pre-format-on-type, alineación y debounce.

use super::*;

pub(super) fn html_has_selection(buffer: &TextBuffer) -> Option<(i32, i32)> {
    if let Some((s, e)) = buffer.selection_bounds()
        && s.offset() != e.offset()
    {
        return Some((s.offset(), e.offset()));
    }
    None
}

/// Char offset to probe for cursor formatting: the char before the cursor
/// which reflects the preceding character's style).
pub(super) fn cursor_probe_offset(buffer: &TextBuffer) -> i32 {
    let len = buffer.bounds().1.offset();
    let pos = buffer.cursor_position();
    if pos >= len && pos > 0 { pos - 1 } else { pos }
}

/// selection → pre-format flag → cursor character.
pub(super) fn html_fmt_active(ui: &Rc<NotesUi>, bit: u8) -> bool {
    let Some(tv) = ui.html_editor.borrow().as_ref().cloned() else {
        return false;
    };
    let Some(tags) = ui.html_tags.borrow().as_ref().cloned() else {
        return false;
    };
    let buffer = tv.buffer();
    let tag = tag_for_bit(&tags, bit);

    if let Some((start, _)) = html_has_selection(&buffer) {
        let iter = buffer.iter_at_offset(start);
        return iter.has_tag(&tag);
    }
    let pre = match bit {
        1 => ui.preformat_bold.get(),
        2 => ui.preformat_italic.get(),
        4 => ui.preformat_underline.get(),
        _ => ui.preformat_strikeout.get(),
    };
    if let Some(v) = pre {
        return v;
    }
    let iter = buffer.iter_at_offset(cursor_probe_offset(&buffer));
    iter.has_tag(&tag)
}

/// tags (documented deviation: GTK cannot resolve the rendered size when a
/// character carries both).
pub(super) fn get_current_font_size(ui: &Rc<NotesUi>) -> i32 {
    let default = font_size(0);
    let Some(tv) = ui.html_editor.borrow().as_ref().cloned() else {
        return default;
    };
    let Some(tags) = ui.html_tags.borrow().as_ref().cloned() else {
        return default;
    };
    let buffer = tv.buffer();

    let size_at = |offset: i32| -> Option<i32> {
        let iter = buffer.iter_at_offset(offset);
        for (&px, tag) in tags.sizes.borrow().iter() {
            if iter.has_tag(tag) {
                return Some(px);
            }
        }
        for (i, tag) in tags.h.iter().enumerate() {
            if iter.has_tag(tag) {
                return Some((font_size(0) as f64 * HEADING_FACTORS[i]) as i32);
            }
        }
        None
    };

    if let Some((start, _)) = html_has_selection(&buffer) {
        return size_at(start).unwrap_or(default);
    }
    if let Some(v) = ui.preformat_font_size.get() {
        return v;
    }
    size_at(cursor_probe_offset(&buffer)).unwrap_or(default)
}

pub(super) fn has_active_preformat(ui: &Rc<NotesUi>) -> bool {
    ui.preformat_bold.get().is_some()
        || ui.preformat_italic.get().is_some()
        || ui.preformat_underline.get().is_some()
        || ui.preformat_strikeout.get().is_some()
        || ui.preformat_font_size.get().is_some()
}

pub(super) fn reset_preformat(ui: &Rc<NotesUi>) {
    ui.preformat_bold.set(None);
    ui.preformat_italic.set(None);
    ui.preformat_underline.set(None);
    ui.preformat_strikeout.set(None);
    ui.preformat_font_size.set(None);
}

/// `toggleBold`/`toggleItalic`/`toggleUnderline`/`toggleStrikeout`
/// flag toggled against the current visual state.
pub(super) fn toggle_html_fmt(ui: &Rc<NotesUi>, bit: u8) {
    let Some(tv) = ui.html_editor.borrow().as_ref().cloned() else {
        return;
    };
    let Some(tags) = ui.html_tags.borrow().as_ref().cloned() else {
        return;
    };
    let buffer = tv.buffer();
    let tag = tag_for_bit(&tags, bit);

    if let Some((start, end)) = html_has_selection(&buffer) {
        let first = buffer.iter_at_offset(start);
        if first.has_tag(&tag) {
            remove_tag_range(&buffer, &tag, start, end);
        } else {
            apply_tag_range(&buffer, &tag, start, end);
        }
    } else {
        let current = html_fmt_active(ui, bit);
        match bit {
            1 => ui.preformat_bold.set(Some(!current)),
            2 => ui.preformat_italic.set(Some(!current)),
            4 => ui.preformat_underline.set(Some(!current)),
            _ => ui.preformat_strikeout.set(Some(!current)),
        }
    }
    tv.grab_focus();
    refresh_html_toolbar(ui);
}

pub(super) fn set_font_size(ui: &Rc<NotesUi>, size: i32) {
    let Some(tv) = ui.html_editor.borrow().as_ref().cloned() else {
        return;
    };
    let Some(tags) = ui.html_tags.borrow().as_ref().cloned() else {
        return;
    };
    let buffer = tv.buffer();

    if let Some((start, end)) = html_has_selection(&buffer) {
        for tag in tags.sizes.borrow().values() {
            remove_tag_range(&buffer, tag, start, end);
        }
        let tag = size_tag(&tags, size);
        apply_tag_range(&buffer, &tag, start, end);
        let s = buffer.iter_at_offset(start);
        let e = buffer.iter_at_offset(end);
        buffer.select_range(&s, &e);
    } else {
        ui.preformat_font_size.set(Some(size));
    }
    tv.grab_focus();
    refresh_html_toolbar(ui);
}

/// `cursorSelection.alignment`).
pub(super) fn html_align_active(ui: &Rc<NotesUi>) -> u8 {
    let Some(tv) = ui.html_editor.borrow().as_ref().cloned() else {
        return 0;
    };
    let Some(tags) = ui.html_tags.borrow().as_ref().cloned() else {
        return 0;
    };
    let buffer = tv.buffer();
    let pos = match html_has_selection(&buffer) {
        Some((start, _)) => start,
        None => cursor_probe_offset(&buffer),
    };
    let iter = buffer.iter_at_offset(pos);
    for (i, tag) in tags.justify.iter().enumerate() {
        if iter.has_tag(tag) {
            return i as u8;
        }
    }
    0
}

/// it to the whole paragraph; GTK lines map 1:1 to the editor's lines).
pub(super) fn set_alignment(ui: &Rc<NotesUi>, justification: u8) {
    let Some(tv) = ui.html_editor.borrow().as_ref().cloned() else {
        return;
    };
    let Some(tags) = ui.html_tags.borrow().as_ref().cloned() else {
        return;
    };
    let buffer = tv.buffer();

    let (start, end) = match html_has_selection(&buffer) {
        Some(range) => range,
        None => {
            // Line range around the cursor.
            let pos = buffer.cursor_position();
            let mut line_start = buffer.iter_at_offset(pos);
            if !line_start.starts_line() {
                line_start.set_line_offset(0);
            }
            let mut line_end = line_start;
            if !line_end.ends_line() {
                line_end.set_line_offset(i32::MAX);
            }
            (line_start.offset(), line_end.offset())
        }
    };

    for tag in &tags.justify {
        remove_tag_range(&buffer, tag, start, end);
    }
    let s = buffer.iter_at_offset(start);
    let e = buffer.iter_at_offset(end);
    buffer.apply_tag(&tags.justify[justification as usize], &s, &e);
    tv.grab_focus();
    refresh_html_toolbar(ui);
}

/// Applies the explicit pre-format states to the character just typed
pub(super) fn apply_preformat_char(ui: &Rc<NotesUi>, buffer: &TextBuffer, start: i32, _end: i32) {
    let Some(tags) = ui.html_tags.borrow().as_ref().cloned() else {
        return;
    };
    let s = buffer.iter_at_offset(start);
    let mut e = s;
    e.forward_char();
    if let Some(v) = ui.preformat_bold.get() {
        if v {
            buffer.apply_tag(&tags.bold, &s, &e);
        } else {
            buffer.remove_tag(&tags.bold, &s, &e);
        }
    }
    if let Some(v) = ui.preformat_italic.get() {
        if v {
            buffer.apply_tag(&tags.italic, &s, &e);
        } else {
            buffer.remove_tag(&tags.italic, &s, &e);
        }
    }
    if let Some(v) = ui.preformat_underline.get() {
        if v {
            buffer.apply_tag(&tags.underline, &s, &e);
        } else {
            buffer.remove_tag(&tags.underline, &s, &e);
        }
    }
    if let Some(v) = ui.preformat_strikeout.get() {
        if v {
            buffer.apply_tag(&tags.strike, &s, &e);
        } else {
            buffer.remove_tag(&tags.strike, &s, &e);
        }
    }
    if let Some(px) = ui.preformat_font_size.get() {
        for tag in tags.sizes.borrow().values() {
            buffer.remove_tag(tag, &s, &e);
        }
        let tag = size_tag(&tags, px);
        buffer.apply_tag(&tag, &s, &e);
    }
}

pub(super) fn restart_save_debounce(ui: &Rc<NotesUi>) {
    if let Some(id) = ui.save_debounce.borrow_mut().take() {
        id.remove();
    }
    let ui2 = Rc::clone(ui);
    let id = glib::timeout_add_local_once(Duration::from_millis(500), move || {
        if !ui2.current_note_id.borrow().is_empty() && ui2.editor_dirty.get() {
            save_current_note(&ui2);
        }
    });
    *ui.save_debounce.borrow_mut() = Some(id);
}

pub(super) fn update_loading_overlay(ui: &Rc<NotesUi>) {
    if let Some(overlay) = ui.loading_overlay.borrow().as_ref() {
        overlay.set_visible(ui.loading_note.get());
        overlay.queue_draw();
    }
}

/// the text origin while the buffer is empty).
pub(super) fn update_editor_placeholders(ui: &Rc<NotesUi>) {
    let html_empty = ui
        .html_editor
        .borrow()
        .as_ref()
        .map(|tv| md_buffer_text(tv).is_empty())
        .unwrap_or(false);
    if let Some(label) = ui.html_placeholder_label.borrow().as_ref() {
        label.set_visible(html_empty);
    }
    let md_empty = ui
        .md_editor
        .borrow()
        .as_ref()
        .map(|tv| md_buffer_text(tv).is_empty())
        .unwrap_or(false);
    if let Some(label) = ui.md_placeholder_label.borrow().as_ref() {
        label.set_visible(md_empty);
    }
}

/// Pushes the current font size / format states into the HTML toolbar
/// (registered by `build_html_toolbar`).
pub(super) fn refresh_html_toolbar(ui: &Rc<NotesUi>) {
    if let Some(refresh) = ui.html_toolbar_refresh.borrow().as_ref() {
        refresh();
    }
}

/// Toolbar glyph markup with italic / underline / strikeout support (the
/// base `markup` helper only carries weight).
#[allow(clippy::too_many_arguments)]
pub(super) fn tool_glyph_markup(
    text: &str,
    family: &str,
    px: i32,
    weight: Option<i32>,
    italic: bool,
    underline: bool,
    strike: bool,
    color: &str,
) -> String {
    let mut attrs = format!("font_desc='{family} {px}px' foreground='{color}'");
    if let Some(weight) = weight {
        attrs.push_str(&format!(" weight='{weight}'"));
    }
    if italic {
        attrs.push_str(" style='italic'");
    }
    if underline {
        attrs.push_str(" underline='single'");
    }
    if strike {
        attrs.push_str(" strikethrough='true'");
    }
    format!("<span {attrs}>{}</span>", glib::markup_escape_text(text))
}

pub(super) fn tool_separator() -> DrawingArea {
    let area = DrawingArea::new();
    area.set_size_request(1, 24);
    area.set_valign(gtk4::Align::Center);
    let (r, g, b) = parse_hex_rgb(&theme_common::resolve_color("outline"));
    area.set_draw_func(move |_, cr, w, h| {
        cr.set_source_rgba(r, g, b, 0.3);
        cr.rectangle(0.0, 0.0, f64::from(w), f64::from(h));
        let _ = cr.fill();
    });
    area
}
