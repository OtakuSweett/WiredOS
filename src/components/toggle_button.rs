use super::*;

#[derive(Clone, Debug, PartialEq)]
pub struct ToggleButtonConfig {
    pub button_icon: String,
    pub tooltip_text: String,
    pub icon_tint: bool,
    pub icon_full_tint: bool,
    pub icon_size: i32,
    pub enable_shadow: bool,
    pub radius: f64,
    pub vertical: bool,
    pub start_radius: Option<f64>,
    pub end_radius: Option<f64>,
}

impl Default for ToggleButtonConfig {
    fn default() -> Self {
        Self {
            button_icon: String::new(),
            tooltip_text: String::new(),
            icon_tint: false,
            icon_full_tint: false,
            icon_size: 18,
            enable_shadow: true,
            radius: 0.0,
            vertical: false,
            start_radius: None,
            end_radius: None,
        }
    }
}

pub fn toggle_button_is_icon_path(button_icon: &str) -> bool {
    button_icon.chars().count() > 1
}

pub fn toggle_button_corner_radii(
    vertical: bool,
    start_radius: f64,
    end_radius: f64,
) -> (f64, f64, f64, f64) {
    let s = start_radius.max(0.0);
    let e = end_radius.max(0.0);
    if vertical { (s, s, e, e) } else { (s, e, e, s) }
}

pub fn toggle_button_overlay_opacity(pressed: bool, hovered: bool) -> f64 {
    if pressed {
        0.22
    } else if hovered {
        0.12
    } else {
        0.0
    }
}

#[allow(clippy::too_many_arguments)]
pub fn rounded_rect_corners(
    cr: &gtk4::cairo::Context,
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    tl: f64,
    tr: f64,
    br: f64,
    bl: f64,
) {
    let max_r = (w.min(h) * 0.5).max(0.0);
    let tl = tl.clamp(0.0, max_r);
    let tr = tr.clamp(0.0, max_r);
    let br = br.clamp(0.0, max_r);
    let bl = bl.clamp(0.0, max_r);
    cr.new_sub_path();
    cr.arc(x + w - tr, y + tr, tr, -FRAC_PI_2, 0.0);
    cr.arc(x + w - br, y + h - br, br, 0.0, FRAC_PI_2);
    cr.arc(x + bl, y + h - bl, bl, FRAC_PI_2, PI);
    cr.arc(x + tl, y + tl, tl, PI, PI + FRAC_PI_2);
    cr.close_path();
}

struct ToggleButtonInner {
    area: DrawingArea,
    image_widget: TintedImage,
    tooltip: StyledToolTip,
    config: RefCell<ToggleButtonConfig>,
    pressed: Cell<bool>,
    hovered: Cell<bool>,
    op_track: RefCell<AnimTrack>,
    ticking: Cell<bool>,
    on_toggle: RefCell<Option<Rc<dyn Fn()>>>,
}

impl ToggleButtonInner {
    fn sync_image(&self) {
        let cfg = self.config.borrow();
        let is_path = toggle_button_is_icon_path(&cfg.button_icon);
        self.image_widget.image.set_visible(is_path);
        if is_path {
            let sz = cfg.icon_size.max(8);
            self.image_widget.image.set_size_request(sz, sz);
            self.image_widget.image.set_pixel_size(sz);
            self.image_widget
                .set_active(cfg.icon_tint || cfg.icon_full_tint);
            self.image_widget.set_full_tint(cfg.icon_full_tint);
            let path = cfg
                .button_icon
                .strip_prefix("file://")
                .unwrap_or(&cfg.button_icon);
            if let Ok(pb) = Pixbuf::from_file_at_scale(path, sz * 2, sz * 2, true) {
                self.image_widget.set_pixbuf(Some(&pb));
            } else {
                self.image_widget.set_pixbuf(None);
            }
        } else {
            self.image_widget.set_pixbuf(None);
        }
    }

