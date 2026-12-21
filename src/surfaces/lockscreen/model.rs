//! Modelos del lockscreen: `LockAnimState` (animación de entrada),
//! `ShakeState` (shake de contraseña errónea), `LockBackdrop` (fondo
//! nítido/desenfocado), `LockPlayerState` (reproductor MPRIS), `LockState`
//! (estado global) y `LockScreenSurface` (ventana por monitor).

use super::*;

#[derive(Clone, Copy)]
pub(super) struct LockAnimState {
    pub(super) progress: f64, // 0.0 (start/hidden) .. 1.0 (locked visible)
    pub(super) from: f64,
    pub(super) target: f64,
    pub(super) start_us: i64,
    pub(super) active: bool,
    pub(super) generation: u64,
}

#[derive(Clone, Copy)]
pub(super) struct ShakeState {
    pub(super) offset: f64,
    pub(super) start_us: i64,
    pub(super) active: bool,
    pub(super) generation: u64,
}

#[derive(Clone)]
pub(super) struct LockBackdrop {
    pub(super) sharp: Option<Pixbuf>,
    pub(super) blurred: Option<Pixbuf>,
}

pub(super) struct LockPlayerState {
    pub(super) overlay: Overlay,
    pub(super) bg_area: DrawingArea,
    pub(super) cover_area: DrawingArea,
    pub(super) slider_area: DrawingArea,
    pub(super) title_lbl: Label,
    pub(super) artist_lbl: Label,
    pub(super) prev_btn: Button,
    pub(super) next_btn: Button,
    pub(super) mode_btn: Button,
    pub(super) player_btn: Button,
    pub(super) players_popover: Popover,
    pub(super) players_menu_box: Box,
    pub(super) track: RefCell<MprisTrack>,
    pub(super) players: RefCell<Vec<MprisPlayerInfo>>,
    pub(super) art_url: RefCell<String>,
    pub(super) art_sharp: RefCell<Option<Pixbuf>>,
    pub(super) art_blurred: RefCell<Option<Pixbuf>>,
    pub(super) cover_hovered: Cell<bool>,
    pub(super) is_dragging: Cell<bool>,
    pub(super) drag_ratio: Cell<f64>,
    pub(super) hold_timer: RefCell<Option<glib::SourceId>>,
    pub(super) suppress_next_click: Cell<bool>,
}

pub(super) struct LockState {
    pub(super) window: gtk4::ApplicationWindow,
    pub(super) root_overlay: Overlay,
    pub(super) scene_area: DrawingArea,
    pub(super) password_box: Box,
    pub(super) password_rect: crate::components::StyledRect,
    pub(super) field_wrap: Box,
    pub(super) field_rect: crate::components::StyledRect,
    pub(super) icon_area: DrawingArea,
    pub(super) avatar_area: DrawingArea,
    pub(super) entry: PasswordEntry,
    pub(super) player: LockPlayerState,
    pub(super) power_pill: Option<Box>,
    /// Greeter-only session selector: pill (bottom-left) + popover listing the
    /// sessions discovered by `wiredos-dm` (`SessionList`). Never built in
    /// Lockscreen mode.
    pub(super) sessions: RefCell<Vec<SessionItem>>,
    pub(super) selected_session: Cell<usize>,
    pub(super) session_pill: Option<Box>,
    pub(super) session_name_lbl: Option<Label>,
    pub(super) session_badge_lbl: Option<Label>,
    pub(super) backend: LockBackend,
    pub(super) greeter_tx: Option<Rc<GreeterTransport>>,
    pub(super) connector: Option<String>,
    pub(super) user_name: String,
    pub(super) start_anim: Cell<bool>,
    pub(super) authenticating: Cell<bool>,
    pub(super) show_error: Cell<bool>,
    pub(super) spinner_deg: Cell<f64>,
    pub(super) spinner_timer: RefCell<Option<glib::SourceId>>,
    pub(super) unlock_timer: RefCell<Option<glib::SourceId>>,
    /// PAM result receiver, owned by the state. The auth polling loop holds
    /// only a weak reference to the state, so a local owner would drop the
    /// channel as soon as construction returns — leaving the spinner running
    /// forever on every attempt.
    pub(super) auth_rx: RefCell<Option<mpsc::Receiver<bool>>>,
    pub(super) anim: RefCell<LockAnimState>,
    pub(super) shake: RefCell<ShakeState>,
    pub(super) backdrop: RefCell<LockBackdrop>,
    pub(super) avatar_pixbuf: RefCell<Option<Pixbuf>>,
    pub(super) top_position: Cell<bool>,
    pub(super) use_12h: Cell<bool>,
    pub(super) roundness: Cell<i32>,
    pub(super) palette: RefCell<ThemePalette>,
    pub(super) on_unlock: RefCell<Option<Rc<dyn Fn()>>>,
}

pub struct LockScreenSurface {
    pub window: gtk4::ApplicationWindow,
    pub(super) state: Rc<LockState>,
}
