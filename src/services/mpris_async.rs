//! `impl MprisService` (parte 2): worker D-Bus async — `refresh` (consulta de
//! properties/_metadata de todos los players MPRIS + snapshot de estado) y
//! `send_command` (brazo consumidor del canal `MPRIS_COMMANDS`).

use super::mpris::*;
use std::time::Instant;

/// Tolerant microsecond parser for MPRIS2 `mpris:length` and `Position`.
/// Handles `i64`, `u64`, `i32`, `u32`, and `f64` D-Bus variants cleanly.
pub fn parse_mpris_micros(val: &zbus::zvariant::OwnedValue) -> Option<i64> {
    let v = val.clone();
    if let Ok(n) = i64::try_from(v.clone()) {
        return Some(n.max(0));
    }
    if let Ok(n) = u64::try_from(v.clone()) {
        return i64::try_from(n).ok().map(|x| x.max(0));
    }
    if let Ok(n) = i32::try_from(v.clone()) {
        return Some(i64::from(n).max(0));
    }
    if let Ok(n) = u32::try_from(v.clone()) {
        return Some(i64::from(n));
    }
    if let Ok(n) = f64::try_from(v)
        && n.is_finite()
    {
        return Some(n.round().max(0.0) as i64);
    }
    None
}

impl MprisService {
    pub(super) async fn refresh(connection: &zbus::Connection) {
        use std::time::Duration;
        use zbus::Proxy;
        const PLAYER_QUERY_TIMEOUT: Duration = Duration::from_millis(800);
        let refresh_gen = MPRIS_STATE
            .get()
            .and_then(|s| s.read().ok().map(|st| st.selection_gen))
            .unwrap_or(0);
        let Ok(bus) = Proxy::new(
            connection,
            "org.freedesktop.DBus",
            "/org/freedesktop/DBus",
            "org.freedesktop.DBus",
        )
        .await
        else {
            return;
        };
        let Ok(Ok(names)) = tokio::time::timeout(
            PLAYER_QUERY_TIMEOUT,
            bus.call::<_, _, Vec<String>>("ListNames", &()),
        )
        .await
        else {
            return;
        };
        // players are hidden unless `Config.bar.enableFirefoxPlayer` is on.
        let enable_firefox =
            crate::shell::config::WiredConfig::qml_module_bool("bar", "enableFirefoxPlayer", false);
        let mut players = Vec::new();
        for name in names
            .into_iter()
            .filter(|n| n.starts_with("org.mpris.MediaPlayer2."))
            .filter(|n| !is_hidden_mpris_player(n, enable_firefox))
        {
            let player_fut = async {
                let player = Proxy::new(
                    connection,
                    name.as_str(),
                    "/org/mpris/MediaPlayer2",
                    "org.mpris.MediaPlayer2.Player",
                )
                .await
                .ok()?;
                let status = player
                    .get_property::<String>("PlaybackStatus")
                    .await
                    .unwrap_or_default();
                let can_play = player
                    .get_property::<bool>("CanPlay")
                    .await
                    .unwrap_or(false);
                let can_pause = player
                    .get_property::<bool>("CanPause")
                    .await
                    .unwrap_or(false);
                let can_go_previous = player
                    .get_property::<bool>("CanGoPrevious")
                    .await
                    .unwrap_or(false);
                let can_go_next = player
                    .get_property::<bool>("CanGoNext")
                    .await
                    .unwrap_or(false);
                let can_control = player
                    .get_property::<bool>("CanControl")
                    .await
                    .unwrap_or(false);
                let can_seek = player
                    .get_property::<bool>("CanSeek")
                    .await
                    .unwrap_or(false);
                let position_us = player
                    .get_property::<zbus::zvariant::OwnedValue>("Position")
                    .await
                    .ok()
                    .and_then(|v| parse_mpris_micros(&v))
                    .unwrap_or(0);
                let shuffle = player.get_property::<bool>("Shuffle").await;
                let shuffle_supported = can_control && shuffle.is_ok();
                let shuffle = shuffle.unwrap_or(false);
                let loop_status = player.get_property::<String>("LoopStatus").await;
                let loop_supported = can_control && loop_status.is_ok();
                let loop_status = loop_status.unwrap_or_else(|_| "None".to_owned());
                let (identity, desktop_entry) = match Proxy::new(
                    connection,
                    name.as_str(),
                    "/org/mpris/MediaPlayer2",
                    "org.mpris.MediaPlayer2",
                )
                .await
                {
                    Ok(root_proxy) => (
                        root_proxy
                            .get_property::<String>("Identity")
                            .await
                            .unwrap_or_default(),
                        root_proxy
                            .get_property::<String>("DesktopEntry")
                            .await
                            .unwrap_or_default(),
                    ),
                    Err(_) => (String::new(), String::new()),
                };
                let metadata = player
                    .get_property::<std::collections::HashMap<String, zbus::zvariant::OwnedValue>>(
                        "Metadata",
                    )
                    .await
                    .unwrap_or_default();
                let title = metadata
                    .get("xesam:title")
                    .and_then(|v| String::try_from(v.clone()).ok())
                    .unwrap_or_default();
                let artist = metadata
                    .get("xesam:artist")
                    .and_then(|v| Vec::<String>::try_from(v.clone()).ok())
                    .unwrap_or_default()
                    .join(", ");
                let album = metadata
                    .get("xesam:album")
                    .and_then(|v| String::try_from(v.clone()).ok())
                    .unwrap_or_default();
                let artwork_url = metadata
                    .get("mpris:artUrl")
                    .and_then(|v| String::try_from(v.clone()).ok())
                    .unwrap_or_default();
                let duration_us = metadata
                    .get("mpris:length")
                    .and_then(parse_mpris_micros)
                    .unwrap_or(0);
                let track_id = metadata
                    .get("mpris:trackid")
                    .and_then(|v| {
                        zbus::zvariant::OwnedObjectPath::try_from(v.clone())
                            .map(|p| p.to_string())
                            .ok()
                            .or_else(|| String::try_from(v.clone()).ok())
                    })
                    .unwrap_or_default();
                let track = MprisTrack {
                    dbus_name: name.clone(),
                    title,
                    artist,
                    album,
                    identity,
                    desktop_entry,
                    artwork_url,
                    track_id,
                    position_us,
                    duration_us,
                    can_seek,
                    position_sampled_at: Some(Instant::now()),
                    can_toggle_playing: can_toggle_playback(&status, can_play, can_pause),
                    can_play,
                    can_pause,
                    can_go_previous,
                    can_go_next,
                    shuffle_supported,
                    loop_supported,
                    shuffle,
                    loop_status,
                    is_playing: status == "Playing",
                };
                Some(MprisPlayer {
                    dbus_name: name.clone(),
                    track,
                })
            };
            if let Ok(Some(player)) = tokio::time::timeout(PLAYER_QUERY_TIMEOUT, player_fut).await {
                players.push(player);
            }
        }
        if let Some(state) = MPRIS_STATE.get()
            && let Ok(mut state) = state.write()
            && let Some((track_opt, players_opt)) =
                apply_refresh_snapshot(&mut state, players, refresh_gen)
        {
            let players_changed = players_opt
                .as_ref()
                .is_some_and(|p| *player_sender().borrow() != *p);
            drop(state);
            if let Some(track) = track_opt {
                track_sender().send_replace(track);
            }
            if players_changed && let Some(players) = players_opt {
                player_sender().send_replace(players);
            }
        }
    }

