use super::*;

#[test]
fn toml_writer_matches_axctl_schema_colors_workspace_style_and_gamemode_1_to_1() {
    assert_eq!(workspace_animation_style("top"), "slidefade 20%");
    assert_eq!(workspace_animation_style("bottom"), "slidefade 20%");
    assert_eq!(workspace_animation_style("left"), "slidefadevert 20%");
    assert_eq!(workspace_animation_style("right"), "slidefadevert 20%");

    let mut palette = serde_json::Map::new();
    palette.insert("primary".into(), serde_json::json!("#dcb9f8"));
    palette.insert("shadow".into(), serde_json::json!("#112233"));
    assert_eq!(
        resolve_color_name("primary", &palette, None, "rgb(87abf8)"),
        "rgb(dcb9f8)"
    );
    assert_eq!(
        resolve_color_name("missingColor", &palette, None, "rgb(87abf8)"),
        "rgb(87abf8)"
    );

    let mut comp = serde_json::Map::new();
    comp.insert("gapsIn".into(), serde_json::json!(3));
    comp.insert("gapsOut".into(), serde_json::json!(6));
    comp.insert("shadowColor".into(), serde_json::json!("shadow"));
    comp.insert("shadowOpacity".into(), serde_json::json!(0.5));
    let mut bar = serde_json::Map::new();
    bar.insert("position".into(), serde_json::json!("left"));
    let kb = serde_json::json!({
        "wiredos": {
            "launcher": {
                "modifiers": ["SUPER"],
                "key": "Space",
                "action": { "id": "wiredos.launcher" }
            }
        }
    });

    let input = build_input_value(
        &comp,
        &serde_json::Map::new(),
        &bar,
        &palette,
        "master",
        &kb,
        false,
    );
    let toml = render_axctl_toml(&input);
    assert!(toml.contains("hyprland = \"hyprland.lua\""));
    assert!(toml.contains("inner = 3\nouter = 6"));
    assert!(toml.contains("active_color = \"rgb(dcb9f8)\""));
    assert!(toml.contains("workspace_style = \"slidefadevert 20%\""));
    assert!(toml.contains("layout = \"master\""));
    // with the palette color's own alpha — NOT scaled by shadowOpacity.
    assert!(
        toml.contains("[appearance.shadow]\nenabled = true\nsize = 8\ncolor = \"rgb(112233)\"")
    );
    assert!(toml.contains("[[keybinds]]\nmodifiers = [\"SUPER\"]\nkey = \"Space\"\ndispatcher = \"exec\"\nargument = \"wiredos run launcher\"\nflags = \"r\"\nenabled = true"));
    assert!(toml.contains("namespace = \"^wiredos(:.*)?$\""));

    let gm_input = build_input_value(
        &comp,
        &serde_json::Map::new(),
        &bar,
        &palette,
        "master",
        &kb,
        true,
    );
    let gm_toml = render_axctl_toml(&gm_input);
    assert!(gm_toml.contains("[appearance.gaps]\ninner = 0\nouter = 0"));
    assert!(gm_toml.contains("width = 1"));
    assert!(gm_toml.contains("rounding = 0"));
    assert!(gm_toml.contains("[appearance.animations]\nenabled = false"));
}
