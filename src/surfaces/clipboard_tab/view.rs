//! 1081-1097, variante expandida 900×392) + API pública
//! (entry/focus_entry/prepare/escape_busy) + tarjeta placeholder.
//! Excepción de cohesión documentada (precedente `bar_popup` 981L).

use super::*;

#[derive(Clone)]
pub struct ClipboardTabView {
    pub root: Box,
    inner: Rc<RefCell<Inner>>,
}

impl ClipboardTabView {
    /// `prefixIcon: Icons.clipboard`, `onBackspaceOnEmpty`, Escape dismissal
    /// handled by the launcher unless the view is busy (delete/alias/expand/
    /// clear-confirm — see `escape_busy`).
    pub fn new(
        left_panel_width: i32,
        prefix_icon: &str,
        on_backspace_empty: Rc<dyn Fn()>,
        on_dismiss: Rc<dyn Fn()>,
    ) -> Self {
        let root = Box::new(Orientation::Horizontal, 8);
        root.set_size_request(900, 392);
        root.set_hexpand(false);
        root.set_vexpand(false);

        // -- Left column (:698-992) -----------------------------------------
        let left_panel = Box::new(Orientation::Vertical, 0);
        left_panel.set_size_request(left_panel_width, -1);
        left_panel.set_hexpand(false);
        left_panel.set_vexpand(true);

        // Search row (:707-712): height 48, spacing 8.
        let search_row = Box::new(Orientation::Horizontal, 8);
        search_row.set_size_request(-1, SEARCH_H);
        search_row.set_vexpand(false);
        search_row.set_valign(gtk4::Align::Start);

        // pill 32×32 "primary" radius(-4) + 18px glyph, transparent entry.
        let search_wrap = crate::components::StyledRect::new("pane");
        let pill_r_48 = if styling_radius(4) > 0.0 {
            (SEARCH_H as f64) * 0.5
        } else {
            0.0
        };
        let pill_r_32 = if styling_radius(0) > 0.0 { 16.0 } else { 0.0 };
        search_wrap.set_radius(pill_r_48);
        search_wrap.overlay.set_size_request(-1, SEARCH_H);
        search_wrap.overlay.set_hexpand(true);
        search_wrap.overlay.set_vexpand(false);
        let search_inner = Box::new(Orientation::Horizontal, 8);
        search_inner.set_margin_start(8);
        search_inner.set_margin_end(8);
        search_inner.set_margin_top(8);
        search_inner.set_margin_bottom(8);

        let pill = crate::components::StyledRect::new("primary");
        pill.set_radius(pill_r_32);
        pill.overlay.set_size_request(32, 32);
        pill.overlay.set_hexpand(false);
        pill.overlay.set_vexpand(false);
        pill.overlay.set_halign(gtk4::Align::Start);
        pill.overlay.set_valign(gtk4::Align::Center);
        let pill_glyph = glyph_label(prefix_icon, "", "clip-search-glyph");
        pill.set_child(&pill_glyph);
        let pill_wrap = Box::new(Orientation::Vertical, 0);
        pill_wrap.set_size_request(32, 32);
        pill_wrap.set_hexpand(false);
        pill_wrap.set_vexpand(false);
        pill_wrap.set_valign(gtk4::Align::Center);
        pill_wrap.append(&pill.overlay);
        search_inner.append(&pill_wrap);

        let entry = Entry::new();
        entry.set_hexpand(true);
        entry.set_valign(gtk4::Align::Center);
        entry.add_css_class("clip-search-entry");
        entry.set_placeholder_text(Some(&i18n::t("clipboard.search")));
        search_inner.append(&entry);
        search_wrap.set_child(&search_inner);
        let search_holder = Box::new(Orientation::Vertical, 0);
        search_holder.set_hexpand(true);
        search_holder.set_vexpand(false);
        search_holder.set_valign(gtk4::Align::Center);
        search_holder.append(&search_wrap.overlay);
        search_row.append(&search_holder);

        // Clear button (:876-983): StyledRect 48→120 × 48, radius =
        // searchInput.radius, variant pane/focus(hover)/error(confirm);
        // content margins 8 spacing 8: icon 32w 20px (trash/alert) + confirm
        // label (Bold, opacity 0→1).
        let clear_btn = crate::components::StyledRect::new("pane");
        clear_btn.set_radius(pill_r_48);
        clear_btn.overlay.set_size_request(48, SEARCH_H);
        clear_btn.overlay.set_hexpand(false);
        clear_btn.overlay.set_vexpand(false);
        clear_btn.overlay.set_halign(gtk4::Align::End);
        clear_btn.overlay.set_valign(gtk4::Align::Center);
        let clear_inner = Box::new(Orientation::Horizontal, 8);
        clear_inner.set_margin_start(8);
        clear_inner.set_margin_end(8);
        clear_inner.set_margin_top(8);
        clear_inner.set_margin_bottom(8);
        let clear_icon = Label::new(Some(icons::TRASH));
        clear_icon.set_size_request(32, -1);
        clear_icon.set_halign(gtk4::Align::Center);
        clear_icon.set_valign(gtk4::Align::Center);
        clear_icon.add_css_class("clip-glyph");
        clear_icon.add_css_class("clip-glyph-20");
        clear_icon.add_css_class("clip-clear-icon-normal");
        clear_inner.append(&clear_icon);
        let clear_label = Label::new(Some(&i18n::t("clipboard.clear_all_confirm")));
        clear_label.set_hexpand(true);
        clear_label.set_halign(gtk4::Align::Start);
        clear_label.set_valign(gtk4::Align::Center);
        clear_label.set_ellipsize(gtk4::pango::EllipsizeMode::End);
        clear_label.add_css_class("clip-clear-label");
        clear_label.set_opacity(0.0);
        clear_label.set_visible(false);
        clear_inner.append(&clear_label);
        clear_btn.set_child(&clear_inner);
        let clear_holder = Box::new(Orientation::Vertical, 0);
        clear_holder.set_hexpand(false);
        clear_holder.set_vexpand(false);
        clear_holder.set_valign(gtk4::Align::Center);
        clear_holder.append(&clear_btn.overlay);
        search_row.append(&clear_holder);

        left_panel.append(&search_row);

        // List area (:985-992): top margin 8, fills the rest.
        let list_area = Box::new(Orientation::Vertical, 0);
        list_area.set_margin_top(8);
        list_area.set_vexpand(true);

        let list_scrolled = ScrolledWindow::new();
        list_scrolled.set_vexpand(true);
        list_scrolled.set_propagate_natural_width(false);
        list_scrolled.set_propagate_natural_height(false);
        list_scrolled.set_hscrollbar_policy(gtk4::PolicyType::Never);
        let list_box = Box::new(Orientation::Vertical, 0);
        list_scrolled.set_child(Some(&list_box));
        list_area.append(&list_scrolled);

        // Empty state (:2396-2426): centered Column spacing 8: clipboard glyph
        // 48px surfaceBright + "no_history" Bold + "copy_to_start" fontSize(-2).
        let empty_box = Box::new(Orientation::Vertical, 8);
        empty_box.set_hexpand(true);
        empty_box.set_vexpand(true);
        empty_box.set_valign(gtk4::Align::Center);
        let empty_glyph = glyph_label(icons::CLIPBOARD, "clip-glyph-48", "clip-empty-glyph");
        empty_box.append(&empty_glyph);
        let empty_title = Label::new(Some(&i18n::t("clipboard.no_history")));
        empty_title.set_halign(gtk4::Align::Center);
        empty_title.add_css_class("clip-empty-title");
        empty_box.append(&empty_title);
        let empty_sub = Label::new(Some(&i18n::t("clipboard.copy_to_start")));
        empty_sub.set_halign(gtk4::Align::Center);
        empty_sub.add_css_class("clip-empty-sub");
        empty_box.append(&empty_sub);
        list_area.append(&empty_box);
        empty_box.set_visible(false);

        left_panel.append(&list_area);
        root.append(&left_panel);

        let vsep = Box::new(Orientation::Vertical, 0);
        vsep.set_size_request(2, -1);
        vsep.set_vexpand(true);
        vsep.add_css_class("clip-vsep");
        root.append(&vsep);

        // -- Preview panel (:2435-3583) --------------------------------------
        let preview_holder = Box::new(Orientation::Vertical, 0);
        preview_holder.set_size_request(580, -1);
        preview_holder.set_hexpand(true);
        preview_holder.set_vexpand(true);

        let preview_content = Box::new(Orientation::Vertical, 0);
        preview_content.set_vexpand(true);

        // Preview area (top → separator, bottom margin 8).
        let preview_area = Box::new(Orientation::Vertical, 0);
        preview_area.set_margin_bottom(8);
        preview_area.set_vexpand(true);

        let preview_image = Picture::new();
        preview_image.set_content_fit(gtk4::ContentFit::Contain);
        preview_image.set_can_shrink(true);
        preview_image.set_hexpand(true);
        preview_image.set_vexpand(true);
        preview_image.set_visible(false);
        let preview_image_wrap = ScrolledWindow::new();
        preview_image_wrap.set_hexpand(true);
        preview_image_wrap.set_vexpand(true);
        preview_image_wrap.set_propagate_natural_width(false);
        preview_image_wrap.set_propagate_natural_height(false);
        preview_image_wrap.set_hscrollbar_policy(gtk4::PolicyType::Never);
        preview_image_wrap.set_vscrollbar_policy(gtk4::PolicyType::Never);
        preview_image_wrap.set_visible(false);
        preview_image_wrap.set_child(Some(&preview_image));
        preview_area.append(&preview_image_wrap);

        // Video / Audio multimedia preview (bounded ScrolledWindow, never pushes layout)
        let preview_video = gtk4::Video::new();
        preview_video.set_autoplay(true);
        preview_video.set_loop(true);
        preview_video.set_hexpand(true);
        preview_video.set_vexpand(true);
        let preview_video_wrap = ScrolledWindow::new();
        preview_video_wrap.set_hexpand(true);
        preview_video_wrap.set_vexpand(true);
        preview_video_wrap.set_propagate_natural_width(false);
        preview_video_wrap.set_propagate_natural_height(false);
        preview_video_wrap.set_hscrollbar_policy(gtk4::PolicyType::Never);
        preview_video_wrap.set_vscrollbar_policy(gtk4::PolicyType::Never);
        preview_video_wrap.set_visible(false);
        preview_video_wrap.set_child(Some(&preview_video));
        preview_area.append(&preview_video_wrap);

        // Image loading placeholder (:2557-2585): 120×120 surfaceBright
        // radius(4) + image glyph 48px srItem("overprimary").
        let preview_img_placeholder = build_120_card(icons::IMAGE);
        preview_img_placeholder.set_visible(false);
        preview_area.append(&preview_img_placeholder);

        // File card (:3156-3200): centered Column spacing 16 — 120×120 card +
        // file glyph 48px + file name; click opens the item.
        let preview_file_box = Box::new(Orientation::Vertical, 16);
        preview_file_box.set_hexpand(true);
        preview_file_box.set_vexpand(true);
        preview_file_box.set_valign(gtk4::Align::Center);
        let file_card = build_120_card(icons::FILE);
        file_card.set_halign(gtk4::Align::Center);
        preview_file_box.append(&file_card);
        let preview_file_name = Label::new(None);
        preview_file_name.set_halign(gtk4::Align::Center);
        preview_file_name.set_ellipsize(gtk4::pango::EllipsizeMode::End);
        preview_file_name.add_css_class("clip-preview-text");
        preview_file_box.append(&preview_file_name);
        preview_file_box.set_visible(false);
        preview_area.append(&preview_file_box);

        // Text preview (:2589-2650): scrollable wrapped text (Phase B: plain
        // content; link embed not ported).
        let preview_text_scroll = ScrolledWindow::new();
        preview_text_scroll.set_vexpand(true);
        preview_text_scroll.set_propagate_natural_width(false);
        preview_text_scroll.set_propagate_natural_height(false);
        preview_text_scroll.set_hscrollbar_policy(gtk4::PolicyType::Never);
        preview_text_scroll.set_visible(false);

        let text_col = Box::new(Orientation::Vertical, 10);
        text_col.set_hexpand(true);

        let preview_link_box = Box::new(Orientation::Horizontal, 0);
        preview_link_box.add_css_class("clip-link-card");
        preview_link_box.set_hexpand(true);
        preview_link_box.set_visible(false);
        let link_accent = Box::new(Orientation::Vertical, 0);
        link_accent.set_size_request(4, -1);
        link_accent.set_hexpand(false);
        link_accent.add_css_class("clip-link-accent");
        preview_link_box.append(&link_accent);
        let link_inner = Box::new(Orientation::Vertical, 6);
        link_inner.set_hexpand(true);
        link_inner.set_margin_start(12);
        link_inner.set_margin_end(12);
        link_inner.set_margin_top(10);
        link_inner.set_margin_bottom(10);
        let preview_link_site = Label::new(None);
        preview_link_site.set_halign(gtk4::Align::Start);
        preview_link_site.set_ellipsize(gtk4::pango::EllipsizeMode::End);
        preview_link_site.add_css_class("clip-link-site");
        link_inner.append(&preview_link_site);
        let preview_link_title = Label::new(None);
        preview_link_title.set_halign(gtk4::Align::Start);
        preview_link_title.set_wrap(true);
        preview_link_title.set_max_width_chars(46);
        preview_link_title.set_xalign(0.0);
        preview_link_title.add_css_class("clip-link-title");
        link_inner.append(&preview_link_title);
        let preview_link_desc = Label::new(None);
        preview_link_desc.set_halign(gtk4::Align::Start);
        preview_link_desc.set_wrap(true);
        preview_link_desc.set_max_width_chars(46);
        preview_link_desc.set_xalign(0.0);
        preview_link_desc.add_css_class("clip-link-desc");
        link_inner.append(&preview_link_desc);
        let preview_link_url = Label::new(None);
        preview_link_url.set_halign(gtk4::Align::Start);
        preview_link_url.set_ellipsize(gtk4::pango::EllipsizeMode::End);
        preview_link_url.set_single_line_mode(true);
        preview_link_url.add_css_class("clip-link-url");
        link_inner.append(&preview_link_url);
        let preview_link_thumb = Picture::new();
        preview_link_thumb.set_content_fit(gtk4::ContentFit::Cover);
        preview_link_thumb.set_can_shrink(true);
        preview_link_thumb.set_hexpand(true);
        preview_link_thumb.set_size_request(-1, 120);
        preview_link_thumb.set_visible(false);
        link_inner.append(&preview_link_thumb);
        preview_link_box.append(&link_inner);
        text_col.append(&preview_link_box);

        let preview_text = Label::new(None);
        preview_text.set_halign(gtk4::Align::Start);
        preview_text.set_wrap(true);
        preview_text.set_wrap_mode(gtk4::pango::WrapMode::WordChar);
        preview_text.set_xalign(0.0);
        preview_text.set_selectable(true);
        preview_text.set_margin_top(8);
        preview_text.add_css_class("clip-preview-text");
        text_col.append(&preview_text);
        preview_text_scroll.set_child(Some(&text_col));
        preview_area.append(&preview_text_scroll);

        preview_content.append(&preview_area);

        // Horizontal separator (:3259-3267): height 2, overBackground @ 0.1.
        let hsep = Box::new(Orientation::Horizontal, 0);
        hsep.set_size_request(-1, 2);
        hsep.add_css_class("clip-hsep");
        preview_content.append(&hsep);

        // Metadata section (:3269-3560): height 80, margin top 8, Row spacing
        // 8: info column (MIME/Size row, Date/Checksum row; labels fontSize(-2)
        // outline, values fontSize overBackground) + open button 36×36.
        let preview_meta = Box::new(Orientation::Horizontal, 8);
        preview_meta.set_size_request(-1, 80);
        preview_meta.set_margin_top(8);

        let info_col = Box::new(Orientation::Vertical, 4);
        info_col.set_hexpand(true);
        let meta_row1 = Box::new(Orientation::Horizontal, 8);
        let (mime_col, meta_mime) = column(&i18n::t("clipboard.mime_type"));
        mime_col.set_hexpand(true);
        let (size_col, meta_size) = column(&i18n::t("clipboard.size"));
        size_col.set_hexpand(true);
        meta_row1.append(&mime_col);
        meta_row1.append(&size_col);
        let meta_row2 = Box::new(Orientation::Horizontal, 8);
        let (date_col, meta_date) = column(&i18n::t("clipboard.date"));
        date_col.set_hexpand(true);
        let (checksum_col, meta_checksum) = column(&i18n::t("clipboard.checksum"));
        checksum_col.set_hexpand(true);
        meta_row2.append(&date_col);
        meta_row2.append(&checksum_col);
        info_col.append(&meta_row1);
        info_col.append(&meta_row2);
        preview_meta.append(&info_col);

        // Open button (:3480-3520): 36×36 StyledRect common (hover: focus +
        // surfaceBright), radius(0), popOpen glyph; click → openItem.
        let open_btn = crate::components::StyledRect::new("common");
        open_btn.set_radius(if styling_radius(0) > 0.0 { 18.0 } else { 0.0 });
        open_btn.overlay.set_size_request(36, 36);
        open_btn.overlay.set_halign(gtk4::Align::End);
        open_btn.overlay.set_valign(gtk4::Align::Start);
        open_btn.overlay.set_hexpand(false);
        open_btn.overlay.set_vexpand(false);
        let open_glyph = glyph_label(icons::POP_OPEN, "clip-glyph-20", "clip-open-glyph-normal");
        open_btn.set_child(&open_glyph);
        let open_wrap = Box::new(Orientation::Vertical, 0);
        open_wrap.set_size_request(36, 36);
        open_wrap.set_halign(gtk4::Align::End);
        open_wrap.set_valign(gtk4::Align::Start);
        open_wrap.set_hexpand(false);
        open_wrap.append(&open_btn.overlay);
        preview_meta.append(&open_wrap);

        preview_content.append(&preview_meta);
        preview_content.set_visible(false);
        preview_holder.append(&preview_content);

        // Cactus placeholder (:3569-3583): centered 48px surfaceBright glyph.
        let preview_placeholder = Box::new(Orientation::Vertical, 0);
        preview_placeholder.set_hexpand(true);
        preview_placeholder.set_vexpand(true);
        preview_placeholder.set_valign(gtk4::Align::Center);
        let cactus = glyph_label(icons::CACTUS, "clip-glyph-48", "clip-cactus");
        preview_placeholder.append(&cactus);
        preview_holder.append(&preview_placeholder);

        root.append(&preview_holder);

        let inner = Rc::new(RefCell::new(Inner {
            _search_wrap: search_wrap,
            _pill: pill,
            search_entry: entry.clone(),
            clear_btn,
            clear_icon,
            clear_label,
            list_scrolled,
            list_box,
            empty_box,
            preview_content,
            preview_image_wrap,
            preview_image,
            preview_video_wrap,
            preview_video,
            preview_img_placeholder,
            preview_file_box,
            preview_file_name,
            preview_text_scroll,
            preview_link_box,
            preview_link_thumb,
            preview_link_site,
            preview_link_title,
            preview_link_desc,
            preview_link_url,
            preview_text,
            meta_mime: meta_mime.clone(),
            meta_size: meta_size.clone(),
            meta_date: meta_date.clone(),
            meta_checksum: meta_checksum.clone(),
            open_btn,
            open_glyph,
            preview_placeholder,
            source: Vec::new(),
            total: 0,
            items: Vec::new(),
            rows: Vec::new(),
            search_text: String::new(),
            selected: -1,
            expanded: -1,
            option_sel: 0,
            has_navigated: false,
            delete_mode: false,
            delete_id: String::new(),
            delete_btn: 0,
            alias_mode: false,
            alias_id: String::new(),
            alias_btn: 0,
            new_alias: String::new(),
            alias_entry: None,
            clear_confirm: false,
            clear_hover: false,
            preview_gen: 0,
            preview_id: String::new(),
            image_cache: std::collections::HashMap::new(),
            image_cache_order: std::collections::VecDeque::new(),
            content_cache: std::collections::HashMap::new(),
            content_cache_order: std::collections::VecDeque::new(),
            link_cache: std::collections::HashMap::new(),
            link_cache_order: std::collections::VecDeque::new(),
            sub: None,
            on_backspace_empty,
            on_dismiss,
        }));

        let view = Self {
            root: root.clone(),
            inner: Rc::clone(&inner),
        };

        // -- Wiring ----------------------------------------------------------
        Self::wire_search_entry(&inner);
        Self::wire_clear_button(&inner, &clear_holder);
        Self::wire_open_button(&inner, &open_wrap);
        Self::wire_keys(&root, &inner);
        Self::wire_subscription(&inner);
        render_clear(&inner);
        render_preview(&inner);

        // Relative-time refresh ONLY while the clipboard tab is mapped (0 Hz when hidden).
        {
            let timer_slot: Rc<RefCell<Option<glib::SourceId>>> = Rc::new(RefCell::new(None));
            let weak_map = Rc::downgrade(&inner);
            let slot_map = Rc::clone(&timer_slot);
            root.connect_map(move |w| {
                if slot_map.borrow().is_some() {
                    return;
                }
                let weak_time = weak_map.clone();
                let w_weak = w.downgrade();
                let slot_clear = Rc::clone(&slot_map);
                let id = glib::timeout_add_local(Duration::from_secs(30), move || {
                    let (Some(inner), Some(widget)) = (weak_time.upgrade(), w_weak.upgrade())
                    else {
                        *slot_clear.borrow_mut() = None;
                        return glib::ControlFlow::Break;
                    };
                    if !widget.is_mapped() {
                        *slot_clear.borrow_mut() = None;
                        return glib::ControlFlow::Break;
                    }
                    let now = now_ms();
                    let rows: Vec<(Label, i64)> = {
                        let st = inner.borrow();
                        st.items
                            .iter()
                            .zip(st.rows.iter())
                            .map(|(it, rw)| (rw.time.clone(), it.created_at))
                            .collect()
                    };
                    for (label, created) in rows {
                        label.set_text(&relative_time(created, now));
                    }
                    glib::ControlFlow::Continue
                });
                *slot_map.borrow_mut() = Some(id);
            });
            let slot_unmap = Rc::clone(&timer_slot);
            root.connect_unmap(move |_| {
                if let Some(id) = slot_unmap.borrow_mut().take() {
                    crate::shell::animation::safe_remove_source(id);
                }
                crate::shell::memory::trim_heap_soon(Duration::from_millis(300));
            });
        }

        view
    }

