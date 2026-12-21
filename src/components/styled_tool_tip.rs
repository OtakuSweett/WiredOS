use super::*;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StyledToolTipConfig {
    pub tooltip_text: String,
    pub description: String,
    pub show: bool,
    pub delay_ms: u32,
    pub timeout_ms: i32,
}

impl Default for StyledToolTipConfig {
    fn default() -> Self {
        Self {
            tooltip_text: String::new(),
            description: String::new(),
            show: false,
            delay_ms: 1000,
            timeout_ms: -1,
        }
    }
}

pub fn styled_tooltip_should_show(show: bool, tooltip_text: &str) -> bool {
    show && !tooltip_text.is_empty()
}

struct StyledToolTipInner {
    popover: gtk4::Popover,
    title_label: Label,
    desc_label: Label,
    config: RefCell<StyledToolTipConfig>,
    hover_gen: Cell<u64>,
}

impl StyledToolTipInner {
    fn sync(&self) {
        let cfg = self.config.borrow();
        self.title_label.set_text(&cfg.tooltip_text);
        self.desc_label.set_text(&cfg.description);
        self.desc_label.set_visible(!cfg.description.is_empty());
        if !styled_tooltip_should_show(cfg.show, &cfg.tooltip_text) {
            self.popover.popdown();
        }
    }
}

#[derive(Clone)]
pub struct StyledToolTip {
    inner: Rc<StyledToolTipInner>,
}

impl StyledToolTip {
    pub fn new(anchor: &impl IsA<gtk4::Widget>, config: StyledToolTipConfig) -> Self {
        let popover = gtk4::Popover::new();
        popover.set_parent(anchor);
        // When the anchor is a plain widget (e.g. a DrawingArea swatch) GTK
        // never releases a parented popover; detach it while the anchor is
        // destroyed so the tooltip does not leak.
        let popover_weak = popover.downgrade();
        anchor.connect_destroy(move |_| {
            if let Some(p) = popover_weak.upgrade() {
                p.unparent();
            }
        });
        popover.set_has_arrow(false);
        popover.set_autohide(false);
        popover.add_css_class("styled-tooltip");

        let col = Box::new(Orientation::Vertical, 0);
        let title_label = Label::new(None);
        title_label.add_css_class("styled-tooltip-title");
        title_label.set_halign(Align::Start);
        let desc_label = Label::new(None);
        desc_label.add_css_class("styled-tooltip-desc");
        desc_label.set_halign(Align::Start);
        col.append(&title_label);
        col.append(&desc_label);
        popover.set_child(Some(&col));

        let inner = Rc::new(StyledToolTipInner {
            popover: popover.clone(),
            title_label,
            desc_label,
            config: RefCell::new(config),
            hover_gen: Cell::new(0),
        });
        inner.sync();

        let unmap_w = Rc::downgrade(&inner);
        anchor.connect_unmap(move |_| {
            if let Some(inner) = unmap_w.upgrade() {
                inner.hover_gen.set(inner.hover_gen.get().wrapping_add(1));
                inner.popover.popdown();
            }
        });

        Self { inner }
    }

    pub fn set_text(&self, text: &str, description: &str) {
        {
            let mut cfg = self.inner.config.borrow_mut();
            cfg.tooltip_text = text.to_owned();
            cfg.description = description.to_owned();
        }
        self.inner.sync();
    }

    pub fn set_show(&self, show: bool) {
        let (should, delay) = {
            let mut cfg = self.inner.config.borrow_mut();
            cfg.show = show;
            (
                styled_tooltip_should_show(cfg.show, &cfg.tooltip_text),
                cfg.delay_ms,
            )
        };
        let r#gen = self.inner.hover_gen.get().wrapping_add(1);
        self.inner.hover_gen.set(r#gen);
        if !should {
            self.inner.popover.popdown();
            return;
        }
        if delay == 0 {
            if self.inner.popover.parent().is_some_and(|p| p.is_mapped()) {
                self.inner.popover.popup();
            }
        } else {
            let weak = Rc::downgrade(&self.inner);
            glib::timeout_add_local_once(Duration::from_millis(u64::from(delay)), move || {
                let Some(inner) = weak.upgrade() else {
                    return;
                };
                let cfg = inner.config.borrow();
                if inner.hover_gen.get() == r#gen
                    && styled_tooltip_should_show(cfg.show, &cfg.tooltip_text)
                    && inner.popover.parent().is_some_and(|p| p.is_mapped())
                {
                    inner.popover.popup();
                }
            });
        }
    }

    pub fn attach_hover(&self, target: &impl IsA<gtk4::Widget>) {
        let motion = EventControllerMotion::new();
        let enter_tip = self.clone();
        let enter_w = Rc::downgrade(&enter_tip.inner);
        motion.connect_enter(move |_, _, _| {
            if let Some(inner) = enter_w.upgrade() {
                let wrapper = Self { inner };
                wrapper.set_show(true);
            }
        });
        let leave_w = Rc::downgrade(&self.inner);
        motion.connect_leave(move |_| {
            if let Some(inner) = leave_w.upgrade() {
                let wrapper = Self { inner };
                wrapper.set_show(false);
            }
        });
        target.add_controller(motion);
    }
}
