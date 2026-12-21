//! Ciclo de vida del lockscreen: recarga de assets, spinner, animación
//! principal y de contraseña errónea, `lock`/`begin_unlock`/`toggle` y las
//! notificaciones del vault (`vault_lock`/`vault_unlock`).

use super::*;

impl LockScreenSurface {
    pub fn refresh_theme(&self) {
        refresh_lock_css();
        let roundness = WiredConfig::qml_theme_integer("roundness", 16);
        *self.state.palette.borrow_mut() = ThemePalette::load();
        self.state.roundness.set(roundness);
        self.state.password_rect.set_variant("bg");
        self.state
            .password_rect
            .set_radius(lockscreen_capsule_radius(96.0, roundness));
        self.state
            .field_rect
            .set_variant(if self.state.show_error.get() {
                "error"
            } else {
                "pane"
            });
        self.state
            .field_rect
            .set_radius(lockscreen_capsule_radius(48.0, roundness));
        self.state.password_rect.overlay.queue_draw();
        self.state.field_rect.overlay.queue_draw();
        self.state.icon_area.queue_draw();
        self.state.player.bg_area.queue_draw();
        self.state.player.cover_area.queue_draw();
        self.state.player.slider_area.queue_draw();
        self.state.scene_area.queue_draw();
    }

    fn reload_runtime_assets(state: &Rc<LockState>) {
        let is_greeter = state.backend.is_greeter();
        let pal = if is_greeter {
            load_greeter_palette()
        } else {
            ThemePalette::load()
        };
        refresh_lock_css_for_palette(&pal, is_greeter);
        let roundness = WiredConfig::qml_theme_integer("roundness", 16);
        *state.palette.borrow_mut() = pal;
        state.roundness.set(roundness);
        state.password_rect.set_variant("bg");
        state
            .password_rect
            .set_radius(lockscreen_capsule_radius(96.0, roundness));
        state.field_rect.set_variant("pane");
        state
            .field_rect
            .set_radius(lockscreen_capsule_radius(48.0, roundness));
        state
            .use_12h
            .set(WiredConfig::qml_module_bool("bar", "use12hFormat", false));
        let pos = WiredConfig::qml_module_string("lockscreen", "position", "bottom");
        state.top_position.set(pos == "top");

        let wp_raw = if is_greeter {
            load_greeter_wallpaper()
        } else {
            resolve_wallpaper_path_for_monitor(state.connector.as_deref())
                .and_then(|p| crate::surfaces::dashboard::load_pixbuf_any_format(&p))
        };
        let wp = wp_raw.map(|pb| {
            // Downscale lockscreen backdrop so huge wallpapers never pin tens of MB in RAM.
            let max_dim = 1920.0_f64;
            let (pw, ph) = (f64::from(pb.width().max(1)), f64::from(pb.height().max(1)));
            let scale = (max_dim / pw.max(ph)).min(1.0);
            if scale < 1.0 {
                let tw = (pw * scale).round().max(1.0) as i32;
                let th = (ph * scale).round().max(1.0) as i32;
                pb.scale_simple(tw, th, gtk4::gdk_pixbuf::InterpType::Bilinear)
                    .unwrap_or(pb)
            } else {
                pb
            }
        });
        let blurred = wp.as_ref().and_then(|pb| box_blur_pixbuf(pb, 320, 10, 3));
        *state.backdrop.borrow_mut() = LockBackdrop { sharp: wp, blurred };

        *state.avatar_pixbuf.borrow_mut() = if is_greeter {
            load_greeter_avatar(&state.user_name)
        } else {
            let home = crate::shared::paths::home_dir();
            let user = std::env::var("USER").unwrap_or_default();
            let candidates = [
                home.join(".face.icon"),
                home.join(".face"),
                std::path::PathBuf::from(format!("/var/lib/AccountsService/icons/{user}")),
            ];
            candidates.iter().find_map(|p| {
                p.is_file()
                    .then(|| crate::surfaces::dashboard::load_pixbuf_any_format(p))
                    .flatten()
            })
        };
        if !is_greeter {
            *state.player.players.borrow_mut() = MprisService::subscribe_players().borrow().clone();
            Self::apply_mpris_track(state, MprisService::get_current_track());
        }
        state.avatar_area.queue_draw();
        state.player.bg_area.queue_draw();
        state.scene_area.queue_draw();
    }

