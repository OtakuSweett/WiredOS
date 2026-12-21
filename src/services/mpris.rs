//! Núcleo MPRIS: filtros de señales D-Bus, lógica pura de reproducción
//! (toggle/seek/interpolación/elección y ciclo de players/modos), tipos
//! (`MprisTrack`/`MprisPlayerInfo`/`MprisPlayer`/`MprisState`/`MprisCommand`),
//! estáticos `OnceLock` y senders `watch`.
//!
//! (los `use` originales se depuran: `StreamExt` y `MessageStream` solo se
//! usan en `mpris_service.rs`).

use std::sync::{OnceLock, RwLock};
use std::time::{Duration, Instant};
use zbus::MatchRule;

pub(super) fn mpris_property_rule() -> zbus::Result<MatchRule<'static>> {
    // Every field is a compile-time constant with valid D-Bus syntax, so the
    // builder never actually errors; `?` keeps this panic-free by construction
    // and the caller retries the subscription on the (unreachable) failure.
    Ok(MatchRule::builder()
        .msg_type(zbus::message::Type::Signal)
        .interface("org.freedesktop.DBus.Properties")?
        .member("PropertiesChanged")?
        .path("/org/mpris/MediaPlayer2")?
        .add_arg("org.mpris.MediaPlayer2.Player")?
        .build())
}

pub(super) fn mpris_seeked_rule() -> zbus::Result<MatchRule<'static>> {
    Ok(MatchRule::builder()
        .msg_type(zbus::message::Type::Signal)
        .interface("org.mpris.MediaPlayer2.Player")?
        .member("Seeked")?
        .path("/org/mpris/MediaPlayer2")?
        .build())
}

pub(super) fn dbus_owner_rule() -> zbus::Result<MatchRule<'static>> {
    MatchRule::try_from(
        "type='signal',sender='org.freedesktop.DBus',interface='org.freedesktop.DBus',member='NameOwnerChanged',arg0namespace='org.mpris.MediaPlayer2'",
    )
}

pub(super) fn can_toggle_playback(status: &str, can_play: bool, can_pause: bool) -> bool {
    match status {
        "Playing" => can_pause,
        "Paused" | "Stopped" => can_play,
        _ => false,
    }
}

pub(super) fn clamp_seek_position(position_us: i64, duration_us: i64) -> Option<i64> {
    (duration_us > 0).then(|| position_us.clamp(0, duration_us))
}

pub(super) fn interpolated_position(
    position_us: i64,
    duration_us: i64,
    is_playing: bool,
    elapsed: Duration,
) -> i64 {
    if !is_playing {
        return position_us.max(0);
    }
    let elapsed_us = elapsed.as_micros().min(i64::MAX as u128) as i64;
    position_us
        .max(0)
        .saturating_add(elapsed_us)
        .min(duration_us.max(0))
}

/// All `org.mpris.MediaPlayer2.*` players (including Firefox, Zen, Mozilla,
/// Chromium, Spotify, VLC, etc.) are discovered dynamically without restrictive
/// blacklists. Only `playerctld` (a meta-proxy that mirrors another player) is
/// excluded when real players exist.
pub(super) fn is_hidden_mpris_player(dbus_name: &str, _enable_firefox_player: bool) -> bool {
    dbus_name == "org.mpris.MediaPlayer2.playerctld"
}

pub(super) fn choose_player_index(
    players: &[MprisPlayer],
    preferred_bus: Option<&str>,
    active_bus: Option<&str>,
) -> Option<usize> {
    preferred_bus
        .and_then(|bus| players.iter().position(|player| player.dbus_name == bus))
        .or_else(|| {
            active_bus.and_then(|bus| {
                players
                    .iter()
                    .position(|player| player.dbus_name == bus && player.track.is_playing)
            })
        })
        .or_else(|| players.iter().position(|player| player.track.is_playing))
        .or_else(|| {
            active_bus.and_then(|bus| players.iter().position(|player| player.dbus_name == bus))
        })
        .or_else(|| (!players.is_empty()).then_some(0))
}

pub(super) fn next_player_index(
    current: Option<usize>,
    len: usize,
    direction: i32,
) -> Option<usize> {
    if len == 0 {
        return None;
    }
    let current = current.unwrap_or(0) as i64;
    Some((current + i64::from(direction)).rem_euclid(len as i64) as usize)
}

/// Deterministic rotation across all active MPRIS players + active window view:
/// returns `(next_show_mpris, next_player_index)`.
pub fn cycle_mpris_or_window_step(
    show_mpris: bool,
    current_idx: Option<usize>,
    player_count: usize,
) -> (bool, Option<usize>) {
    if player_count == 0 {
        return (false, None);
    }
    if !show_mpris {
        return (true, Some(0));
    }
    match current_idx {
        Some(idx) if idx + 1 < player_count => (true, Some(idx + 1)),
        _ => (false, None),
    }
}

