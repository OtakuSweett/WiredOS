use crate::shared::hypr_ipc::HyprIpc;
use crate::shell::animation::Motion;
use crate::shell::icons;
use crate::theme::{ThemePalette, parse_hex_rgb};
use gtk4::gdk;
use gtk4::glib;
use gtk4::prelude::*;
use gtk4::{Box, DrawingArea, EventControllerMotion, Label, Orientation};
use gtk4_layer_shell::{Edge, Layer, LayerShell};
use std::cell::{Cell, RefCell};
use std::f64::consts::PI;
use std::rc::Rc;
use std::time::Duration;

pub const OSD_HIDE_TIMEOUT_MS: u64 = 1500;
const BAR_ANIM_DURATION_MS: f64 = 180.0;
const BAR_ANIM_DURATION_US: f64 = BAR_ANIM_DURATION_MS * 1000.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OsdIndicator {
    Volume,
    Mic,
    Brightness,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OsdRoute {
    Notch,
    FloatingFallback,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OsdAccentRole {
    Normal,
    Muted,
    Boost,
}

pub fn osd_label(indicator: OsdIndicator) -> &'static str {
    match indicator {
        OsdIndicator::Volume => "AUDIO",
        OsdIndicator::Mic => "MIC",
        OsdIndicator::Brightness => "BRIGHTNESS",
    }
}

pub fn osd_icon(indicator: OsdIndicator, pct: u8, muted: bool) -> &'static str {
    match indicator {
        OsdIndicator::Volume => {
            if muted {
                icons::SPEAKER_X
            } else if pct == 0 {
                icons::SPEAKER_NONE
            } else if pct < 33 {
                icons::SPEAKER_LOW
            } else {
                icons::SPEAKER_HIGH
            }
        }
        OsdIndicator::Mic => {
            if muted {
                icons::MIC_SLASH
            } else {
                icons::MIC
            }
        }
        OsdIndicator::Brightness => icons::SUN,
    }
}

pub fn osd_accent_role(indicator: OsdIndicator, pct: u8, muted: bool) -> OsdAccentRole {
    if muted {
        OsdAccentRole::Muted
    } else if matches!(indicator, OsdIndicator::Volume | OsdIndicator::Mic) && pct > 100 {
        OsdAccentRole::Boost
    } else {
        OsdAccentRole::Normal
    }
}

/// Pure route decision: integrate into the Notch when available, otherwise use
/// the floating M3 Expressive fallback pill.
#[allow(dead_code)]
pub fn resolve_osd_route(notch_available: bool) -> OsdRoute {
    if notch_available {
        OsdRoute::Notch
    } else {
        OsdRoute::FloatingFallback
    }
}

/// Effective high-contrast RGB colors for the OSD surface, respecting the
/// active preset's `StyledRect` / Material 3 palette tokens.
pub struct OsdColors {
    pub bg: (f64, f64, f64),
    pub border: (f64, f64, f64),
    pub fg: (f64, f64, f64),
    pub track: (f64, f64, f64),
    pub fill: (f64, f64, f64),
    pub thumb: (f64, f64, f64),
}

pub fn osd_effective_colors(
    palette: &ThemePalette,
    indicator: OsdIndicator,
    pct: u8,
    muted: bool,
) -> OsdColors {
    let bg_rgb = parse_hex_rgb(&palette.background);
    let is_oled = bg_rgb.0 <= 0.01 && bg_rgb.1 <= 0.01 && bg_rgb.2 <= 0.01;
    let bg = if is_oled {
        bg_rgb
    } else {
        parse_hex_rgb(&palette.surface_container_high)
    };
    let fg = parse_hex_rgb(&palette.over_surface);
    let role = osd_accent_role(indicator, pct, muted);
    let fill = match role {
        OsdAccentRole::Muted => parse_hex_rgb(&palette.outline),
        OsdAccentRole::Boost => parse_hex_rgb(&palette.error),
        OsdAccentRole::Normal => parse_hex_rgb(&palette.primary),
    };
    let border = match role {
        OsdAccentRole::Muted => parse_hex_rgb(&palette.outline_variant),
        OsdAccentRole::Boost => parse_hex_rgb(&palette.error),
        OsdAccentRole::Normal if is_oled => parse_hex_rgb(&palette.primary),
        OsdAccentRole::Normal => parse_hex_rgb(&palette.outline_variant),
    };
    let track = parse_hex_rgb(&palette.over_surface);
    let thumb = match role {
        OsdAccentRole::Muted => fg,
        OsdAccentRole::Boost => parse_hex_rgb(&palette.error),
        OsdAccentRole::Normal => fill,
    };
    OsdColors {
        bg,
        border,
        fg,
        track,
        fill,
        thumb,
    }
}

