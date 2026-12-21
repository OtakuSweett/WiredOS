//! Tests del paquete services (verbatim desde el cuerpo del `mod
//! mpris_signal_tests` original de `services.rs` 1450-1742; wrapper eliminado e
//! imports reencaminados a los submódulos mpris/focus_grab/suspend; las
//! referencias cualificadas `super::MprisService::` siguen resolviendo vía el
//! reexport de `mod.rs`).

use super::mpris::{
    MprisPlayer, MprisState, MprisTrack, can_toggle_playback, choose_player_index,
    clamp_seek_position, cycle_mpris_or_window_step, dbus_owner_rule, interpolated_position,
    is_hidden_mpris_player, mpris_property_rule, next_playback_mode, next_player_index,
    player_info,
};
use std::time::Duration;

fn player(name: &str, is_playing: bool) -> MprisPlayer {
    MprisPlayer {
        dbus_name: name.to_owned(),
        track: MprisTrack {
            dbus_name: name.to_owned(),
            identity: name.to_owned(),
            is_playing,
            ..MprisTrack::default()
        },
    }
}

#[test]
fn property_signal_filter_targets_mpris_player_state() {
    let rule = mpris_property_rule().unwrap().to_string();
    assert!(rule.contains("interface='org.freedesktop.DBus.Properties'"));
    assert!(rule.contains("member='PropertiesChanged'"));
    assert!(rule.contains("path='/org/mpris/MediaPlayer2'"));
    assert!(rule.contains("arg0='org.mpris.MediaPlayer2.Player'"));
}

#[test]
fn owner_signal_filter_tracks_player_start_and_exit() {
    let rule = dbus_owner_rule().unwrap().to_string();
    assert!(rule.contains("interface='org.freedesktop.DBus'"));
    assert!(rule.contains("member='NameOwnerChanged'"));
}

#[test]
fn toggle_capability_matches_current_playback_state() {
    assert!(can_toggle_playback("Playing", false, true));
    assert!(!can_toggle_playback("Playing", true, false));
    assert!(can_toggle_playback("Paused", true, false));
    assert!(!can_toggle_playback("Stopped", false, true));
    assert!(!can_toggle_playback("Unknown", true, true));
}

#[test]
fn seek_target_clamps_to_track_and_rejects_unknown_duration() {
    assert_eq!(clamp_seek_position(-10, 1_000_000), Some(0));
    assert_eq!(clamp_seek_position(1_500_000, 1_000_000), Some(1_000_000));
    assert_eq!(clamp_seek_position(500_000, 1_000_000), Some(500_000));
    assert_eq!(clamp_seek_position(0, 0), None);
}

#[test]
fn playback_position_interpolates_locally_and_stops_at_track_end() {
    assert_eq!(
        interpolated_position(2_000_000, 10_000_000, true, Duration::from_secs(3)),
        5_000_000
    );
    assert_eq!(
        interpolated_position(9_500_000, 10_000_000, true, Duration::from_secs(2)),
        10_000_000
    );
    assert_eq!(
        interpolated_position(2_000_000, 10_000_000, false, Duration::from_secs(3)),
        2_000_000
    );
}

#[test]
fn player_choice_restores_preference_then_active_and_playing_fallbacks() {
    let players = [
        player("org.mpris.MediaPlayer2.vlc", false),
        player("org.mpris.MediaPlayer2.spotify", true),
    ];
    assert_eq!(
        choose_player_index(
            &players,
            Some("org.mpris.MediaPlayer2.vlc"),
            Some("org.mpris.MediaPlayer2.spotify")
        ),
        Some(0)
    );
    // When active_bus is paused and another player is Playing, Playing wins.
    assert_eq!(
        choose_player_index(&players, None, Some("org.mpris.MediaPlayer2.vlc")),
        Some(1)
    );
    assert_eq!(choose_player_index(&players, None, None), Some(1));
    assert_eq!(choose_player_index(&[], None, None), None);
}

#[test]
fn player_cycle_wraps_in_both_directions() {
    assert_eq!(next_player_index(Some(2), 3, 1), Some(0));
    assert_eq!(next_player_index(Some(0), 3, -1), Some(2));
    assert_eq!(next_player_index(None, 0, 1), None);
}

#[test]
fn multi_mpris_and_active_window_cycle_is_deterministic() {
    // 0 players -> always stays on active window
    assert_eq!(cycle_mpris_or_window_step(true, None, 0), (false, None));
    assert_eq!(cycle_mpris_or_window_step(false, None, 0), (false, None));

    // 2 players: player 0 -> player 1 -> active window -> player 0
    assert_eq!(
        cycle_mpris_or_window_step(true, Some(0), 2),
        (true, Some(1))
    );
    assert_eq!(cycle_mpris_or_window_step(true, Some(1), 2), (false, None));
    assert_eq!(
        cycle_mpris_or_window_step(false, Some(1), 2),
        (true, Some(0))
    );
}

