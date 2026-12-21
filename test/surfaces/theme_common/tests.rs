use super::*;

#[test]
fn sr_name_round_trip_matches_qml() {
    assert_eq!(sr_name_to_id("srPrimaryFocus"), "primaryfocus");
    assert_eq!(sr_name_to_id("srBg"), "bg");
    assert_eq!(variant_to_sr_name("bg"), "srBg");
    assert_eq!(variant_to_sr_name("primaryfocus"), "srPrimaryfocus");
    assert_eq!(variant_to_sr_name("barbg"), "srBarbg");
}

#[test]
fn default_gradient_key_map_matches_qml() {
    assert_eq!(
        default_gradient("barbg"),
        vec![("surfaceDim".to_string(), 0.0)]
    );
    assert_eq!(
        default_gradient("primaryfocus"),
        vec![("overPrimaryContainer".to_string(), 0.0)]
    );
    assert_eq!(
        default_gradient("unknown"),
        vec![("surface".to_string(), 0.0)]
    );
    assert_eq!(
        default_gradient("srCommon"),
        vec![("surface".to_string(), 0.0)]
    );
}

#[test]
fn expand_tilde_matches_qml() {
    assert_eq!(expand_tilde(""), "");
    assert_eq!(expand_tilde("/abs/path"), "/abs/path");
    assert_eq!(
        expand_tilde("~/x"),
        format!("{}/x", crate::shared::paths::home_dir().to_string_lossy())
    );
}

#[test]
fn color_names_list_is_complete() {
    let names = available_color_names();
    assert_eq!(names.len(), 83);
    assert_eq!(names[0], "background");
    assert_eq!(names[82], "overWhiteContainer");
}
