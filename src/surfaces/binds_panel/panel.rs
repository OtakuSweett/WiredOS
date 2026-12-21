//! markup y `build_binds_panel`.

use super::*;

// no cambiar los call sites.
pub(super) use crate::surfaces::text_common::{font_size, markup_label, span_markup};

/// `root.currentCategory` (:21).
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Category {
    WiredOs,
    Custom,
}

/// slots; the list is rebuilt wholesale on data/category changes while the
/// edit view is rebuilt on structural changes only (text inputs update state
/// in place so typing never loses focus).
pub(super) struct BindsUi {
    /// Whole `binds.json` document (unknown keys preserved).
    pub(super) doc: RefCell<Value>,
    /// `root.maxContentWidth` (:16) — caps the list and edit columns.
    pub(super) max_content_width: Cell<i32>,
    pub(super) category: Cell<Category>,
    /// Content column inside the list scroller (rebuilt).
    pub(super) list_box: RefCell<Option<Box>>,
    /// Fixed header (titlebar + category row) — edit-mode fade target.
    pub(super) header_box: RefCell<Option<Box>>,
    /// List scroller wrapper — edit-mode fade target.
    pub(super) list_scroller: RefCell<Option<ScrolledWindow>>,
    /// Root overlay (the edit container is layered on top of it, z:100).
    pub(super) root_overlay: RefCell<Option<Overlay>>,
    /// Edit container child of the root overlay (built on open).
    pub(super) edit_container: RefCell<Option<Box>>,
    pub(super) edit_mode: Cell<bool>,
    pub(super) editing_index: Cell<i32>,
    pub(super) editing_wiredos: Cell<bool>,
    pub(super) creating_new: Cell<bool>,
    /// `editingBind.path` (WiredOS save/reset target; "" for custom).
    pub(super) edit_path: RefCell<String>,
    /// `editingBind.name` (WiredOS bind name shown in the edit view).
    pub(super) edit_bind_name: RefCell<String>,
    pub(super) edit_name: RefCell<String>,
    pub(super) edit_keys: RefCell<Vec<Value>>,
    pub(super) edit_actions: RefCell<Vec<Value>>,
    pub(super) current_key_page: Cell<usize>,
    pub(super) current_action_page: Cell<usize>,
    /// Live preview label (updated while the key input changes).
    pub(super) preview_label: RefCell<Option<Label>>,
    /// x ±30 is not reproducible in gtk4-rs 0.11 — documented limitation).
    pub(super) fade_track: RefCell<crate::shell::animation::AnimTrack>,
    pub(super) fade_ticking: Cell<bool>,
    pub(super) fade_timer: RefCell<Option<glib::SourceId>>,
}

/// `color: btn.item` / `Styling.srItem(variant)` / fixed tokens): hover and
/// press syncs only need `queue_draw`.
pub(super) fn phosphor_icon(
    glyph: &str,
    px: f64,
    w: i32,
    h: i32,
    color: Rc<RefCell<String>>,
) -> DrawingArea {
    let area = DrawingArea::new();
    area.set_content_width(w);
    area.set_content_height(h);
    let glyph = glyph.to_string();
    area.set_draw_func(move |_, cr, wd, ht| {
        let rgb = parse_hex_rgb(&color.borrow());
        crate::components::draw_phosphor_icon(
            cr,
            f64::from(wd) / 2.0,
            f64::from(ht) / 2.0,
            &glyph,
            px,
            0.0,
            1.0,
            rgb,
        );
    });
    area
}

/// `ThemePalette::sr_item` ≡ `Styling.srItem(variant)` (theme.rs:1003-1009
/// documents the equivalence); also ≡ `StyledRect::item_color()` for the
/// same variant.
pub(super) fn item_color(variant: &str) -> String {
    ThemePalette::load().sr_item(variant)
}