    fn ensure_tick(self: &Rc<Self>) {
        if self.ticking.get() {
            return;
        }
        self.ticking.set(true);
        let weak = Rc::downgrade(self);
        glib::timeout_add_local(Duration::from_millis(16), move || {
            let Some(inner) = weak.upgrade() else {
                return glib::ControlFlow::Break;
            };
            let now = glib::monotonic_time();
            let active = inner.op_track.borrow_mut().advance(now);
            inner.area.queue_draw();
            if active {
                glib::ControlFlow::Continue
            } else {
                inner.ticking.set(false);
                glib::ControlFlow::Break
            }
        });
    }

    fn retarget_overlay(self: &Rc<Self>) {
        let target = toggle_button_overlay_opacity(self.pressed.get(), self.hovered.get());
        let dur = Motion::load().duration(0.5);
        let now = glib::monotonic_time();
        self.op_track.borrow_mut().set_target(target, dur, now);
        self.ensure_tick();
    }
}

#[derive(Clone)]
pub struct ToggleButton {
    pub widget: Overlay,
    inner: Rc<ToggleButtonInner>,
}

impl ToggleButton {
    pub fn new(config: ToggleButtonConfig, on_toggle: impl Fn() + 'static) -> Self {
        let overlay = Overlay::new();
        overlay.set_size_request(36, 36);
        overlay.set_hexpand(false);
        overlay.set_vexpand(false);
        overlay.set_halign(Align::Center);
        overlay.set_valign(Align::Center);
        overlay.set_cursor_from_name(Some("pointer"));

        let area = DrawingArea::new();
        area.set_size_request(36, 36);
        area.set_hexpand(false);
        area.set_vexpand(false);
        overlay.set_child(Some(&area));

        let image_widget = TintedImage::new(TintedConfig {
            active: config.icon_tint || config.icon_full_tint,
            full_tint: config.icon_full_tint,
        });
        image_widget.image.set_halign(Align::Center);
        image_widget.image.set_valign(Align::Center);
        overlay.add_overlay(&image_widget.image);

        let tooltip = StyledToolTip::new(
            &overlay,
            StyledToolTipConfig {
                tooltip_text: config.tooltip_text.clone(),
                delay_ms: 1000,
                ..StyledToolTipConfig::default()
            },
        );
        // and 1000 ms delay are wired but the tooltip is NEVER shown, so no
        // hover controller is attached here (kept for strict parity).

        let inner = Rc::new(ToggleButtonInner {
            area: area.clone(),
            image_widget,
            tooltip,
            config: RefCell::new(config),
            pressed: Cell::new(false),
            hovered: Cell::new(false),
            op_track: RefCell::new(AnimTrack::new(0.0, EasingCurve::Linear)),
            ticking: Cell::new(false),
            on_toggle: RefCell::new(Some(Rc::new(on_toggle))),
        });
        inner.sync_image();

        let draw_w = Rc::downgrade(&inner);
        area.set_draw_func(move |_, cr, w, h| {
            let Some(inner) = draw_w.upgrade() else {
                return;
            };
            let wf = f64::from(w);
            let hf = f64::from(h);
            if wf <= 1.0 || hf <= 1.0 {
                return;
            }
            let cfg = inner.config.borrow();
            let start_r = cfg.start_radius.unwrap_or(cfg.radius);
            let end_r = cfg.end_radius.unwrap_or(cfg.radius);
            let (tl, tr, br, bl) = toggle_button_corner_radii(cfg.vertical, start_r, end_r);
            let pal = ThemePalette::load();
            let bg_cfg = pal.styled_rect_config("bg");
            let show_bg = pal.sr_bar_bg().opacity > 0.0;
            if cfg.enable_shadow && show_bg {
                draw_bg_shadow(
                    cr,
                    0.0,
                    0.0,
                    wf,
                    hf,
                    start_r.max(end_r),
                    &theme_shadow_spec(),
                );
            }

            let _ = cr.save();
            rounded_rect_corners(cr, 0.0, 0.0, wf, hf, tl, tr, br, bl);
            cr.clip();

            fill_styled_rect_pattern(cr, wf, hf, &bg_cfg, bg_cfg.opacity);

            let hov_op = inner.op_track.borrow().current;
            if hov_op > 0.001 {
                let (ir, ig, ib) = parse_hex_rgb(&bg_cfg.item_color);
                cr.set_source_rgba(ir, ig, ib, hov_op);
                let _ = cr.paint();
            }
            let _ = cr.restore();

            if bg_cfg.border_width > 0.0 {
                let bw = bg_cfg.border_width;
                let inset = bw * 0.5;
                let iw = (wf - bw).max(0.0);
                let ih = (hf - bw).max(0.0);
                if iw > 0.0 && ih > 0.0 {
                    let _ = cr.save();
                    rounded_rect_corners(
                        cr,
                        inset,
                        inset,
                        iw,
                        ih,
                        (tl - inset).max(0.0),
                        (tr - inset).max(0.0),
                        (br - inset).max(0.0),
                        (bl - inset).max(0.0),
                    );
                    let (br_c, bg_c, bb_c) = parse_hex_rgb(&bg_cfg.border_color);
                    cr.set_source_rgba(br_c, bg_c, bb_c, 1.0);
                    cr.set_line_width(bw);
                    let _ = cr.stroke();
                    let _ = cr.restore();
                }
            }

            if !toggle_button_is_icon_path(&cfg.button_icon) && !cfg.button_icon.is_empty() {
                let fg_rgb = parse_hex_rgb(&if inner.pressed.get() {
                    pal.background.clone()
                } else {
                    bg_cfg.item_color.clone()
                });
                draw_phosphor_icon(
                    cr,
                    wf * 0.5,
                    hf * 0.5,
                    &cfg.button_icon,
                    // the text-glyph branch regardless of `iconSize` (which only
                    // sizes the image branch, :78-79).
                    18.0,
                    0.0,
                    1.0,
                    fg_rgb,
                );
            }
        });

        let motion = EventControllerMotion::new();
        let ent_w = Rc::downgrade(&inner);
        motion.connect_enter(move |_, _, _| {
            if let Some(inner) = ent_w.upgrade() {
                inner.hovered.set(true);
                inner.retarget_overlay();
            }
        });
        let lv_w = Rc::downgrade(&inner);
        motion.connect_leave(move |_| {
            if let Some(inner) = lv_w.upgrade() {
                inner.hovered.set(false);
                inner.pressed.set(false);
                inner.retarget_overlay();
            }
        });
        overlay.add_controller(motion);

        let click = GestureClick::new();
        let pr_w = Rc::downgrade(&inner);
        click.connect_pressed(move |_, _, _, _| {
            if let Some(inner) = pr_w.upgrade() {
                inner.pressed.set(true);
                inner.retarget_overlay();
            }
        });
        let rel_w = Rc::downgrade(&inner);
        click.connect_released(move |_, _, _, _| {
            let Some(inner) = rel_w.upgrade() else {
                return;
            };
            let was_pressed = inner.pressed.replace(false);
            inner.retarget_overlay();
            if was_pressed {
                let cb = inner.on_toggle.borrow().as_ref().cloned();
                if let Some(cb) = cb {
                    cb();
                }
            }
        });
        overlay.add_controller(click);

        Self {
            widget: overlay,
            inner,
        }
    }

    pub fn update_config(&self, config: ToggleButtonConfig) {
        let mut cfg = self.inner.config.borrow_mut();
        let tooltip_changed = cfg.tooltip_text != config.tooltip_text;
        let image_changed = cfg.button_icon != config.button_icon
            || cfg.icon_tint != config.icon_tint
            || cfg.icon_full_tint != config.icon_full_tint
            || cfg.icon_size != config.icon_size;
        let next_tooltip = config.tooltip_text.clone();
        *cfg = config;
        drop(cfg);
        if tooltip_changed {
            self.inner.tooltip.set_text(&next_tooltip, "");
        }
        if image_changed {
            self.inner.sync_image();
        }
        self.inner.area.queue_draw();
    }

    pub fn queue_draw(&self) {
        self.inner.sync_image();
        self.inner.area.queue_draw();
    }
}
