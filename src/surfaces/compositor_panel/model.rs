//! Estado del panel de compositor (struct `Ui`).

use super::*;

// ── Panel state ──

pub(super) struct Ui {
    pub(super) max_width: i32,
    pub(super) current_section: RefCell<String>,
    pub(super) active_tab: Cell<u8>,
    pub(super) title_label: Label,
    pub(super) status_label: Label,
    pub(super) back: Rc<ActionButton>,
    pub(super) discard: Rc<ActionButton>,
    pub(super) apply: Rc<ActionButton>,
    pub(super) tabs_box: RefCell<Box>,
    pub(super) content: RefCell<Box>,
    pub(super) main_box: RefCell<Box>,
    pub(super) picker_box: RefCell<Option<Box>>,
    pub(super) picker_view: RefCell<Option<Rc<ColorPickerView>>>,
    #[allow(clippy::type_complexity)]
    pub(super) picker_callback: RefCell<Option<Rc<dyn Fn(String)>>>,
    /// `StyledToolTip` wrappers must outlive `swatch()`; the FlowBox owns
    /// the swatches but not the tooltip popovers' Rust handles.
    pub(super) tooltips: RefCell<Vec<StyledToolTip>>,
}
