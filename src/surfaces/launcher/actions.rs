//! Acciones sobre filas del launcher: estilos, scroll, activación,
//! lanzamiento y opciones (anclar al dock / crear atajo).

use super::*;

impl LauncherSurface {
    pub(super) fn refresh_row_styles(inner: &Rc<RefCell<LauncherInner>>) {
        let state = inner.borrow();
        let sel_idx = state.nav.selected_index;
        let exp_idx = state.nav.expanded_item_index;
        let sel_opt = state.nav.selected_option_index;

        for (idx, rw) in state.rendered_rows.iter().enumerate() {
            let idx_i32 = idx as i32;
            let is_expanded = idx_i32 == exp_idx;
            let is_selected = idx_i32 == sel_idx && !is_expanded;

            if is_expanded {
                rw.outer_box.add_css_class("expanded");
                rw.outer_box.remove_css_class("selected");
            } else if is_selected {
                rw.outer_box.add_css_class("selected");
                rw.outer_box.remove_css_class("expanded");
            } else {
                rw.outer_box.remove_css_class("selected");
                rw.outer_box.remove_css_class("expanded");
            }
            rw.revealer.set_reveal_child(is_expanded);

            for (opt_idx, opt) in rw.options.iter().enumerate() {
                let v_cls = opt.variant_class.borrow().clone();
                for cls in [
                    "opt-primary",
                    "opt-tertiary",
                    "opt-error",
                    "opt-secondary",
                    "active",
                ] {
                    opt.row_box.remove_css_class(cls);
                }
                if is_expanded && opt_idx as i32 == sel_opt {
                    opt.row_box.add_css_class(&v_cls);
                    opt.row_box.add_css_class("active");
                }
            }
        }
    }

    pub(super) fn scroll_to_selected(inner: &Rc<RefCell<LauncherInner>>) {
        let state = inner.borrow();
        let idx = state.nav.selected_index;
        if idx < 0 {
            state.scrolled.vadjustment().set_value(0.0);
            return;
        }
        let expanded_h = (ROW_BASE_HEIGHT + 4 + OPTION_HEIGHT * 3 + 8) as f64;
        let mut item_y = 0.0;
        for i in 0..idx {
            item_y += if i == state.nav.expanded_item_index {
                expanded_h
            } else {
                ROW_BASE_HEIGHT as f64
            };
        }
        let item_h = if idx == state.nav.expanded_item_index {
            expanded_h
        } else {
            ROW_BASE_HEIGHT as f64
        };
        let adj = state.scrolled.vadjustment();
        let top = adj.value();
        let page = adj.page_size().max(ROW_BASE_HEIGHT as f64);
        let bottom = top + page;
        if item_y < top {
            adj.set_value(item_y);
        } else if item_y + item_h > bottom {
            let max_y = (adj.upper() - page).max(0.0);
            adj.set_value((item_y + item_h - page).min(max_y));
        }
    }

    pub(super) fn activate_current(inner: &Rc<RefCell<LauncherInner>>) {
        let (exp_idx, opt_idx, sel_idx) = {
            let state = inner.borrow();
            (
                state.nav.expanded_item_index,
                state.nav.selected_option_index,
                state.nav.selected_index,
            )
        };
        if exp_idx >= 0 && (0..=2).contains(&opt_idx) {
            Self::execute_option(inner, exp_idx as usize, opt_idx as usize);
        } else if sel_idx >= 0 {
            Self::launch_row(inner, sel_idx as usize);
        }
    }

    pub(super) fn launch_row(inner: &Rc<RefCell<LauncherInner>>, row_idx: usize) {
        let app = {
            let state = inner.borrow();
            let Some(rw) = state.rendered_rows.get(row_idx) else {
                return;
            };
            rw.app.clone()
        };
        Self::dismiss(inner);
        crate::surfaces::launch_desktop_app_async(
            &app.id,
            &app.exec_string,
            &app.name,
            app.run_in_terminal,
        );
    }

    pub(super) fn execute_option(
        inner: &Rc<RefCell<LauncherInner>>,
        row_idx: usize,
        opt_idx: usize,
    ) {
        match opt_idx {
            0 => Self::launch_row(inner, row_idx),
            1 => {
                let now_pinned = {
                    let state = inner.borrow();
                    let Some(rw) = state.rendered_rows.get(row_idx) else {
                        return;
                    };
                    let pinned = toggle_pinned_app_at(&dock_pinned_path(), &rw.app);
                    let pin_opt = &rw.options[1];
                    pin_opt
                        .icon_lbl
                        .set_text(if pinned { icons::UNPIN } else { icons::PIN });
                    pin_opt.text_lbl.set_text(&if pinned {
                        i18n::t("launcher.unpin_from_dock")
                    } else {
                        i18n::t("launcher.pin_to_dock")
                    });
                    *pin_opt.variant_class.borrow_mut() = if pinned {
                        "opt-error".to_string()
                    } else {
                        "opt-tertiary".to_string()
                    };
                    pinned
                };
                let _ = now_pinned;
                {
                    let mut state = inner.borrow_mut();
                    state.nav.expanded_item_index = -1;
                    state.nav.selected_option_index = 0;
                }
                Self::refresh_row_styles(inner);
            }
            2 => {
                let app = {
                    let mut state = inner.borrow_mut();
                    state.nav.expanded_item_index = -1;
                    state.nav.selected_option_index = 0;
                    let Some(rw) = state.rendered_rows.get(row_idx) else {
                        return;
                    };
                    rw.app.clone()
                };
                Self::refresh_row_styles(inner);
                crate::shell::backend::async_call(
                    "desktop.create_shortcut",
                    serde_json::json!({
                        "name": app.name,
                        "exec": app.exec_string,
                        "icon": app.icon,
                        "comment": app.comment,
                        "terminal": app.run_in_terminal,
                    }),
                    |_| {},
                );
            }
            _ => {}
        }
    }

    pub(super) fn dismiss(inner: &Rc<RefCell<LauncherInner>>) {
        let win_weak = inner.borrow().window_weak.clone();
        if let Some(win) = win_weak.upgrade() {
            win.set_visible(false);
        }
        crate::surfaces::effects::morph::request_close();
    }
}
