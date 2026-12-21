//! Non-interactive rounded screen corners overlay (`modules/corners/*`, `modules/frame/*` parity).
use gtk4::glib;
use gtk4::prelude::*;
use gtk4::{Application, ApplicationWindow, DrawingArea, gdk};
use gtk4_layer_shell::{Edge, KeyboardMode, Layer, LayerShell};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

pub struct CornersSurface {
    pub window: ApplicationWindow,
    side_windows: [ApplicationWindow; 3],
    pub connector: Option<String>,
    area: DrawingArea,
    side_areas: [DrawingArea; 3],
    options: Rc<Cell<FrameOptions>>,
    fullscreen: Rc<Cell<bool>>,
    restore_hover_edges: Rc<Cell<(bool, bool, bool)>>,
    edge_progress: Rc<Cell<[f64; 3]>>,
    edge_animation: Rc<RefCell<EdgeAnimation>>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FrameOptions {
    pub radius: f64,
    pub show_corners: bool,
    pub frame_enabled: bool,
    pub frame_thickness: f64,
    pub contain_bar: bool,
    pub bar_side: FrameSide,
    pub dock_side: FrameSide,
    pub notch_side: FrameSide,
    pub bar_size: f64,
}

impl FrameOptions {
    pub fn should_be_visible(&self) -> bool {
        (self.show_corners && self.radius > 0.0) || self.frame_enabled
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum FrameSide {
    Top,
    Bottom,
    Left,
    Right,
}

impl FrameSide {
    pub fn from_config(value: Option<&str>, default: Self) -> Self {
        match value {
            Some("top") => Self::Top,
            Some("bottom") => Self::Bottom,
            Some("left") => Self::Left,
            Some("right") => Self::Right,
            _ => default,
        }
    }
}

#[derive(Clone, Copy)]
struct EdgeAnimation {
    from: [f64; 3],
    to: [f64; 3],
    start_us: i64,
    generation: u64,
}

impl CornersSurface {
    pub fn new(app: &Application, monitor: Option<&gdk::Monitor>, options: FrameOptions) -> Self {
        let connector = monitor
            .and_then(|m| m.connector())
            .map(|c| c.to_string())
            .filter(|c| !c.is_empty());
        let make_strip = |anchors: &[Edge]| -> (ApplicationWindow, DrawingArea) {
            let win = ApplicationWindow::builder()
                .application(app)
                .title("WiredOS Corners")
                .build();
            win.init_layer_shell();
            win.set_monitor(monitor);
            win.set_layer(Layer::Top);
            win.set_namespace(Some("wiredos-frame"));
            win.set_keyboard_mode(KeyboardMode::None);
            win.set_exclusive_zone(-1);
            for &edge in anchors {
                win.set_anchor(edge, true);
            }
            win.connect_realize(|w| {
                if let Some(surface) = w.surface() {
                    let empty_region = gtk4::cairo::Region::create();
                    surface.set_input_region(Some(&empty_region));
                }
            });
            let da = DrawingArea::new();
            win.set_child(Some(&da));
            (win, da)
        };

        // Replace fullscreen 1920x1080 transparent-hole surface (16.2 MB Pss_Shmem!)
        // with 4 thin edge strips (saves ~15 MB PSS / ~30 MB RSS with identical pixels).
        let (window, area) = make_strip(&[Edge::Top, Edge::Left, Edge::Right]);
        let (bottom_win, bottom_area) = make_strip(&[Edge::Bottom, Edge::Left, Edge::Right]);
        let (left_win, left_area) = make_strip(&[Edge::Left, Edge::Top, Edge::Bottom]);
        let (right_win, right_area) = make_strip(&[Edge::Right, Edge::Top, Edge::Bottom]);

        let options = Rc::new(Cell::new(options));
        let fullscreen = Rc::new(Cell::new(false));
        let restore_hover_edges = Rc::new(Cell::new((false, false, false)));
        let edge_progress = Rc::new(Cell::new([0.0; 3]));
        let edge_animation = Rc::new(RefCell::new(EdgeAnimation {
            from: [0.0; 3],
            to: [0.0; 3],
            start_us: -1,
            generation: 0,
        }));

        let corner_pad = |opts: FrameOptions, is_fs: bool| -> f64 {
            if !is_fs && opts.show_corners && opts.radius > 0.0 {
                compute_screen_corner_size(opts.radius, opts.frame_enabled, opts.frame_thickness)
            } else {
                0.0
            }
        };
        let init_geom = compute_frame_geometry(options.get(), false, [0.0; 3]);
        let init_c = corner_pad(options.get(), false);
        area.set_size_request(-1, (init_geom.top + init_c).ceil().max(1.0) as i32);
        bottom_area.set_size_request(-1, (init_geom.bottom + init_c).ceil().max(1.0) as i32);
        left_area.set_size_request(init_geom.left.ceil().max(1.0) as i32, -1);
        right_area.set_size_request(init_geom.right.ceil().max(1.0) as i32, -1);

        let draw_strip = |da: &DrawingArea, strip_idx: u8| {
            let opt_w = Rc::downgrade(&options);
            let fs_w = Rc::downgrade(&fullscreen);
            let pr_w = Rc::downgrade(&edge_progress);
            da.set_draw_func(move |_, cr, w, h| {
                let (Some(opt_c), Some(fs_c), Some(pr_c)) =
                    (opt_w.upgrade(), fs_w.upgrade(), pr_w.upgrade())
                else {
                    return;
                };
                let opts = opt_c.get();
                let is_fs = fs_c.get();
                if is_fs && !opts.frame_enabled {
                    return;
                }
                let wf = w as f64;
                let hf = h as f64;
                let geom = compute_frame_geometry(opts, is_fs, pr_c.get());
                let palette = crate::theme::ThemePalette::load();
                let (r, g, b) = crate::theme::parse_hex_rgb(&palette.background);
                match strip_idx {
                    0 => {
                        // Top strip + top rounded corner cutouts
                        if opts.frame_enabled && geom.top > 0.0 {
                            cr.set_source_rgba(r, g, b, 1.0);
                            cr.rectangle(0.0, 0.0, wf, geom.top.min(hf));
                            let _ = cr.fill();
                        }
                        let cs = corner_pad(opts, is_fs).min(wf / 2.0).min(hf);
                        if cs > 0.0 {
                            let y0 = if opts.frame_enabled { geom.top } else { 0.0 };
                            cr.set_source_rgba(0.0, 0.0, 0.0, 1.0);
                            draw_corner_cutouts_top(cr, wf, y0, cs);
                        }
                    }
                    1 => {
                        // Bottom strip + bottom rounded corner cutouts
                        if opts.frame_enabled && geom.bottom > 0.0 {
                            cr.set_source_rgba(r, g, b, 1.0);
                            let y0 = (hf - geom.bottom).max(0.0);
                            cr.rectangle(0.0, y0, wf, geom.bottom.min(hf));
                            let _ = cr.fill();
                        }
                        let cs = corner_pad(opts, is_fs).min(wf / 2.0).min(hf);
                        if cs > 0.0 {
                            let y_bot = if opts.frame_enabled {
                                (hf - geom.bottom).max(0.0)
                            } else {
                                hf
                            };
                            cr.set_source_rgba(0.0, 0.0, 0.0, 1.0);
                            draw_corner_cutouts_bottom(cr, wf, y_bot, cs);
                        }
                    }
                    2 => {
                        // Left strip
                        if opts.frame_enabled && geom.left > 0.0 {
                            cr.set_source_rgba(r, g, b, 1.0);
                            cr.rectangle(0.0, 0.0, geom.left.min(wf), hf);
                            let _ = cr.fill();
                        }
                    }
                    _ => {
                        // Right strip
                        if opts.frame_enabled && geom.right > 0.0 {
                            cr.set_source_rgba(r, g, b, 1.0);
                            let x0 = (wf - geom.right).max(0.0);
                            cr.rectangle(x0, 0.0, geom.right.min(wf), hf);
                            let _ = cr.fill();
                        }
                    }
                }
            });
        };
        draw_strip(&area, 0);
        draw_strip(&bottom_area, 1);
        draw_strip(&left_area, 2);
        draw_strip(&right_area, 3);

        let vis = options.get().should_be_visible();
        bottom_win.set_visible(vis);
        left_win.set_visible(vis && options.get().frame_enabled);
        right_win.set_visible(vis && options.get().frame_enabled);

        Self {
            window,
            side_windows: [bottom_win, left_win, right_win],
            connector,
            area,
            side_areas: [bottom_area, left_area, right_area],
            options,
            fullscreen,
            restore_hover_edges,
            edge_progress,
            edge_animation,
        }
    }

    pub fn set_fullscreen(&self, fullscreen: bool) {
        if self.fullscreen.replace(fullscreen) != fullscreen {
            self.animate_edges();
        }
    }

    pub fn set_corners_enabled(&self, enabled: bool) {
        let mut options = self.options.get();
        options.show_corners = enabled;
        self.update_options(options);
    }

    pub fn update_options(&self, options: FrameOptions) {
        if self.options.replace(options) != options {
            let vis = options.should_be_visible();
            self.window.set_visible(vis);
            self.side_windows[0].set_visible(vis);
            self.side_windows[1].set_visible(vis && options.frame_enabled);
            self.side_windows[2].set_visible(vis && options.frame_enabled);
            self.area.queue_draw();
            for da in &self.side_areas {
                da.queue_draw();
            }
        }
    }

    pub fn set_restore_hover_edges(
        &self,
        bar_hovered: bool,
        dock_revealed: bool,
        notch_hovered_or_open: bool,
    ) {
        // `notchHoverActive` on the bar and notch sharing the same side —
        // hovering the notch on the bar's side reveals the bar
        let options = self.options.get();
        let notch_sync = options.bar_side == options.notch_side && notch_hovered_or_open;
        let value = (
            bar_hovered || notch_sync,
            dock_revealed,
            notch_hovered_or_open,
        );
        if self.restore_hover_edges.replace(value) != value {
            self.animate_edges();
        }
    }

    fn animate_edges(&self) {
        let fullscreen = self.fullscreen.get();
        let (bar, dock, notch) = self.restore_hover_edges.get();
        let target = if fullscreen {
            [bar as u8 as f64, dock as u8 as f64, notch as u8 as f64]
        } else {
            [0.0; 3]
        };
        let generation = {
            let mut animation = self.edge_animation.borrow_mut();
            if animation.to == target {
                return;
            }
            animation.generation = animation.generation.wrapping_add(1);
            animation.from = self.edge_progress.get();
            animation.to = target;
            animation.start_us = -1;
            animation.generation
        };
        let duration_us = crate::shell::animation::Motion::load().duration(0.5) as i64 * 1000;
        if duration_us == 0 {
            self.edge_progress.set(target);
            self.area.queue_draw();
            return;
        }
        let animation = Rc::downgrade(&self.edge_animation);
        let progress = Rc::downgrade(&self.edge_progress);
        self.area.add_tick_callback(move |area, clock| {
            let (Some(animation), Some(progress)) = (animation.upgrade(), progress.upgrade())
            else {
                return glib::ControlFlow::Break;
            };
            let now = clock.frame_time();
            let (from, to, start) = {
                let mut state = animation.borrow_mut();
                if state.generation != generation {
                    return glib::ControlFlow::Break;
                }
                if state.start_us < 0 {
                    state.start_us = now;
                }
                (state.from, state.to, state.start_us)
            };
            let t = ((now - start) as f64 / duration_us as f64).clamp(0.0, 1.0);
            let eased = ease_out_cubic(t);
            progress.set(std::array::from_fn(|index| {
                from[index] + (to[index] - from[index]) * eased
            }));
            area.queue_draw();
            if t >= 1.0 {
                glib::ControlFlow::Break
            } else {
                glib::ControlFlow::Continue
            }
        });
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct FrameGeometry {
    top: f64,
    bottom: f64,
    left: f64,
    right: f64,
    inner_radius: f64,
}

/// and `innerRadius`).
fn compute_frame_geometry(
    options: FrameOptions,
    fullscreen: bool,
    progress: [f64; 3],
) -> FrameGeometry {
    let base = options.frame_thickness.round().clamp(0.0, 40.0);
    let side_thickness = |side: FrameSide| -> f64 {
        let t = if fullscreen {
            let mut p = 0.0_f64;
            if options.bar_side == side {
                p = p.max(progress[0]);
            }
            if options.dock_side == side {
                p = p.max(progress[1]);
            }
            if options.notch_side == side {
                p = p.max(progress[2]);
            }
            base * p
        } else {
            base
        };
        let expansion = if options.frame_enabled && options.contain_bar && options.bar_side == side
        {
            let bar_prog = if fullscreen { progress[0] } else { 1.0 };
            ((options.bar_size + base) * bar_prog).round()
        } else {
            0.0
        };
        t.round() + expansion
    };

    let max_progress = progress[0]
        .max(progress[1])
        .max(progress[2])
        .clamp(0.0, 1.0);
    let inner_radius = if fullscreen {
        options.radius.max(0.0) * max_progress
    } else {
        options.radius.max(0.0)
    };

    FrameGeometry {
        top: side_thickness(FrameSide::Top),
        bottom: side_thickness(FrameSide::Bottom),
        left: side_thickness(FrameSide::Left),
        right: side_thickness(FrameSide::Right),
        inner_radius,
    }
}

pub fn compute_screen_corner_size(
    radius_p4: f64,
    frame_enabled: bool,
    frame_thickness: f64,
) -> f64 {
    let extra = if frame_enabled {
        frame_thickness.round().clamp(1.0, 40.0)
    } else {
        0.0
    };
    (radius_p4.max(0.0)) + extra
}

fn ease_out_cubic(progress: f64) -> f64 {
    crate::shell::animation::Motion::ease_out(progress)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CornerKind {
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
}

#[cfg_attr(not(test), allow(dead_code))]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RoundCornerConfig {
    pub corner: CornerKind,
    pub size: i32,
    pub color: String,
}

impl Default for RoundCornerConfig {
    fn default() -> Self {
        Self {
            corner: CornerKind::TopLeft,
            size: 25,
            color: "#000000".to_owned(),
        }
    }
}

impl RoundCornerConfig {
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn dimensions(&self) -> (i32, i32) {
        let s = self.size.max(0);
        (s, s)
    }

    #[cfg_attr(not(test), allow(dead_code))]
    pub fn resolve_rgb(&self, palette: &crate::theme::ThemePalette) -> (f64, f64, f64) {
        let hex = palette.resolve_color(&self.color);
        crate::theme::parse_hex_rgb(&hex)
    }
}

pub(crate) fn append_round_corner_subpath(
    cr: &gtk4::cairo::Context,
    corner: CornerKind,
    origin_x: f64,
    origin_y: f64,
    r: f64,
) {
    use std::f64::consts::{FRAC_PI_2, PI};
    if r <= 0.0 {
        return;
    }
    cr.new_sub_path();
    match corner {
        CornerKind::TopLeft => {
            cr.arc(origin_x + r, origin_y + r, r, PI, 1.5 * PI);
            cr.line_to(origin_x, origin_y);
        }
        CornerKind::TopRight => {
            cr.arc(origin_x, origin_y + r, r, 1.5 * PI, 2.0 * PI);
            cr.line_to(origin_x + r, origin_y);
        }
        CornerKind::BottomLeft => {
            cr.arc(origin_x + r, origin_y, r, FRAC_PI_2, PI);
            cr.line_to(origin_x, origin_y + r);
        }
        CornerKind::BottomRight => {
            cr.arc(origin_x, origin_y, r, 0.0, FRAC_PI_2);
            cr.line_to(origin_x + r, origin_y + r);
        }
    }
    cr.close_path();
}

#[cfg_attr(not(test), allow(dead_code))]
pub fn draw_round_corner(
    cr: &gtk4::cairo::Context,
    origin_x: f64,
    origin_y: f64,
    cfg: &RoundCornerConfig,
    palette: &crate::theme::ThemePalette,
) {
    let r = f64::from(cfg.size.max(0));
    if r <= 0.0 {
        return;
    }
    let _ = cr.save();
    cr.set_antialias(gtk4::cairo::Antialias::Best);
    let (red, green, blue) = cfg.resolve_rgb(palette);
    cr.set_source_rgba(red, green, blue, 1.0);
    append_round_corner_subpath(cr, cfg.corner, origin_x, origin_y, r);
    let _ = cr.fill();
    let _ = cr.restore();
}

#[cfg_attr(not(test), allow(dead_code))]
pub(crate) fn draw_corner_cutouts(cr: &gtk4::cairo::Context, w: f64, h: f64, r: f64) {
    if r <= 0.0 || w <= 0.0 || h <= 0.0 {
        return;
    }
    let _ = cr.save();
    cr.set_antialias(gtk4::cairo::Antialias::Best);
    append_round_corner_subpath(cr, CornerKind::TopLeft, 0.0, 0.0, r);
    append_round_corner_subpath(cr, CornerKind::TopRight, w - r, 0.0, r);
    append_round_corner_subpath(cr, CornerKind::BottomLeft, 0.0, h - r, r);
    append_round_corner_subpath(cr, CornerKind::BottomRight, w - r, h - r, r);
    let _ = cr.fill();
    let _ = cr.restore();
}

pub(crate) fn draw_corner_cutouts_top(cr: &gtk4::cairo::Context, w: f64, y0: f64, r: f64) {
    if r <= 0.0 || w <= 0.0 {
        return;
    }
    let _ = cr.save();
    cr.set_antialias(gtk4::cairo::Antialias::Best);
    append_round_corner_subpath(cr, CornerKind::TopLeft, 0.0, y0, r);
    append_round_corner_subpath(cr, CornerKind::TopRight, w - r, y0, r);
    let _ = cr.fill();
    let _ = cr.restore();
}

pub(crate) fn draw_corner_cutouts_bottom(cr: &gtk4::cairo::Context, w: f64, y_bot: f64, r: f64) {
    if r <= 0.0 || w <= 0.0 {
        return;
    }
    let _ = cr.save();
    cr.set_antialias(gtk4::cairo::Antialias::Best);
    append_round_corner_subpath(cr, CornerKind::BottomLeft, 0.0, y_bot - r, r);
    append_round_corner_subpath(cr, CornerKind::BottomRight, w - r, y_bot - r, r);
    let _ = cr.fill();
    let _ = cr.restore();
}

pub(crate) fn rounded_rect(cr: &gtk4::cairo::Context, x: f64, y: f64, w: f64, h: f64, r: f64) {
    let r = r.min(w.max(0.0) / 2.0).min(h.max(0.0) / 2.0);
    if w <= 0.0 || h <= 0.0 {
        return;
    }
    cr.new_sub_path();
    cr.arc(x + w - r, y + r, r, -std::f64::consts::FRAC_PI_2, 0.0);
    cr.arc(x + w - r, y + h - r, r, 0.0, std::f64::consts::FRAC_PI_2);
    cr.arc(
        x + r,
        y + h - r,
        r,
        std::f64::consts::FRAC_PI_2,
        std::f64::consts::PI,
    );
    cr.arc(
        x + r,
        y + r,
        r,
        std::f64::consts::PI,
        3.0 * std::f64::consts::FRAC_PI_2,
    );
    cr.close_path();
}

#[cfg(test)]
#[path = "../../../test/surfaces/overlays/corners/tests.rs"]
mod tests;