#[test]
fn firefox_and_zen_players_are_discovered_regardless_of_flag() {
    assert!(!is_hidden_mpris_player(
        "org.mpris.MediaPlayer2.firefox",
        false
    ));
    assert!(!is_hidden_mpris_player(
        "org.mpris.MediaPlayer2.firefox.instance_1_100",
        false
    ));
    assert!(!is_hidden_mpris_player("org.mpris.MediaPlayer2.zen", false));
    assert!(!is_hidden_mpris_player("org.mpris.MediaPlayer2.vlc", false));
    assert!(is_hidden_mpris_player(
        "org.mpris.MediaPlayer2.playerctld",
        false
    ));
}

#[test]
fn player_list_snapshot_marks_the_persisted_active_player() {
    let state = MprisState {
        players: vec![player("org.mpris.MediaPlayer2.vlc", false)],
        player_bus: Some("org.mpris.MediaPlayer2.vlc".to_owned()),
        ..MprisState::default()
    };
    let info = player_info(&state);
    assert_eq!(info.len(), 1);
    assert_eq!(info[0].identity, "org.mpris.MediaPlayer2.vlc");
    assert!(info[0].is_active);
}

#[test]
fn shuffle_and_repeat_mode_cycles_like_the_qml_controller() {
    assert_eq!(
        next_playback_mode(false, true, true, "None"),
        (Some(true), None)
    );
    assert_eq!(
        next_playback_mode(true, true, true, "None"),
        (Some(false), Some("Playlist"))
    );
    assert_eq!(
        next_playback_mode(false, true, true, "Playlist"),
        (None, Some("Track"))
    );
    assert_eq!(
        next_playback_mode(false, true, true, "Track"),
        (None, Some("None"))
    );
    assert_eq!(
        next_playback_mode(false, false, false, "None"),
        (None, None)
    );
}