    pub(super) fn start_spinner(state: &Rc<LockState>) {
        Self::stop_spinner(state);
        state.spinner_deg.set(0.0);
        state.icon_area.queue_draw();
        let st_weak = Rc::downgrade(state);
        let id = glib::timeout_add_local(Duration::from_millis(100), move || {
            let Some(st) = st_weak.upgrade() else {
                return glib::ControlFlow::Break;
            };
            if !st.authenticating.get() {
                return glib::ControlFlow::Break;
            }
            st.spinner_deg.set((st.spinner_deg.get() + 45.0) % 360.0);
            st.icon_area.queue_draw();
            glib::ControlFlow::Continue
        });
        *state.spinner_timer.borrow_mut() = Some(id);
    }

    pub(super) fn stop_spinner(state: &Rc<LockState>) {
        if let Some(id) = state.spinner_timer.borrow_mut().take() {
            crate::shell::animation::safe_remove_source(id);
        }
        state.spinner_deg.set(0.0);
    }

    fn start_main_anim(state: &Rc<LockState>, target: f64) {
        let dur_ms = Motion::load().duration(2.0);
        let generation = {
            let mut a = state.anim.borrow_mut();
            a.generation = a.generation.wrapping_add(1);
            a.from = a.progress;
            a.target = target;
            a.start_us = -1;
            a.active = dur_ms > 0;
            a.generation
        };
        if dur_ms == 0 {
            state.anim.borrow_mut().progress = target;
            state.password_rect.overlay.set_opacity(target);
            state.player.overlay.set_opacity(target);
            state.root_overlay.queue_allocate();
            state.scene_area.queue_draw();
            return;
        }
        let st_weak = Rc::downgrade(state);
        let dur_us = f64::from(dur_ms) * 1000.0;
        state.scene_area.add_tick_callback(move |_, clock| {
            let Some(st) = st_weak.upgrade() else {
                return glib::ControlFlow::Break;
            };
            let now = clock.frame_time();
            let (from, to, start) = {
                let mut a = st.anim.borrow_mut();
                if a.generation != generation || !a.active {
                    return glib::ControlFlow::Break;
                }
                if a.start_us < 0 {
                    a.start_us = now;
                }
                (a.from, a.target, a.start_us)
            };
            let t = ((now - start) as f64 / dur_us).clamp(0.0, 1.0);
            let prog = from + (to - from) * t;
            {
                let mut a = st.anim.borrow_mut();
                a.progress = prog;
                if t >= 1.0 {
                    a.progress = to;
                    a.active = false;
                }
            }
            st.password_rect
                .overlay
                .set_opacity(lockscreen_stagger_progress(prog, 0.14, 0.86));
            st.player
                .overlay
                .set_opacity(lockscreen_stagger_progress(prog, 0.28, 0.72));
            if let Some(ref pill) = st.power_pill {
                pill.set_opacity(lockscreen_stagger_progress(prog, 0.28, 0.72));
            }
            st.root_overlay.queue_allocate();
            st.scene_area.queue_draw();
            if t >= 1.0 {
                glib::ControlFlow::Break
            } else {
                glib::ControlFlow::Continue
            }
        });
    }

    /// `showError = true` -> +10 (50ms) -> -10 (100ms) -> +10 (100ms) -> 0 (50ms) -> reset.
    pub(super) fn start_wrong_password_anim(state: &Rc<LockState>) {
        if Motion::load().duration(1.0) == 0 {
            state.entry.set_text("");
            state.authenticating.set(false);
            state.entry.set_sensitive(true);
            state.show_error.set(false);
            state.field_wrap.remove_css_class("error");
            state.icon_area.queue_draw();
            state.entry.grab_focus();
            return;
        }

        state.show_error.set(true);
        state.field_wrap.add_css_class("error");
        state.icon_area.queue_draw();

        let generation = {
            let mut s = state.shake.borrow_mut();
            s.generation = s.generation.wrapping_add(1);
            s.offset = 0.0;
            s.start_us = -1;
            s.active = true;
            s.generation
        };
        let st_weak = Rc::downgrade(state);
        state.password_box.add_tick_callback(move |_, clock| {
            let Some(st) = st_weak.upgrade() else {
                return glib::ControlFlow::Break;
            };
            let now = clock.frame_time();
            let start = {
                let mut s = st.shake.borrow_mut();
                if s.generation != generation || !s.active {
                    return glib::ControlFlow::Break;
                }
                if s.start_us < 0 {
                    s.start_us = now;
                }
                s.start_us
            };
            let elapsed_ms = (now - start) as f64 / 1000.0;
            let offset = wrong_password_shake_offset(elapsed_ms);
            st.shake.borrow_mut().offset = offset;
            st.root_overlay.queue_allocate();

            if elapsed_ms >= 300.0 {
                let mut s = st.shake.borrow_mut();
                s.offset = 0.0;
                s.active = false;
                drop(s);
                st.entry.set_text("");
                st.authenticating.set(false);
                st.entry.set_sensitive(true);
                st.show_error.set(false);
                st.field_wrap.remove_css_class("error");
                st.icon_area.queue_draw();
                st.root_overlay.queue_allocate();
                st.entry.grab_focus();
                glib::ControlFlow::Break
            } else {
                glib::ControlFlow::Continue
            }
        });
    }

