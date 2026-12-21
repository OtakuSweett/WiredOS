use super::*;

#[test]
fn unavailable_shape_is_stable() {
    let v = unavailable();
    assert_eq!(v["available"], false);
    assert!(v["default_zone"].is_null());
    assert_eq!(v["active_zones"].as_array().map(|a| a.len()), Some(0));
    assert_eq!(v["version"], "");
}

#[test]
fn status_degrades_without_firewalld() {
    // En este host firewalld no está instalado: la respuesta debe tener
    // el shape documentado (available false) o available true con las
    // claves completas — nunca un panic ni un shape roto.
    let v = firewall_status();
    let available = v["available"].as_bool().unwrap_or(false);
    assert!(v.get("default_zone").is_some());
    assert!(v.get("active_zones").is_some());
    assert!(v.get("version").is_some());
    if available {
        assert!(v["default_zone"].is_string());
    } else {
        assert!(v["default_zone"].is_null());
    }
}
