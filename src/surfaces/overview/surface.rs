//! `OverviewSurface` layer-shell (Super+Tab): ventana, entrada
//! de búsqueda y wiring de UI/polling.

use super::css::{ensure_ov_css, rr_path};
use super::state::{OverviewShared, OverviewUi};
use super::*;

// ── Surface ────────────────────────────────────────────────────────────────

pub struct OverviewSurface {
    pub window: gtk4::ApplicationWindow,
    pub entry: Entry,
    ui: Rc<OverviewUi>,
}

impl OverviewSurface {
    pub fn new(app: &gtk4::Application, ipc: Rc<RefCell<Option<HyprIpc>>>) -> Self {
        ensure_ov_css();
        let window = gtk4::ApplicationWindow::new(app);
        window.init_layer_shell();
        window.set_layer(Layer::Overlay);
        window.set_namespace(Some("wiredos:overview"));
        window.set_keyboard_mode(KeyboardMode::Exclusive);
        window.set_exclusive_zone(-1);
        window.set_anchor(Edge::Top, true);
        window.set_anchor(Edge::Bottom, true);
        window.set_anchor(Edge::Left, true);
        window.set_anchor(Edge::Right, true);

        let pal = crate::theme::ThemePalette::load();

        // (search + overview), spacing 12. Hosted inside `MorphHost` which
        // already provides the outer `CONTENT_MARGIN` ring and backdrop.
        let main_col = Box::new(Orientation::Vertical, 12);
        main_col.set_halign(gtk4::Align::Center);
        main_col.set_valign(gtk4::Align::Center);

        // Initial placeholder sizes; `rebuild` adjusts them to the grid.
        let panel_w = 760i32;
        let panel_h = 340i32;

        // centered above the workspace grid.
        let search_wrap = gtk4::Overlay::new();
        search_wrap.set_size_request(panel_w.min(420), 52);
        search_wrap.set_halign(gtk4::Align::Center);
        let search_bg = crate::components::StyledRect::new("surface");
        search_bg.set_radius(styling_radius(16));
        search_bg.overlay.set_hexpand(true);
        search_bg.overlay.set_vexpand(true);
        search_wrap.set_child(Some(&search_bg.overlay));
        let search_row = Box::new(Orientation::Horizontal, 8);
        search_row.set_margin_start(12);
        search_row.set_margin_end(12);
        search_row.set_margin_top(4);
        search_row.set_margin_bottom(4);
        search_wrap.add_overlay(&search_row);
        search_wrap.set_measure_overlay(&search_row, true);

        // 36×36 icon column: OVERVIEW glyph 20px overprimary.
        let icon_box = Box::new(Orientation::Horizontal, 0);
        icon_box.set_size_request(36, 36);
        icon_box.set_valign(gtk4::Align::Center);
        let icon_lbl = Label::new(None);
        icon_lbl.set_markup(&format!(
            "<span font_desc='{} 20px' color='{}'>{}</span>",
            crate::shell::icons::glyph_font(crate::shell::icons::OVERVIEW),
            pal.sr_item("overprimary"),
            crate::shell::icons::OVERVIEW
        ));
        icon_lbl.set_halign(gtk4::Align::Center);
        icon_lbl.set_valign(gtk4::Align::Center);
        icon_lbl.set_hexpand(true);
        icon_lbl.set_vexpand(true);
        icon_box.append(&icon_lbl);
        search_row.append(&icon_box);

        // SearchInput (variant "common") — borderless Entry inside the pill.
        let entry_wrap = gtk4::Overlay::new();
        entry_wrap.set_hexpand(true);
        entry_wrap.set_valign(gtk4::Align::Center);
        let entry = Entry::new();
        entry.add_css_class("ov-search-entry");
        entry.set_placeholder_text(Some(&crate::shell::i18n::t("overview.search")));
        entry_wrap.set_child(Some(&entry));
        let counter_lbl = Label::new(Some("0"));
        counter_lbl.add_css_class("ov-match-counter");
        counter_lbl.set_halign(gtk4::Align::End);
        counter_lbl.set_valign(gtk4::Align::Center);
        counter_lbl.set_margin_end(8);
        counter_lbl.set_visible(false);
        entry_wrap.add_overlay(&counter_lbl);
        entry_wrap.set_measure_overlay(&counter_lbl, true);
        search_row.append(&entry_wrap);

        let panel = gtk4::Overlay::new();
        panel.set_size_request(panel_w, panel_h);
        panel.set_halign(gtk4::Align::Center);

        // Grid container (absolute positioning via `gtk4::Fixed`).
        let grid = gtk4::Fixed::new();
        grid.set_size_request(panel_w, panel_h);
        grid.set_halign(gtk4::Align::Center);
        grid.set_valign(gtk4::Align::Center);
        panel.set_child(Some(&grid));

        main_col.append(&search_wrap);
        main_col.append(&panel);
        window.set_child(Some(&main_col));
        window.set_visible(false);

        // Glow widget (created once; re-inserted at the right stacking layer
        // on each rebuild: after cells, before delegates). Visibility is
        // managed by `OverviewUi::update_glow`.
        let glow = DrawingArea::new();
        glow.set_visible(false);
        glow.set_can_target(false);
        {
            let tertiary = parse_hex_rgb(&pal.tertiary);
            let radius = styling_radius(-2);
            glow.set_draw_func(move |_, cr, w, h| {
                let wf = w as f64;
                let hf = h as f64;
                cr.set_source_rgba(tertiary.0, tertiary.1, tertiary.2, 0.6);
                cr.set_line_width(2.0);
                rr_path(cr, 1.0, 1.0, wf - 2.0, hf - 2.0, radius + 4.0);
                let _ = cr.stroke();
            });
        }

        let apps: Rc<Vec<crate::shared::app_search::DesktopApp>> =
            Rc::new(crate::shared::app_search::scan_desktop_apps());
        let shared: Rc<RefCell<OverviewShared>> = Rc::new(RefCell::new(OverviewShared::default()));

        let ui = Rc::new(OverviewUi {
            grid: grid.clone(),
            glow: glow.clone(),
            panel: panel.clone(),
            search_wrap: search_wrap.clone(),
            counter: counter_lbl.clone(),
            entry: entry.clone(),
            shared,
            apps,
            ipc,
            wallpaper: RefCell::new(None),
        });

        // Entry wiring: search text → matching windows.
        {
            let ui_c = Rc::clone(&ui);
            let ui_r = Rc::clone(&ui);
            entry.connect_changed(move |_| {
                if !ui_c.recompute_matches() {
                    // Re-entrant borrow: defer one idle tick (never panic).
                    let ui2 = ui_r.clone();
                    glib::idle_add_local_once(move || {
                        ui2.recompute_matches();
                    });
                }
            });
        }

        // `main_col` so navigation works before/alongside `Entry` focus.
        {
            let ui_k = Rc::clone(&ui);
            let keys = EventControllerKey::new();
            keys.set_propagation_phase(gtk4::PropagationPhase::Capture);
            keys.connect_key_pressed(move |_, keyval, _, modifier| {
                let shift = modifier.contains(gdk::ModifierType::SHIFT_MASK);
                if ui_k.handle_key(keyval, shift) {
                    glib::Propagation::Stop
                } else {
                    glib::Propagation::Proceed
                }
            });
            main_col.add_controller(keys);
        }

        // Poll refresh ONLY while overview is mapped and active in the morph host (500ms).
        // 0 Hz when hidden/unmapped.
        {
            let timer_id: Rc<RefCell<Option<glib::SourceId>>> = Rc::new(RefCell::new(None));
            let ui_map = Rc::downgrade(&ui);
            let col_map = main_col.downgrade();
            let timer_map = Rc::clone(&timer_id);
            main_col.connect_map(move |_| {
                if timer_map.borrow().is_some() {
                    return;
                }
                let ui_w = ui_map.clone();
                let col_w = col_map.clone();
                let timer_clear = Rc::clone(&timer_map);
                let id = glib::timeout_add_local(Duration::from_millis(500), move || {
                    let (Some(ui_p), Some(col)) = (ui_w.upgrade(), col_w.upgrade()) else {
                        *timer_clear.borrow_mut() = None;
                        return glib::ControlFlow::Break;
                    };
                    if !col.is_mapped()
                        || !crate::surfaces::effects::morph::is_module_active("overview")
                    {
                        *timer_clear.borrow_mut() = None;
                        return glib::ControlFlow::Break;
                    }
                    let signature = ui_p.compute_signature();
                    if signature != ui_p.shared.borrow().signature {
                        ui_p.shared.borrow_mut().signature = signature;
                        ui_p.rebuild();
                    } else {
                        ui_p.request_thumbnail_refresh();
                    }
                    glib::ControlFlow::Continue
                });
                *timer_map.borrow_mut() = Some(id);
            });
            let timer_unmap = Rc::clone(&timer_id);
            let ui_unmap = Rc::downgrade(&ui);
            main_col.connect_unmap(move |_| {
                if let Some(id) = timer_unmap.borrow_mut().take() {
                    crate::shell::animation::safe_remove_source(id);
                }
                // Release captured window thumbnails and overview wallpaper preview when closed.
                if let Some(ui_u) = ui_unmap.upgrade() {
                    {
                        let mut sh = ui_u.shared.borrow_mut();
                        sh.thumbnails.clear();
                        sh.thumbnails.shrink_to_fit();
                    }
                    *ui_u.wallpaper.borrow_mut() = None;
                }
                crate::shell::memory::trim_heap_soon(Duration::from_millis(300));
            });
            let timer_destroy = Rc::clone(&timer_id);
            main_col.connect_destroy(move |_| {
                if let Some(id) = timer_destroy.borrow_mut().take() {
                    crate::shell::animation::safe_remove_source(id);
                }
            });
        }

        Self { window, entry, ui }
    }

    /// Morph open hook: clear the search, reset workspace selection, and rebuild.
    pub fn prepare(&self) {
        self.entry.set_text("");
        self.ui.shared.borrow_mut().selected_ws = 0;
        self.ui.rebuild();
    }

    /// Key handler invoked by `MorphHost` in Capture phase so arrows, Tab,
    /// and Enter work even when focus is outside `entry`.
    pub fn handle_key(&self, key: gdk::Key) -> bool {
        self.ui.handle_key(key, false)
    }
}
