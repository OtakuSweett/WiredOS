use super::*;

#[test]
fn keystore_crud_enforces_0600_permissions_and_matches_qml_1_to_1() {
    let base = std::env::temp_dir().join(format!("wiredos-keystore-{}", std::process::id()));
    let _ = fs::remove_dir_all(&base);
    let path = base.join("keystore.json");

    let mut ks = KeyStore::open_at(path.clone());
    assert!(ks.list().is_empty());
    assert_eq!(ks.get_key("openai"), "");
    assert!(!ks.has_key("openai"));
    assert!(ks.set_key("", "k", "", "").is_err());

    ks.set_key("openai", "sk-test-123", "https://api.example/v1", "")
        .unwrap();
    assert!(ks.has_key("openai"));
    assert_eq!(ks.get_key("openai"), "sk-test-123");
    assert_eq!(ks.get_endpoint("openai"), "https://api.example/v1");
    assert_eq!(ks.get_custom_curl("openai"), "");

    let mode = fs::metadata(&path).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode, 0o600);

    let reloaded = KeyStore::open_at(path.clone());
    let list = reloaded.list();
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].provider, "openai");
    assert_eq!(list[0].api_key, "sk-test-123");

    assert!(ks.delete_key("openai").unwrap());
    assert!(!ks.has_key("openai"));
    assert!(ks.list().is_empty());

    let _ = fs::remove_dir_all(&base);
}
