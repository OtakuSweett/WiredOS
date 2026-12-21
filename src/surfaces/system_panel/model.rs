//! Estado del panel (`Ui`).

use super::*;

// ── Panel state ──

pub(super) struct Ui {
    pub(super) current_section: RefCell<String>,
    pub(super) title_label: Label,
    pub(super) back: Rc<ActionButton>,
    pub(super) content: RefCell<Box>,
}
