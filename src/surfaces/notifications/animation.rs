//! salida con overshoot y margen izquierdo.

use super::*;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NotificationAnimationConfig {
    pub parent_width: f64,
    pub dismiss_overshoot: f64,
    pub is_discard_all: bool,
    pub initial_left_margin: f64,
}

impl Default for NotificationAnimationConfig {
    fn default() -> Self {
        Self {
            parent_width: 0.0,
            dismiss_overshoot: 20.0,
            is_discard_all: false,
            initial_left_margin: 0.0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NotificationAnimationSample {
    pub left_margin: f64,
    pub scale: f64,
    pub opacity: f64,
}

pub fn notification_animation_target_left_margin(parent_width: f64, dismiss_overshoot: f64) -> f64 {
    parent_width / 8.0 + dismiss_overshoot
}

/// - `leftMargin`: `OutBack(overshoot: 1.1)` -> `parentWidth / 8 + dismissOvershoot`
/// - `scale`: `OutQuad` `1.0 -> 0.8`
/// - `opacity`: `OutQuad` `1.0 -> 0.0`
pub fn notification_animation_sample(
    cfg: NotificationAnimationConfig,
    progress: f64,
) -> NotificationAnimationSample {
    let t = progress.clamp(0.0, 1.0);
    let margin_eased = crate::shell::animation::Motion::ease_out_back(t, 1.1);
    let quad = crate::shell::animation::Motion::ease_out_quad(t);
    let target_margin =
        notification_animation_target_left_margin(cfg.parent_width, cfg.dismiss_overshoot);
    NotificationAnimationSample {
        left_margin: cfg.initial_left_margin
            + (target_margin - cfg.initial_left_margin) * margin_eased,
        scale: 1.0 - 0.2 * quad,
        opacity: 1.0 - quad,
    }
}

pub struct NotificationAnimation {
    target: gtk4::glib::WeakRef<gtk4::Widget>,
    config: Cell<NotificationAnimationConfig>,
    running: Cell<bool>,
}

impl NotificationAnimation {
    pub fn new(target: &gtk4::Widget, config: NotificationAnimationConfig) -> Rc<Self> {
        let weak = gtk4::glib::WeakRef::new();
        weak.set(Some(target));
        Rc::new(Self {
            target: weak,
            config: Cell::new(config),
            running: Cell::new(false),
        })
    }

    /// Starts `destroyAnimation` (`Config.animDuration`, compositor-synced `add_tick_callback`,
    /// 0 Hz at rest) and fires `on_finished` once.
    pub fn start_destroy<F: FnOnce() + 'static>(self: &Rc<Self>, on_finished: F) {
        if self.running.replace(true) {
            return;
        }
        let cfg = self.config.get();
        let duration_ms = crate::shell::animation::Motion::load().duration(1.0);
        let Some(widget) = self.target.upgrade() else {
            self.running.set(false);
            on_finished();
            return;
        };
        if duration_ms == 0 || !widget.is_mapped() {
            let end = notification_animation_sample(cfg, 1.0);
            widget.set_margin_start(end.left_margin.round() as i32);
            widget.set_opacity(end.opacity);
            widget.add_css_class("notif-destroying");
            self.running.set(false);
            on_finished();
            return;
        }

        widget.add_css_class("notif-destroying");
        let start_us = gtk4::glib::monotonic_time();
        let duration_us = f64::from(duration_ms) * 1000.0;
        let anim = Rc::clone(self);
        let finish_slot = RefCell::new(Some(on_finished));

        widget.add_tick_callback(move |w, _| {
            let elapsed_us = (gtk4::glib::monotonic_time() - start_us).max(0) as f64;
            let progress = (elapsed_us / duration_us).clamp(0.0, 1.0);
            let sample = notification_animation_sample(anim.config.get(), progress);

            w.set_margin_start(sample.left_margin.round() as i32);
            w.set_opacity(sample.opacity.clamp(0.0, 1.0));

            if progress >= 1.0 {
                anim.running.set(false);
                if let Some(cb) = finish_slot.borrow_mut().take() {
                    cb();
                }
                gtk4::glib::ControlFlow::Break
            } else {
                gtk4::glib::ControlFlow::Continue
            }
        });
    }
}
