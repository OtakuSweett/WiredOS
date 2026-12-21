use super::*;

#[test]
fn idle_monitor_evaluates_enabled_inhibitors_and_wire_events_1_to_1() {
    assert!(!evaluate_effective_idle(true, false, true, false));
    assert!(!evaluate_effective_idle(true, true, true, true));
    assert!(evaluate_effective_idle(true, true, false, true));
    assert!(evaluate_effective_idle(true, true, true, false));
    assert!(!evaluate_effective_idle(false, true, true, false));

    assert_eq!(
        parse_idle_wire_event(IDLE_NOTIFICATION_ID, EXT_IDLE_NOTIFICATION_IDLED_EVENT),
        Some(IdleWireEvent::Idled)
    );
    assert_eq!(
        parse_idle_wire_event(IDLE_NOTIFICATION_ID, EXT_IDLE_NOTIFICATION_RESUMED_EVENT),
        Some(IdleWireEvent::Resumed)
    );
    assert_eq!(parse_idle_wire_event(999, 0), None);

    let pkt_respect = wl_get_idle_notification(
        IDLE_NOTIFIER_ID,
        2,
        IDLE_NOTIFICATION_ID,
        5000,
        SEAT_ID,
        true,
    );
    let hdr_respect = read_u32(&pkt_respect, 4).unwrap();
    assert_eq!(
        (hdr_respect & 0xffff) as u16,
        EXT_IDLE_NOTIFIER_GET_NOTIFICATION
    );

    let pkt_input = wl_get_idle_notification(
        IDLE_NOTIFIER_ID,
        2,
        IDLE_NOTIFICATION_ID,
        5000,
        SEAT_ID,
        false,
    );
    let hdr_input = read_u32(&pkt_input, 4).unwrap();
    assert_eq!(
        (hdr_input & 0xffff) as u16,
        EXT_IDLE_NOTIFIER_GET_INPUT_NOTIFICATION
    );

    let mgr = IdleMonitorManager::new();
    let id = mgr.create(0, true, false);
    assert_eq!(mgr.get(id).unwrap().timeout_ms, 0);
    assert!(mgr.update(id, 3000, false, false));
    assert!(!mgr.get(id).unwrap().respect_inhibitors);
    assert!(mgr.destroy(id));
    assert!(mgr.get(id).is_none());
}

#[test]
fn idle_service_triggers_listeners_and_resumes_in_reverse_order_1_to_1() {
    assert!(should_use_internal_sleep_lock("loginctl lock-session"));
    assert!(should_use_internal_sleep_lock("loginctl lock-sessions"));
    assert!(should_use_internal_sleep_lock("  wiredos lock  "));
    assert!(!should_use_internal_sleep_lock("swaylock"));

    assert_eq!(
        parse_native_idle_action("wiredos brightness 10 -s"),
        Some(NativeIdleAction::BrightnessSave("10".into()))
    );
    assert_eq!(
        parse_native_idle_action("wiredos brightness -r"),
        Some(NativeIdleAction::BrightnessRestore)
    );
    assert_eq!(
        parse_native_idle_action("wiredos screen off"),
        Some(NativeIdleAction::ScreenOff)
    );
    assert_eq!(
        parse_native_idle_action("wiredos suspend"),
        Some(NativeIdleAction::Suspend)
    );

    let listeners = vec![
        IdleListenerSpec {
            timeout: 2,
            on_timeout: Some("first".into()),
            on_resume: Some("undo_first".into()),
        },
        IdleListenerSpec {
            timeout: 3,
            on_timeout: Some("second".into()),
            on_resume: Some("undo_second".into()),
        },
    ];

    let mut engine = IdleServiceState::default();
    assert!(engine.tick_and_collect_triggers(&listeners).is_empty()); // 1s
    assert_eq!(engine.tick_and_collect_triggers(&listeners), vec!["first"]); // 2s
    assert_eq!(engine.tick_and_collect_triggers(&listeners), vec!["second"]); // 3s
    assert!(engine.tick_and_collect_triggers(&listeners).is_empty()); // already triggered

    assert_eq!(
        engine.reset_and_collect_resumes(&listeners),
        vec!["undo_second", "undo_first"]
    );
    assert_eq!(engine.elapsed_idle_secs, 0);
    assert!(engine.triggered_indices.is_empty());
}
