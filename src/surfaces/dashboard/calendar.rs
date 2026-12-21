//! Calendario del Dashboard 1:1 (`widgets/calendar/layout.js` +
//! comportamiento.
use super::*;
// ─── Calendar (`widgets/calendar/layout.js` 1:1) ──────────────────────────

/// `layout.js:11` `checkLeapYear`.
pub fn cal_is_leap_year(year: i32) -> bool {
    year % 400 == 0 || (year % 4 == 0 && year % 100 != 0)
}

/// `layout.js:17` `getMonthDays` (`month` is 1-12).
pub fn cal_month_days(month: u32, year: i32) -> u32 {
    let leap = cal_is_leap_year(year);
    if (month <= 7 && month % 2 == 1) || (month >= 8 && month.is_multiple_of(2)) {
        31
    } else if month == 2 {
        if leap { 29 } else { 28 }
    } else {
        30
    }
}

/// `layout.js:25` `getNextMonthDays`: days in the month AFTER `month`.
pub fn cal_next_month_days(month: u32, year: i32) -> u32 {
    let leap = cal_is_leap_year(year);
    if month == 1 {
        if leap { 29 } else { 28 }
    } else if month == 12 {
        31
    } else if (month <= 7 && month % 2 == 1) || (month >= 8 && month.is_multiple_of(2)) {
        30
    } else {
        31
    }
}

/// `layout.js:34` `getPrevMonthDays`: days in the month BEFORE `month`.
pub fn cal_prev_month_days(month: u32, year: i32) -> u32 {
    let leap = cal_is_leap_year(year);
    if month == 3 {
        if leap { 29 } else { 28 }
    } else if month == 1 {
        31
    } else if (month <= 7 && month % 2 == 1) || (month >= 8 && month.is_multiple_of(2)) {
        30
    } else {
        31
    }
}

/// `layout.js:43` `getDateInXMonthsTime`: first day of the month shifted by
/// `x` months from `base` (JS `Math.floor` month math, day always 1).
pub fn cal_date_in_x_months(x: i32, base: NaiveDate) -> NaiveDate {
    if x == 0 {
        return base;
    }
    let mut target_month = base.month() as i32 - 1 + x;
    let mut target_year = base.year();
    target_year += target_month.div_euclid(12);
    target_month = target_month.rem_euclid(12);
    NaiveDate::from_ymd_opt(target_year, target_month as u32 + 1, 1).unwrap_or(base)
}

/// One cell of the 6×7 grid (`layout.js:89-95`). `today`: 1 = today (only
/// when highlighted), 0 = other day of the viewed month, -1 = adjacent month.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct CalCell {
    pub day: u32,
    pub today: i32,
}

/// `layout.js:63` `getCalendarLayout`: 6×7 Monday-first grid plus
/// `currentWeekRow` (row holding today, -1 when `highlight` is false).
pub fn cal_layout(date: NaiveDate, highlight: bool) -> (Vec<[CalCell; 7]>, i32) {
    let weekday = date.weekday().num_days_from_monday() as i32;
    let day = date.day();
    let month = date.month();
    let year = date.year();
    let weekday_of_month_first = (weekday + 35 - (day as i32 - 1)) % 7;
    let days_in_month = cal_month_days(month, year);
    let days_in_next = cal_next_month_days(month, year);
    let days_in_prev = cal_prev_month_days(month, year);

    let mut month_diff = if weekday_of_month_first == 0 { 0 } else { -1 };
    let (mut to_fill, mut dim) = if weekday_of_month_first == 0 {
        (1u32, days_in_month)
    } else {
        (
            days_in_prev - (weekday_of_month_first as u32 - 1),
            days_in_prev,
        )
    };

    let mut calendar: Vec<[CalCell; 7]> = Vec::with_capacity(6);
    let mut current_week_row = -1i32;
    let mut row = [CalCell { day: 0, today: 0 }; 7];
    let mut i = 0i32;
    let mut j = 0i32;
    while i < 6 && j < 7 {
        let today = if to_fill == day && month_diff == 0 && highlight {
            1
        } else if month_diff == 0 {
            0
        } else {
            -1
        };
        if today == 1 {
            current_week_row = i;
        }
        row[j as usize] = CalCell {
            day: to_fill,
            today,
        };
        j += 1;
        if j == 7 {
            j = 0;
            calendar.push(row);
            i += 1;
            row = [CalCell { day: 0, today: 0 }; 7];
        }
        to_fill += 1;
        if to_fill > dim {
            month_diff += 1;
            if month_diff == 0 {
                dim = days_in_month;
            } else if month_diff == 1 {
                dim = days_in_next;
            }
            to_fill = 1;
        }
    }
    (calendar, current_week_row)
}