#[test]
fn focus_grab_tracks_unique_id_active_cleared_signal_and_drop_cleanup() {
    use super::focus_grab::{
        FocusGrab, FocusGrabManagerState, clear_all_focus_grabs, clear_top_focus_grab,
        focus_grab_count, has_active_focus_grab,
    };
    use std::cell::{Cell, RefCell};
    use std::rc::Rc;

    clear_all_focus_grabs();
    let order = Rc::new(RefCell::new(Vec::<&'static str>::new()));
    let o1 = Rc::clone(&order);
    let o2 = Rc::clone(&order);

    let mut g1 = FocusGrab::new(move || o1.borrow_mut().push("g1"));
    let mut g2 = FocusGrab::new(move || o2.borrow_mut().push("g2"));
    assert_ne!(g1.grab_id(), g2.grab_id());
    assert!(g1.grab_id().starts_with("grab_"));
    assert!(!has_active_focus_grab());

    g1.set_active(true);
    g2.set_active(true);
    assert!(has_active_focus_grab());
    assert_eq!(focus_grab_count(), 2);

    assert!(clear_top_focus_grab());
    assert_eq!(&*order.borrow(), &["g2"]);
    assert!(!g2.is_active());
    assert!(g1.is_active());
    assert_eq!(focus_grab_count(), 1);

    drop(g1);
    assert_eq!(focus_grab_count(), 0);
    assert!(!has_active_focus_grab());
    assert!(!clear_top_focus_grab());

    let mut mgr = FocusGrabManagerState::default();
    let hit = Rc::new(Cell::new(0usize));
    let h1 = Rc::clone(&hit);
    let h2 = Rc::clone(&hit);
    mgr.request_grab("id1".into(), Rc::new(move || h1.set(h1.get() + 1)));
    mgr.request_grab("id1".into(), Rc::new(move || h2.set(h2.get() + 10)));
    assert_eq!(mgr.active_count(), 1);
    mgr.pop_top_grab().unwrap()();
    assert_eq!(hit.get(), 10);
    assert!(!mgr.has_active_grab());
}

#[test]
fn suspend_manager_tracks_sleep_wake_and_timer_generations() {
    use super::suspend::{SuspendEvent, SuspendManagerState};
    use std::cell::RefCell;
    use std::rc::Rc;

    let mut mgr = SuspendManagerState::default();
    assert!(!mgr.is_suspending);
    assert!(mgr.wake_ready);

    let seen = Rc::new(RefCell::new(Vec::<SuspendEvent>::new()));
    let seen_cb = Rc::clone(&seen);
    let listener: Rc<dyn Fn(SuspendEvent)> = Rc::new(move |ev| seen_cb.borrow_mut().push(ev));
    mgr.subscribe(&listener);

    let listeners = mgr.prepare_for_sleep();
    for cb in listeners {
        cb(SuspendEvent::PreparingForSleep);
    }
    assert!(mgr.is_suspending);
    assert!(!mgr.wake_ready);

    let (gen1, listeners) = mgr.waking_up();
    for cb in listeners {
        cb(SuspendEvent::WakingUp);
    }
    assert!(!mgr.is_suspending);
    assert!(!mgr.wake_ready);

    // Stale timer generation after another prepare/wake cycle must not flip wake_ready early.
    let _ = mgr.prepare_for_sleep();
    assert!(!mgr.complete_wake_ready(gen1));
    assert!(!mgr.wake_ready);

    let (gen2, listeners) = mgr.waking_up();
    for cb in listeners {
        cb(SuspendEvent::WakingUp);
    }
    assert!(!mgr.complete_wake_ready(gen1));
    assert!(mgr.complete_wake_ready(gen2));
    assert!(mgr.wake_ready);

    assert_eq!(
        &*seen.borrow(),
        &[
            SuspendEvent::PreparingForSleep,
            SuspendEvent::WakingUp,
            SuspendEvent::WakingUp
        ]
    );

    drop(listener);
    assert!(mgr.prepare_for_sleep().is_empty());
}

#[test]
fn mpris_shared_show_state_syncs_notch_and_dashboard_bidirectionally() {
    let mut rx_notch = super::MprisService::subscribe_show_mpris();
    let mut rx_dash = super::MprisService::subscribe_show_mpris();
    super::MprisService::set_show_mpris(true);
    assert!(*rx_notch.borrow_and_update());
    assert!(*rx_dash.borrow_and_update());

    super::MprisService::set_show_mpris(false);
    assert!(!*rx_notch.borrow_and_update());
    assert!(!*rx_dash.borrow_and_update());

    super::MprisService::set_show_mpris(true);
    assert!(*rx_notch.borrow_and_update());
    assert!(*rx_dash.borrow_and_update());
}

#[test]
fn stale_refresh_snapshot_and_late_artwork_from_previous_player_are_discarded() {
    use super::mpris::{apply_refresh_snapshot, is_current_art_key};

    let mut player_a = player("org.mpris.MediaPlayer2.playerA", true);
    player_a.track.title = "Song A".into();
    player_a.track.position_us = 50_000_000;
    player_a.track.duration_us = 180_000_000;

    let mut player_b = player("org.mpris.MediaPlayer2.playerB", false);
    player_b.track.title = "Song B".into();
    player_b.track.position_us = 10_000_000;
    player_b.track.duration_us = 120_000_000;

    let mut state = MprisState {
        track: player_a.track.clone(),
        player_bus: Some("org.mpris.MediaPlayer2.playerA".into()),
        preferred_bus: Some("org.mpris.MediaPlayer2.playerA".into()),
        players: vec![player_a.clone(), player_b.clone()],
        selection_gen: 1,
    };

    // User switches A -> B (selection_gen bumps to 2).
    state.selection_gen = state.selection_gen.wrapping_add(1);
    state.preferred_bus = Some("org.mpris.MediaPlayer2.playerB".into());
    state.player_bus = Some("org.mpris.MediaPlayer2.playerB".into());
    state.track = player_b.track.clone();

    // Late refresh started at gen=1 (with A still advancing to 55s) must be dropped.
    let mut stale_a = player_a.clone();
    stale_a.track.position_us = 55_000_000;
    assert!(apply_refresh_snapshot(&mut state, vec![stale_a, player_b.clone()], 1).is_none());
    assert_eq!(state.track.dbus_name, "org.mpris.MediaPlayer2.playerB");
    assert_eq!(state.track.position_us, 10_000_000);
    assert!(!state.track.is_playing);

    // Fresh refresh at gen=2 applies B cleanly.
    let mut fresh_b = player_b.clone();
    fresh_b.track.position_us = 10_500_000;
    let applied = apply_refresh_snapshot(&mut state, vec![player_a.clone(), fresh_b], 2);
    assert!(applied.is_some());
    assert_eq!(state.track.dbus_name, "org.mpris.MediaPlayer2.playerB");
    assert_eq!(state.track.position_us, 10_500_000);

    // Switch back B -> A (gen=3); stale gen=2 snapshot must be dropped.
    state.selection_gen = state.selection_gen.wrapping_add(1);
    state.preferred_bus = Some("org.mpris.MediaPlayer2.playerA".into());
    state.player_bus = Some("org.mpris.MediaPlayer2.playerA".into());
    state.track = player_a.track.clone();
    assert!(
        apply_refresh_snapshot(&mut state, vec![player_a.clone(), player_b.clone()], 2).is_none()
    );
    assert_eq!(state.track.dbus_name, "org.mpris.MediaPlayer2.playerA");
    assert!(state.track.is_playing);

    // Late artwork fetch from player A must not overwrite player B's key or cleared state.
    assert!(is_current_art_key(
        Some("file:///b.jpg#1"),
        "file:///b.jpg#1"
    ));
    assert!(!is_current_art_key(
        Some("file:///b.jpg#1"),
        "file:///a.jpg#1"
    ));
    assert!(!is_current_art_key(None, "file:///a.jpg#1"));
}