pub fn out_cubic(t: f64) -> f64 {
    let t = t.clamp(0.0, 1.0);
    let inv = 1.0 - t;
    1.0 - inv * inv * inv
}

/// Pure, unit-testable state machine for the Notch-integrated & fallback OSD.
/// Ensures smooth progress/morph interpolation and returns `false` (0 Hz) once
/// resting at either fully open-steady or fully closed.
#[derive(Clone, Debug)]
pub struct OsdStateMachine {
    pub active: bool,
    pub indicator: OsdIndicator,
    pub percentage: u8,
    pub muted: bool,
    pub route: OsdRoute,
    pub displayed_progress: f64,
    pub target_progress: f64,
    pub morph_progress: f64,
    pub morph_target: f64,
    pub hide_deadline_ms: u64,
    pub icon_pop: f64,
}

impl Default for OsdStateMachine {
    fn default() -> Self {
        Self {
            active: false,
            indicator: OsdIndicator::Volume,
            percentage: 0,
            muted: false,
            route: OsdRoute::Notch,
            displayed_progress: 0.0,
            target_progress: 0.0,
            morph_progress: 0.0,
            morph_target: 0.0,
            hide_deadline_ms: 0,
            icon_pop: 1.0,
        }
    }
}

impl OsdStateMachine {
    pub fn show(
        &mut self,
        indicator: OsdIndicator,
        percentage: u8,
        muted: bool,
        route: OsdRoute,
        now_ms: u64,
    ) {
        let clamped = percentage.min(100);
        let target = f64::from(clamped) / 100.0;
        let same_indicator = self.active && self.indicator == indicator;
        self.active = true;
        self.indicator = indicator;
        self.percentage = percentage;
        self.muted = muted;
        self.route = route;
        self.target_progress = target;
        if !same_indicator {
            self.displayed_progress = target;
        }
        self.morph_target = 1.0;
        self.hide_deadline_ms = now_ms.saturating_add(OSD_HIDE_TIMEOUT_MS);
        self.icon_pop = 1.18;
    }

    pub fn dismiss(&mut self) {
        self.active = false;
        self.morph_target = 0.0;
        self.hide_deadline_ms = 0;
        self.icon_pop = 1.0;
    }

    /// Checks whether the auto-hide deadline has passed. Returns `true` if the
    /// machine transitioned to closing morph.
    pub fn tick_hide(&mut self, now_ms: u64) -> bool {
        if self.active && self.hide_deadline_ms > 0 && now_ms >= self.hide_deadline_ms {
            self.dismiss();
            return true;
        }
        false
    }

    /// Advances interpolation by `dt_s` seconds (exponential ease-out approximating
    /// a ~180 ms critically damped spring). Returns `true` while still moving,
    /// `false` once completely at rest (**0 Hz**).
    pub fn step(&mut self, dt_s: f64) -> bool {
        let dt = dt_s.clamp(0.0, 0.05);
        let k = 1.0 - (-dt * 18.0).exp();
        let mut moving = false;

        let dp = self.target_progress - self.displayed_progress;
        if dp.abs() > 0.002 {
            self.displayed_progress += dp * k;
            moving = true;
        } else {
            self.displayed_progress = self.target_progress;
        }

        let dm = self.morph_target - self.morph_progress;
        if dm.abs() > 0.003 {
            self.morph_progress += dm * k;
            moving = true;
        } else {
            self.morph_progress = self.morph_target;
        }

        let di = 1.0 - self.icon_pop;
        if di.abs() > 0.004 {
            self.icon_pop += di * k;
            moving = true;
        } else {
            self.icon_pop = 1.0;
        }

        moving
    }

    pub fn is_visible(&self) -> bool {
        self.active || self.morph_progress > 0.003
    }

    #[allow(dead_code)]
    pub fn is_animating(&self) -> bool {
        (self.target_progress - self.displayed_progress).abs() > 0.002
            || (self.morph_target - self.morph_progress).abs() > 0.003
            || (1.0 - self.icon_pop).abs() > 0.004
    }

    pub fn accent_role(&self) -> OsdAccentRole {
        osd_accent_role(self.indicator, self.percentage, self.muted)
    }
}

