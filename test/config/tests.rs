use super::*;

#[test]
fn test_config_defaults_and_validate() {
    let mut cfg = WiredConfig::default();
    cfg.bar.height = 999;
    cfg.validate();
    assert_eq!(cfg.bar.height, 64);
    assert_eq!(cfg.workspaces.count, 10);

    let pomo = PomodoroConfig::default();
    assert_eq!(pomo.work_time, 1500);
    assert_eq!(pomo.rest_time, 300);
    assert!(!pomo.auto_start);
    assert!(!pomo.sync_spotify);
    let json = serde_json::to_value(&pomo).expect("serialize pomodoro");
    assert_eq!(json["workTime"], 1500);
    assert_eq!(json["restTime"], 300);
    assert_eq!(json["autoStart"], false);
    assert_eq!(json["syncSpotify"], false);

    let bar_zero = serde_json::json!({ "opacity": 0 });
    let bar_one = serde_json::json!({ "opacity": 1 });
    assert!(!WiredConfig::show_background_from_bar_value(
        Some(&bar_zero),
        true
    ));
    assert!(WiredConfig::show_background_from_bar_value(
        Some(&bar_one),
        false
    ));
    assert!(WiredConfig::show_background_from_bar_value(None, true));
}
