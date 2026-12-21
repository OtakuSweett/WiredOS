//! Acciones — RPCs del daemon (copy/clear/pin/delete/alias/move/open) +
//! transiciones de modo + popout de texto.

use super::*;

// Actions (daemon RPCs + mode transitions)

pub(super) fn copy_selected(inner: &Rc<RefCell<Inner>>) {
    let id = {
        let st = inner.borrow();
        match st.items.get(st.selected as usize) {
            Some(item) => item.id.clone(),
            None => return,
        }
    };
    crate::shell::backend::notify("clipboard.copy", serde_json::json!({ "id": id }));
    (inner.borrow().on_dismiss)();
}

pub(super) fn clear_history(inner: &Rc<RefCell<Inner>>) {
    crate::shell::backend::notify("clipboard.clear", serde_json::json!({}));
    refresh(inner);
}

pub(super) fn toggle_pin(inner: &Rc<RefCell<Inner>>, idx: usize) {
    let id = {
        let st = inner.borrow();
        match st.items.get(idx) {
            Some(item) => item.id.clone(),
            None => return,
        }
    };
    crate::shell::backend::notify("clipboard.togglePin", serde_json::json!({ "id": id }));
    refresh(inner);
}

pub(super) fn enter_delete_mode(inner: &Rc<RefCell<Inner>>, idx: usize) {
    let id = {
        let st = inner.borrow();
        match st.items.get(idx) {
            Some(item) => item.id.clone(),
            None => return,
        }
    };
    {
        let mut st = inner.borrow_mut();
        st.delete_mode = true;
        st.delete_id = id;
        st.delete_btn = 0;
        st.expanded = -1;
        st.option_sel = 0;
    }
    render(inner);
}

pub(super) fn cancel_delete_mode(inner: &Rc<RefCell<Inner>>) {
    let mut st = inner.borrow_mut();
    st.delete_mode = false;
    st.delete_id.clear();
    st.delete_btn = 0;
    drop(st);
    render(inner);
}

pub(super) fn confirm_delete(inner: &Rc<RefCell<Inner>>) {
    let id = inner.borrow().delete_id.clone();
    {
        let mut st = inner.borrow_mut();
        st.delete_mode = false;
        st.delete_id.clear();
    }
    crate::shell::backend::notify("clipboard.delete", serde_json::json!({ "id": id }));
    render(inner);
    refresh(inner);
}

pub(super) fn enter_alias_mode(inner: &Rc<RefCell<Inner>>, idx: usize) {
    let (id, existing) = {
        let st = inner.borrow();
        match st.items.get(idx) {
            Some(item) => (item.id.clone(), item.alias.clone()),
            None => return,
        }
    };
    {
        let mut st = inner.borrow_mut();
        st.alias_mode = true;
        st.alias_id = id;
        st.alias_btn = 0;
        st.new_alias = existing;
        st.expanded = -1;
        st.option_sel = 0;
    }
    render(inner);
}

pub(super) fn cancel_alias_mode(inner: &Rc<RefCell<Inner>>) {
    let mut st = inner.borrow_mut();
    st.alias_mode = false;
    st.alias_id.clear();
    st.alias_btn = 0;
    st.new_alias.clear();
    drop(st);
    render(inner);
    if let Some(e) = inner.borrow().alias_entry.clone() {
        e.grab_focus();
    }
}

pub(super) fn confirm_alias(inner: &Rc<RefCell<Inner>>) {
    let (id, alias) = {
        let st = inner.borrow();
        (st.alias_id.clone(), st.new_alias.clone())
    };
    {
        let mut st = inner.borrow_mut();
        st.alias_mode = false;
        st.alias_id.clear();
        st.alias_btn = 0;
    }
    crate::shell::backend::notify(
        "clipboard.setAlias",
        serde_json::json!({ "id": id, "alias": alias }),
    );
    render(inner);
    refresh(inner);
    inner.borrow().search_entry.grab_focus();
}

/// inside the same pinned group.
pub(super) fn move_item(inner: &Rc<RefCell<Inner>>, idx: usize, down: bool) {
    let ids = {
        let st = inner.borrow();
        let Some(item) = st.items.get(idx) else {
            return;
        };
        let target = if down {
            Some(idx + 1)
        } else {
            idx.checked_sub(1)
        };
        let Some(target) = target else {
            return;
        };
        let Some(other) = st.items.get(target) else {
            return;
        };
        if item.pinned != other.pinned {
            return;
        }
        (item.id.clone(), other.id.clone())
    };
    crate::shell::backend::notify(
        "clipboard.swap",
        serde_json::json!({ "id1": ids.0, "id2": ids.1 }),
    );
    refresh(inner);
}

pub(super) fn open_selected(inner: &Rc<RefCell<Inner>>) {
    let (is_image, id) = {
        let st = inner.borrow();
        match st.items.get(st.selected as usize) {
            Some(item) => (item.is_image, item.id.clone()),
            None => return,
        }
    };
    if is_image {
        let weak = Rc::downgrade(inner);
        crate::shell::backend::async_call(
            "clipboard.imagePath",
            serde_json::json!({ "id": id }),
            move |res| {
                let path = res
                    .ok()
                    .and_then(|v| v.get("path")?.as_str().map(|s| s.to_string()))
                    .unwrap_or_default();
                if !path.is_empty() {
                    spawn_open(&path);
                }
                let _ = weak.upgrade();
            },
        );
        return;
    }
    let weak = Rc::downgrade(inner);
    crate::shell::backend::async_call(
        "clipboard.getContent",
        serde_json::json!({ "id": id }),
        move |res| {
            let content = res
                .ok()
                .and_then(|v| {
                    v.get("content")
                        .and_then(|c| c.as_str())
                        .map(|s| s.trim().to_string())
                })
                .unwrap_or_default();
            if !content.is_empty() {
                spawn_open(&content);
            }
            let _ = weak.upgrade();
        },
    );
}

