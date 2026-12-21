//! Estado del panel `ShellPanel`: struct `Ui` con las RefCell compartidas
//! entre titlebar, secciones y picker.

use super::*;

// ── Panel state ──

pub(super) struct Ui {
    pub(super) max_width: i32,
    pub(super) current_section: RefCell<String>,
    pub(super) title_label: Label,
    pub(super) status_label: Label,
    pub(super) back: Rc<ActionButton>,
    pub(super) discard: Rc<ActionButton>,
    pub(super) apply: Rc<ActionButton>,
    pub(super) content: RefCell<Box>,
    pub(super) main_box: RefCell<Box>,
    pub(super) picker_box: RefCell<Option<Box>>,
    pub(super) picker_view: RefCell<Option<Rc<ColorPickerView>>>,
    pub(super) picker_callback: RefCell<Option<theme_common::ColorSelected>>,
}
