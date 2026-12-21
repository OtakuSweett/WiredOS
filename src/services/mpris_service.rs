//! `impl MprisService` (parte 1): API pública de reproducción (start/play_pause/
//! next/previous/seek/cycle_mode/cycle_player/cycle_source_or_window/
//! show_mpris/select_player) + helpers privados (set/persist_preferred_player,
//! send). El worker async (`refresh`/`send_command`) vive en `mpris_async.rs`.

use super::mpris::*;
use futures_util::StreamExt;
use std::sync::RwLock;
use std::time::{Duration, Instant};
use zbus::MessageStream;

impl MprisService {
    /// Maintain one session-bus connection and a small metadata cache. UI reads
    /// are then memory-only and never spawn a polling subprocess.
    pub fn start() {
        if MPRIS_COMMANDS.get().is_some() {
            return;
        }
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        let _ = track_sender();
        let _ = player_sender();
        if MPRIS_COMMANDS.set(tx).is_err() {
            return;
        }
        let _ = MPRIS_STATE.set(RwLock::new(MprisState::default()));
        crate::shell::backend::async_call("config.statesGet", serde_json::json!({}), |result| {
            let preferred = result.ok().and_then(|state| {
                state
                    .get("lastPlayerDbusName")
                    .and_then(serde_json::Value::as_str)
                    .map(str::to_owned)
            });
            if let Some(preferred) = preferred {
                MprisService::set_preferred_player(preferred, false);
            }
        });
        std::thread::spawn(move || {
            let Ok(runtime) = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
            else {
                return;
            };
            runtime.block_on(async move {
                'connection: loop {
                    let connection = loop {
                        if let Ok(connection) = crate::shared::dbus::session_connection().await {
                            break connection;
                        }
                        tokio::time::sleep(Duration::from_secs(2)).await;
                    };
                    let Ok(mpris_rule) = mpris_property_rule() else {
                        tokio::time::sleep(Duration::from_secs(2)).await;
                        continue 'connection;
                    };
                    let Ok(mut property_changes) =
                        MessageStream::for_match_rule(mpris_rule, &connection, Some(16)).await
                    else {
                        tokio::time::sleep(Duration::from_secs(2)).await;
                        continue 'connection;
                    };
                    let Ok(owner_rule) = dbus_owner_rule() else {
                        tokio::time::sleep(Duration::from_secs(2)).await;
                        continue 'connection;
                    };
                    let Ok(mut owner_changes) =
                        MessageStream::for_match_rule(owner_rule, &connection, Some(16)).await
                    else {
                        tokio::time::sleep(Duration::from_secs(2)).await;
                        continue 'connection;
                    };
                    let Ok(seeked_rule) = mpris_seeked_rule() else {
                        tokio::time::sleep(Duration::from_secs(2)).await;
                        continue 'connection;
                    };
                    let Ok(mut seeked_signals) =
                        MessageStream::for_match_rule(seeked_rule, &connection, Some(16)).await
                    else {
                        tokio::time::sleep(Duration::from_secs(2)).await;
                        continue 'connection;
                    };
                    // Subscribe before reading the snapshot so property and player lifecycle
                    // changes that race startup stay queued instead of being lost.
                    Self::refresh(&connection).await;
                    loop {
                        tokio::select! {
                            signal = property_changes.next() => {
                                match signal {
                                    Some(Ok(_)) => Self::refresh(&connection).await,
                                    Some(Err(_)) => continue,
                                    None => break 'connection,
                                }
                            }
                            signal = owner_changes.next() => {
                                let signal = match signal {
                                    Some(Ok(signal)) => signal,
                                    Some(Err(_)) => continue,
                                    None => break 'connection,
                                };
                                if signal
                                    .body()
                                    .deserialize::<(&str, &str, &str)>()
                                    .is_ok_and(|(name, _, _)| {
                                        name.starts_with("org.mpris.MediaPlayer2.")
                                    })
                                {
                                    Self::refresh(&connection).await;
                                }
                            }
                            signal = seeked_signals.next() => {
                                match signal {
                                    Some(Ok(_)) => Self::refresh(&connection).await,
                                    Some(Err(_)) => continue,
                                    None => break 'connection,
                                }
                            }
                            command = rx.recv() => {
                                let Some(command) = command else { break 'connection };
                                match command {
                                    MprisCommand::Refresh => Self::refresh(&connection).await,
                                    command => Self::send_command(&connection, command).await,
                                }
                            }
                        }
                    }
                }
            });
        });
    }