pub fn cal_day_abbrev_keys() -> [&'static str; 7] {
    [
        "calendar.day.mon",
        "calendar.day.tue",
        "calendar.day.wed",
        "calendar.day.thu",
        "calendar.day.fri",
        "calendar.day.sat",
        "calendar.day.sun",
    ]
}

pub fn cal_month_keys() -> [&'static str; 12] {
    [
        "calendar.month.january",
        "calendar.month.february",
        "calendar.month.march",
        "calendar.month.april",
        "calendar.month.may",
        "calendar.month.june",
        "calendar.month.july",
        "calendar.month.august",
        "calendar.month.september",
        "calendar.month.october",
        "calendar.month.november",
        "calendar.month.december",
    ]
}

/// Out-of-month days (`today == -1`) are dimmed via `over_surface_variant` at 0.40 alpha
/// so only the active month stands out in bright white (`over_surface` at 1.0).
pub fn calendar_day_text_style(
    today: i32,
    bold: bool,
    is_current_day_of_week: bool,
    pal: &ThemePalette,
) -> (String, f64) {
    if bold {
        if is_current_day_of_week {
            (pal.over_background.clone(), 1.0)
        } else {
            (pal.outline.clone(), 1.0)
        }
    } else if today == 0 {
        (pal.over_surface.clone(), 1.0)
    } else {
        (pal.over_surface_variant.clone(), 0.40)
    }
}

/// ("primary" variant when `today == 1`) and the l.38-47 color rules.
pub fn calendar_day_cell(
    day: &str,
    today: i32,
    bold: bool,
    is_current_day_of_week: bool,
) -> DrawingArea {
    let area = DrawingArea::new();
    area.set_content_width(28);
    area.set_content_height(28);
    area.set_hexpand(true);
    let day = day.to_string();
    area.set_draw_func(move |_, cr, w, h| {
        let pal = ThemePalette::load();
        let (wf, hf) = (f64::from(w), f64::from(h));
        let side = wf.min(hf);
        let x0 = (wf - side) / 2.0;
        let y0 = (hf - side) / 2.0;
        let (text_hex, text_alpha) = if today == 1 {
            let cfg = pal.styled_rect_config("primary");
            if crate::components::active_preset_is_expressive_m3() {
                let (pr, pg, pb) = parse_hex_rgb(&pal.primary);
                crate::components::clover_path(
                    cr,
                    x0 + side * 0.5,
                    y0 + side * 0.5,
                    side * 0.44,
                    8,
                    0.10,
                    0.0,
                );
                cr.set_source_rgba(pr, pg, pb, 1.0);
                let _ = cr.fill();
                (pal.over_primary.clone(), 1.0)
            } else {
                let radius = crate::theme::styling_radius(-2);
                let _ = cr.save();
                cr.translate(x0, y0);
                crate::components::draw_styled_rect(
                    cr, side, side, radius, &cfg, -1.0, true, false,
                );
                let _ = cr.restore();
                (cfg.item_color.clone(), 1.0)
            }
        } else {
            calendar_day_text_style(today, bold, is_current_day_of_week, &pal)
        };
        let (r, g, b) = parse_hex_rgb(&text_hex);
        let _ = cr.save();
        cr.translate(x0 + side / 2.0, y0 + side / 2.0);
        cr.set_source_rgba(r, g, b, text_alpha);
        cr.select_font_face(
            &crate::shell::config::WiredConfig::qml_theme_string("font", "Roboto Condensed"),
            gtk4::cairo::FontSlant::Normal,
            gtk4::cairo::FontWeight::Bold,
        );
        cr.set_font_size(
            (crate::shell::config::WiredConfig::qml_theme_integer("fontSize", 14) - 2).max(8)
                as f64,
        );
        if let Ok(ext) = cr.text_extents(&day) {
            cr.move_to(
                -(ext.x_bearing() + ext.width() / 2.0),
                -(ext.y_bearing() + ext.height() / 2.0),
            );
        }
        let _ = cr.show_text(&day);
        let _ = cr.restore();
    });
    area
}

