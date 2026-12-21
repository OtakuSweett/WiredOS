use super::*;

#[test]
fn commit_trimmed_matches_prefix_row_rules() {
    // Same raw value → no edit.
    assert_eq!(commit_trimmed("cc", "cc"), None);
    // Different raw (even when the trim equals) → emits the trim.
    assert_eq!(commit_trimmed(" cc ", "cc"), Some("cc".to_string()));
    // Empty or whitespace-only → dropped.
    assert_eq!(commit_trimmed("", "cc"), None);
    assert_eq!(commit_trimmed("   ", "cc"), None);
    // Normal edit.
    assert_eq!(commit_trimmed("ee", "cc"), Some("ee".to_string()));
}

#[test]
fn detected_language_name_falls_back_to_code() {
    assert_eq!(detected_language_name("en"), "English");
    assert_eq!(detected_language_name("ru"), "Русский");
    assert_eq!(detected_language_name("es"), "Español");
    assert_eq!(detected_language_name("xx"), "xx");
}