    /// The search entry (launcher focus/prefix logic uses it).
    pub fn entry(&self) -> Entry {
        self.inner.borrow().search_entry.clone()
    }

    pub fn focus_entry(&self) {
        self.inner.borrow().search_entry.grab_focus();
    }

    /// refresh history, focus the input.
    pub fn prepare(&self, initial_query: &str) {
        {
            let mut st = self.inner.borrow_mut();
            st.search_entry.set_text(initial_query);
            st.search_text = initial_query.to_string();
            st.has_navigated = false;
            st.selected = 0;
            st.expanded = -1;
            st.delete_mode = false;
            st.alias_mode = false;
            st.clear_confirm = false;
            st.list_scrolled.vadjustment().set_value(0.0);
        }
        refresh(&self.inner);
        self.focus_entry();
    }

    /// True while Escape must be handled inside the view (delete/alias mode,
    /// expanded options or clear-confirm state) instead of dismissing the
    /// launcher.
    pub fn escape_busy(&self) -> bool {
        let st = self.inner.borrow();
        st.delete_mode || st.alias_mode || st.expanded >= 0 || st.clear_confirm
    }
}

/// 120×120 surfaceBright radius(4) card + 48px glyph (image/file placeholders).
pub(super) fn build_120_card(glyph: &str) -> Box {
    let card = Box::new(Orientation::Vertical, 0);
    card.set_size_request(120, 120);
    card.add_css_class("clip-file-card");
    let g = glyph_label(glyph, "clip-glyph-48", "clip-glyph-overprimary");
    card.append(&g);
    card
}
