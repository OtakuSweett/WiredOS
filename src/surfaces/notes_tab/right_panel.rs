use super::*;

/// Rebuilds the right panel for the current selection: placeholder
/// markdown split column. The previous content stays visible while a note
pub(crate) fn empty_state_visible(current_note_id: &str) -> bool {
    current_note_id.is_empty()
}

pub(super) fn selected_note_opens_editor(selected_index: i32, notes: &[NoteEntry]) -> bool {
    if selected_index < 0 {
        return false;
    }
    notes
        .get(selected_index as usize)
        .is_some_and(|n| !n.is_create_button)
}

pub(super) fn rebuild_right_panel(ui: &Rc<NotesUi>) {
    let Some(panel) = ui.right_panel.borrow().as_ref().cloned() else {
        return;
    };
    while let Some(child) = panel.first_child() {
        panel.remove(&child);
    }
    // Editor widgets are destroyed with the panel.
    *ui.html_editor.borrow_mut() = None;
    *ui.md_editor.borrow_mut() = None;
    *ui.md_preview.borrow_mut() = None;
    *ui.md_heading_label.borrow_mut() = None;
    *ui.font_size_field.borrow_mut() = None;
    *ui.html_toolbar_refresh.borrow_mut() = None;
    *ui.html_toolbar_syncs.borrow_mut() = Vec::new();
    *ui.html_tags.borrow_mut() = None;
    *ui.md_tags.borrow_mut() = None;
    *ui.md_editor_scroll.borrow_mut() = None;
    *ui.md_preview_scroll.borrow_mut() = None;
    *ui.html_placeholder_label.borrow_mut() = None;
    *ui.md_placeholder_label.borrow_mut() = None;

    let note_id = ui.current_note_id.borrow().clone();
    if empty_state_visible(&note_id) {
        let label = text_label(
            &crate::shell::i18n::t("notes.select_or_create"),
            &ui_font(),
            font_size(0),
            None,
            &theme_common::resolve_color("outline"),
        );
        label.set_halign(gtk4::Align::Center);
        label.set_valign(gtk4::Align::Center);
        label.set_hexpand(true);
        label.set_vexpand(true);
        panel.append(&label);
        return;
    }

    if ui.current_note_is_markdown.get() {
        build_md_column(ui, &panel);
    } else {
        build_html_column(ui, &panel);
    }
}

pub(super) fn placeholder_label(text: &str) -> Label {
    let label = Label::new(None);
    let color = with_alpha(&theme_common::resolve_color("overSurface"), 0.5);
    label.set_markup(&markup(text, &ui_font(), font_size(0), None, &color));
    label.set_halign(gtk4::Align::Start);
    label.set_valign(gtk4::Align::Start);
    label.set_margin_start(8);
    label.set_margin_top(8);
    label.set_can_target(false);
    label.set_visible(false);
    label
}

pub(super) fn build_html_column(ui: &Rc<NotesUi>, column: &Box) {
    column.append(&build_html_toolbar(ui));
    column.append(&separator(false));

    let ed_overlay = gtk4::Overlay::new();
    ed_overlay.set_hexpand(true);
    ed_overlay.set_vexpand(true);
    let scroll = ScrolledWindow::new();
    scroll.set_hexpand(true);
    scroll.set_vexpand(true);
    scroll.set_propagate_natural_width(false);
    scroll.set_propagate_natural_height(false);

    let tags = Rc::new(build_html_tags());
    let buffer = TextBuffer::new(Some(&tags.table));
    let tv = TextView::with_buffer(&buffer);
    tv.add_css_class("nt-editor");
    tv.set_wrap_mode(WrapMode::WordChar);
    tv.set_left_margin(8);
    tv.set_right_margin(8);
    tv.set_top_margin(8);
    tv.set_bottom_margin(8);
    scroll.set_child(Some(&tv));
    ed_overlay.set_child(Some(&scroll));

    let placeholder = placeholder_label(&crate::shell::i18n::t("notes.start_typing"));
    ed_overlay.add_overlay(&placeholder);
    *ui.html_placeholder_label.borrow_mut() = Some(placeholder.clone());

    column.append(&ed_overlay);

    *ui.html_tags.borrow_mut() = Some(Rc::clone(&tags));
    *ui.html_editor.borrow_mut() = Some(tv.clone());
    wire_html_editor(ui, &tv);

    // Pre-fill with the current content (old note while loading, new note
    // right after a load).
    if !ui.current_note_content.borrow().is_empty() {
        load_html_into_editor(ui, &tv);
    } else {
        update_editor_placeholders(ui);
    }
}

/// (editor | vertical separator | preview).
pub(super) fn build_md_column(ui: &Rc<NotesUi>, column: &Box) {
    column.append(&build_md_toolbar(ui));
    column.append(&separator(false));

    let split = Box::new(Orientation::Horizontal, 8);
    split.set_hexpand(true);
    split.set_vexpand(true);

    let ed_overlay = gtk4::Overlay::new();
    ed_overlay.set_hexpand(true);
    ed_overlay.set_vexpand(true);
    let ed_scroll = ScrolledWindow::new();
    ed_scroll.set_hexpand(true);
    ed_scroll.set_vexpand(true);
    ed_scroll.set_propagate_natural_width(false);
    ed_scroll.set_propagate_natural_height(false);
    let tv = TextView::new();
    tv.add_css_class("nt-editor-mono");
    tv.set_wrap_mode(WrapMode::WordChar);
    tv.set_left_margin(8);
    tv.set_right_margin(8);
    tv.set_top_margin(8);
    tv.set_bottom_margin(8);
    ed_scroll.set_child(Some(&tv));
    ed_overlay.set_child(Some(&ed_scroll));
    let placeholder = placeholder_label(&crate::shell::i18n::t("notes.write_markdown"));
    ed_overlay.add_overlay(&placeholder);
    *ui.md_placeholder_label.borrow_mut() = Some(placeholder.clone());
    split.append(&ed_overlay);

    split.append(&separator(true));

    let pv_scroll = ScrolledWindow::new();
    pv_scroll.set_hexpand(true);
    pv_scroll.set_vexpand(true);
    pv_scroll.set_propagate_natural_width(false);
    pv_scroll.set_propagate_natural_height(false);
    let md_tags = Rc::new(build_md_tags());
    let pv_buffer = TextBuffer::new(Some(&md_tags.table));
    let pv = TextView::with_buffer(&pv_buffer);
    pv.add_css_class("nt-preview");
    pv.set_editable(false);
    pv.set_cursor_visible(false);
    pv.set_wrap_mode(WrapMode::WordChar);
    pv.set_left_margin(8);
    pv.set_right_margin(8);
    pv.set_top_margin(8);
    pv.set_bottom_margin(8);
    pv_scroll.set_child(Some(&pv));
    split.append(&pv_scroll);

    column.append(&split);

    *ui.md_tags.borrow_mut() = Some(Rc::clone(&md_tags));
    *ui.md_editor.borrow_mut() = Some(tv.clone());
    *ui.md_preview.borrow_mut() = Some(pv.clone());
    *ui.md_editor_scroll.borrow_mut() = Some(ed_scroll.clone());
    *ui.md_preview_scroll.borrow_mut() = Some(pv_scroll.clone());
    wire_md_editor(ui, &tv);
    wire_scroll_sync(ui);

    // Pre-fill (old note while loading).
    if !ui.current_note_content.borrow().is_empty() {
        tv.buffer().set_text(&ui.current_note_content.borrow());
    } else {
        update_editor_placeholders(ui);
    }
    md_update_heading_display(ui);
    render_markdown_preview(ui);
}