/// Shared Material 3 Expressive progress bar renderer (thick rounded pill track,
/// active fill, crisp vertical/pill thumb indicator).
#[allow(clippy::too_many_arguments)]
pub fn draw_osd_bar(
    cr: &gtk4::cairo::Context,
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    progress: f64,
    colors: &OsdColors,
    alpha: f64,
) {
    if w <= 2.0 || h <= 1.0 || alpha <= 0.001 {
        return;
    }
    let track_h = h.max(4.0);
    let track_y = y + (h - track_h) * 0.5;
    let r = track_h * 0.5;
    let prog = progress.clamp(0.0, 1.0);

    // Background track
    rounded_rect_path(cr, x, track_y, w, track_h, r);
    cr.set_source_rgba(colors.track.0, colors.track.1, colors.track.2, 0.18 * alpha);
    let _ = cr.fill();

    // Active progress fill
    let fw = (w * prog).clamp(0.0, w);
    if fw > 1.0 {
        let fr = r.min(fw * 0.5);
        rounded_rect_path(cr, x, track_y, fw, track_h, fr);
        cr.set_source_rgba(colors.fill.0, colors.fill.1, colors.fill.2, alpha);
        let _ = cr.fill();
    }

    // M3 Expressive pill thumb indicator
    let thumb_w = 4.0;
    let thumb_h = (track_h + 6.0).max(12.0);
    let thumb_x = (x + fw - thumb_w * 0.5).clamp(x, (x + w - thumb_w).max(x));
    let thumb_y = y + (h - thumb_h) * 0.5;
    rounded_rect_path(cr, thumb_x, thumb_y, thumb_w, thumb_h, thumb_w * 0.5);
    cr.set_source_rgba(colors.thumb.0, colors.thumb.1, colors.thumb.2, alpha);
    let _ = cr.fill();
}

/// Renders the compact Notch-integrated OSD pill directly inside the Notch's
/// title pill slot with high contrast and active preset colors.
pub fn draw_notch_osd_pill(
    cr: &gtk4::cairo::Context,
    w: f64,
    h: f64,
    state: &OsdStateMachine,
    palette: &ThemePalette,
) {
    let alpha = state.morph_progress.clamp(0.0, 1.0);
    if alpha <= 0.005 || w <= 24.0 || h <= 16.0 {
        return;
    }
    let colors = osd_effective_colors(palette, state.indicator, state.percentage, state.muted);
    let cfg = palette.styled_rect_config("bg");
    let raw_radius = crate::theme::styling_radius(-2);
    let radius = if raw_radius <= 1.0 {
        0.0
    } else {
        raw_radius.min(h * 0.5)
    };
    let bg_rgb = parse_hex_rgb(&palette.background);
    let is_oled = bg_rgb.0 <= 0.01 && bg_rgb.1 <= 0.01 && bg_rgb.2 <= 0.01;

    // Pill container inherits the active preset's live StyledRect (OLED pure
    // black, M3 Expressive tonal, Frutiger glossy, Manga halftone, 0px corners).
    let _ = cr.save();
    rounded_rect_path(cr, 0.0, 0.0, w, h, radius);
    cr.clip();
    if is_oled {
        cr.set_source_rgba(colors.bg.0, colors.bg.1, colors.bg.2, alpha);
        let _ = cr.paint();
    } else {
        crate::components::draw_styled_rect(cr, w, h, radius, &cfg, alpha, false, false);
    }
    let _ = cr.restore();

    let border_alpha = if is_oled {
        match state.accent_role() {
            OsdAccentRole::Boost => 0.65 * alpha,
            OsdAccentRole::Muted => 0.30 * alpha,
            OsdAccentRole::Normal => 0.32 * alpha,
        }
    } else {
        0.48 * alpha
    };
    rounded_rect_path(cr, 0.5, 0.5, (w - 1.0).max(0.0), (h - 1.0).max(0.0), radius);
    cr.set_source_rgba(
        colors.border.0,
        colors.border.1,
        colors.border.2,
        border_alpha,
    );
    cr.set_line_width(1.0);
    let _ = cr.stroke();

    // Left expressive icon
    let icon_cx = 16.0;
    let icon_cy = h * 0.5;
    let icon_color = match state.accent_role() {
        OsdAccentRole::Muted => colors.fill,
        OsdAccentRole::Boost => colors.fill,
        OsdAccentRole::Normal => colors.fg,
    };
    let glyph = osd_icon(state.indicator, state.percentage, state.muted);
    crate::components::draw_phosphor_icon(
        cr,
        icon_cx,
        icon_cy,
        glyph,
        15.0 * state.icon_pop,
        0.0,
        alpha,
        icon_color,
    );

    // Right percentage text
    let pct_text = format!("{}%", state.percentage);
    let pct_w = if state.percentage >= 100 { 38.0 } else { 32.0 };
    let bar_x = 30.0;
    let bar_w = (w - bar_x - pct_w - 10.0).max(20.0);
    let bar_h = 6.0;
    draw_osd_bar(
        cr,
        bar_x,
        (h - bar_h) * 0.5,
        bar_w,
        bar_h,
        state.displayed_progress,
        &colors,
        alpha,
    );

    // Draw crisp percentage using Cairo
    cr.select_font_face(
        "sans-serif",
        gtk4::cairo::FontSlant::Normal,
        gtk4::cairo::FontWeight::Bold,
    );
    cr.set_font_size(11.0);
    let (tw, th, y_bearing) = cr
        .text_extents(&pct_text)
        .map(|ext| (ext.width(), ext.height(), ext.y_bearing()))
        .unwrap_or((pct_w, 10.0, -9.0));
    let tx = w - tw - 10.0;
    let ty = (h - th) * 0.5 - y_bearing;
    let text_color = if state.accent_role() == OsdAccentRole::Boost {
        colors.fill
    } else {
        colors.fg
    };
    cr.set_source_rgba(text_color.0, text_color.1, text_color.2, alpha);
    cr.move_to(tx, ty);
    let _ = cr.show_text(&pct_text);
}