    pub fn get_current_track() -> MprisTrack {
        let mut track = MPRIS_STATE
            .get()
            .and_then(|s| s.read().ok().map(|s| s.track.clone()))
            .unwrap_or_default();
        if track.is_playing
            && let Some(sampled_at) = track.position_sampled_at
        {
            track.position_us = interpolated_position(
                track.position_us,
                track.duration_us,
                true,
                sampled_at.elapsed(),
            );
        }
        track
    }

    pub fn subscribe() -> tokio::sync::watch::Receiver<MprisTrack> {
        track_sender().subscribe()
    }

    pub fn subscribe_players() -> tokio::sync::watch::Receiver<Vec<MprisPlayerInfo>> {
        player_sender().subscribe()
    }

    pub fn play_pause() {
        if MPRIS_STATE
            .get()
            .and_then(|state| state.read().ok())
            .is_some_and(|state| state.track.can_toggle_playing)
        {
            Self::send(MprisCommand::PlayPause);
        }
    }

    pub fn has_player_matching(needle: &str) -> bool {
        let q = needle.to_ascii_lowercase();
        MPRIS_STATE
            .get()
            .and_then(|state| state.read().ok())
            .is_some_and(|state| {
                state
                    .players
                    .iter()
                    .any(|p| p.dbus_name.to_ascii_lowercase().contains(&q))
            })
    }

    pub fn sync_player_playback(needle: &str, should_play: bool) {
        let q = needle.to_ascii_lowercase();
        let cmd = MPRIS_STATE
            .get()
            .and_then(|state| state.read().ok())
            .and_then(|state| {
                state
                    .players
                    .iter()
                    .find(|p| p.dbus_name.to_ascii_lowercase().contains(&q))
                    .and_then(|p| {
                        if should_play && !p.track.is_playing && p.track.can_play {
                            Some(MprisCommand::PlayOn(p.dbus_name.clone()))
                        } else if !should_play && p.track.is_playing && p.track.can_pause {
                            Some(MprisCommand::PauseOn(p.dbus_name.clone()))
                        } else {
                            None
                        }
                    })
            });
        if let Some(cmd) = cmd {
            Self::send(cmd);
        }
    }

    pub fn next() {
        if MPRIS_STATE
            .get()
            .and_then(|state| state.read().ok())
            .is_some_and(|state| state.track.can_go_next)
        {
            Self::send(MprisCommand::Next);
        }
    }

    pub fn previous() {
        if MPRIS_STATE
            .get()
            .and_then(|state| state.read().ok())
            .is_some_and(|state| state.track.can_go_previous)
        {
            Self::send(MprisCommand::Previous);
        }
    }

    /// Seek to an absolute position. MPRIS values are expressed in microseconds.
    pub fn seek(position_us: i64) {
        let Some(state) = MPRIS_STATE.get() else {
            return;
        };
        let Ok(mut state) = state.write() else { return };
        if !state.track.can_seek {
            return;
        }
        let Some(position) = clamp_seek_position(position_us, state.track.duration_us) else {
            return;
        };
        state.track.position_us = position;
        state.track.position_sampled_at = Some(Instant::now());
        let updated_track = state.track.clone();
        drop(state);
        track_sender().send_replace(updated_track);
        Self::send(MprisCommand::Seek(position));
    }

    pub fn cycle_mode() {
        let actions = MPRIS_STATE
            .get()
            .and_then(|state| state.read().ok())
            .map(|state| {
                next_playback_mode(
                    state.track.shuffle,
                    state.track.shuffle_supported,
                    state.track.loop_supported,
                    &state.track.loop_status,
                )
            });
        let Some((shuffle, loop_status)) = actions else {
            return;
        };
        if let Some(shuffle) = shuffle {
            Self::send(MprisCommand::SetShuffle(shuffle));
        }
        if let Some(loop_status) = loop_status {
            Self::send(MprisCommand::SetLoopStatus(loop_status.to_owned()));
        }
    }

    pub fn get_players() -> Vec<MprisPlayerInfo> {
        player_sender().borrow().clone()
    }

    pub fn subscribe_show_mpris() -> tokio::sync::watch::Receiver<bool> {
        show_mpris_sender().subscribe()
    }

