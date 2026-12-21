use super::*;
use serde_json::json;

#[test]
fn summary_accepts_documented_available_shape() {
    let payload = json!({
        "available": true,
        "default_zone": "public",
        "active_zones": ["public", "block"],
        "version": "2.1.1"
    });
    let summary = firewall_summary(&payload).expect("available payload");
    assert_eq!(summary.0, "public");
    assert_eq!(summary.1, vec!["public".to_string(), "block".to_string()]);
    assert_eq!(summary.2, "2.1.1");
}

#[test]
fn summary_rejects_unavailable_and_malformed_payloads() {
    // Shape de degradación del daemon.
    assert!(
        firewall_summary(&json!({
            "available": false,
            "default_zone": Value::Null,
            "active_zones": [],
            "version": ""
        }))
        .is_none()
    );
    // Malformados / incompletos: nunca panic.
    assert!(firewall_summary(&json!({})).is_none());
    assert!(firewall_summary(&json!({"available": "yes"})).is_none());
    assert!(firewall_summary(&json!({"available": true})).is_none());
    assert!(firewall_summary(&json!({"available": true, "default_zone": 7})).is_none());
    assert!(firewall_summary(&Value::Null).is_none());
}

#[test]
fn summary_tolerates_missing_version_and_non_string_zones() {
    let payload = json!({
        "available": true,
        "default_zone": "home",
        "active_zones": ["home", 42, "work"],
        "version": null
    });
    let summary = firewall_summary(&payload).expect("available payload");
    assert_eq!(summary.0, "home");
    // Los no-string se filtran; la versión ausente queda vacía.
    assert_eq!(summary.1, vec!["home".to_string(), "work".to_string()]);
    assert_eq!(summary.2, "");
}

#[test]
fn detail_text_includes_zones_only_when_present() {
    let with_zones = (
        "public".to_string(),
        vec!["public".to_string()],
        "".to_string(),
    );
    let text = firewall_detail_text(&with_zones);
    assert!(text.contains("public"));
    // Sin zonas activas solo se muestra la zona por defecto.
    let no_zones = ("public".to_string(), vec![], "".to_string());
    let text2 = firewall_detail_text(&no_zones);
    assert_eq!(text2.matches("public").count(), 1);
}
