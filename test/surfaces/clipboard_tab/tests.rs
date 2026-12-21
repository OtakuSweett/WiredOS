//! variantes y búsqueda).
//!

// Tests (pure helpers)

use super::*;

fn item(json: serde_json::Value) -> ClipItem {
    ClipItem::from_json(&json).expect("valid item")
}

#[test]
fn from_json_tolerates_list_and_search_shapes() {
    let list = serde_json::json!({
        "id": "7", "preview": "hello", "fullContent": "hello",
        "mime": "text/plain", "isImage": false, "isFile": false,
        "hash": "abc", "size": 42, "createdAt": 1700000000000i64,
        "pinned": true, "alias": "greting", "displayIndex": 0
    });
    let it = item(list);
    assert_eq!(it.mime, "text/plain");
    assert_eq!(it.hash, "abc");
    assert_eq!(it.size, 42);
    assert!(it.pinned);

    let search = serde_json::json!({
        "id": "8", "preview": "https://x.dev", "isImage": false,
        "isFile": false, "icon": "link", "mimeType": "text/uri-list",
        "pinned": false, "alias": "", "createdAt": 1, "displayIndex": 1
    });
    let it2 = item(search);
    assert_eq!(it2.mime, "text/uri-list");
    assert_eq!(it2.icon, "link");
    assert_eq!(it2.size, 0);
}

#[test]
fn display_text_variants() {
    let plain = item(serde_json::json!({"id": "1", "preview": "line1\nline2"}));
    assert_eq!(plain.display_text(false), "line1 line2");
    let long = item(serde_json::json!({"id": "2", "preview": "abcdefghijkmnopqrstuvwxyz"}));
    assert_eq!(
        long.display_text(true),
        "Delete \"abcdefghijkmnopqrstu...\"?"
    );
    let img = item(serde_json::json!({"id": "3", "preview": "[Image]", "isImage": true}));
    assert_eq!(img.display_text(false), "Image");
    let aliased =
        item(serde_json::json!({"id": "4", "preview": "p", "alias": "a", "isImage": true}));
    assert_eq!(aliased.display_text(false), "a");
}

#[test]
fn search_matches_preview_or_alias() {
    let it = item(serde_json::json!({"id": "1", "preview": "Hello World", "alias": "saludo"}));
    assert!(item_matches(&it, "hello"));
    assert!(item_matches(&it, "SALUDO".to_lowercase().as_str()));
    assert!(item_matches(&it, ""));
    assert!(!item_matches(&it, "xyz"));
}

#[test]
fn option_order_and_open_presence() {
    let text = item(serde_json::json!({"id": "1", "preview": "hi"}));
    let keys: Vec<&str> = option_labels(&text).iter().map(|(k, _, _)| *k).collect();
    assert_eq!(
        keys,
        [
            "common.copy",
            "clipboard.pin",
            "clipboard.alias",
            "common.delete"
        ]
    );

    let url = item(serde_json::json!({"id": "2", "preview": "https://x.dev", "pinned": true}));
    let keys: Vec<&str> = option_labels(&url).iter().map(|(k, _, _)| *k).collect();
    assert_eq!(
        keys,
        [
            "common.copy",
            "common.open",
            "clipboard.unpin",
            "clipboard.alias",
            "common.delete"
        ]
    );
    let kinds: Vec<&str> = option_labels(&url).iter().map(|(_, _, k)| *k).collect();
    assert_eq!(kinds.last().copied(), Some("error"));
    assert_eq!(kinds[3], "secondary");
}

#[test]
fn relative_time_buckets() {
    let now = 1_700_000_000_000i64;
    assert_eq!(
        relative_time(now - 30_000, now),
        i18n::t("clipboard.just_now")
    );
    assert_eq!(
        relative_time(now - 5 * 60_000, now),
        i18n::t("clipboard.min_ago").replace("%1", "5")
    );
    assert_eq!(
        relative_time(now - 3 * 3_600_000, now),
        i18n::t("clipboard.hours_ago").replace("%1", "3")
    );
    assert_eq!(
        relative_time(now - 2 * 86_400_000, now),
        i18n::t("clipboard.days_ago").replace("%1", "2")
    );
    assert_eq!(relative_time(0, now), "");
}

#[test]
fn size_and_variant_matrices() {
    assert_eq!(format_size(0), "0 B");
    assert_eq!(format_size(512), "512 B");
    assert_eq!(format_size(1536), "1.5 KB");
    assert_eq!(format_size(5 * 1024 * 1024), "5.0 MB");

    assert_eq!(icon_variant(true, false, false, false), "overerror");
    assert_eq!(icon_variant(false, true, false, false), "oversecondary");
    assert_eq!(icon_variant(false, false, true, false), "primary");
    assert_eq!(icon_variant(false, false, false, true), "overprimary");
    assert_eq!(icon_variant(false, false, false, false), "common");

    assert_eq!(row_bg_variant(false, false, false, false), "transparent");
    assert_eq!(row_bg_variant(false, false, false, true), "primary");
    assert_eq!(row_bg_variant(true, false, false, true), "error");
    assert_eq!(row_bg_variant(false, true, false, true), "secondary");
    assert_eq!(row_bg_variant(false, false, true, true), "pane");

    assert_eq!(LEFT_PANEL_WIDTH, 300);
    assert_eq!(SEARCH_H, 48);
    assert_eq!(row_height(false), 48);
    assert_eq!(row_height(true), 168);

    assert!(is_image_path("/tmp/a.PNG"));
    assert!(is_image_path("file:///x/y.jpeg"));
    assert!(!is_image_path("/tmp/a.txt"));
    assert_eq!(file_path_from_uri("file:///home/u/a.txt"), "/home/u/a.txt");
    assert_eq!(file_path_from_uri("/home/u/b.txt"), "/home/u/b.txt");
}