    pub fn get_show_mpris() -> bool {
        *show_mpris_sender().borrow()
    }

    pub fn set_show_mpris(show: bool) {
        show_mpris_sender().send_replace(show);
    }

    pub fn cycle_shared_source_or_window() -> bool {
        Self::cycle_source_or_window(Self::get_show_mpris())
    }

    pub fn cycle_player(direction: i32) {
        let selected = MPRIS_STATE.get().and_then(|state| {
            let mut state = state.write().ok()?;
            if state.players.is_empty() {
                return None;
            }
            let current = state.player_bus.as_ref().and_then(|bus| {
                state
                    .players
                    .iter()
                    .position(|player| &player.dbus_name == bus)
            });
            let next = next_player_index(current, state.players.len(), direction)?;
            let player = state.players[next].clone();
            state.selection_gen = state.selection_gen.wrapping_add(1);
            state.player_bus = Some(player.dbus_name.clone());
            state.preferred_bus = Some(player.dbus_name.clone());
            state.track = player.track;
            Some((
                player.dbus_name,
                Some(state.track.clone()),
                player_info(&state),
            ))
        });
        Self::set_show_mpris(true);
        if let Some((bus, track, players)) = selected {
            if let Some(track) = track {
                track_sender().send_replace(track);
            }
            player_sender().send_replace(players);
            Self::persist_preferred_player(&bus);
            Self::send(MprisCommand::Refresh);
        }
    }

    /// Rotates deterministically through all active MPRIS players and then the
    /// active window view (`show_mpris = false`), returning the new `show_mpris`
    /// state.
    pub fn cycle_source_or_window(show_mpris: bool) -> bool {
        let result = MPRIS_STATE.get().and_then(|state| {
            let mut state = state.write().ok()?;
            let current = state.player_bus.as_ref().and_then(|bus| {
                state
                    .players
                    .iter()
                    .position(|player| &player.dbus_name == bus)
            });
            let (next_show, next_idx) =
                cycle_mpris_or_window_step(show_mpris, current, state.players.len());
            let selected = next_idx.and_then(|idx| {
                let player = state.players.get(idx)?.clone();
                state.selection_gen = state.selection_gen.wrapping_add(1);
                state.player_bus = Some(player.dbus_name.clone());
                state.preferred_bus = Some(player.dbus_name.clone());
                state.track = player.track;
                Some((
                    player.dbus_name,
                    Some(state.track.clone()),
                    player_info(&state),
                ))
            });
            Some((next_show, selected))
        });
        match result {
            Some((next_show, Some((bus, track, players)))) => {
                Self::set_show_mpris(next_show);
                if let Some(track) = track {
                    track_sender().send_replace(track);
                }
                player_sender().send_replace(players);
                Self::persist_preferred_player(&bus);
                Self::send(MprisCommand::Refresh);
                next_show
            }
            Some((next_show, None)) => {
                Self::set_show_mpris(next_show);
                next_show
            }
            None => {
                Self::set_show_mpris(false);
                false
            }
        }
    }

    pub fn select_player(bus: String) {
        Self::set_show_mpris(true);
        Self::set_preferred_player(bus, true);
    }

    fn set_preferred_player(bus: String, persist: bool) {
        if let Some(state) = MPRIS_STATE.get()
            && let Ok(mut state) = state.write()
        {
            state.selection_gen = state.selection_gen.wrapping_add(1);
            state.preferred_bus = Some(bus.clone());
            let selected = state
                .players
                .iter()
                .find(|player| player.dbus_name == bus)
                .cloned();
            if let Some(player) = selected {
                state.player_bus = Some(player.dbus_name);
                state.track = player.track;
                let track = Some(state.track.clone());
                let players = player_info(&state);
                drop(state);
                if let Some(track) = track {
                    track_sender().send_replace(track);
                }
                player_sender().send_replace(players);
            }
        }
        if persist {
            Self::persist_preferred_player(&bus);
        }
        Self::send(MprisCommand::Refresh);
    }

    fn persist_preferred_player(bus: &str) {
        crate::shell::backend::async_call(
            "config.stateSet",
            serde_json::json!({ "key": "lastPlayerDbusName", "value": bus }),
            |_| {},
        );
    }

    fn send(command: MprisCommand) {
        if let Some(tx) = MPRIS_COMMANDS.get() {
            let _ = tx.send(command);
        }
    }
}