#[derive(Clone, Copy)]
struct BarAnim {
    from: f64,
    current: f64,
    to: f64,
    t0: i64,
    indicator: OsdIndicator,
    percentage: u8,
    muted: bool,
}

pub struct OsdSurface {
    pub window: gtk4::ApplicationWindow,
    icon_label: Label,
    kind_label: Label,
    val_label: Label,
    bar: DrawingArea,
    bar_anim: Rc<RefCell<BarAnim>>,
    hide_timer: Rc<RefCell<Option<glib::SourceId>>>,
    hide_ticket: Rc<Cell<u64>>,
    tick_id: Rc<RefCell<Option<gtk4::TickCallbackId>>>,
}

impl OsdSurface {
    pub fn new(app: &gtk4::Application) -> Self {
        let window = gtk4::ApplicationWindow::new(app);
        window.init_layer_shell();
        window.set_layer(Layer::Overlay);
        window.set_namespace(Some("wiredos-osd"));
        window.set_keyboard_mode(gtk4_layer_shell::KeyboardMode::None);
        window.set_exclusive_zone(-1);
        window.set_anchor(Edge::Bottom, true);
        window.set_anchor(Edge::Left, true);
        window.set_anchor(Edge::Right, true);
        window.set_margin(Edge::Bottom, 96);

        let outer = Box::new(Orientation::Vertical, 0);
        outer.set_halign(gtk4::Align::Center);
        outer.set_valign(gtk4::Align::End);

        let card = Box::new(Orientation::Horizontal, 12);
        card.set_size_request(276, 52);
        card.add_css_class("osd-card");

        let icon_label = Label::new(Some(icons::SPEAKER_HIGH));
        icon_label.set_valign(gtk4::Align::Center);
        icon_label.add_css_class("osd-icon");
        card.append(&icon_label);

        let col = Box::new(Orientation::Vertical, 5);
        col.set_hexpand(true);
        col.set_valign(gtk4::Align::Center);

        let header = Box::new(Orientation::Horizontal, 0);
        header.set_hexpand(true);
        let kind_label = Label::new(Some("AUDIO"));
        kind_label.set_halign(gtk4::Align::Start);
        kind_label.set_valign(gtk4::Align::Center);
        kind_label.add_css_class("osd-title");
        let spacer = Box::new(Orientation::Horizontal, 0);
        spacer.set_hexpand(true);
        let val_label = Label::new(Some("50%"));
        val_label.set_halign(gtk4::Align::End);
        val_label.set_valign(gtk4::Align::Center);
        val_label.add_css_class("osd-percent");
        header.append(&kind_label);
        header.append(&spacer);
        header.append(&val_label);
        col.append(&header);

        let bar = DrawingArea::new();
        bar.set_hexpand(true);
        bar.set_size_request(-1, 14);

        let bar_anim = Rc::new(RefCell::new(BarAnim {
            from: 0.0,
            current: 0.0,
            to: 0.0,
            t0: -1,
            indicator: OsdIndicator::Volume,
            percentage: 0,
            muted: false,
        }));
        let anim_weak = Rc::downgrade(&bar_anim);
        bar.set_draw_func(move |_, cr, width, height| {
            let Some(anim) = anim_weak.upgrade() else {
                return;
            };
            let state = *anim.borrow();
            let palette = ThemePalette::load();
            let colors =
                osd_effective_colors(&palette, state.indicator, state.percentage, state.muted);
            let w = width as f64;
            let h = height as f64;
            let bar_h = 6.0;
            draw_osd_bar(
                cr,
                0.0,
                (h - bar_h) * 0.5,
                w,
                bar_h,
                state.current,
                &colors,
                1.0,
            );
        });
        col.append(&bar);
        card.append(&col);
        outer.append(&card);

        let hide_timer: Rc<RefCell<Option<glib::SourceId>>> = Rc::new(RefCell::new(None));
        let hide_ticket = Rc::new(Cell::new(0u64));
        let tick_id = Rc::new(RefCell::new(None));

        let motion = EventControllerMotion::new();
        let win_weak_hover = window.downgrade();
        let timer_weak_hover = Rc::downgrade(&hide_timer);
        let ticket_weak_hover = Rc::downgrade(&hide_ticket);
        motion.connect_enter(move |_, _, _| {
            if let Some(timer_cell) = timer_weak_hover.upgrade()
                && let Some(id) = timer_cell.borrow_mut().take()
            {
                crate::shell::animation::safe_remove_source(id);
            }
            if let Some(ticket) = ticket_weak_hover.upgrade() {
                ticket.set(ticket.get().wrapping_add(1));
            }
            if let Some(win) = win_weak_hover.upgrade() {
                // Hide via opacity + empty input region, never unmap: re-mapping
                // a layer-shell surface renders it with an invalid size.
                win.set_opacity(0.0);
                if let Some(surface) = win.surface() {
                    surface.set_input_region(Some(&gtk4::cairo::Region::create()));
                }
            }
        });
        outer.add_controller(motion);

        window.set_child(Some(&outer));
        window.set_visible(false);

        Self {
            window,
            icon_label,
            kind_label,
            val_label,
            bar,
            bar_anim,
            hide_timer,
            hide_ticket,
            tick_id,
        }
    }