pub(super) fn next_playback_mode(
    shuffle: bool,
    shuffle_supported: bool,
    loop_supported: bool,
    loop_status: &str,
) -> (Option<bool>, Option<&'static str>) {
    if shuffle {
        (Some(false), loop_supported.then_some("Playlist"))
    } else if loop_supported && loop_status == "Playlist" {
        (None, Some("Track"))
    } else if loop_supported && loop_status == "Track" {
        (None, Some("None"))
    } else if shuffle_supported {
        (Some(true), None)
    } else {
        (None, None)
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MprisTrack {
    pub dbus_name: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub identity: String,
    pub desktop_entry: String,
    pub artwork_url: String,
    pub track_id: String,
    pub position_us: i64,
    pub duration_us: i64,
    pub can_seek: bool,
    pub(super) position_sampled_at: Option<Instant>,
    pub can_toggle_playing: bool,
    pub can_play: bool,
    pub can_pause: bool,
    pub can_go_previous: bool,
    pub can_go_next: bool,
    pub shuffle_supported: bool,
    pub loop_supported: bool,
    pub shuffle: bool,
    pub loop_status: String,
    pub is_playing: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MprisPlayerInfo {
    pub dbus_name: String,
    pub identity: String,
    pub desktop_entry: String,
    pub title: String,
    pub is_playing: bool,
    pub is_active: bool,
}

pub struct MprisService;

#[derive(Clone)]
pub(super) struct MprisPlayer {
    pub(super) dbus_name: String,
    pub(super) track: MprisTrack,
}

#[derive(Default)]
pub(super) struct MprisState {
    pub(super) track: MprisTrack,
    pub(super) player_bus: Option<String>,
    pub(super) preferred_bus: Option<String>,
    pub(super) players: Vec<MprisPlayer>,
    /// Monotonically incremented whenever the user explicitly selects/cycles
    /// a player so in-flight D-Bus refreshes from an earlier selection cannot
    /// overwrite the newly selected player's state or position.
    pub(super) selection_gen: u64,
}

/// Applies a completed D-Bus refresh snapshot only if it matches the current
/// `selection_gen`. Returns `None` when a player switch superseded the refresh
/// while it was in flight.
pub(super) fn apply_refresh_snapshot(
    state: &mut MprisState,
    players: Vec<MprisPlayer>,
    refresh_gen: u64,
) -> Option<(Option<MprisTrack>, Option<Vec<MprisPlayerInfo>>)> {
    if state.selection_gen != refresh_gen {
        return None;
    }
    let selected = choose_player_index(
        &players,
        state.preferred_bus.as_deref(),
        state.player_bus.as_deref(),
    );
    let selected_player = selected.and_then(|index| players.get(index)).cloned();
    state.players = players;
    state.player_bus = selected_player
        .as_ref()
        .map(|player| player.dbus_name.clone());
    let track = selected_player
        .map(|player| player.track)
        .unwrap_or_default();
    let changed = state.track != track;
    state.track = track.clone();
    let info = player_info(state);
    Some((changed.then_some(track), Some(info)))
}

/// Returns `true` when an async artwork fetch matches the still-active cache
/// key, guarding against late responses from a previous MPRIS player.
#[cfg_attr(not(test), allow(dead_code))]
pub(super) fn is_current_art_key(current_key: Option<&str>, expected_key: &str) -> bool {
    current_key == Some(expected_key)
}

pub(super) enum MprisCommand {
    PlayPause,
    PlayOn(String),
    PauseOn(String),
    Next,
    Previous,
    SetShuffle(bool),
    SetLoopStatus(String),
    Seek(i64),
    Refresh,
}

pub(super) static MPRIS_STATE: OnceLock<RwLock<MprisState>> = OnceLock::new();
pub(super) static MPRIS_COMMANDS: OnceLock<tokio::sync::mpsc::UnboundedSender<MprisCommand>> =
    OnceLock::new();
pub(super) static MPRIS_TRACK_CHANGES: OnceLock<tokio::sync::watch::Sender<MprisTrack>> =
    OnceLock::new();
pub(super) static MPRIS_PLAYER_CHANGES: OnceLock<tokio::sync::watch::Sender<Vec<MprisPlayerInfo>>> =
    OnceLock::new();
pub(super) static MPRIS_SHOW_VIEW: OnceLock<tokio::sync::watch::Sender<bool>> = OnceLock::new();

pub(super) fn track_sender() -> &'static tokio::sync::watch::Sender<MprisTrack> {
    MPRIS_TRACK_CHANGES.get_or_init(|| tokio::sync::watch::channel(MprisTrack::default()).0)
}

pub(super) fn player_sender() -> &'static tokio::sync::watch::Sender<Vec<MprisPlayerInfo>> {
    MPRIS_PLAYER_CHANGES.get_or_init(|| tokio::sync::watch::channel(Vec::new()).0)
}

pub(super) fn show_mpris_sender() -> &'static tokio::sync::watch::Sender<bool> {
    MPRIS_SHOW_VIEW.get_or_init(|| tokio::sync::watch::channel(true).0)
}

pub(super) fn player_info(state: &MprisState) -> Vec<MprisPlayerInfo> {
    state
        .players
        .iter()
        .map(|player| MprisPlayerInfo {
            dbus_name: player.dbus_name.clone(),
            identity: player.track.identity.clone(),
            desktop_entry: player.track.desktop_entry.clone(),
            title: player.track.title.clone(),
            is_playing: player.track.is_playing,
            is_active: state.player_bus.as_deref() == Some(player.dbus_name.as_str()),
        })
        .collect()
}
