//! Render — refresh asíncrono, bucle filter+render, actualización de
//! estilos de fila/opción y botón clear.

use super::*;

// Rendering

pub(super) fn refresh(inner: &Rc<RefCell<Inner>>) {
    let weak = Rc::downgrade(inner);
    crate::shell::backend::async_call("clipboard.list", serde_json::json!({}), move |res| {
        let Some(inner) = weak.upgrade() else {
            return;
        };
        let Ok(value) = res else {
            return;
        };
        let Some(arr) = value.as_array() else {
            return;
        };
        let items: Vec<ClipItem> = arr.iter().filter_map(ClipItem::from_json).collect();
        {
            let mut st = inner.borrow_mut();
            st.source = items;
            st.total = st.source.len();
        }
        filter_and_render(&inner);
    });
}

/// restore rules, then full rebuild.
pub(super) fn filter_and_render(inner: &Rc<RefCell<Inner>>) {
    {
        let mut st = inner.borrow_mut();
        let current_id = st
            .selected
            .checked_mul(1)
            .and_then(|i| st.items.get(i as usize))
            .map(|it| it.id.clone());
        let query_lc = st.search_text.to_lowercase();
        st.items = st
            .source
            .iter()
            .filter(|it| item_matches(it, &query_lc))
            .cloned()
            .collect();

        let mut next_sel = -1i32;
        if let Some(cid) = &current_id
            && let Some(pos) = st.items.iter().position(|it| &it.id == cid)
        {
            next_sel = pos as i32;
        }
        if next_sel < 0 {
            if !st.search_text.is_empty() && !st.items.is_empty() {
                next_sel = if st.selected < 0 || st.selected as usize >= st.items.len() {
                    0
                } else {
                    st.selected
                };
            } else if st.items.is_empty() {
                next_sel = -1;
            } else if !st.has_navigated || st.selected < 0 {
                next_sel = 0;
            } else if st.selected as usize >= st.items.len() {
                next_sel = (st.items.len() as i32 - 1).max(0);
            } else {
                next_sel = st.selected;
            }
        }
        st.selected = next_sel;
        if st.expanded >= st.items.len() as i32 {
            st.expanded = -1;
        }
        if st.option_sel >= 8 {
            st.option_sel = 0;
        }
    }
    render(inner);
}

pub(super) fn render(inner: &Rc<RefCell<Inner>>) {
    let scroll_keep = {
        let st = inner.borrow();
        st.list_scrolled.vadjustment().value()
    };
    {
        let mut st = inner.borrow_mut();
        while let Some(child) = st.list_box.first_child() {
            st.list_box.remove(&child);
        }
        st.rows.clear();
        let count = st.items.len();
        for idx in 0..count {
            let rw = build_row_widgets(&st, idx);
            attach_row_handlers(&st, idx, &rw, inner);
            st.list_box.append(&rw.row_rect.overlay);
            st.rows.push(rw);
        }
        st.list_scrolled.set_visible(st.total > 0);
        st.empty_box.set_visible(st.total == 0);
        st.alias_entry = st.rows.iter().find_map(|rw| rw.alias_entry.clone());
    }
    {
        let st = inner.borrow();
        let adj = st.list_scrolled.vadjustment();
        let upper = (adj.upper() - adj.page_size()).max(0.0);
        adj.set_value(scroll_keep.min(upper));
    }
    let alias_active = inner.borrow().alias_mode;
    if alias_active && let Some(e) = inner.borrow().alias_entry.clone() {
        e.grab_focus();
    }
    render_preview(inner);
    render_clear(inner);
}

/// Selection-only change: refresh row styles AND the preview panel
pub(super) fn selection_changed(inner: &Rc<RefCell<Inner>>) {
    update_row_styles(inner);
    render_preview(inner);
}