pub(super) fn open_text_popout(content: &str) {
    let win = gtk4::Window::builder()
        .title("Clipboard Item")
        .default_width(560)
        .default_height(420)
        .build();
    win.add_css_class("wiredos-popout-window");
    let root = Box::new(Orientation::Vertical, 8);
    root.set_margin_start(14);
    root.set_margin_end(14);
    root.set_margin_top(14);
    root.set_margin_bottom(14);

    let header = Box::new(Orientation::Horizontal, 8);
    let title = Label::new(Some("Clipboard Content"));
    title.add_css_class("dash-card-title");
    title.set_hexpand(true);
    title.set_halign(gtk4::Align::Start);
    header.append(&title);

    let close_btn = gtk4::Button::with_label("Close");
    close_btn.add_css_class("wifi-item-action");
    close_btn.add_css_class("disconnect");
    {
        let win_w = win.downgrade();
        close_btn.connect_clicked(move |_| {
            if let Some(w) = win_w.upgrade() {
                w.close();
            }
        });
    }
    header.append(&close_btn);
    root.append(&header);

    let scroller = ScrolledWindow::new();
    scroller.set_vexpand(true);
    scroller.set_hexpand(true);
    let tv = gtk4::TextView::new();
    tv.set_editable(false);
    tv.set_cursor_visible(false);
    tv.set_wrap_mode(gtk4::WrapMode::WordChar);
    tv.set_monospace(true);
    tv.buffer().set_text(content);
    scroller.set_child(Some(&tv));
    root.append(&scroller);

    let key = gtk4::EventControllerKey::new();
    {
        let win_w = win.downgrade();
        key.connect_key_pressed(move |_, k, _, _| {
            if k == gdk::Key::Escape {
                if let Some(w) = win_w.upgrade() {
                    w.close();
                }
                return glib::Propagation::Stop;
            }
            glib::Propagation::Proceed
        });
    }
    win.add_controller(key);
    win.set_child(Some(&root));
    win.present();
}

pub(super) fn spawn_open(target: &str) {
    let trimmed = target.trim();
    if trimmed.is_empty() {
        return;
    }
    if trimmed.contains("://") {
        let _ = crate::shared::app_launch::open_uri(trimmed);
    } else if std::path::Path::new(trimmed).exists() {
        let uri = crate::shared::app_launch::file_uri(trimmed);
        let _ = crate::shared::app_launch::open_uri(&uri);
    } else {
        open_text_popout(trimmed);
    }
}

/// Execute the option at `opt_idx` (or `option_sel`) of the expanded row.
pub(super) fn execute_option(inner: &Rc<RefCell<Inner>>, row_idx: i32, opt_idx: Option<usize>) {
    if row_idx < 0 {
        return;
    }
    let (item, oi) = {
        let st = inner.borrow();
        let Some(item) = st.items.get(row_idx as usize) else {
            return;
        };
        let opts = option_labels(item);
        let oi = opt_idx.unwrap_or(st.option_sel).min(opts.len() - 1);
        (item.clone(), oi)
    };
    let opts = option_labels(&item);
    let (key, _, _) = opts[oi];
    match key {
        "common.copy" => {
            crate::shell::backend::notify("clipboard.copy", serde_json::json!({ "id": item.id }));
            (inner.borrow().on_dismiss)();
        }
        "common.open" => {
            let item_clone = item.clone();
            let weak = Rc::downgrade(inner);
            crate::shell::backend::async_call(
                "clipboard.getContent",
                serde_json::json!({ "id": item_clone.id }),
                move |res| {
                    let content = res
                        .ok()
                        .and_then(|v| {
                            v.get("content")
                                .and_then(|c| c.as_str())
                                .map(|s| s.trim().to_string())
                        })
                        .unwrap_or_default();
                    if !content.is_empty() {
                        spawn_open(&content);
                    }
                    let _ = weak.upgrade();
                },
            );
        }
        "clipboard.pin" | "clipboard.unpin" => {
            crate::shell::backend::notify(
                "clipboard.togglePin",
                serde_json::json!({ "id": item.id }),
            );
            {
                let mut st = inner.borrow_mut();
                st.expanded = -1;
                st.option_sel = 0;
            }
            render(inner);
            refresh(inner);
        }
        "clipboard.alias" => {
            let idx = row_idx as usize;
            {
                let mut st = inner.borrow_mut();
                st.expanded = -1;
                st.option_sel = 0;
            }
            enter_alias_mode(inner, idx);
        }
        "common.delete" => {
            let idx = row_idx as usize;
            {
                let mut st = inner.borrow_mut();
                st.expanded = -1;
                st.option_sel = 0;
            }
            enter_delete_mode(inner, idx);
        }
        _ => {}
    }
}
