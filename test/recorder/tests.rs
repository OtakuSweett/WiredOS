use super::*;

#[test]
fn parses_qml_region_strings_including_negative_origins() {
    assert_eq!(parse_region("800x600+10+20"), Ok((10, 20, 800, 600)));
    assert_eq!(parse_region("800x600-1920+0"), Ok((-1920, 0, 800, 600)));
    assert_eq!(parse_region("10x10-5-7"), Ok((-5, -7, 10, 10)));
    assert!(parse_region("0x10+0+0").is_err());
    assert!(parse_region("garbage").is_err());
    assert!(parse_region("10x10+5").is_err());
}

#[test]
fn start_params_follow_qml_contract() {
    let params = StartParams::from_json(&json!({
        "mode": "region", "region": "100x50+3+4", "audioOut": true,
        "audioIn": false, "framerate": 60, "output": "DP-2"
    }))
    .unwrap();
    assert_eq!(params.region, Some((3, 4, 100, 50)));
    assert!(params.audio_out && !params.audio_in);
    assert_eq!(params.framerate, 60);
    assert!(StartParams::from_json(&json!({"mode": "region"})).is_err());
    assert_eq!(
        StartParams::from_json(&json!({"mode": "screen", "framerate": 0}))
            .unwrap()
            .framerate,
        1
    );
}

#[test]
fn dimensions_are_forced_even() {
    assert_eq!((even(1921), even(1081), even(1)), (1920, 1080, 2));
}

#[test]
fn pipeline_wires_audio_only_when_requested() {
    let none = pipeline_description("x264enc", 64, 48, 30, "/tmp/a.mp4", false, false);
    assert!(none.contains("width=64,height=48,framerate=30/1"));
    assert!(!none.contains("pulsesrc"));
    let both = pipeline_description("x264enc", 64, 48, 30, "/tmp/a.mp4", true, true);
    assert!(both.contains("@DEFAULT_MONITOR@") && both.contains("@DEFAULT_SOURCE@"));
    assert!(both.contains("audiomixer"));
    let mic = pipeline_description("x264enc", 64, 48, 30, "/tmp/a.mp4", false, true);
    assert!(mic.contains("@DEFAULT_SOURCE@") && !mic.contains("@DEFAULT_MONITOR@"));
}

#[test]
fn live_video_queues_are_bounded_and_do_not_block_at_capture_rate() {
    let direct = pipeline_description("x264enc", 1920, 1080, 60, "/tmp/a.mp4", false, false);
    assert!(direct.contains("block=false max-buffers=1 leaky-type=downstream"));
    assert!(
        direct
            .contains("queue max-size-buffers=1 max-size-bytes=0 max-size-time=0 leaky=downstream")
    );

    let portal = portal_pipeline_description("x264enc", 9, 42, "/tmp/a.mp4", false, false);
    assert!(
        portal
            .contains("queue max-size-buffers=1 max-size-bytes=0 max-size-time=0 leaky=downstream")
    );
}

/// Needs a live Wayland session with wlr-screencopy: `cargo test -- --ignored`.
#[test]
#[ignore]
fn records_the_live_screen() {
    let params = StartParams::from_json(&json!({"mode": "screen", "framerate": 15})).unwrap();
    let done = Arc::new(AtomicBool::new(false));
    let flag = Arc::clone(&done);
    let publish: Publisher = Arc::new(move |event| {
        if event["data"]["recording"] == json!(false) {
            flag.store(true, Ordering::SeqCst);
        }
    });
    let started = start(&params, publish).expect("start");
    let path = started["path"].as_str().unwrap().to_string();
    std::thread::sleep(Duration::from_secs(3));
    assert_eq!(status()["recording"], json!(true));
    stop().unwrap();
    for _ in 0..200 {
        if done.load(Ordering::SeqCst) {
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    assert!(done.load(Ordering::SeqCst), "recorder never finished");
    assert_eq!(status()["error"], json!(""));
    let size = std::fs::metadata(&path).unwrap().len();
    let _ = std::fs::remove_file(&path);
    assert!(size > 2000, "recording too small: {size}");
}

#[test]
fn encoder_candidates_try_nvidia_and_vaapi_before_software() {
    let hd = encoders_for(1920, 1080);
    assert!(hd[0].starts_with("nvh264enc"));
    assert!(hd.iter().any(|encoder| encoder.starts_with("vah264enc")));
    assert!(hd.iter().any(|encoder| encoder.starts_with("vaapih264enc")));
    assert!(
        hd.iter()
            .position(|encoder| encoder.starts_with("vah264enc"))
            < hd.iter().position(|encoder| encoder.starts_with("x264enc"))
    );
    let tiny = encoders_for(64, 48);
    assert!(!tiny.iter().any(|encoder| encoder.starts_with("nvh264enc")));
    assert!(tiny[0].starts_with("vah264enc"));
}

#[test]
fn portal_pipeline_wires_pipewiresrc_and_audio_when_requested() {
    let p = portal_pipeline_description("nvh264enc", 9, 42, "/tmp/p.mp4", true, false);
    assert!(p.contains("pipewiresrc name=pwsrc fd=9 path=42"));
    assert!(p.contains("@DEFAULT_MONITOR@"));
    assert_eq!(sanitize_dbus_sender(":1.234"), "1_234");
}

#[test]
fn status_reports_idle_when_not_recording() {
    assert_eq!(status()["recording"], json!(false));
    assert!(stop().is_err());
    assert!(stop_and_wait(Duration::from_millis(50)));
}
