use super::*;

#[derive(Clone, Debug, PartialEq)]
pub struct OptionsMenuConfig {
    pub menu_width: i32,
    pub item_height: i32,
    pub background_color: String,
    pub border_color: String,
    pub border_width: i32,
    pub menu_radius: i32,
    pub default_highlight_color: String,
    pub default_text_color: String,
    pub normal_text_color: String,
}

impl Default for OptionsMenuConfig {
    fn default() -> Self {
        let pal = ThemePalette::load();
        let roundness = crate::shell::config::WiredConfig::qml_theme_integer("roundness", 16);
        Self {
            menu_width: 140,
            item_height: 36,
            background_color: pal.background.clone(),
            border_color: pal.surface_bright.clone(),
            border_width: 2,
            menu_radius: roundness,
            default_highlight_color: pal.sr_item("overprimary"),
            default_text_color: pal.over_primary.clone(),
            normal_text_color: pal.over_background.clone(),
        }
    }
}

pub fn options_menu_item_radius(menu_radius: i32) -> i32 {
    if menu_radius > 6 { menu_radius - 6 } else { 0 }
}

pub fn options_menu_has_icons(items: &[ContextMenuItem]) -> bool {
    items.iter().any(|it| !it.icon.is_empty())
}

/// `max(measure(text) + (hasIcons ? 24 : 0) + 40)` clamped `[120, 300]`, or `120` when empty.
pub fn options_menu_auto_width(
    items: &[ContextMenuItem],
    measure_text: impl Fn(&str) -> f64,
) -> i32 {
    if items.is_empty() {
        return 120;
    }
    let has_icons = options_menu_has_icons(items);
    let icon_space = if has_icons { 24.0 } else { 0.0 };
    let mut max_w = 0.0_f64;
    for it in items {
        if it.is_separator {
            continue;
        }
        let total = measure_text(&it.text) + icon_space + 40.0;
        if total > max_w {
            max_w = total;
        }
    }
    (max_w.round() as i32).clamp(120, 300)
}

pub fn options_menu_highlight_y(
    items: &[ContextMenuItem],
    hovered_index: Option<usize>,
    item_height: i32,
) -> f64 {
    let Some(idx) = hovered_index else {
        return 8.0;
    };
    if idx >= items.len() {
        return 8.0;
    }
    let mut y = 8;
    for item in items.iter().take(idx) {
        if item.is_separator {
            y += 10;
        } else {
            y += item_height;
        }
    }
    f64::from(y)
}

/// overrides can be applied on hover (Pango markup, repo convention).
struct OptionsMenuRow {
    button: Button,
    label: Label,
    icon: Option<Label>,
    text: String,
    glyph: String,
}

fn xml_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(ch),
        }
    }
    out
}

struct OptionsMenuInner {
    overlay: Overlay,
    bg_area: DrawingArea,
    rows_box: Box,
    config: RefCell<OptionsMenuConfig>,
    items: RefCell<Vec<ContextMenuItem>>,
    row_buttons: RefCell<Vec<Option<OptionsMenuRow>>>,
    hovered_index: Cell<Option<usize>>,
    previous_hovered_index: Cell<Option<usize>>,
    y_track: RefCell<AnimTrack>,
    op_track: RefCell<AnimTrack>,
    color_t: RefCell<AnimTrack>,
    from_rgb: Cell<(f64, f64, f64)>,
    target_rgb: Cell<(f64, f64, f64)>,
    ticking: Cell<bool>,
}

impl OptionsMenuInner {
    fn current_highlight_rgb(&self, hovered: Option<usize>) -> (f64, f64, f64) {
        let pal = ThemePalette::load();
        let cfg = self.config.borrow();
        let items = self.items.borrow();
        if let Some(idx) = hovered
            && let Some(custom) = items.get(idx).and_then(|it| it.highlight_color.as_deref())
        {
            return parse_hex_rgb(&pal.resolve_color(custom));
        }
        parse_hex_rgb(&pal.resolve_color(&cfg.default_highlight_color))
    }

