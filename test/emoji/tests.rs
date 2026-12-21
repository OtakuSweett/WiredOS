use super::EmojiEngine;
use std::fs;

#[test]
fn searches_emoji_by_name_slug_and_group() {
    let path = std::env::temp_dir().join(format!("wiredos-emoji-{}.json", std::process::id()));
    fs::write(&path, r#"{
        "😀": {"name":"Grinning Face","slug":"grinning-face","group":"Smileys","skin_tone_support":false},
        "🐈": {"name":"Cat","slug":"cat","group":"Animals","skin_tone_support":false}
    }"#).unwrap();
    let engine = EmojiEngine::new(&path);
    assert_eq!(engine.search("grin", 10).first().unwrap().emoji, "😀");
    assert_eq!(engine.search("animals", 10).first().unwrap().emoji, "🐈");
    assert_eq!(engine.list(0, 10).len(), 2);
    let _ = fs::remove_file(path);
}