    pub fn lock(&self) {
        if let Some(id) = self.state.unlock_timer.borrow_mut().take() {
            crate::shell::animation::safe_remove_source(id);
        }
        Self::stop_spinner(&self.state);
        Self::reload_runtime_assets(&self.state);
        self.state.entry.set_text("");
        self.state.authenticating.set(false);
        self.state.entry.set_sensitive(true);
        self.state.show_error.set(false);
        self.state.field_wrap.remove_css_class("error");
        self.state.shake.borrow_mut().active = false;
        self.state.shake.borrow_mut().offset = 0.0;

        self.state.start_anim.set(true);
        self.state.anim.borrow_mut().progress = 0.0;
        self.state.password_rect.overlay.set_opacity(0.0);
        self.state.player.overlay.set_opacity(0.0);
        if let Some(ref pill) = self.state.power_pill {
            pill.set_opacity(0.0);
        }
        self.state.icon_area.queue_draw();

        self.window.set_visible(true);
        self.window.present();
        self.state.entry.grab_focus();
        Self::start_main_anim(&self.state, 1.0);
    }

    pub fn begin_unlock(&self) {
        Self::begin_unlock_internal(&self.state);
    }

    pub(super) fn begin_unlock_internal(state: &Rc<LockState>) {
        if let Some(id) = state.unlock_timer.borrow_mut().take() {
            crate::shell::animation::safe_remove_source(id);
        }
        state.start_anim.set(false);
        Self::start_main_anim(state, 0.0);
        let delay_ms = u64::from(Motion::load().duration(2.0).max(1));
        let st_weak = Rc::downgrade(state);
        let id = glib::timeout_add_local_once(Duration::from_millis(delay_ms), move || {
            let Some(st) = st_weak.upgrade() else {
                return;
            };
            *st.unlock_timer.borrow_mut() = None;
            if !st.start_anim.get() {
                st.window.set_visible(false);
                // Release decoded lockscreen assets (backdrop/blur/avatar/cover art) on unlock.
                *st.backdrop.borrow_mut() = LockBackdrop {
                    sharp: None,
                    blurred: None,
                };
                *st.avatar_pixbuf.borrow_mut() = None;
                *st.player.art_sharp.borrow_mut() = None;
                *st.player.art_blurred.borrow_mut() = None;
                gtk4::prelude::WidgetExt::unrealize(&st.window);
                crate::shell::memory::trim_heap();
            }
        });
        *state.unlock_timer.borrow_mut() = Some(id);
    }
}

/// visibility: lock the vault when the screen locks, unlock it when the
/// screen unlocks, and unlock once at shell startup (`Component.onCompleted`).
/// same operations natively via the `vault.lock` / `vault.unlock` RPCs
/// (`src/daemon/vault.rs`: systemd Credentials decrypt + KeePassXC launch via a
/// transient unit / D-Bus `lockAllDatabases`). These are fired once per
/// transition from the global chokepoints in `main.rs` (dispatcher `lock`,
/// the sleep-lock handler, and the unlock callback) so a multi-monitor lock
/// session triggers a single vault operation — the RPCs are idempotent, but
/// this avoids concurrent duplicate calls racing on the daemon side.
pub fn vault_lock() {
    crate::shell::backend::notify("vault.lock", serde_json::json!({}));
}

pub fn vault_unlock() {
    crate::shell::backend::notify("vault.unlock", serde_json::json!({}));
}
