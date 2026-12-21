//! Navegación — scroll a selección, activación actual/índice y feedback de apply/save.

use super::*;

impl PresetsSurface {
    pub(super) fn scroll_to_selected(inner: &Rc<RefCell<PresetsInner>>) {
        let s = inner.borrow();
        let idx = s.selected_index;
        if idx < 0 {
            s.scrolled.vadjustment().set_value(0.0);
            return;
        }
        let mut y = 0.0;
        for i in 0..idx {
            let mut h = ROW_HEIGHT as f64;
            if s.mode == ActiveMode::Normal && i == s.expanded_item_index {
                let n = s
                    .rows
                    .get(i as usize)
                    .map(|r| r.option_defs.len() as i32)
                    .unwrap_or(3);
                h = (ROW_HEIGHT + 4 + OPTION_HEIGHT * n + 8) as f64;
            }
            y += h;
        }
        let mut cur_h = ROW_HEIGHT as f64;
        if s.mode == ActiveMode::Normal && idx == s.expanded_item_index {
            let n = s
                .rows
                .get(idx as usize)
                .map(|r| r.option_defs.len() as i32)
                .unwrap_or(3);
            cur_h = (ROW_HEIGHT + 4 + OPTION_HEIGHT * n + 8) as f64;
        }
        let adj = s.scrolled.vadjustment();
        let top = adj.value();
        let page = adj.page_size().max(ROW_HEIGHT as f64);
        if y < top {
            adj.set_value(y);
        } else if y + cur_h > top + page {
            adj.set_value((y + cur_h - page).max(0.0));
        }
    }

    pub(super) fn activate_current(inner: &Rc<RefCell<PresetsInner>>) {
        let (exp, opt, sel) = {
            let s = inner.borrow();
            (
                s.expanded_item_index,
                s.selected_option_index,
                s.selected_index,
            )
        };
        if exp >= 0 && opt >= 0 {
            Self::run_context_action(inner, exp as usize, opt as usize);
        } else if sel >= 0 {
            Self::activate_index(inner, sel as usize);
        }
    }

    pub(super) fn activate_index(inner: &Rc<RefCell<PresetsInner>>, idx: usize) {
        let (entry, search_text) = {
            let s = inner.borrow();
            let Some(rw) = s.rows.get(idx) else {
                return;
            };
            (rw.entry.clone(), s.search.text().to_string())
        };
        match entry {
            ListEntry::CreateNew { .. } => {
                let name = if search_text.trim().is_empty() {
                    "New Preset".to_string()
                } else {
                    search_text.trim().to_string()
                };
                let files: Vec<String> = AVAILABLE_CONFIG_FILES
                    .iter()
                    .map(|s| (*s).to_string())
                    .collect();
                Self::save_with_feedback(inner, &name, &files);
                Self::dismiss(inner);
            }
            ListEntry::CreateSpecific { target_name, .. } => {
                let files: Vec<String> = AVAILABLE_CONFIG_FILES
                    .iter()
                    .map(|s| (*s).to_string())
                    .collect();
                Self::save_with_feedback(inner, target_name.trim(), &files);
                Self::dismiss(inner);
            }
            ListEntry::PresetItem(p) => {
                Self::apply_with_feedback(inner, &p.name);
                Self::dismiss(inner);
            }
        }
    }

    pub(super) fn apply_with_feedback(inner: &Rc<RefCell<PresetsInner>>, name: &str) -> bool {
        if name.trim().is_empty() {
            return false;
        }
        let ok = inner.borrow().service.apply(name).is_ok();
        notify_preset(PresetFeedback::Loaded { name, ok });
        if ok {
            Self::rebuild_list(inner);
        }
        ok
    }

    pub(super) fn save_with_feedback(
        inner: &Rc<RefCell<PresetsInner>>,
        name: &str,
        files: &[String],
    ) -> bool {
        if name.is_empty() || files.is_empty() {
            return false;
        }
        if inner.borrow().service.is_official_name(name) {
            notify_preset(PresetFeedback::ReservedSave { name });
            return false;
        }
        let ok = inner.borrow().service.save(name, files).is_ok();
        notify_preset(PresetFeedback::Saved { name, ok });
        if ok {
            Self::rebuild_list(inner);
            Self::sync_file_monitors(inner);
        }
        ok
    }
}