/// (fixed header + category row + list scroller, with the edit overlay on
/// top). `max_content_width` ≡ `root.maxContentWidth` (480).
pub fn build_binds_panel(max_content_width: i32) -> Box {
    let root = Box::new(Orientation::Vertical, 0);
    root.set_hexpand(true);
    root.set_vexpand(true);

    let root_overlay = Overlay::new();
    root_overlay.set_hexpand(true);
    root_overlay.set_vexpand(true);
    root.append(&root_overlay);

    let doc = RefCell::new(load_binds_doc());
    let ui = Rc::new(BindsUi {
        doc,
        max_content_width: Cell::new(max_content_width),
        category: Cell::new(Category::WiredOs),
        list_box: RefCell::new(None),
        header_box: RefCell::new(None),
        list_scroller: RefCell::new(None),
        root_overlay: RefCell::new(Some(root_overlay.clone())),
        edit_container: RefCell::new(None),
        edit_mode: Cell::new(false),
        editing_index: Cell::new(-1),
        editing_wiredos: Cell::new(false),
        creating_new: Cell::new(false),
        edit_path: RefCell::new(String::new()),
        edit_bind_name: RefCell::new(String::new()),
        edit_name: RefCell::new(String::new()),
        edit_keys: RefCell::new(Vec::new()),
        edit_actions: RefCell::new(Vec::new()),
        current_key_page: Cell::new(0),
        current_action_page: Cell::new(0),
        preview_label: RefCell::new(None),
        fade_track: RefCell::new(crate::shell::animation::AnimTrack::new(
            0.0,
            crate::shell::animation::EasingCurve::OutQuart,
        )),
        fade_ticking: Cell::new(false),
        fade_timer: RefCell::new(None),
    });

    // ── Fixed header (`fixedHeader` :531-656: titlebar + category row,
    //    ColumnLayout spacing 8, z:10) ──
    let header_box = Box::new(Orientation::Vertical, 8);
    header_box.set_hexpand(true);

    let titlebar = Box::new(Orientation::Horizontal, 8);
    titlebar.set_size_request(-1, 36);
    titlebar.set_hexpand(true);
    let title = markup_label(
        &crate::shell::i18n::t("settings.binds"),
        font_size(0),
        Some(500),
        &ThemePalette::load().over_background,
    );
    title.set_halign(gtk4::Align::Start);
    titlebar.append(&title);
    let spacer = Box::new(Orientation::Horizontal, 0);
    spacer.set_hexpand(true);
    titlebar.append(&spacer);

    // Action 1: add new bind (`binds.add_keybind` → `addNewBind` :473-501).
    let add_button = {
        let ui = Rc::clone(&ui);
        ActionButton::new(
            icons::PLUS,
            "binds.add_keybind",
            Rc::new(move || add_new_bind(&ui)),
        )
    };
    titlebar.append(&add_button.rect.overlay);

    // Action 2: reload (`binds.reload_binds` → `Config.keybindsLoader.reload()`).
    let reload_button = {
        let ui = Rc::clone(&ui);
        ActionButton::new(
            icons::SYNC,
            "binds.reload_binds",
            Rc::new(move || {
                *ui.doc.borrow_mut() = load_binds_doc();
                rebuild_list(&ui);
            }),
        )
    };
    titlebar.append(&reload_button.rect.overlay);

    header_box.append(&titlebar);

    // Category selector (:593-655): Row spacing 4, tags h36 radius(-2).
    let category_row = build_category_row(&ui);
    header_box.append(&category_row);

    *ui.header_box.borrow_mut() = Some(header_box.clone());

    // ── Main column: header + list scroller (`mainFlickable` :658-798) ──
    let main_box = Box::new(Orientation::Vertical, 0);
    main_box.set_hexpand(true);
    main_box.set_vexpand(true);
    main_box.append(&header_box);

    let list_scroller = ScrolledWindow::new();
    list_scroller.set_policy(gtk4::PolicyType::Never, gtk4::PolicyType::Automatic);
    list_scroller.set_hexpand(true);
    list_scroller.set_vexpand(true);
    list_scroller.set_margin_top(8);
    // `root.contentWidth = min(width, 480)` centered (:16-18) — same cap the
    // sibling panels apply.
    list_scroller.set_max_content_width(max_content_width);
    let list_box = Box::new(Orientation::Vertical, 4);
    list_box.set_halign(gtk4::Align::Center);
    list_box.set_hexpand(true);
    list_scroller.set_child(Some(&list_box));
    *ui.list_box.borrow_mut() = Some(list_box.clone());
    *ui.list_scroller.borrow_mut() = Some(list_scroller.clone());
    main_box.append(&list_scroller);

    root_overlay.add_overlay(&main_box);

    rebuild_list(&ui);
    root
}
