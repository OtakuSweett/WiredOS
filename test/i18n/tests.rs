use super::*;

#[test]
fn resolves_auto_language_like_qml_i18n() {
    assert_eq!(
        resolve_language_with("auto", &[Some("es_MX.UTF-8"), Some("en_US.UTF-8")]),
        "es"
    );
    assert_eq!(
        resolve_language_with(
            "auto",
            &[Some("C.UTF-8"), Some("POSIX"), Some("ru_RU.UTF-8")]
        ),
        "ru"
    );
    assert_eq!(resolve_language_with("auto", &[Some("fr_FR.UTF-8")]), "en");
    assert_eq!(resolve_language_with("es", &[Some("en_US.UTF-8")]), "es");
}

#[test]
fn available_languages_keeps_file_order() {
    let langs = available_languages();
    let keys: Vec<&str> = langs.iter().map(|(k, _)| k.as_str()).collect();
    assert_eq!(keys, ["en", "ru", "es"]);
    assert_eq!(langs[0].1, "English");
    assert_eq!(langs[1].1, "Русский");
    assert_eq!(langs[2].1, "Español");
}

#[test]
fn detect_system_language_reads_env_like_qml() {
    // Same raw detection as `resolve_language`'s auto branch (the env of
    // the test runner decides; just assert the fallback contract).
    let detected = detect_system_language();
    assert_eq!(detected.len(), 2);
    assert!(detected.chars().all(|c| c.is_ascii_lowercase()));
}

#[test]
fn translates_tools_keys_with_exact_en_es_strings_and_humanize_fallback() {
    assert_eq!(t_for_lang("en", "tools.screenshot"), "Screenshot");
    assert_eq!(
        t_for_lang("en", "tools.screenshot_directory"),
        "Open Screenshots"
    );
    assert_eq!(
        t_for_lang("en", "tools.screenrecord_start"),
        "Screen Recorder"
    );
    assert_eq!(
        t_for_lang("en", "tools.screenrecord_stop"),
        "Stop Recording"
    );
    assert_eq!(
        t_for_lang("en", "tools.screenrecord_directory"),
        "Open Recordings"
    );
    assert_eq!(t_for_lang("en", "tools.color_picker"), "Color Picker");
    assert_eq!(t_for_lang("en", "tools.ocr"), "OCR");
    assert_eq!(t_for_lang("en", "tools.qr"), "QR Code");
    assert_eq!(t_for_lang("en", "tools.google_lens"), "Google Lens");
    assert_eq!(t_for_lang("en", "tools.mirror"), "Mirror");

    assert_eq!(t_for_lang("es", "tools.screenshot"), "Captura de pantalla");
    assert_eq!(
        t_for_lang("es", "tools.screenrecord_stop"),
        "Detener grabación"
    );
    assert_eq!(t_for_lang("unknown", "tools.color_picker"), "Color Picker");
    assert_eq!(humanize("tools.some_unknown_key"), "Some unknown key");
}
