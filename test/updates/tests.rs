use super::{
    EIGHT_HOURS_MS, ONE_HOUR_MS, evaluate_update_check, extract_latest_tag_from_github_json,
    is_newer_version, load_cache_at, save_cache_at,
};

#[test]
fn update_service_semver_tags_cache_and_dedup_match_qml_1_to_1() {
    assert!(is_newer_version("2.1.0", "2.0.9"));
    assert!(is_newer_version("v1.2.3.1", "1.2.3"));
    assert!(!is_newer_version("1.2.0", "1.2.0"));
    assert!(!is_newer_version("1.1.9", "1.2.0"));

    let tag = extract_latest_tag_from_github_json(r#"[{"name":"v3.4.5"}]"#).unwrap();
    assert_eq!(tag, "3.4.5");

    let cache_file = std::env::temp_dir().join(format!(
        "wiredos-update-test-{}-{}.json",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let mut cache = load_cache_at(&cache_file, 10_000.0);
    assert_eq!(cache.next_check_time, 10_000.0);

    // Newer version with empty history notifies & advances nextCheckTime by 1h.
    let notify = evaluate_update_check(&mut cache, Some("3.4.5"), "3.4.0", false, 10_000.0);
    assert_eq!(notify.as_deref(), Some("3.4.5"));
    assert_eq!(cache.last_detected_version, "3.4.5");
    assert_eq!(cache.next_check_time, 10_000.0 + ONE_HOUR_MS);

    // Same version when notification IS already in history must NOT re-notify.
    let supressed = evaluate_update_check(&mut cache, Some("3.4.5"), "3.4.0", true, 20_000.0);
    assert_eq!(supressed, None);

    // User dismissed notification from history -> re-notifies for same version.
    let renote = evaluate_update_check(&mut cache, Some("3.4.5"), "3.4.0", false, 30_000.0);
    assert_eq!(renote.as_deref(), Some("3.4.5"));

    // "Maybe later" 8-hour snooze persists and prevents overriding future nextCheckTime > now.
    cache.next_check_time = 30_000.0 + EIGHT_HOURS_MS;
    save_cache_at(&cache_file, &cache);
    let reloaded = load_cache_at(&cache_file, 40_000.0);
    assert_eq!(reloaded.next_check_time, 30_000.0 + EIGHT_HOURS_MS);
    let _ = std::fs::remove_file(cache_file);
}
