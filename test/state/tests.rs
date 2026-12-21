use super::{clear_at, get_at, merge_at, parse_systray_hidden, set_at};
use serde_json::json;
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

static TEST_SEQUENCE: AtomicU64 = AtomicU64::new(0);

fn test_path() -> PathBuf {
    std::env::temp_dir().join(format!(
        "wiredos-state-test-{}-{}.json",
        std::process::id(),
        TEST_SEQUENCE.fetch_add(1, Ordering::Relaxed)
    ))
}

fn remove_state_and_lock(path: &PathBuf) {
    let _ = fs::remove_file(path);
    let mut lock_name = path.file_name().unwrap().to_os_string();
    lock_name.push(".lock");
    let _ = fs::remove_file(path.with_file_name(lock_name));
}

#[test]
fn state_updates_preserve_other_keys_and_json_types() {
    let path = test_path();
    set_at(
        &path,
        "lastPlayerDbusName",
        json!("org.mpris.MediaPlayer2.vlc"),
    )
    .unwrap();
    set_at(&path, "panel", json!({"open": true})).unwrap();
    let state = get_at(&path).unwrap();
    assert_eq!(state["lastPlayerDbusName"], "org.mpris.MediaPlayer2.vlc");
    assert_eq!(state["panel"]["open"], true);
    remove_state_and_lock(&path);
}

#[test]
fn state_rejects_empty_keys_and_non_object_documents() {
    let path = test_path();
    assert!(set_at(&path, "", json!(1)).is_err());
    fs::write(&path, "[]").unwrap();
    assert!(get_at(&path).is_err());
    remove_state_and_lock(&path);
}

#[test]
fn state_merge_preserves_keys_not_present_in_the_update() {
    let path = test_path();
    set_at(
        &path,
        "lastPlayerDbusName",
        json!("org.mpris.MediaPlayer2.vlc"),
    )
    .unwrap();
    let merged = merge_at(&path, json!({"systrayHidden": ["foo"]})).unwrap();
    assert_eq!(merged["lastPlayerDbusName"], "org.mpris.MediaPlayer2.vlc");
    assert_eq!(merged["systrayHidden"][0], "foo");
    remove_state_and_lock(&path);
}

#[test]
fn concurrent_state_writes_keep_every_key() {
    let path = test_path();
    let workers = (0..8)
        .map(|index| {
            let path = path.clone();
            std::thread::spawn(move || set_at(&path, &format!("key-{index}"), json!(index)))
        })
        .collect::<Vec<_>>();
    for worker in workers {
        worker.join().unwrap().unwrap();
    }
    let state = get_at(&path).unwrap();
    for index in 0..8 {
        assert_eq!(state[format!("key-{index}")], index);
    }
    remove_state_and_lock(&path);
}

#[test]
fn state_clear_and_systray_hidden_array_guard_match_state_service_qml_1_to_1() {
    let path = test_path();
    set_at(&path, "systrayHidden", json!(["nm-applet", "blueman"])).unwrap();
    assert_eq!(
        parse_systray_hidden(get_at(&path).unwrap().get("systrayHidden")),
        vec!["nm-applet".to_string(), "blueman".to_string()]
    );
    assert!(parse_systray_hidden(Some(&json!("not-an-array"))).is_empty());
    assert!(parse_systray_hidden(None).is_empty());

    let cleared = clear_at(&path).unwrap();
    assert_eq!(cleared, json!({}));
    assert_eq!(get_at(&path).unwrap(), json!({}));
    remove_state_and_lock(&path);
}