    fn interpolated_rgb(&self) -> (f64, f64, f64) {
        let t = self.color_t.borrow().current.clamp(0.0, 1.0);
        let a = self.from_rgb.get();
        let b = self.target_rgb.get();
        (
            a.0 + (b.0 - a.0) * t,
            a.1 + (b.1 - a.1) * t,
            a.2 + (b.2 - a.2) * t,
        )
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
            let a = inner.y_track.borrow_mut().advance(now);
            let b = inner.op_track.borrow_mut().advance(now);
            let c = inner.color_t.borrow_mut().advance(now);
            inner.bg_area.queue_draw();
            if a || b || c {
                glib::ControlFlow::Continue
            } else {
                inner.ticking.set(false);
                glib::ControlFlow::Break
            }
        });
    }

    fn set_hover(self: &Rc<Self>, next: Option<usize>) {
        let cur = self.hovered_index.get();
        if cur == next {
            return;
        }
        self.previous_hovered_index.set(cur);
        self.hovered_index.set(next);

        {
            let btns = self.row_buttons.borrow();
            if let Some(prev_idx) = cur
                && let Some(Some(btn)) = btns.get(prev_idx)
            {
                btn.button.remove_css_class("hovered");
            }
            if let Some(next_idx) = next
                && let Some(Some(btn)) = btns.get(next_idx)
            {
                btn.button.add_css_class("hovered");
            }
        }

        // `item.textColor` (falling back to `defaultTextColor`); the previous
        // row reverts to the plain CSS color.
        if let Some(prev_idx) = cur {
            self.clear_row_text_override(prev_idx);
        }
        if let Some(next_idx) = next {
            let color = self
                .items
                .borrow()
                .get(next_idx)
                .and_then(|it| it.text_color.clone());
            if let Some(color) = color {
                self.apply_row_text_override(next_idx, &color);
            }
        }

        let is_valid = next.is_some_and(|i| {
            self.items
                .borrow()
                .get(i)
                .is_some_and(|it| !it.is_separator)
        });
        let dur = Motion::load().duration(0.5);
        let now = glib::monotonic_time();
        let target_y = {
            let items = self.items.borrow();
            let ih = self.config.borrow().item_height;
            options_menu_highlight_y(&items, next, ih)
        };
        let y_dur = if cur.is_some() && next.is_some() {
            dur
        } else {
            0
        };
        self.y_track.borrow_mut().set_target(target_y, y_dur, now);
        self.op_track
            .borrow_mut()
            .set_target(if is_valid { 1.0 } else { 0.0 }, dur, now);

        let cur_rgb = self.interpolated_rgb();
        let next_rgb = self.current_highlight_rgb(next);
        self.from_rgb.set(cur_rgb);
        self.target_rgb.set(next_rgb);
        {
            let mut ct = self.color_t.borrow_mut();
            ct.current = 0.0;
            ct.from = 0.0;
            ct.set_target(1.0, dur, now);
        }
        self.ensure_tick();
    }

    fn rebuild(self: &Rc<Self>, before_trigger: Rc<dyn Fn()>) {
        while let Some(child) = self.rows_box.first_child() {
            self.rows_box.remove(&child);
        }
        self.row_buttons.borrow_mut().clear();

        let items = self.items.borrow().clone();
        let cfg = self.config.borrow().clone();
        let has_icons = options_menu_has_icons(&items);
        let w = cfg.menu_width.clamp(120, 300);
        self.overlay.set_size_request(w, -1);

        for (idx, item) in items.iter().enumerate() {
            if item.is_separator {
                let sep = Box::new(Orientation::Horizontal, 0);
                sep.add_css_class("options-menu-sep");
                self.rows_box.append(&sep);
                self.row_buttons.borrow_mut().push(None);
                continue;
            }
            let row = Button::new();
            row.add_css_class("options-menu-row");
            row.set_size_request((w - 16).max(80), cfg.item_height.max(20));
            row.set_sensitive(item.enabled);

            let hbox = Box::new(Orientation::Horizontal, if has_icons { 8 } else { 0 });
            hbox.set_valign(Align::Center);
            let mut icon_ref: Option<Label> = None;
            if has_icons {
                let icon_box = Box::new(Orientation::Horizontal, 0);
                icon_box.set_size_request(16, 16);
                icon_box.set_valign(Align::Center);
                if !item.icon.is_empty() {
                    if item.is_image_icon {
                        let img = if let Some(path) = item.icon.strip_prefix("file://") {
                            Image::from_file(path)
                        } else if item.icon.contains('/') {
                            Image::from_file(&item.icon)
                        } else {
                            Image::from_icon_name(&item.icon)
                        };
                        img.set_pixel_size(16);
                        icon_box.append(&img);
                    } else {
                        let icon_lbl = Label::new(Some(&item.icon));
                        icon_lbl.add_css_class("options-menu-icon");
                        icon_lbl.set_hexpand(true);
                        icon_box.append(&icon_lbl);
                        icon_ref = Some(icon_lbl);
                    }
                }
                hbox.append(&icon_box);
            }

            let text_lbl = Label::new(Some(&item.text));
            text_lbl.add_css_class("options-menu-label");
            text_lbl.set_halign(Align::Start);
            text_lbl.set_hexpand(true);
            text_lbl.set_ellipsize(gtk4::pango::EllipsizeMode::End);
            hbox.append(&text_lbl);
            row.set_child(Some(&hbox));

            let motion = EventControllerMotion::new();
            let enter_w = Rc::downgrade(self);
            motion.connect_enter(move |_, _, _| {
                if let Some(inner) = enter_w.upgrade() {
                    inner.set_hover(Some(idx));
                }
            });
            let leave_w = Rc::downgrade(self);
            motion.connect_leave(move |_| {
                if let Some(inner) = leave_w.upgrade()
                    && inner.hovered_index.get() == Some(idx)
                {
                    inner.set_hover(None);
                }
            });
            row.add_controller(motion);

            let before = Rc::clone(&before_trigger);
            let cb = item.on_triggered.clone();
            row.connect_clicked(move |_| {
                before();
                if let Some(cb) = cb.clone() {
                    glib::idle_add_local_once(move || cb());
                }
            });

            self.rows_box.append(&row);
            self.row_buttons.borrow_mut().push(Some(OptionsMenuRow {
                button: row.clone(),
                label: text_lbl.clone(),
                icon: icon_ref,
                text: item.text.clone(),
                glyph: item.icon.clone(),
            }));
        }
        self.bg_area.queue_draw();
    }

    fn clear_row_text_override(&self, idx: usize) {
        let rows = self.row_buttons.borrow();
        if let Some(Some(row)) = rows.get(idx) {
            row.label.set_text(&row.text);
            if let Some(ic) = &row.icon {
                ic.set_text(&row.glyph);
            }
        }
    }

    fn apply_row_text_override(&self, idx: usize, color: &str) {
        let pal = ThemePalette::load();
        let rgb = parse_hex_rgb(&pal.resolve_color(color));
        let hex = format!(
            "#{:02X}{:02X}{:02X}",
            (rgb.0.clamp(0.0, 1.0) * 255.0).round() as u8,
            (rgb.1.clamp(0.0, 1.0) * 255.0).round() as u8,
            (rgb.2.clamp(0.0, 1.0) * 255.0).round() as u8
        );
        let rows = self.row_buttons.borrow();
        let Some(Some(row)) = rows.get(idx) else {
            return;
        };
        row.label.set_markup(&format!(
            "<span foreground=\"{}\">{}</span>",
            hex,
            xml_escape(&row.text)
        ));
        if let Some(ic) = &row.icon {
            ic.set_markup(&format!(
                "<span foreground=\"{}\">{}</span>",
                hex,
                xml_escape(&row.glyph)
            ));
        }
    }
}

