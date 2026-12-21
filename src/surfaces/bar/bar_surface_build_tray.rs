//! BarSurface — constructores SysTray (sección 4) e IntegratedDock
//! de comportamiento. Ambas secciones son autocontenidas.

use super::*;

impl BarSurface {
    pub(super) fn build_tray() -> (Box, SysTrayState) {
        let tray_box = Box::new(Orientation::Horizontal, 0);
        tray_box.set_valign(gtk4::Align::Center);
        tray_box.set_halign(gtk4::Align::Center);
        tray_box.set_visible(false);

        let tray_overlay = Overlay::new();
        let tray_pill_bg_area = DrawingArea::new();
        tray_pill_bg_area.set_can_target(false);
        tray_overlay.set_child(Some(&tray_pill_bg_area));

        let tray_inner_box = Box::new(Orientation::Horizontal, 8);
        tray_inner_box.set_margin_top(8);
        tray_inner_box.set_margin_bottom(8);
        tray_inner_box.set_margin_start(8);
        tray_inner_box.set_margin_end(8);
        tray_inner_box.set_valign(gtk4::Align::Center);
        tray_inner_box.set_halign(gtk4::Align::Center);

        let tray_visible_box = Box::new(Orientation::Horizontal, 8);
        tray_visible_box.set_valign(gtk4::Align::Center);
        tray_visible_box.set_halign(gtk4::Align::Center);
        tray_visible_box.set_visible(false);
        tray_inner_box.append(&tray_visible_box);

        let tray_chevron_wrap = Overlay::new();
        tray_chevron_wrap.set_size_request(20, 20);
        tray_chevron_wrap.set_valign(gtk4::Align::Center);
        tray_chevron_wrap.set_halign(gtk4::Align::Center);
        tray_chevron_wrap.set_cursor_from_name(Some("pointer"));
        let tray_chevron_area = DrawingArea::new();
        tray_chevron_area.set_size_request(20, 20);
        tray_chevron_wrap.set_child(Some(&tray_chevron_area));
        tray_inner_box.append(&tray_chevron_wrap);

        tray_overlay.add_overlay(&tray_inner_box);
        tray_overlay.set_measure_overlay(&tray_inner_box, true);
        tray_box.append(&tray_overlay);

        // `popupPadding: 10`, `visualMargin: 16`, `clickThroughMargins: true`
        // and natural content size (the grid/hint card grows with the
        // overflow count); group "bar" gives the shared mutual exclusion.
        let tray_overflow_pop = crate::components::BarPopup::new(
            &tray_chevron_wrap,
            crate::components::BarPopupConfig {
                popup_padding: 10,
                visual_margin: 16,
                click_through_margins: true,
                content_width: 0,
                content_height: 0,
                ..Default::default()
            },
        );

        let tray_overflow_overlay = Overlay::new();
        tray_overflow_overlay.set_hexpand(true);
        tray_overflow_overlay.set_vexpand(true);
        tray_overflow_overlay.set_halign(gtk4::Align::Fill);
        tray_overflow_overlay.set_valign(gtk4::Align::Fill);
        let tray_overflow_drop_bg = DrawingArea::new();
        tray_overflow_drop_bg.set_can_target(false);
        tray_overflow_drop_bg.set_hexpand(true);
        tray_overflow_drop_bg.set_vexpand(true);
        tray_overflow_overlay.set_child(Some(&tray_overflow_drop_bg));

        // No margins here: `popupPadding: 10` is applied by the popup's own
        let tray_overflow_col = Box::new(Orientation::Vertical, 0);
        tray_overflow_col.set_hexpand(true);
        tray_overflow_col.set_vexpand(true);
        tray_overflow_col.set_halign(gtk4::Align::Center);
        tray_overflow_col.set_valign(gtk4::Align::Center);

        let tray_overflow_grid = gtk4::Grid::new();
        tray_overflow_grid.set_row_spacing(8);
        tray_overflow_grid.set_column_spacing(8);
        tray_overflow_grid.set_row_homogeneous(true);
        tray_overflow_grid.set_column_homogeneous(true);
        tray_overflow_grid.set_hexpand(true);
        tray_overflow_grid.set_vexpand(true);
        tray_overflow_grid.set_halign(gtk4::Align::Center);
        tray_overflow_grid.set_valign(gtk4::Align::Center);
        tray_overflow_grid.set_visible(false);

        let tray_overflow_empty_lbl = Label::new(Some(&i18n::t("bar.systray.overflow_empty")));
        tray_overflow_empty_lbl.add_css_class("systray-overflow-empty");
        tray_overflow_col.append(&tray_overflow_grid);
        tray_overflow_col.append(&tray_overflow_empty_lbl);

        tray_overflow_overlay.add_overlay(&tray_overflow_col);
        tray_overflow_overlay.set_measure_overlay(&tray_overflow_col, true);
        tray_overflow_pop
            .content_box()
            .append(&tray_overflow_overlay);

        let systray_state = SysTrayState {
            items: RefCell::new(Vec::new()),
            hidden_ids: RefCell::new(crate::shell::backend::systray_hidden()),
            order: RefCell::new(crate::shell::backend::systray_order()),
            pill_bg_area: tray_pill_bg_area.clone(),
            inner_box: tray_inner_box,
            visible_box: tray_visible_box,
            chevron_wrap: tray_chevron_wrap.clone(),
            chevron_area: tray_chevron_area.clone(),
            overflow_pop: tray_overflow_pop.clone(),
            active_child_menu: RefCell::new(None),
            overflow_overlay: tray_overflow_overlay.clone(),
            overflow_grid: tray_overflow_grid,
            overflow_empty_lbl: tray_overflow_empty_lbl,
            overflow_drop_bg: tray_overflow_drop_bg.clone(),
            chev_hovered: Cell::new(false),
            chev_drag_hot: Cell::new(false),
            popup_open: Cell::new(false),
            popup_drag_hot: Cell::new(false),
            chev_overlay_t: RefCell::new(AnimTrack::new(0.0, EasingCurve::Linear)),
            chev_opacity_t: RefCell::new(AnimTrack::new(0.8, EasingCurve::Linear)),
            chev_rot_t: RefCell::new(AnimTrack::new(0.0, EasingCurve::OutCubic)),
            popup_overlay_t: RefCell::new(AnimTrack::new(0.0, EasingCurve::Linear)),
            anim_ticking: Cell::new(false),
        };

        (tray_box, systray_state)
    }