/// primary variants (hover/press) and a phosphor caret glyph.
pub fn calendar_nav_button(glyph: &str) -> (crate::components::StyledRect, gtk4::GestureClick) {
    let rect = crate::components::StyledRect::new("internalbg");
    // User request: compact 1:1 circular nav buttons (32×32, radius 50%).
    rect.overlay.set_size_request(32, 32);
    rect.set_radius(16.0);
    let lbl = Label::new(Some(glyph));
    lbl.add_css_class("phosphor-icon");
    lbl.add_css_class("dash-cal-nav-item");
    rect.set_child(&lbl);

    let hover = Rc::new(Cell::new(false));
    let pressed = Rc::new(Cell::new(false));

    let h_in = Rc::clone(&hover);
    let p_in = Rc::clone(&pressed);
    let r_in = rect.clone();
    let h_out = Rc::clone(&hover);
    let p_out = Rc::clone(&pressed);
    let r_out = rect.clone();
    let motion = gtk4::EventControllerMotion::new();
    motion.connect_enter(move |_, _, _| {
        h_in.set(true);
        if !p_in.get() {
            r_in.set_variant("focus");
        }
    });
    motion.connect_leave(move |_| {
        h_out.set(false);
        if !p_out.get() {
            r_out.set_variant("internalbg");
        }
    });
    rect.overlay.add_controller(motion);

    let p_down = Rc::clone(&pressed);
    let r_down = rect.clone();
    let click = gtk4::GestureClick::new();
    click.connect_pressed(move |_, _, _, _| {
        p_down.set(true);
        r_down.set_variant("primary");
    });
    let p_up = Rc::clone(&pressed);
    let h_up = Rc::clone(&hover);
    let r_up = rect.clone();
    click.connect_released(move |_, _, _, _| {
        p_up.set(false);
        r_up.set_variant(if h_up.get() { "focus" } else { "internalbg" });
    });
    rect.overlay.add_controller(click.clone());
    (rect, click)
}
/// the row holding today (highlight), radius(-4), 7 day cells.
pub fn calendar_week_row(cells: [CalCell; 7], is_current_week: bool) -> gtk4::Overlay {
    let overlay = gtk4::Overlay::new();
    overlay.set_size_request(-1, 28);
    overlay.set_vexpand(true);
    if is_current_week {
        let bg = DrawingArea::new();
        bg.set_can_target(false);
        bg.set_draw_func(move |_, cr, w, h| {
            let pal = ThemePalette::load();
            let cfg = pal.styled_rect_config("pane");
            let radius = crate::theme::styling_radius(-4);
            crate::components::draw_styled_rect(
                cr,
                f64::from(w),
                f64::from(h),
                radius,
                &cfg,
                -1.0,
                true,
                false,
            );
        });
        overlay.set_child(Some(&bg));
    }
    let row = Box::new(Orientation::Horizontal, 0);
    row.set_hexpand(true);
    row.set_valign(gtk4::Align::Center);
    for cell in cells {
        let day_cell = calendar_day_cell(&cell.day.to_string(), cell.today, false, false);
        row.append(&day_cell);
    }
    overlay.add_overlay(&row);
    overlay
}