#[derive(Clone)]
pub struct OptionsMenu {
    pub overlay: Overlay,
    inner: Rc<OptionsMenuInner>,
}

impl OptionsMenu {
    pub fn new(config: OptionsMenuConfig) -> Self {
        let overlay = Overlay::new();
        overlay.add_css_class("options-menu-card");

        let bg_area = DrawingArea::new();
        bg_area.set_can_target(false);
        bg_area.set_hexpand(true);
        bg_area.set_vexpand(true);
        overlay.set_child(Some(&bg_area));

        let rows_box = Box::new(Orientation::Vertical, 0);
        overlay.add_overlay(&rows_box);

        let pal = ThemePalette::load();
        let init_rgb = parse_hex_rgb(&pal.resolve_color(&config.default_highlight_color));

        let inner = Rc::new(OptionsMenuInner {
            overlay: overlay.clone(),
            bg_area: bg_area.clone(),
            rows_box,
            config: RefCell::new(config),
            items: RefCell::new(Vec::new()),
            row_buttons: RefCell::new(Vec::new()),
            hovered_index: Cell::new(None),
            previous_hovered_index: Cell::new(None),
            y_track: RefCell::new(AnimTrack::new(8.0, EasingCurve::OutQuart)),
            op_track: RefCell::new(AnimTrack::new(0.0, EasingCurve::OutQuart)),
            color_t: RefCell::new(AnimTrack::new(1.0, EasingCurve::OutQuart)),
            from_rgb: Cell::new(init_rgb),
            target_rgb: Cell::new(init_rgb),
            ticking: Cell::new(false),
        });

        let draw_w = Rc::downgrade(&inner);
        bg_area.set_draw_func(move |_, cr, w, _h| {
            let Some(inner) = draw_w.upgrade() else {
                return;
            };
            let op = inner.op_track.borrow().current.clamp(0.0, 1.0);
            if op <= 0.001 {
                return;
            }
            let cfg = inner.config.borrow();
            let rgb = inner.interpolated_rgb();
            let rad = f64::from(options_menu_item_radius(cfg.menu_radius));
            let y = inner.y_track.borrow().current;
            let hw = (f64::from(w) - 16.0).max(1.0);
            let hh = f64::from(cfg.item_height.max(1));
            rounded_rect(cr, 8.0, y, hw, hh, rad);
            cr.set_source_rgba(rgb.0, rgb.1, rgb.2, op);
            let _ = cr.fill();
        });

        Self { overlay, inner }
    }

    pub fn set_dimensions(&self, menu_width: i32, item_height: i32) {
        let mut cfg = self.inner.config.borrow_mut();
        cfg.menu_width = menu_width;
        cfg.item_height = item_height;
    }

    pub fn set_items_with_before_trigger(
        &self,
        items: &[ContextMenuItem],
        before: impl Fn() + 'static,
    ) {
        *self.inner.items.borrow_mut() = items.to_vec();
        self.inner.set_hover(None);
        // through `updateMenuWidth()` (:21-42), overriding any explicit value
        let w = options_menu_auto_width(items, |s| (s.chars().count() as f64) * 8.5);
        self.inner.config.borrow_mut().menu_width = w;
        self.inner.rebuild(Rc::new(before));
    }

    pub fn reset_hover(&self) {
        self.inner.set_hover(None);
    }

    pub fn clear(&self) {
        self.inner.items.borrow_mut().clear();
        self.inner.set_hover(None);
        while let Some(child) = self.inner.rows_box.first_child() {
            self.inner.rows_box.remove(&child);
        }
        self.inner.row_buttons.borrow_mut().clear();
    }
}
