//! `ModRowHandle`) y `ModsUi` + `ModsUi::new`.

use super::*;

#[derive(Clone)]
pub(super) struct ActionBtnHandle {
    pub(super) rect: StyledRect,
    /// Extra enabled condition beyond `!busy` (install needs non-empty
    /// source; move up needs `order > 0`; settings need `!settingsBusy`).
    pub(super) extra_enabled: Option<Rc<dyn Fn() -> bool>>,
    pub(super) enabled: Rc<Cell<bool>>,
}

pub(super) struct SettingInputHandle {
    pub(super) entry: Entry,
}

pub(super) struct ModRowHandle {
    pub(super) id: String,
    pub(super) index: usize,
    /// `dropTarget` overlay rect (:696-702), visible only while dragging.
    pub(super) drop_indicator: StyledRect,
}

pub(super) struct ModsUi {
    pub(super) mods: RefCell<Vec<Value>>,
    pub(super) base_version: RefCell<String>,
    pub(super) base_revision: RefCell<String>,
    pub(super) active_generation: RefCell<String>,
    pub(super) previous_generation: RefCell<String>,
    pub(super) generation_current: Cell<bool>,
    pub(super) generation_error: RefCell<String>,
    pub(super) bypass_version_check: Cell<bool>,
    pub(super) mods_enabled: Cell<bool>,
    pub(super) restart_required: Cell<bool>,
    pub(super) busy: Cell<bool>,
    pub(super) loaded: Cell<bool>,
    pub(super) error_message: RefCell<String>,
    pub(super) status_message: RefCell<String>,
    pub(super) status_message_key: RefCell<String>,
    pub(super) settings_mod_id: RefCell<String>,
    pub(super) settings_fields: RefCell<Vec<Value>>,
    pub(super) settings_values: RefCell<Value>,
    pub(super) settings_busy: Cell<bool>,

    pub(super) search_query: RefCell<String>,
    pub(super) sort_mode: RefCell<String>,
    pub(super) selected_id: RefCell<String>,
    pub(super) remove_armed_id: RefCell<String>,
    pub(super) files_expanded: Cell<bool>,
    pub(super) dragging_id: RefCell<String>,
    pub(super) drop_index: Cell<i32>,
    pub(super) confirm_kind: RefCell<String>,
    pub(super) confirm_source: RefCell<String>,
    pub(super) confirm_mod: RefCell<Option<Value>>,
    /// `root.effectiveId` tracking for `onEffectiveIdChanged` (:224-228).
    pub(super) last_effective_id: RefCell<String>,

    // ── Widget handles (persistent holders filled by the rebuild fns) ──
    pub(super) root_overlay: RefCell<Option<Overlay>>,
    pub(super) status_banner_holder: RefCell<Option<Box>>,
    pub(super) toggle_card_holder: RefCell<Option<Box>>,
    pub(super) bypass_card_holder: RefCell<Option<Box>>,
    pub(super) sort_row_holder: RefCell<Option<Box>>,
    pub(super) sort_button_holder: RefCell<Option<Box>>,
    pub(super) list_card: RefCell<Option<StyledRect>>,
    pub(super) list_box: RefCell<Option<Box>>,
    pub(super) empty_state: RefCell<Option<Box>>,
    pub(super) details_card: RefCell<Option<StyledRect>>,
    pub(super) details_box: RefCell<Option<Box>>,
    pub(super) footer_box: RefCell<Option<Box>>,
    pub(super) count_label: RefCell<Option<Label>>,
    pub(super) search_wrapper: RefCell<Option<StyledRect>>,
    pub(super) source_input: RefCell<Option<Entry>>,
    pub(super) titlebar_status: RefCell<Option<Label>>,
    pub(super) titlebar_refresh: RefCell<Option<StyledRect>>,
    pub(super) refresh_icon_color: RefCell<Option<Rc<RefCell<String>>>>,
    pub(super) rows: RefCell<Vec<ModRowHandle>>,
    pub(super) setting_inputs: RefCell<Vec<SettingInputHandle>>,
    /// Buttons that live as long as the panel (titlebar rebuild, toggle,
    /// install, bypass). Never destroyed by rebuilds.
    pub(super) action_buttons: RefCell<Vec<ActionBtnHandle>>,
    /// Buttons inside dynamically rebuilt scopes (banner, sort row, list
    /// rows, details, footer, confirm dialog). Cleared by `rebuild_all`.
    pub(super) dynamic_buttons: RefCell<Vec<ActionBtnHandle>>,
    /// Floating drag preview (list-card overlay child, :808-843).
    pub(super) drag_preview: RefCell<Option<StyledRect>>,
    pub(super) confirm_layer: RefCell<Option<Box>>,
    /// Panel root for `is_visible()` gating of the 5s timer (:235-240).
    pub(super) panel_root: RefCell<Option<gtk4::Widget>>,
    pub(super) restart_timer: RefCell<Option<glib::SourceId>>,
}

impl ModsUi {
    pub(super) fn new() -> Rc<Self> {
        Rc::new(ModsUi {
            mods: RefCell::new(Vec::new()),
            base_version: RefCell::new(String::new()),
            base_revision: RefCell::new(String::new()),
            active_generation: RefCell::new(String::new()),
            previous_generation: RefCell::new(String::new()),
            generation_current: Cell::new(true),
            generation_error: RefCell::new(String::new()),
            bypass_version_check: Cell::new(false),
            mods_enabled: Cell::new(true),
            restart_required: Cell::new(false),
            busy: Cell::new(false),
            loaded: Cell::new(false),
            error_message: RefCell::new(String::new()),
            status_message: RefCell::new(String::new()),
            status_message_key: RefCell::new(String::new()),
            settings_mod_id: RefCell::new(String::new()),
            settings_fields: RefCell::new(Vec::new()),
            settings_values: RefCell::new(Value::Object(serde_json::Map::new())),
            settings_busy: Cell::new(false),
            search_query: RefCell::new(String::new()),
            sort_mode: RefCell::new("name".to_string()),
            selected_id: RefCell::new(String::new()),
            remove_armed_id: RefCell::new(String::new()),
            files_expanded: Cell::new(false),
            dragging_id: RefCell::new(String::new()),
            drop_index: Cell::new(-1),
            confirm_kind: RefCell::new(String::new()),
            confirm_source: RefCell::new(String::new()),
            confirm_mod: RefCell::new(None),
            last_effective_id: RefCell::new(String::new()),
            root_overlay: RefCell::new(None),
            status_banner_holder: RefCell::new(None),
            toggle_card_holder: RefCell::new(None),
            bypass_card_holder: RefCell::new(None),
            sort_row_holder: RefCell::new(None),
            sort_button_holder: RefCell::new(None),
            list_card: RefCell::new(None),
            list_box: RefCell::new(None),
            empty_state: RefCell::new(None),
            details_card: RefCell::new(None),
            details_box: RefCell::new(None),
            footer_box: RefCell::new(None),
            count_label: RefCell::new(None),
            search_wrapper: RefCell::new(None),
            source_input: RefCell::new(None),
            titlebar_status: RefCell::new(None),
            titlebar_refresh: RefCell::new(None),
            refresh_icon_color: RefCell::new(None),
            rows: RefCell::new(Vec::new()),
            setting_inputs: RefCell::new(Vec::new()),
            action_buttons: RefCell::new(Vec::new()),
            dynamic_buttons: RefCell::new(Vec::new()),
            drag_preview: RefCell::new(None),
            confirm_layer: RefCell::new(None),
            panel_root: RefCell::new(None),
            restart_timer: RefCell::new(None),
        })
    }
}
