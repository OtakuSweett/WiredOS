//! 400×392 layer-shell) + API pública `close`/`load_preset`/`toggle`.

use super::*;

impl PresetsSurface {
    pub fn new(app: &gtk4::Application) -> Self {
        let window = gtk4::ApplicationWindow::new(app);
        window.init_layer_shell();
        window.set_layer(Layer::Overlay);
        window.set_namespace(Some("wiredos:presets"));
        window.set_keyboard_mode(KeyboardMode::None);
        window.set_exclusive_zone(-1);
        for e in [Edge::Top, Edge::Bottom, Edge::Left, Edge::Right] {
            window.set_anchor(e, true);
        }

        // plus (when `needsScrollbar`) the 32px external scrollbar container
        let popup = Box::new(Orientation::Horizontal, 0);
        popup.set_valign(gtk4::Align::Center);
        popup.set_halign(gtk4::Align::Center);

        let panel_wrap = Box::new(Orientation::Vertical, 0);
        panel_wrap.add_css_class("presets-popup");

        let panel_bg_overlay = Overlay::new();
        let panel_bg_draw = DrawingArea::new();
        panel_bg_draw.set_can_target(false);
        panel_bg_draw.set_draw_func(|_, cr, w, h| {
            let pal = crate::theme::ThemePalette::load();
            let cfg = pal.styled_rect_config("bg");
            let radius = crate::theme::styling_radius(20);
            crate::components::draw_styled_rect(
                cr,
                f64::from(w),
                f64::from(h),
                radius,
                &cfg,
                -1.0,
                true,
                false,
            );
        });
        panel_bg_overlay.set_child(Some(&panel_bg_draw));

        let root_overlay = Overlay::new();
        root_overlay.set_size_request(PANEL_WIDTH, PANEL_HEIGHT);
        root_overlay.set_margin_start(24);
        root_overlay.set_margin_end(24);
        root_overlay.set_margin_top(24);
        root_overlay.set_margin_bottom(24);

        let main_col = Box::new(Orientation::Vertical, 8);
        let search_overlay = Overlay::new();
        let search_bg = DrawingArea::new();
        search_bg.set_can_target(false);
        search_bg.set_draw_func(|_, cr, w, h| {
            let pal = crate::theme::ThemePalette::load();
            let cfg = pal.styled_rect_config("pane");
            let radius = crate::theme::styling_radius(-4);
            crate::components::draw_styled_rect(
                cr,
                f64::from(w),
                f64::from(h),
                radius,
                &cfg,
                -1.0,
                true,
                false,
            );
        });
        search_overlay.set_child(Some(&search_bg));
        let search_box = Box::new(Orientation::Horizontal, 8);
        search_box.add_css_class("launcher-search-box");
        search_box.add_css_class("presets-search-box");
        let search = Entry::new();
        search.set_hexpand(true);
        search.set_valign(gtk4::Align::Center);
        search.set_has_frame(false);
        search.set_placeholder_text(Some(&i18n::t("presets.search")));
        search.add_css_class("launcher-entry");
        search_box.append(&search);
        search_overlay.add_overlay(&search_box);
        search_overlay.set_measure_overlay(&search_box, true);
        main_col.append(&search_overlay);

        let scrolled = ScrolledWindow::new();
        scrolled.set_vexpand(true);
        scrolled.set_hscrollbar_policy(gtk4::PolicyType::Never);
        scrolled.set_propagate_natural_width(false);
        scrolled.set_propagate_natural_height(false);
        let list = ListBox::new();
        list.set_selection_mode(gtk4::SelectionMode::None);
        scrolled.set_child(Some(&list));
        main_col.append(&scrolled);

        root_overlay.set_child(Some(&main_col));

        let update_overlay = Box::new(Orientation::Vertical, 12);
        update_overlay.add_css_class("presets-update-overlay");
        update_overlay.set_visible(false);

        let header = Box::new(Orientation::Horizontal, 8);
        let pill = Box::new(Orientation::Vertical, 0);
        pill.set_size_request(32, 32);
        pill.add_css_class("presets-update-pill");
        let pill_lbl = Label::new(Some(icons::ARROW_COUNTER_CLOCKWISE));
        pill_lbl.set_hexpand(true);
        pill_lbl.set_vexpand(true);
        pill_lbl.set_halign(gtk4::Align::Center);
        pill_lbl.set_valign(gtk4::Align::Center);
        pill.append(&pill_lbl);
        header.append(&pill);

        let update_title = Label::new(None);
        update_title.set_hexpand(true);
        update_title.set_halign(gtk4::Align::Start);
        update_title.add_css_class("presets-update-title");
        header.append(&update_title);
        update_overlay.append(&header);

        let sub = Label::new(Some(&i18n::t("presets.select_config_files")));
        sub.set_halign(gtk4::Align::Start);
        sub.add_css_class("presets-update-sub");
        update_overlay.append(&sub);

        let grid_scroll = ScrolledWindow::new();
        grid_scroll.set_vexpand(true);
        grid_scroll.set_hscrollbar_policy(gtk4::PolicyType::Never);
        let update_grid = Grid::new();
        update_grid.set_column_homogeneous(true);
        update_grid.set_column_spacing(8);
        update_grid.set_row_spacing(4);
        grid_scroll.set_child(Some(&update_grid));
        update_overlay.append(&grid_scroll);

        let btn_row = Box::new(Orientation::Horizontal, 12);
        btn_row.set_homogeneous(true);
        let cancel_btn = Box::new(Orientation::Horizontal, 0);
        cancel_btn.add_css_class("presets-btn-cancel");
        let cancel_lbl = Label::new(Some(&i18n::t("common.cancel")));
        cancel_lbl.set_hexpand(true);
        cancel_lbl.set_halign(gtk4::Align::Center);
        cancel_lbl.set_valign(gtk4::Align::Center);
        cancel_btn.append(&cancel_lbl);

        let update_confirm_btn = Box::new(Orientation::Horizontal, 0);
        update_confirm_btn.add_css_class("presets-btn-update");
        let update_confirm_lbl = Label::new(None);
        update_confirm_lbl.set_hexpand(true);
        update_confirm_lbl.set_halign(gtk4::Align::Center);
        update_confirm_lbl.set_valign(gtk4::Align::Center);
        update_confirm_btn.append(&update_confirm_lbl);

        btn_row.append(&cancel_btn);
        btn_row.append(&update_confirm_btn);
        update_overlay.append(&btn_row);
        root_overlay.add_overlay(&update_overlay);

        panel_bg_overlay.add_overlay(&root_overlay);
        panel_bg_overlay.set_measure_overlay(&root_overlay, true);
        panel_wrap.append(&panel_bg_overlay);

        // 32px wide, height max(panel*0.6, 200) = 264, bg variant, radius(0),
        // vertically centered, 8px right of the panel; contains a 12px wide,
        // height-16 (248px) AlwaysOn ScrollBar (thumb overprimary radius(-10),
        // track surfaceContainer @0.3). Visible only when the list overflows
        let sb_container = Box::new(Orientation::Vertical, 0);
        sb_container.add_css_class("presets-sb-container");
        sb_container.set_size_request(32, 264);
        sb_container.set_valign(gtk4::Align::Center);
        sb_container.set_margin_start(8);
        sb_container.set_visible(false);
        let sb_bg_overlay = Overlay::new();
        let sb_bg_draw = DrawingArea::new();
        sb_bg_draw.set_can_target(false);
        sb_bg_draw.set_draw_func(|_, cr, w, h| {
            let pal = crate::theme::ThemePalette::load();
            let cfg = pal.styled_rect_config("bg");
            let radius = crate::theme::styling_radius(0);
            crate::components::draw_styled_rect(
                cr,
                f64::from(w),
                f64::from(h),
                radius,
                &cfg,
                -1.0,
                true,
                false,
            );
        });
        sb_bg_overlay.set_child(Some(&sb_bg_draw));
        let sb_draw = DrawingArea::new();
        sb_draw.set_size_request(12, 248);
        sb_draw.set_halign(gtk4::Align::Center);
        sb_draw.set_valign(gtk4::Align::Center);
        sb_bg_overlay.add_overlay(&sb_draw);
        sb_bg_overlay.set_measure_overlay(&sb_draw, true);
        sb_container.append(&sb_bg_overlay);
        popup.append(&panel_wrap);
        popup.append(&sb_container);

        // (#000000) at 0.5 opacity; clicking it closes the popup
        // (`Visibilities.setActiveModule("")` → hide this window). The
        // OutQuart opacity Behavior is instant (global convention).
        let backdrop = DrawingArea::new();
        backdrop.set_hexpand(true);
        backdrop.set_vexpand(true);
        backdrop.set_draw_func(|_, cr, _, _| {
            cr.set_source_rgba(0.0, 0.0, 0.0, 0.5);
            let _ = cr.paint();
        });

        let root = Overlay::new();
        root.set_child(Some(&backdrop));
        root.add_overlay(&popup);
        root.set_measure_overlay(&popup, false);
        window.set_child(Some(&root));
        window.set_visible(false);

        let service = PresetService::new();
        let _ = service.ensure_presets_dir();
        let active_preset = service.active();
        let inner = Rc::new(RefCell::new(PresetsInner {
            window_weak: window.downgrade(),
            search: search.clone(),
            scrolled,
            list,
            update_overlay,
            update_title,
            update_grid,
            update_confirm_btn: update_confirm_btn.clone(),
            update_confirm_lbl,
            service,
            active_preset,
            rows: Vec::new(),
            selected_index: -1,
            expanded_item_index: -1,
            selected_option_index: 0,
            mode: ActiveMode::Normal,
            target_preset: String::new(),
            saved_selected_index: -1,
            clear_selection_after_delete: false,
            mode_button_index: 0,
            pending_rename_select: String::new(),
            rename_buffer: String::new(),
            selected_config_files: HashSet::new(),
            file_monitors: Vec::new(),
            watcher_rescan_queued: false,
            scrollbar_container: sb_container.clone(),
            scrollbar_draw: sb_draw.clone(),
            scrollbar_hover: false,
            scrollbar_drag_start_p: 0.0,
        }));

        {
            let click = GestureClick::new();
            click.set_button(1);
            let inner_backdrop = Rc::downgrade(&inner);
            click.connect_released(move |_, _, _, _| {
                if let Some(inner) = inner_backdrop.upgrade() {
                    Self::dismiss(&inner);
                }
            });
            backdrop.add_controller(click);
        }
        Self::wire_search(&search, &inner);
        Self::wire_update_buttons(&cancel_btn, &update_confirm_btn, &inner);
        Self::wire_window_keys(&window, &inner);
        Self::wire_list_guards(&root_overlay, &inner);
        Self::wire_scrollbar(&sb_container, &sb_draw, &inner);
        Self::rebuild_list(&inner);
        Self::sync_file_monitors(&inner);

        Self { window, inner }
    }
}

impl PresetsSurface {
    pub fn close(&self) {
        Self::dismiss(&self.inner);
    }

    pub fn refresh_theme(&self) {
        Self::refresh_styles(&self.inner);
    }

    pub fn load_preset(&self, name: &str) -> bool {
        Self::apply_with_feedback(&self.inner, name)
    }

    pub fn toggle(&self) {
        if self.window.is_visible() {
            Self::dismiss(&self.inner);
        } else {
            Self::reset_modal_state(&self.inner);
            let search = self.inner.borrow().search.clone();
            search.set_placeholder_text(Some(&i18n::t("presets.search")));
            search.set_text("");
            Self::rebuild_list(&self.inner);
            self.window.set_keyboard_mode(KeyboardMode::Exclusive);
            self.window.present();
            let search_w = self.inner.borrow().search.downgrade();
            glib::idle_add_local_once(move || {
                if let Some(search) = search_w.upgrade() {
                    search.grab_focus();
                }
            });
        }
    }
}
