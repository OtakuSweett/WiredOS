use super::{AppManager, AppUsageRecord, DAY_IN_MS};
use std::collections::HashMap;

#[test]
fn usage_tracker_scoring_top_apps_and_90_day_pruning_match_qml_1_to_1() {
    let now = 1_700_000_000_000u64;
    let recent = AppUsageRecord {
        count: 3,
        last_used: now,
    };
    let expected = 200.0 + (4.0_f64.ln() * 20.0);
    assert!((AppManager::calculate_score_f64(&recent, now) - expected).abs() < 1e-9);

    let seven_days_old = AppUsageRecord {
        count: 1,
        last_used: now - 7 * DAY_IN_MS,
    };
    let expected_7d = 200.0 * (-1.0_f64).exp() + (2.0_f64.ln() * 20.0);
    assert!((AppManager::calculate_score_f64(&seven_days_old, now) - expected_7d).abs() < 1e-9);

    let path = std::env::temp_dir().join(format!(
        "wiredos-usage-test-{}-{}.json",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let mut data = HashMap::new();
    data.insert("fresh.desktop".to_string(), recent);
    data.insert(
        "stale.desktop".to_string(),
        AppUsageRecord {
            count: 10,
            last_used: now - 91 * DAY_IN_MS,
        },
    );
    let mut mgr = AppManager {
        apps: Vec::new(),
        usage_path: path.clone(),
        usage_data: data,
    };
    assert_eq!(mgr.top_apps_at(1, now)[0].app_id, "fresh.desktop");
    assert!(mgr.prune_old_entries_at(now));
    assert!(!mgr.usage_data.contains_key("stale.desktop"));
    assert!(mgr.usage_data.contains_key("fresh.desktop"));
    assert!(!mgr.prune_old_entries_at(now));
    let _ = std::fs::remove_file(path);
}
