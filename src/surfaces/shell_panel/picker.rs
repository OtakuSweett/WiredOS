//! 1880-1933`): construcción perezosa y apertura con callback.

use super::*;

fn ensure_picker(ui: &Rc<Ui>) -> Rc<ColorPickerView> {
    if let Some(view) = ui.picker_view.borrow().as_ref() {
        return Rc::clone(view);
    }
    let ui2 = Rc::clone(ui);
    let ui3 = Rc::clone(ui);
    let on_color_selected: Rc<dyn Fn(String)> = Rc::new(move |color: String| {
        if let Some(cb) = ui2.picker_callback.borrow().as_ref() {
            cb(color.clone());
        }
        if let Some(view) = ui2.picker_view.borrow().as_ref() {
            view.set_current_color(&color);
        }
        // The ColorButton caption re-reads `Config.desktop.textColor` through
        rebuild(&ui2);
    });
    let on_closed: Rc<dyn Fn()> = Rc::new(move || {
        *ui3.picker_callback.borrow_mut() = None;
        ui3.main_box.borrow().set_visible(true);
        if let Some(picker_box) = ui3.picker_box.borrow().as_ref() {
            picker_box.set_visible(false);
        }
    });
    let view = ColorPickerView::new("", &on_color_selected, &on_closed);
    let root = view.root.clone();
    root.set_halign(gtk4::Align::Center);
    root.set_size_request(ui.max_width, -1);
    if let Some(picker_box) = ui.picker_box.borrow().as_ref() {
        picker_box.append(&root);
    }
    *ui.picker_view.borrow_mut() = Some(Rc::clone(&view));
    view
}

pub(super) fn open_picker(ui: &Rc<Ui>, current: &str, title: &str, callback: Rc<dyn Fn(String)>) {
    let view = ensure_picker(ui);
    *ui.picker_callback.borrow_mut() = Some(callback);
    view.set_dialog_title(title);
    view.set_current_color(current);
    ui.main_box.borrow().set_visible(false);
    if let Some(picker_box) = ui.picker_box.borrow().as_ref() {
        picker_box.set_visible(true);
    }
}
