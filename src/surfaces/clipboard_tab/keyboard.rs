//! Teclado — `handle_key`: navegación, expansión, modos delete/alias y

use super::*;

// Keyboard

pub(super) fn handle_key(
    inner: &Rc<RefCell<Inner>>,
    key: gdk::Key,
    mods: gdk::ModifierType,
) -> glib::Propagation {
    use gdk::Key;
    use glib::Propagation::{Proceed, Stop};

    let ctrl = mods.contains(gdk::ModifierType::CONTROL_MASK);
    let shift = mods.contains(gdk::ModifierType::SHIFT_MASK);

    // Backspace on empty entry always returns to the app-launcher prefix tab.
    if key == Key::BackSpace {
        let empty = inner.borrow().search_entry.text().is_empty();
        if empty {
            (inner.borrow().on_backspace_empty)();
            return Stop;
        }
        return Proceed;
    }

    let (delete_mode, alias_mode, expanded, selected, items_len) = {
        let st = inner.borrow();
        (
            st.delete_mode,
            st.alias_mode,
            st.expanded,
            st.selected,
            st.items.len(),
        )
    };

    // -- Delete mode ---------------------------------------------------------
    if delete_mode {
        match key {
            Key::Left => {
                inner.borrow_mut().delete_btn = 0;
                render(inner);
                Stop
            }
            Key::Right => {
                inner.borrow_mut().delete_btn = 1;
                render(inner);
                Stop
            }
            Key::Return | Key::space => {
                let btn = inner.borrow().delete_btn;
                if btn == 0 {
                    cancel_delete_mode(inner);
                } else {
                    confirm_delete(inner);
                }
                Stop
            }
            Key::Escape => {
                cancel_delete_mode(inner);
                Stop
            }
            _ => Proceed,
        }
    }
    // -- Alias mode ------------------------------------------------------------
    else if alias_mode {
        match key {
            Key::Left => {
                inner.borrow_mut().alias_btn = 0;
                render(inner);
                Stop
            }
            Key::Right => {
                inner.borrow_mut().alias_btn = 1;
                render(inner);
                Stop
            }
            Key::Return => {
                confirm_alias(inner);
                Stop
            }
            Key::Escape => {
                cancel_alias_mode(inner);
                Stop
            }
            _ => Proceed,
        }
    }
    // -- Normal / expanded ------------------------------------------------------
    else {
        match key {
            Key::Down | Key::Up => {
                let down = key == Key::Down;
                if expanded >= 0 {
                    let count = {
                        let st = inner.borrow();
                        st.items
                            .get(expanded as usize)
                            .map(|it| option_labels(it).len())
                            .unwrap_or(0)
                    };
                    if count == 0 {
                        return Proceed;
                    }
                    let mut st = inner.borrow_mut();
                    if down {
                        st.option_sel = (st.option_sel + 1).min(count - 1);
                    } else if st.option_sel > 0 {
                        st.option_sel -= 1;
                    }
                    drop(st);
                    update_option_styles(inner);
                    return Stop;
                }
                let mut st = inner.borrow_mut();
                if items_len == 0 {
                    return Proceed;
                }
                if down {
                    if !st.has_navigated {
                        st.has_navigated = true;
                        if st.selected < 0 {
                            st.selected = 0;
                        }
                    } else if st.selected < items_len as i32 - 1 {
                        st.selected += 1;
                    }
                } else if st.selected > 0 {
                    st.selected -= 1;
                }
                let sel = st.selected;
                drop(st);
                selection_changed(inner);
                scroll_row_into_view(inner, sel as usize);
                Stop
            }
            Key::Return => {
                if shift {
                    // Toggle expanded options for the selected row.
                    if selected >= 0 && (selected as usize) < items_len {
                        let mut st = inner.borrow_mut();
                        if st.expanded == selected {
                            st.expanded = -1;
                            st.option_sel = 0;
                        } else {
                            st.expanded = selected;
                            st.option_sel = 0;
                        }
                        drop(st);
                        render(inner);
                        return Stop;
                    }
                    return Proceed;
                }
                if expanded >= 0 {
                    execute_option(inner, selected, None);
                    return Stop;
                }
                if selected >= 0 && (selected as usize) < items_len {
                    copy_selected(inner);
                    return Stop;
                }
                Proceed
            }
            Key::Escape => {
                if expanded >= 0 {
                    let mut st = inner.borrow_mut();
                    st.expanded = -1;
                    st.option_sel = 0;
                    drop(st);
                    render(inner);
                    return Stop;
                }
                if inner.borrow().clear_confirm {
                    let mut st = inner.borrow_mut();
                    st.clear_confirm = false;
                    st.clear_hover = false;
                    drop(st);
                    render_clear(inner);
                    return Stop;
                }
                Proceed
            }
            _ if ctrl && key == Key::R => {
                if selected >= 0 && (selected as usize) < items_len {
                    let mut st = inner.borrow_mut();
                    st.expanded = -1;
                    drop(st);
                    enter_alias_mode(inner, selected as usize);
                    Stop
                } else {
                    Proceed
                }
            }
            _ if ctrl && key == Key::P => {
                if selected >= 0 && (selected as usize) < items_len {
                    toggle_pin(inner, selected as usize);
                    Stop
                } else {
                    Proceed
                }
            }
            _ if ctrl && (key == Key::Up || key == Key::Down) => {
                if selected >= 0 && (selected as usize) < items_len {
                    move_item(inner, selected as usize, key == Key::Down);
                    Stop
                } else {
                    Proceed
                }
            }
            _ => Proceed,
        }
    }
}
