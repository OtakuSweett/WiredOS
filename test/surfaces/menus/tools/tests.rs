use super::*;

#[test]
fn items_match_qml_order_separators_and_i18n_tooltips() {
    let specs = item_specs();
    assert_eq!(specs.len(), 13);
    assert_eq!(specs[0].action, Some(Action::Screenshot));
    assert_eq!(specs[1].action, Some(Action::ScreenshotsDir));
    assert_eq!(specs[2].action, None);
    assert_eq!(specs[3].action, Some(Action::Record));
    assert_eq!(specs[4].action, Some(Action::RecordingsDir));
    assert_eq!(specs[5].action, None);
    assert_eq!(specs[6].action, Some(Action::ColorPicker));
    assert_eq!(specs[7].action, Some(Action::Ocr));
    assert_eq!(specs[8].action, Some(Action::Qr));
    assert_eq!(specs[9].action, Some(Action::Lens));
    assert_eq!(specs[10].action, Some(Action::Mirror));
    assert_eq!(specs[11].action, None);
    assert_eq!(specs[12].action, Some(Action::Vault));

    assert_eq!(resolve_tooltip(&specs[0], false, "en"), "Screenshot");
    assert_eq!(resolve_tooltip(&specs[1], false, "en"), "Open Screenshots");
    assert_eq!(resolve_tooltip(&specs[3], false, "en"), "Screen Recorder");
    assert_eq!(resolve_tooltip(&specs[3], true, "en"), "Stop Recording");
    assert_eq!(resolve_tooltip(&specs[4], false, "en"), "Open Recordings");
    assert_eq!(resolve_tooltip(&specs[6], false, "en"), "Color Picker");
    assert_eq!(resolve_tooltip(&specs[7], false, "en"), "OCR");
    assert_eq!(resolve_tooltip(&specs[8], false, "en"), "QR Code");
    assert_eq!(resolve_tooltip(&specs[9], false, "en"), "Google Lens");
    assert_eq!(resolve_tooltip(&specs[10], false, "en"), "Mirror");
    assert_eq!(resolve_tooltip(&specs[12], false, "en"), "KeePass Vault");

    assert_eq!(resolve_tooltip(&specs[3], true, "es"), "Detener grabación");
    assert_eq!(resolve_tooltip(&specs[12], false, "es"), "KeePass Vault");
}

#[test]
fn next_valid_skips_separators_and_wraps() {
    let specs = item_specs();
    assert_eq!(next_valid(&specs, 1, 1), 3);
    assert_eq!(next_valid(&specs, 3, -1), 1);
    assert_eq!(next_valid(&specs, 10, 1), 12);
    assert_eq!(next_valid(&specs, 12, 1), 0);
    assert_eq!(next_valid(&specs, 0, -1), 12);
}

#[test]
fn formats_recording_duration_like_screenrecorder_qml() {
    assert_eq!(format_duration(0), "00:00");
    assert_eq!(format_duration(5_900), "00:05");
    assert_eq!(format_duration(65_000), "01:05");
    assert_eq!(format_duration(3_661_000), "01:01:01");
}

#[test]
fn highlight_uses_error_variant_only_when_recording_is_selected() {
    let specs = item_specs();
    assert_eq!(
        highlight_variant_for(&specs, 3, false),
        HighlightVariant::Primary
    );
    assert_eq!(
        highlight_variant_for(&specs, 3, true),
        HighlightVariant::Error
    );
    assert_eq!(
        highlight_variant_for(&specs, 0, true),
        HighlightVariant::Primary
    );
}