    /// Keep the layer surface mapped and toggle visibility via opacity +
    /// input region: unmapping and re-mapping a layer shell renders it with
    /// an invalid size (gdkshm.c:204) and crashes the cairo renderer.
    fn set_demoted(&self, demoted: bool) {
        self.window.set_opacity(if demoted { 0.0 } else { 1.0 });
        if let Some(surface) = self.window.surface() {
            if demoted {
                surface.set_input_region(Some(&gtk4::cairo::Region::create()));
            } else {
                surface.set_input_region(None::<&gtk4::cairo::Region>);
            }
        }
    }

    pub fn hide(&self) {
        if let Some(prev) = self.hide_timer.borrow_mut().take() {
            crate::shell::animation::safe_remove_source(prev);
        }
        if let Some(prev_tick) = self.tick_id.borrow_mut().take() {
            prev_tick.remove();
        }
        self.hide_ticket.set(self.hide_ticket.get().wrapping_add(1));
        self.set_demoted(true);
    }

    pub fn show(&self, indicator: OsdIndicator, percentage: u8, muted: bool) {
        if crate::surfaces::effects::morph::is_module_active("dashboard") {
            return;
        }
        self.focus_active_monitor();

        let clamped = percentage.min(100);
        self.icon_label
            .set_text(osd_icon(indicator, percentage, muted));
        let role = osd_accent_role(indicator, percentage, muted);
        match role {
            OsdAccentRole::Muted => {
                self.icon_label.add_css_class("muted");
                self.icon_label.remove_css_class("boost");
                self.val_label.remove_css_class("boost");
            }
            OsdAccentRole::Boost => {
                self.icon_label.remove_css_class("muted");
                self.icon_label.add_css_class("boost");
                self.val_label.add_css_class("boost");
            }
            OsdAccentRole::Normal => {
                self.icon_label.remove_css_class("muted");
                self.icon_label.remove_css_class("boost");
                self.val_label.remove_css_class("boost");
            }
        }
        self.kind_label.set_text(osd_label(indicator));
        self.val_label.set_text(&format!("{percentage}%"));

        let target_fraction = f64::from(clamped) / 100.0;
        let animate = Motion::load().duration_ms > 0;
        {
            let mut anim = self.bar_anim.borrow_mut();
            anim.indicator = indicator;
            anim.percentage = percentage;
            anim.muted = muted;
            if animate {
                anim.from = anim.current;
                anim.to = target_fraction;
                anim.t0 = -1;
            } else {
                anim.from = target_fraction;
                anim.current = target_fraction;
                anim.to = target_fraction;
                anim.t0 = -1;
            }
        }
        self.bar.queue_draw();

        if animate {
            if let Some(prev_tick) = self.tick_id.borrow_mut().take() {
                prev_tick.remove();
            }
            let anim_weak = Rc::downgrade(&self.bar_anim);
            let tick_weak = Rc::downgrade(&self.tick_id);
            let id = self.bar.add_tick_callback(move |area, clock| {
                let Some(anim_rc) = anim_weak.upgrade() else {
                    return glib::ControlFlow::Break;
                };
                let frame_t = clock.frame_time();
                let mut anim = anim_rc.borrow_mut();
                if anim.t0 < 0 {
                    anim.t0 = frame_t;
                }
                let p = ((frame_t - anim.t0) as f64 / BAR_ANIM_DURATION_US).clamp(0.0, 1.0);
                let eased = out_cubic(p);
                anim.current = anim.from + (anim.to - anim.from) * eased;
                drop(anim);
                area.queue_draw();
                if p >= 1.0 {
                    if let Some(t_rc) = tick_weak.upgrade() {
                        *t_rc.borrow_mut() = None;
                    }
                    glib::ControlFlow::Break
                } else {
                    glib::ControlFlow::Continue
                }
            });
            *self.tick_id.borrow_mut() = Some(id);
        }

        // Map once on first show; afterwards the surface stays mapped and
        // `set_demoted` toggles visibility (never unmap/remap).
        if !self.window.is_visible() {
            self.window.set_visible(true);
        }
        self.set_demoted(false);

        if let Some(prev) = self.hide_timer.borrow_mut().take() {
            crate::shell::animation::safe_remove_source(prev);
        }
        let next_ticket = self.hide_ticket.get().wrapping_add(1);
        self.hide_ticket.set(next_ticket);

        let win_weak = self.window.downgrade();
        let ticket_weak = Rc::downgrade(&self.hide_ticket);
        let timer_weak = Rc::downgrade(&self.hide_timer);
        let src =
            glib::timeout_add_local_once(Duration::from_millis(OSD_HIDE_TIMEOUT_MS), move || {
                if let Some(t) = timer_weak.upgrade() {
                    *t.borrow_mut() = None;
                }
                let matches = ticket_weak
                    .upgrade()
                    .is_some_and(|c| c.get() == next_ticket);
                if matches && let Some(win) = win_weak.upgrade() {
                    win.set_visible(false);
                }
            });
        *self.hide_timer.borrow_mut() = Some(src);
    }

