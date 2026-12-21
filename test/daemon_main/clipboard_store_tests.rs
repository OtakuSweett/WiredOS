use crate::ClipboardStore;

fn store_with(items: &[&str]) -> ClipboardStore {
    let path = std::env::temp_dir().join(format!(
        "wiredos-clip-store-test-{}-{}.json",
        std::process::id(),
        items.len()
    ));
    let _ = std::fs::remove_file(&path);
    let mut store = ClipboardStore::load(path);
    for text in items {
        store.add(text);
    }
    store
}

#[test]
fn reorder_swap_and_alias_match_qml_service_semantics() {
    // `add()` inserts newest-first: after add a,b,c → [c, b, a] (ids 3,2,1).
    let mut store = store_with(&["a", "b", "c"]);
    let ids: Vec<i64> = store.items.iter().map(|i| i.id).collect();
    assert_eq!(ids, vec![3, 2, 1]);

    // swap positions of id 3 (c) and id 1 (a) → [a, b, c].
    assert!(store.swap_positions("3", "1"));
    let ids: Vec<i64> = store.items.iter().map(|i| i.id).collect();
    assert_eq!(ids, vec![1, 2, 3]);

    // Same-id or unknown-id swaps are no-ops.
    assert!(!store.swap_positions("1", "1"));
    assert!(!store.swap_positions("1", "99"));

    // reorder: move id 2 (b, at position 1) to index 0 → [b, a, c].
    assert!(store.reorder("2", 0));
    let ids: Vec<i64> = store.items.iter().map(|i| i.id).collect();
    assert_eq!(ids, vec![2, 1, 3]);

    // Out-of-range index clamps to the end: id 1 (a) → last.
    assert!(store.reorder("1", 99));
    let ids: Vec<i64> = store.items.iter().map(|i| i.id).collect();
    assert_eq!(ids, vec![2, 3, 1]);

    // Unknown id is a no-op.
    assert!(!store.reorder("99", 0));

    assert!(store.set_alias("2", "work laptop"));
    assert_eq!(
        store.items.iter().find(|i| i.id == 2).unwrap().alias,
        "work laptop"
    );
    assert!(store.set_alias("2", ""));
    assert_eq!(store.items.iter().find(|i| i.id == 2).unwrap().alias, "");
    assert!(!store.set_alias("99", "x"));
}
