use super::*;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DiagonalStripePatternConfig {
    pub stripe_color: String,
    pub background_color: String,
    pub stripe_width: i32,
    pub stripe_spacing: i32,
    pub animation_duration_ms: i32,
    pub animation_running: bool,
}

impl Default for DiagonalStripePatternConfig {
    fn default() -> Self {
        let pal = ThemePalette::load();
        Self {
            stripe_color: pal.resolve_color("criticalRed"),
            background_color: pal.shadow,
            stripe_width: 8,
            stripe_spacing: 20,
            animation_duration_ms: 1000,
            animation_running: true,
        }
    }
}

pub fn diagonal_stripe_count(width: f64, height: f64, stripe_width: i32) -> usize {
    let sw = f64::from(stripe_width.max(1));
    ((width.max(0.0) + height.max(0.0)) / sw).ceil() as usize
}

pub fn diagonal_stripe_x(index: usize, stripe_spacing: i32, anim_offset: f64) -> f64 {
    let sp = f64::from(stripe_spacing.max(1));
    (index as f64 * sp) - anim_offset.rem_euclid(sp) - sp
}

pub fn draw_diagonal_stripe_pattern(
    cr: &gtk4::cairo::Context,
    w: f64,
    h: f64,
    cfg: &DiagonalStripePatternConfig,
    anim_offset: f64,
) {
    if w <= 0.0 || h <= 0.0 {
        return;
    }
    let pal = ThemePalette::load();
    let (bg_r, bg_g, bg_b) = parse_hex_rgb(&pal.resolve_color(&cfg.background_color));
    let (st_r, st_g, st_b) = parse_hex_rgb(&pal.resolve_color(&cfg.stripe_color));
    let sw = f64::from(cfg.stripe_width.max(1));
    let sp = cfg.stripe_spacing.max(1);
    let count = diagonal_stripe_count(w, h, cfg.stripe_width);
    let stripe_h = h * 3.0;
    let rot_rad = (-45.0_f64).to_radians();

    let _ = cr.save();
    cr.rectangle(0.0, 0.0, w, h);
    cr.clip();

    cr.set_source_rgba(bg_r, bg_g, bg_b, 1.0);
    let _ = cr.paint();

    cr.set_source_rgba(st_r, st_g, st_b, 1.0);
    for idx in 0..count {
        let rx = diagonal_stripe_x(idx, sp, anim_offset);
        let _ = cr.save();
        cr.translate(rx + sw * 0.5, h * 0.5);
        cr.rotate(rot_rad);
        cr.rectangle(-sw * 0.5, -stripe_h * 0.5, sw, stripe_h);
        let _ = cr.fill();
        let _ = cr.restore();
    }

    for (margin, rgb) in [
        (4.0, (bg_r, bg_g, bg_b)),
        (6.0, (st_r, st_g, st_b)),
        (8.0, (bg_r, bg_g, bg_b)),
    ] {
        let band_h = h - margin * 2.0;
        if band_h > 0.0 {
            cr.set_source_rgba(rgb.0, rgb.1, rgb.2, 1.0);
            cr.rectangle(0.0, margin, w, band_h);
            let _ = cr.fill();
        }
    }

    let _ = cr.restore();
}

#[derive(Clone)]
pub struct DiagonalStripePattern {
    pub area: DrawingArea,
    config: Rc<RefCell<DiagonalStripePatternConfig>>,
    offset: Rc<Cell<f64>>,
    last_tick_us: Rc<Cell<Option<i64>>>,
    ticking: Rc<Cell<bool>>,
}

impl DiagonalStripePattern {
    pub fn new(config: DiagonalStripePatternConfig) -> Self {
        let area = DrawingArea::new();
        let cfg = Rc::new(RefCell::new(config));
        let offset = Rc::new(Cell::new(0.0_f64));
        let last_tick_us = Rc::new(Cell::new(None));
        let ticking = Rc::new(Cell::new(false));

        let cfg_draw = Rc::clone(&cfg);
        let off_draw = Rc::clone(&offset);
        area.set_draw_func(move |_, cr, w, h| {
            draw_diagonal_stripe_pattern(
                cr,
                f64::from(w),
                f64::from(h),
                &cfg_draw.borrow(),
                off_draw.get(),
            );
        });

        let obj = Self {
            area,
            config: cfg,
            offset,
            last_tick_us,
            ticking,
        };
        obj.ensure_tick();
        obj
    }

    fn ensure_tick(&self) {
        if self.ticking.get() || !self.config.borrow().animation_running {
            return;
        }
        self.ticking.set(true);
        // Strong state refs: the pattern widget is often a builder local whose
        // struct dies immediately after `new()`; weak refs here left the draw
        // func and the tick resolving to nothing (no stripes at all). The
        // closures outlive only as long as the DrawingArea / the glib source,
        // and the area itself stays weak so there is no cycle.
        let cfg_s = Rc::clone(&self.config);
        let off_s = Rc::clone(&self.offset);
        let last_s = Rc::clone(&self.last_tick_us);
        let tick_s = Rc::clone(&self.ticking);
        let area_w = self.area.downgrade();
        glib::timeout_add_local(Duration::from_millis(16), move || {
            let Some(area) = area_w.upgrade() else {
                return glib::ControlFlow::Break;
            };
            if !cfg_s.borrow().animation_running {
                last_s.set(None);
                tick_s.set(false);
                return glib::ControlFlow::Break;
            }
            let now_us = glib::monotonic_time();
            let dt_ms = last_s.replace(Some(now_us)).map_or(16.0, |prev| {
                ((now_us - prev) as f64 / 1000.0).clamp(1.0, 100.0)
            });
            let active = area.is_mapped() && area.is_visible() && area.opacity() > 0.0;
            if active {
                let c = cfg_s.borrow();
                let sp = f64::from(c.stripe_spacing.max(1));
                let dur = f64::from(c.animation_duration_ms.max(1));
                let next = (off_s.get() + (dt_ms / dur) * sp).rem_euclid(sp);
                off_s.set(next);
                area.queue_draw();
            }
            glib::ControlFlow::Continue
        });
    }
}
