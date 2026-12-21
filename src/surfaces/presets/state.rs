use super::*;

pub(super) struct RowWidgets {
    pub(super) entry: ListEntry,
    pub(super) outer_box: Box,
    pub(super) bg_variant: Rc<std::cell::Cell<&'static str>>,
    pub(super) bg_draw: DrawingArea,
    pub(super) icon_lbl: Label,
    pub(super) title_lbl: Label,
    pub(super) sub_lbl: Label,
    pub(super) official_badge: Option<Box>,
    pub(super) active_badge: Option<Box>,
    pub(super) revealer: Revealer,
    pub(super) option_defs: Vec<OptionDef>,
    pub(super) option_boxes: Vec<Box>,
    pub(super) rename_entry: Option<Entry>,
    pub(super) inline_actions: Option<Box>,
    pub(super) cancel_btn: Option<Box>,
    pub(super) confirm_btn: Option<Box>,
}

pub(super) struct PresetsInner {
    pub(super) window_weak: glib::WeakRef<gtk4::ApplicationWindow>,
    pub(super) search: Entry,
    pub(super) scrolled: ScrolledWindow,
    pub(super) list: ListBox,
    pub(super) update_overlay: Box,
    pub(super) update_title: Label,
    pub(super) update_grid: Grid,
    pub(super) update_confirm_btn: Box,
    pub(super) update_confirm_lbl: Label,

    pub(super) service: PresetService,
    pub(super) active_preset: String,
    pub(super) rows: Vec<RowWidgets>,
    pub(super) selected_index: i32,
    pub(super) expanded_item_index: i32,
    pub(super) selected_option_index: i32,

    pub(super) mode: ActiveMode,
    pub(super) target_preset: String,
    pub(super) saved_selected_index: i32,
    /// Clear selection after a successful deletion.
    pub(super) clear_selection_after_delete: bool,
    pub(super) mode_button_index: i32,
    pub(super) pending_rename_select: String,
    pub(super) rename_buffer: String,
    pub(super) selected_config_files: HashSet<String>,
    pub(super) file_monitors: Vec<gtk4::gio::FileMonitor>,
    pub(super) watcher_rescan_queued: bool,
    pub(super) scrollbar_container: Box,
    pub(super) scrollbar_draw: DrawingArea,
    pub(super) scrollbar_hover: bool,
    pub(super) scrollbar_drag_start_p: f64,
}

pub struct PresetsSurface {
    pub window: gtk4::ApplicationWindow,
    pub(super) inner: Rc<RefCell<PresetsInner>>,
}
