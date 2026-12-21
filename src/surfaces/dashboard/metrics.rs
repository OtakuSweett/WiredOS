use super::*;

pub fn resource_fill_width(bar_w: f64, value: f64) -> f64 {
    (bar_w - 8.0) * value.clamp(0.0, 1.0)
}

pub fn metric_gpu_vendor_token(vendor: &str) -> &'static str {
    match vendor.to_lowercase().as_str() {
        "nvidia" => "green",
        "amd" => "red",
        "intel" => "blue",
        _ => "magenta",
    }
}

pub fn metric_disk_icon(disk_type: &str) -> &'static str {
    match disk_type {
        "ssd" => icons::SSD,
        "hdd" => icons::HDD,
        _ => icons::DISK,
    }
}

/// (height 16, radius(0), `surface` background, 2px `barColor` border) with
/// percentage text is `visible: false` and is intentionally omitted.
pub struct ResourceItem {
    pub row: Box,
    pub bar: DrawingArea,
    pub track: Rc<RefCell<AnimTrack>>,
    pub ticking: Rc<Cell<bool>>,
    pub timer: Rc<RefCell<Option<glib::SourceId>>>,
}

impl ResourceItem {
    pub fn new(icon_glyph: &str, bar_hex: String) -> Rc<Self> {
        let row = Box::new(Orientation::Horizontal, 8);
        row.set_size_request(-1, 24); // ResourceItem.qml:15 implicitHeight

        let icon = DrawingArea::new();
        icon.set_content_width(20); // Layout.preferredWidth: 20
        icon.set_content_height(24);
        let glyph = icon_glyph.to_string();
        icon.set_draw_func(move |_, cr, w, h| {
            let pal = ThemePalette::load();
            let rgb = parse_hex_rgb(&pal.over_background);
            crate::components::draw_phosphor_icon(
                cr,
                f64::from(w) / 2.0,
                f64::from(h) / 2.0,
                &glyph,
                18.0,
                0.0,
                1.0,
                rgb,
            );
        });
        row.append(&icon);

        let bar = DrawingArea::new();
        bar.set_content_height(16); // Layout.preferredHeight: 16
        bar.set_hexpand(true);
        bar.set_valign(gtk4::Align::Center);
        let bar_hex = Rc::new(RefCell::new(bar_hex));
        let track = Rc::new(RefCell::new(AnimTrack::new(0.0, EasingCurve::OutCubic)));
        {
            let bh = Rc::clone(&bar_hex);
            let tk = Rc::clone(&track);
            bar.set_draw_func(move |_, cr, w, h| {
                let (wf, hf) = (f64::from(w), f64::from(h));
                let radius = crate::theme::styling_radius(0);
                let pal = ThemePalette::load();
                let surface = parse_hex_rgb(&pal.surface);
                let accent = parse_hex_rgb(&bh.borrow());
                crate::components::rounded_rect_corners(
                    cr,
                    1.0,
                    1.0,
                    wf - 2.0,
                    hf - 2.0,
                    radius,
                    radius,
                    radius,
                    radius,
                );
                cr.set_source_rgb(surface.0, surface.1, surface.2);
                let _ = cr.fill_preserve();
                cr.set_source_rgb(accent.0, accent.1, accent.2);
                cr.set_line_width(2.0);
                let _ = cr.stroke();
                let fill_w = resource_fill_width(wf, tk.borrow().current);
                if fill_w > 0.5 {
                    crate::components::rounded_rect_corners(
                        cr,
                        4.0,
                        4.0,
                        fill_w,
                        hf - 8.0,
                        radius,
                        radius,
                        radius,
                        radius,
                    );
                    cr.set_source_rgb(accent.0, accent.1, accent.2);
                    let _ = cr.fill();
                }
            });
        }
        row.append(&bar);

        Rc::new(Self {
            row,
            bar,
            track,
            ticking: Rc::new(Cell::new(false)),
            timer: Rc::new(RefCell::new(None)),
        })
    }

    pub fn set_value(&self, value: f64) {
        let now = glib::monotonic_time();
        let needs_tick = self.track.borrow_mut().set_target(
            value.clamp(0.0, 1.0),
            Motion::load().duration_ms,
            now,
        );
        if !needs_tick {
            self.bar.queue_draw();
            return;
        }
        self.ensure_tick();
    }

    pub fn ensure_tick(&self) {
        if self.ticking.get() {
            return;
        }
        self.ticking.set(true);
        let track = Rc::clone(&self.track);
        let bar = self.bar.clone();
        let ticking = Rc::clone(&self.ticking);
        let timer = Rc::clone(&self.timer);
        let timer_inner = Rc::clone(&timer);
        let id = glib::timeout_add_local(Duration::from_millis(16), move || {
            let now = glib::monotonic_time();
            let running = track.borrow_mut().advance(now);
            bar.queue_draw();
            if running {
                glib::ControlFlow::Continue
            } else {
                ticking.set(false);
                *timer_inner.borrow_mut() = None;
                glib::ControlFlow::Break
            }
        });
        *timer.borrow_mut() = Some(id);
    }
}

/// One dynamic metrics row (GPU/disk): group box + resource item + detail
pub struct DynMetricRow {
    pub group: Box,
    pub item: Rc<ResourceItem>,
    pub detail: Label,
    pub pct: Label,
    pub temp_icon: Label,
    pub temp_lbl: Label,
}

/// Syncs a dynamic metrics row list (Repeater semantics): creates missing
/// rows via `make`, removes extras, then updates every row via `update`.
pub fn sync_metric_rows(
    rows: &mut Vec<DynMetricRow>,
    container: &Box,
    count: usize,
    make: &dyn Fn(usize) -> DynMetricRow,
    update: &dyn Fn(&mut DynMetricRow, usize),
) {
    while rows.len() > count {
        let row = rows.pop();
        if let Some(row) = row {
            container.remove(&row.group);
        }
    }
    while rows.len() < count {
        let row = make(rows.len());
        container.append(&row.group);
        rows.push(row);
    }
    for (i, row) in rows.iter_mut().enumerate() {
        update(row, i);
    }
}