    pub(super) async fn send_command(connection: &zbus::Connection, command: MprisCommand) {
        use zbus::Proxy;
        let (target_bus, targeted_method) = match &command {
            MprisCommand::PlayOn(bus) => (Some(bus.clone()), Some("Play")),
            MprisCommand::PauseOn(bus) => (Some(bus.clone()), Some("Pause")),
            _ => (None, None),
        };
        let player_bus = target_bus.or_else(|| {
            MPRIS_STATE
                .get()
                .and_then(|s| s.read().ok()?.player_bus.clone())
        });
        let Some(player_bus) = player_bus else { return };
        let Ok(player) = Proxy::new(
            connection,
            player_bus,
            "/org/mpris/MediaPlayer2",
            "org.mpris.MediaPlayer2.Player",
        )
        .await
        else {
            return;
        };
        if let Some(method) = targeted_method {
            let _ = player.call_method(method, &()).await;
            return;
        }
        let method = match command {
            MprisCommand::PlayPause => "PlayPause",
            MprisCommand::PlayOn(_) | MprisCommand::PauseOn(_) => return,
            MprisCommand::Next => "Next",
            MprisCommand::Previous => "Previous",
            MprisCommand::SetShuffle(value) => {
                let _ = player.set_property("Shuffle", value).await;
                Self::refresh(connection).await;
                return;
            }
            MprisCommand::SetLoopStatus(value) => {
                let _ = player.set_property("LoopStatus", value).await;
                Self::refresh(connection).await;
                return;
            }
            MprisCommand::Seek(position_us) => {
                let (track_id, prev_pos) = MPRIS_STATE
                    .get()
                    .and_then(|s| {
                        s.read()
                            .ok()
                            .map(|st| (st.track.track_id.clone(), st.track.position_us))
                    })
                    .unwrap_or_default();
                let obj_path = zbus::zvariant::OwnedObjectPath::try_from(track_id).ok();
                if let Some(track_id) = obj_path {
                    let _ = player
                        .call_method("SetPosition", &(track_id, position_us))
                        .await;
                } else {
                    let offset = position_us.saturating_sub(prev_pos);
                    let _ = player.call_method("Seek", &(offset,)).await;
                }
                return;
            }
            MprisCommand::Refresh => return,
        };
        let _ = player.call_method(method, &()).await;
    }
}