    pub(super) fn build_dock() -> (Overlay, DrawingArea, ScrolledWindow, Box) {
        let integrated_dock_wrap = Overlay::new();
        integrated_dock_wrap.set_valign(gtk4::Align::Center);
        integrated_dock_wrap.set_halign(gtk4::Align::Center);
        integrated_dock_wrap.set_overflow(gtk4::Overflow::Hidden);

        let integrated_dock_bg = DrawingArea::new();
        integrated_dock_bg.set_can_target(false);
        integrated_dock_wrap.set_child(Some(&integrated_dock_bg));

        let integrated_dock_scroll = ScrolledWindow::new();
        integrated_dock_scroll.set_kinetic_scrolling(true);
        integrated_dock_scroll.set_overlay_scrolling(false);
        let integrated_dock_items_box = Box::new(Orientation::Horizontal, 2);
        integrated_dock_items_box.set_halign(gtk4::Align::Center);
        integrated_dock_items_box.set_valign(gtk4::Align::Center);
        integrated_dock_scroll.set_child(Some(&integrated_dock_items_box));
        integrated_dock_wrap.add_overlay(&integrated_dock_scroll);
        integrated_dock_wrap.set_measure_overlay(&integrated_dock_scroll, true);

        (
            integrated_dock_wrap,
            integrated_dock_bg,
            integrated_dock_scroll,
            integrated_dock_items_box,
        )
    }
}
