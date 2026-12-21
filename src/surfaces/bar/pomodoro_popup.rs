//! Pomodoro de la barra — construcción del popup del reloj

use super::pomodoro_controller::{PomodoroSwitch, PomodoroView};
use super::*;

impl PomodoroController {
    pub fn attach_to_bar(self: &Rc<Self>, bar: &BarSurface) {
        let slot = bar.clock_pomodoro_slot();
        while let Some(child) = slot.first_child() {
            slot.remove(&child);
        }

        let content = Box::new(Orientation::Vertical, 12);
        content.set_size_request(300, -1);
        content.set_margin_top(12);
        content.set_margin_bottom(12);
        content.set_margin_start(12);
        content.set_margin_end(12);

        // Top Row: Work/Rest toggle pill + Reset
        let top_row = Box::new(Orientation::Horizontal, 0);
        let mode_btn = Button::with_label(&i18n::t("pomodoro.work_session"));
        mode_btn.add_css_class("pomodoro-pill-btn");
        mode_btn.set_size_request(110, 28);
        mode_btn.set_cursor_from_name(Some("pointer"));
        let this_mode = Rc::downgrade(self);
        mode_btn.connect_clicked(move |_| {
            if let Some(this) = this_mode.upgrade() {
                this.toggle_session_mode();
            }
        });

        let spacer = Box::new(Orientation::Horizontal, 0);
        spacer.set_hexpand(true);

        let reset_btn = Button::with_label(icons::ARROW_COUNTER_CLOCKWISE);
        reset_btn.add_css_class("pomodoro-reset-btn");
        reset_btn.set_size_request(28, 28);
        reset_btn.set_cursor_from_name(Some("pointer"));
        let this_reset = Rc::downgrade(self);
        reset_btn.connect_clicked(move |_| {
            if let Some(this) = this_reset.upgrade() {
                this.reset_timer();
            }
        });

        top_row.append(&mode_btn);
        top_row.append(&spacer);
        top_row.append(&reset_btn);
        content.append(&top_row);

        // Stack-like view (`Item { height: 60 }`) for centered `TimerInput`s + bottom `180×4` progress bar
        let timer_wrap = Overlay::new();
        timer_wrap.set_size_request(-1, 60);
        timer_wrap.set_hexpand(true);

        let timer_inputs = Box::new(Orientation::Horizontal, 4);
        timer_inputs.set_halign(gtk4::Align::Center);
        timer_inputs.set_valign(gtk4::Align::Center);

        let syncing_inputs = Rc::new(Cell::new(false));
        let make_timer_input = |is_minutes: bool| -> gtk4::Entry {
            let entry = gtk4::Entry::new();
            entry.add_css_class("pomodoro-timer-input");
            entry.set_size_request(60, -1);
            entry.set_max_length(2);
            entry.set_width_chars(2);
            gtk4::prelude::EditableExt::set_alignment(&entry, 0.5);
            entry.set_has_frame(false);

            let sync_chg = Rc::clone(&syncing_inputs);
            let this_chg = Rc::downgrade(self);
            entry.connect_changed(move |e| {
                if sync_chg.get() {
                    return;
                }
                let raw = e.text().to_string();
                let digits: String = raw.chars().filter(char::is_ascii_digit).take(2).collect();
                if digits != raw {
                    sync_chg.set(true);
                    e.set_text(&digits);
                    sync_chg.set(false);
                }
                if let Ok(v) = digits.parse::<u32>()
                    && let Some(this) = this_chg.upgrade()
                {
                    this.on_input_edited(is_minutes, v);
                }
            });

            let this_act = Rc::downgrade(self);
            entry.connect_activate(move |_| {
                if let Some(this) = this_act.upgrade() {
                    this.resync_inputs(true);
                }
            });
            let focus_ctrl = gtk4::EventControllerFocus::new();
            let this_foc = Rc::downgrade(self);
            focus_ctrl.connect_leave(move |_| {
                if let Some(this) = this_foc.upgrade() {
                    this.resync_inputs(true);
                }
            });
            entry.add_controller(focus_ctrl);
            entry
        };

        let min_in = make_timer_input(true);
        let colon_lbl = Label::new(Some(":"));
        colon_lbl.add_css_class("pomodoro-colon");
        colon_lbl.set_valign(gtk4::Align::Center);
        let sec_in = make_timer_input(false);

        timer_inputs.append(&min_in);
        timer_inputs.append(&colon_lbl);
        timer_inputs.append(&sec_in);
        timer_wrap.set_child(Some(&timer_inputs));

        let progress_area = DrawingArea::new();
        progress_area.set_size_request(180, 4);
        progress_area.set_halign(gtk4::Align::Center);
        progress_area.set_valign(gtk4::Align::End);
        progress_area.set_can_target(false);
        let this_prog = Rc::downgrade(self);
        progress_area.set_draw_func(move |area, cr, w, h| {
            let Some(this) = this_prog.upgrade() else {
                return;
            };
            let active_bar = this.is_running.get()
                || this.alarm_active.get()
                || this.visual_progress.get() < 1.0;
            area.set_opacity(if active_bar { 1.0 } else { 0.3 });
            let p = ThemePalette::load();
            let (bg_r, bg_g, bg_b) = parse_hex_rgb(&p.surface);
            cr.set_source_rgba(bg_r, bg_g, bg_b, 1.0);
            rounded_rect(cr, 0.0, 0.0, w as f64, h as f64, 2.0);
            let _ = cr.fill();

            let fw = this.visual_progress.get() * (w as f64);
            if fw > 0.0 {
                let (fg_r, fg_g, fg_b) = parse_hex_rgb(&p.sr_item("overprimary"));
                cr.set_source_rgba(fg_r, fg_g, fg_b, 1.0);
                // track width when the time is adjusted upward) and Qt clamps
                // the radius to min(w, h) / 2.
                rounded_rect(cr, 0.0, 0.0, fw, h as f64, 2.0f64.min(fw / 2.0));
                let _ = cr.fill();
            }
        });
        timer_wrap.add_overlay(&progress_area);
        content.append(&timer_wrap);

        // Quick Adjust & Start Row (`spacing: 12`)
        let ctrl_row = Box::new(Orientation::Horizontal, 12);
        let minus_btn = Button::with_label(&i18n::t("pomodoro.minus_1m"));
        minus_btn.add_css_class("pomodoro-ctrl-btn");
        minus_btn.set_size_request(44, 40);
        minus_btn.set_cursor_from_name(Some("pointer"));
        let this_m1 = Rc::downgrade(self);
        minus_btn.connect_clicked(move |_| {
            if let Some(this) = this_m1.upgrade() {
                this.adjust_minutes(-1);
            }
        });

        let play_btn = Button::with_label(&i18n::t("pomodoro.start_work"));
        play_btn.add_css_class("pomodoro-play-btn");
        play_btn.set_hexpand(true);
        play_btn.set_size_request(-1, 40);
        play_btn.set_cursor_from_name(Some("pointer"));
        let this_play = Rc::downgrade(self);
        play_btn.connect_clicked(move |_| {
            if let Some(this) = this_play.upgrade() {
                this.toggle_timer();
            }
        });

        let plus_btn = Button::with_label(&i18n::t("pomodoro.plus_1m"));
        plus_btn.add_css_class("pomodoro-ctrl-btn");
        plus_btn.set_size_request(44, 40);
        plus_btn.set_cursor_from_name(Some("pointer"));
        let this_p1 = Rc::downgrade(self);
        plus_btn.connect_clicked(move |_| {
            if let Some(this) = this_p1.upgrade() {
                this.adjust_minutes(1);
            }
        });

        ctrl_row.append(&minus_btn);
        ctrl_row.append(&play_btn);
        ctrl_row.append(&plus_btn);
        content.append(&ctrl_row);

        // Settings Row (`spacing: 20`, centered): Auto + Sync Spotify
        let settings_row = Box::new(Orientation::Horizontal, 20);
        settings_row.set_halign(gtk4::Align::Center);

        let auto_box = Box::new(Orientation::Horizontal, 8);
        let auto_lbl = Label::new(Some(&i18n::t("common.auto")));
        auto_lbl.add_css_class("pomodoro-setting-label");
        let cfg_snap = self.config.borrow().clone();
        let this_auto = Rc::downgrade(self);
        let auto_sw = PomodoroSwitch::new(
            cfg_snap.auto_start,
            Rc::new(move || {
                if let Some(this) = this_auto.upgrade() {
                    this.toggle_auto_start();
                }
            }),
        );
        auto_box.append(&auto_lbl);
        auto_box.append(&auto_sw.area);

        let spotify_box = Box::new(Orientation::Horizontal, 8);
        let spotify_lbl = Label::new(Some(&i18n::t("pomodoro.sync_spotify")));
        spotify_lbl.add_css_class("pomodoro-setting-label");
        let this_spot = Rc::downgrade(self);
        let spotify_sw = PomodoroSwitch::new(
            cfg_snap.sync_spotify,
            Rc::new(move || {
                if let Some(this) = this_spot.upgrade() {
                    this.toggle_sync_spotify();
                }
            }),
        );
        spotify_box.append(&spotify_lbl);
        spotify_box.append(&spotify_sw.area);

        settings_row.append(&auto_box);
        settings_row.append(&spotify_box);
        content.append(&settings_row);

        slot.append(&content);

        self.views.borrow_mut().push(PomodoroView {
            mode_btn,
            min_in,
            colon_lbl,
            sec_in,
            progress_area,
            play_btn,
            auto_sw,
            spotify_sw,
            syncing_inputs,
        });
        self.resync_inputs(true);
        self.sync_views();
    }
}