pub(super) fn update_row_styles(inner: &Rc<RefCell<Inner>>) {
    let st = inner.borrow();
    for (idx, rw) in st.rows.iter().enumerate() {
        let Some(item) = st.items.get(idx) else {
            continue;
        };
        let in_delete = st.delete_mode && st.delete_id == item.id;
        let in_alias = st.alias_mode && st.alias_id == item.id;
        let is_expanded = st.expanded == idx as i32;
        let selected = st.selected == idx as i32;
        rw.row_rect
            .set_variant(row_bg_variant(in_delete, in_alias, is_expanded, selected));
        rw.row_rect.set_radius(if styling_radius(4) > 0.0 {
            f64::from(row_height(false)) * 0.5
        } else {
            0.0
        });
        rw.row_rect
            .set_background_opacity(if selected { -1.0 } else { 0.0 });
        let variant = icon_variant(in_delete, in_alias, is_expanded, selected);
        rw.icon_rect.set_variant(variant);
        rw.icon_rect
            .set_radius(if styling_radius(0) > 0.0 { 16.0 } else { 0.0 });
        let glyph = if in_delete {
            icons::TRASH
        } else if in_alias {
            icons::EDIT
        } else {
            item.glyph()
        };
        rw.glyph.set_text(glyph);
        set_glyph_color(&rw.glyph, variant_glyph_class(variant));
        if let Some(title) = &rw.title {
            swap_color_class(
                title,
                &TITLE_CLASSES,
                title_color_class(in_delete, is_expanded, selected),
            );
        }
        swap_color_class(
            &rw.time,
            &TIME_CLASSES,
            time_color_class(in_delete, is_expanded, selected),
        );
    }
}

/// Option text color class per highlight kind + current state.
pub(super) fn opt_color_class(kind: &str, current: bool) -> &'static str {
    if !current {
        return "clip-opt-normal";
    }
    match kind {
        "primary" => "clip-opt-primary",
        "secondary" => "clip-opt-secondary",
        "error" => "clip-opt-error",
        _ => "clip-opt-normal",
    }
}

/// Refresh option highlight classes/colors after keyboard/hover navigation.
pub(super) fn update_option_styles(inner: &Rc<RefCell<Inner>>) {
    let st = inner.borrow();
    for (idx, rw) in st.rows.iter().enumerate() {
        if st.expanded != idx as i32 {
            continue;
        }
        let Some(item) = st.items.get(idx) else {
            continue;
        };
        let opts = option_labels(item);
        for (oi, opt) in rw.options.iter().enumerate() {
            let Some((_, _, kind)) = opts.get(oi) else {
                continue;
            };
            let current = st.option_sel == oi;
            opt.row.remove_css_class("hl-primary");
            opt.row.remove_css_class("hl-secondary");
            opt.row.remove_css_class("hl-error");
            if current {
                opt.row.add_css_class(&format!("hl-{kind}"));
            }
            let color_class = opt_color_class(kind, current);
            swap_color_class(&opt.icon, &OPT_COLOR_CLASSES, color_class);
            if current {
                opt.label.add_css_class("clip-opt-label-current");
            } else {
                opt.label.remove_css_class("clip-opt-label-current");
            }
            swap_color_class(&opt.label, &OPT_COLOR_CLASSES, color_class);
        }
    }
}

pub(super) fn render_clear(inner: &Rc<RefCell<Inner>>) {
    let st = inner.borrow();
    let variant = if st.clear_confirm {
        "error"
    } else if st.clear_hover {
        "focus"
    } else {
        "pane"
    };
    st.clear_btn.set_variant(variant);
    st.clear_btn.set_radius(if styling_radius(4) > 0.0 {
        (SEARCH_H as f64) * 0.5
    } else {
        0.0
    });
    let w = if st.clear_confirm { 120 } else { 48 };
    st.clear_btn.overlay.set_size_request(w, SEARCH_H);
    st.clear_label.set_visible(st.clear_confirm);
    st.clear_icon.set_text(if st.clear_confirm {
        icons::ALERT
    } else {
        icons::TRASH
    });
    if st.clear_confirm {
        st.clear_icon.remove_css_class("clip-clear-icon-normal");
        st.clear_icon.add_css_class("clip-clear-icon-confirm");
    } else {
        st.clear_icon.remove_css_class("clip-clear-icon-confirm");
        st.clear_icon.add_css_class("clip-clear-icon-normal");
    }
    st.clear_label
        .set_opacity(if st.clear_confirm { 1.0 } else { 0.0 });
}
