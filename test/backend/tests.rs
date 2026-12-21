use super::{
    StateClientCache, SubscriptionEvent, format_rpc_request, format_subscribe_request,
    parse_subscription_event_line,
};

#[test]
fn rpc_and_subscription_protocol_match_backend_service_qml_1_to_1() {
    let req = format_rpc_request(7, "volume.get", &serde_json::json!({}));
    let parsed: serde_json::Value = serde_json::from_str(req.trim()).unwrap();
    assert_eq!(parsed["id"], 7);
    assert_eq!(parsed["method"], "volume.get");

    let sub = format_subscribe_request(1, &["compositor".into(), "hypr".into()]);
    let parsed_sub: serde_json::Value = serde_json::from_str(sub.trim()).unwrap();
    assert_eq!(parsed_sub["method"], "subscribe");
    assert_eq!(
        parsed_sub["params"]["services"],
        serde_json::json!(["compositor", "hypr"])
    );

    // Ack lines without `.service` are ignored cleanly
    assert_eq!(
        parse_subscription_event_line(r#"{"id":1,"result":"subscribed"}"#, &[]),
        None
    );

    // Prefix filter `"compositor"` matches `"compositor.state"` & exact `"network.state"`
    let ev_line = r#"{"id":1,"result":{"service":"compositor.state","data":{"ok":true}}}"#;
    assert_eq!(
        parse_subscription_event_line(ev_line, &["compositor".into()]),
        Some(SubscriptionEvent {
            service: "compositor.state".into(),
            data: serde_json::json!({ "ok": true }),
        })
    );
    assert_eq!(
        parse_subscription_event_line(ev_line, &["network".into()]),
        None
    );
}

#[test]
fn state_client_cache_matches_state_service_qml_init_and_guards() {
    let mut cache = StateClientCache::default();
    assert!(!cache.set("blocked", serde_json::json!(1)));
    assert!(!cache.initialized);

    assert!(cache.apply_loaded(serde_json::json!({
        "systrayHidden": ["tray-a"],
        "count": 3
    })));
    assert!(!cache.apply_loaded(serde_json::json!({ "count": 4 })));
    assert_eq!(cache.get("count", serde_json::json!(0)), 4);
    assert_eq!(
        cache.get("missing", serde_json::json!("fallback")),
        "fallback"
    );
    assert!(cache.set("theme", serde_json::json!("dark")));
    assert_eq!(cache.get("theme", serde_json::Value::Null), "dark");

    cache.clear();
    assert_eq!(cache.get("theme", serde_json::json!("none")), "none");
}