    fn focus_active_monitor(&self) {
        let Some(focused) = HyprIpc::new()
            .and_then(|ipc| ipc.focused_monitor().ok().flatten())
            .and_then(|m| {
                m.get("name")
                    .and_then(serde_json::Value::as_str)
                    .map(str::to_owned)
            })
        else {
            return;
        };
        let Some(display) = gdk::Display::default() else {
            return;
        };
        let mons = display.monitors();
        for i in 0..mons.n_items() {
            if let Some(mon) = mons.item(i).and_then(|o| o.downcast::<gdk::Monitor>().ok())
                && mon.connector().map(|c| c.to_string()).as_deref() == Some(focused.as_str())
            {
                self.window.set_monitor(Some(&mon));
                break;
            }
        }
    }
}

fn rounded_rect_path(cr: &gtk4::cairo::Context, x: f64, y: f64, w: f64, h: f64, r: f64) {
    let r = r.max(0.0).min(w / 2.0).min(h / 2.0);
    cr.new_sub_path();
    cr.arc(x + w - r, y + r, r, -PI / 2.0, 0.0);
    cr.arc(x + w - r, y + h - r, r, 0.0, PI / 2.0);
    cr.arc(x + r, y + h - r, r, PI / 2.0, PI);
    cr.arc(x + r, y + r, r, PI, 3.0 * PI / 2.0);
    cr.close_path();
}

#[cfg(test)]
#[path = "../../../test/surfaces/overlays/osd/tests.rs"]
mod tests;
