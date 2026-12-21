//! BarSurface — clúster layout: refresco del fondo, actualización del
//! layout del compositor y filas del popup de layout, port 1:1 de
//! comportamiento.

use super::*;

impl BarSurface {
    pub fn refresh_bg(&self) {
        let next = BarBgConfig::load();
        *self.state.bg_config.borrow_mut() = next;
        Self::apply_bg_layout(&self.state);
        Self::sync_pin_visual(&self.state);
        Self::render_integrated_dock_items(&self.state);
        Self::update_reveal(&self.state);
        self.state.widgets.logo_btn.queue_draw();
        self.state.widgets.theme_btn.queue_draw();
        self.state.widgets.tools_btn.queue_draw();
        self.state.widgets.power_btn.queue_draw();
        self.state.widgets.pin_area.queue_draw();
        self.state.widgets.battery_area.queue_draw();
        self.state.widgets.controls_area.queue_draw();
        self.state.widgets.layout_area.queue_draw();
        self.state.widgets.clock_bg.queue_draw();
        self.state.widgets.integrated_dock_bg.queue_draw();
        self.state.widgets.ws_bg_area.queue_draw();
        self.state.ws_area.queue_draw();
        self.state.systray.pill_bg_area.queue_draw();
        self.state.systray.chevron_area.queue_draw();
        self.state.bg_area.queue_draw();
        self.update_metrics();
    }

    pub fn update_compositor_layout(&self, layout: &str) {
        if layout.is_empty() {
            return;
        }
        let changed = *self.state.layout.compositor_layout.borrow() != layout;
        if !changed {
            return;
        }
        *self.state.layout.compositor_layout.borrow_mut() = layout.to_owned();
        if !self
            .state
            .layout
            .available_layouts
            .borrow()
            .iter()
            .any(|l| l == layout)
        {
            self.state
                .layout
                .available_layouts
                .borrow_mut()
                .push(layout.to_owned());
        }
        if !self.state.layout.popup_open.get() {
            self.state
                .widgets
                .layout_btn
                .set_tooltip_text(Some(&layout_selector_button_tooltip(layout)));
        }
        Self::sync_layout_popup_rows(&self.state);
        self.state.widgets.layout_area.queue_draw();
    }

    pub(super) fn sync_layout_popup_rows(state: &Rc<BarShellState>) {
        let col = state.layout.layout_popup.content_box().clone();
        while let Some(c) = col.first_child() {
            col.remove(&c);
        }
        let layouts = state.layout.available_layouts.borrow().clone();
        let active = state.layout.compositor_layout.borrow().clone();
        let selected_idx = layouts.iter().position(|l| l == &active).unwrap_or(0);
        let len = layouts.len();
        let mut max_row_w = 0i32;

        for (idx, name) in layouts.into_iter().enumerate() {
            let is_selected = selected_idx == idx;
            let btn = Button::new();
            btn.set_focusable(false);
            btn.set_cursor_from_name(Some("pointer"));
            btn.add_css_class("layout-popup-btn");
            if is_selected {
                btn.add_css_class("selected");
                if idx == 0 {
                    btn.add_css_class("first");
                }
                if idx + 1 == len {
                    btn.add_css_class("last");
                }
            }

            // (icon-independent), height 36.
            let row_w = layout_popup_row_width(&btn, layout_selector_display_name(&name));
            max_row_w = max_row_w.max(row_w);
            btn.set_size_request(row_w, 36);

            let row = Box::new(Orientation::Horizontal, 8);
            row.set_halign(gtk4::Align::Center);
            row.set_valign(gtk4::Align::Center);

            let ico = Label::new(Some(layout_selector_icon(&name)));
            ico.add_css_class("layout-popup-icon");
            let lbl = Label::new(Some(layout_selector_display_name(&name)));
            lbl.add_css_class("layout-popup-label");
            row.append(&ico);
            row.append(&lbl);
            btn.set_child(Some(&row));

            let st_opt = Rc::downgrade(state);
            let chosen = name.clone();
            btn.connect_clicked(move |_| {
                let Some(st) = st_opt.upgrade() else {
                    return;
                };
                if let Some(ref hypr) = *st.hypr.borrow() {
                    let _ = hypr.dispatch(&format!("keyword general:layout {chosen}"));
                }
                *st.layout.compositor_layout.borrow_mut() = chosen.clone();
                if !st.layout.popup_open.get() {
                    st.widgets
                        .layout_btn
                        .set_tooltip_text(Some(&layout_selector_button_tooltip(&chosen)));
                }
                Self::sync_layout_popup_rows(&st);
                st.widgets.layout_area.queue_draw();
            });

            col.append(&btn);
        }

        // layoutColumn.implicitWidth/Height + popupPadding * 2 — i.e. the
        // BarPopup inner column is (max row width) × (n*36 + (n-1)*4).
        let content_h = if len == 0 {
            36
        } else {
            len as i32 * 36 + (len as i32 - 1) * 4
        };
        state
            .layout
            .layout_popup
            .set_content_size(max_row_w.max(1), content_h);
    }
}
