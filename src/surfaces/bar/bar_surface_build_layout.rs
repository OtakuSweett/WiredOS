//! BarSurface — constructores Layout Selector (sección 3) y Bar Pin
//! comportamiento. Input: `initial_pinned` (estado inicial del pin y del
//! revealer).

use super::*;

impl BarSurface {
    pub(super) fn build_layout(
        initial_pinned: bool,
    ) -> (
        Box,
        DrawingArea,
        LayoutBtnState,
        Button,
        DrawingArea,
        Rc<RefCell<PinAnim>>,
    ) {
        let layout_btn = Box::new(Orientation::Horizontal, 0);
        layout_btn.set_size_request(36, 36);
        layout_btn.set_valign(gtk4::Align::Center);
        layout_btn.set_halign(gtk4::Align::Center);
        layout_btn.set_cursor_from_name(Some("pointer"));
        layout_btn.set_tooltip_text(Some(&layout_selector_button_tooltip("dwindle")));
        let layout_area = DrawingArea::new();
        layout_area.set_size_request(36, 36);
        layout_area.set_can_target(false);
        layout_btn.append(&layout_area);

        // (default), contentWidth/Height: layoutColumn.implicitWidth/Height +
        // popupPadding * 2 }` — the faithful `BarPopup` component (srPopup
        // card, fade/scale OutCubic, mutually-exclusive "bar" group).
        let layout_popup = BarPopup::new(
            &layout_btn,
            BarPopupConfig {
                popup_padding: 8,
                ..Default::default()
            },
        );
        layout_popup.content_box().set_spacing(4);

        let layout_state = LayoutBtnState {
            compositor_layout: RefCell::new("dwindle".to_owned()),
            available_layouts: RefCell::new(vec![
                "dwindle".to_owned(),
                "master".to_owned(),
                "scrolling".to_owned(),
            ]),
            popup_open: Cell::new(false),
            hover_t: RefCell::new(AnimTrack::new(0.0, EasingCurve::Linear)),
            hover_tick_active: Cell::new(false),
            layout_popup,
        };

        let pin_btn = Button::new();
        pin_btn.add_css_class("qml-action-btn");
        pin_btn.set_size_request(36, 36);
        pin_btn.set_valign(gtk4::Align::Center);
        pin_btn.set_halign(gtk4::Align::Center);
        let pin_area = DrawingArea::new();
        pin_area.set_size_request(36, 36);
        pin_area.set_can_target(false);
        pin_btn.set_child(Some(&pin_area));
        let pin_anim = Rc::new(RefCell::new(PinAnim {
            progress: if initial_pinned { 1.0 } else { 0.0 },
            from: if initial_pinned { 1.0 } else { 0.0 },
            target: if initial_pinned { 1.0 } else { 0.0 },
            start_us: 0,
            active: false,
        }));

        (
            layout_btn,
            layout_area,
            layout_state,
            pin_btn,
            pin_area,
            pin_anim,
        )
    }
}
