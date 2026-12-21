use crate::daemon::keybinds::{build_keybinds_batch, keybinds_config_path};
use crate::shared::hypr_ipc::try_format_color_for_compositor;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

pub const FALLBACK_AXCTL_TOML: &str = "[target]\nhyprland = \"hyprland.lua\"\n";

pub fn axctl_toml_path() -> PathBuf {
    let base = std::env::var_os("XDG_DATA_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")))
        .unwrap_or_else(|| PathBuf::from("/tmp"));
    base.join("wiredos/axctl.toml")
}

pub fn workspace_animation_style(bar_position: &str) -> &'static str {
    if bar_position == "left" || bar_position == "right" {
        "slidefadevert 20%"
    } else {
        "slidefade 20%"
    }
}

pub fn resolve_color_name(
    name: &str,
    palette: &serde_json::Map<String, serde_json::Value>,
    alpha_scale: Option<f64>,
    fallback_rgba: &str,
) -> String {
    try_format_color_for_compositor(name, palette, alpha_scale)
        .unwrap_or_else(|| fallback_rgba.to_string())
}

fn read_json_map(path: &Path) -> serde_json::Map<String, serde_json::Value> {
    fs::read_to_string(path)
        .ok()
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default()
}

pub fn has_user_compositor_or_keybind_config() -> bool {
    let cfg_dir = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
        .unwrap_or_else(|| PathBuf::from("/tmp"))
        .join("wiredos/config");
    cfg_dir.join("compositor.json").is_file() || keybinds_config_path().is_file()
}

/// `bar.json`, `colors.json`, `keybinds.json`), applying GameMode overrides when active.
pub fn gather_input_from_disk(layout: Option<&str>, gamemode: bool) -> serde_json::Value {
    let config_dir = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
        .unwrap_or_else(|| PathBuf::from("/tmp"))
        .join("wiredos/config");
    let comp = read_json_map(&config_dir.join("compositor.json"));
    let theme = read_json_map(&config_dir.join("theme.json"));
    let bar = read_json_map(&config_dir.join("bar.json"));
    let colors_path = std::env::var_os("HOME")
        .map(|h| PathBuf::from(h).join(".cache/wiredos/colors.json"))
        .unwrap_or_else(|| PathBuf::from("/tmp/colors.json"));
    let palette = read_json_map(&colors_path);

    let keybinds = fs::read_to_string(keybinds_config_path())
        .ok()
        .and_then(|raw| serde_json::from_str::<serde_json::Value>(&raw).ok())
        .unwrap_or_else(|| serde_json::json!({ "wiredos": {}, "system": {}, "custom": [] }));

    build_input_value(
        &comp,
        &theme,
        &bar,
        &palette,
        layout.unwrap_or(""),
        &keybinds,
        gamemode,
    )
}

pub fn build_input_value(
    comp: &serde_json::Map<String, serde_json::Value>,
    theme: &serde_json::Map<String, serde_json::Value>,
    bar: &serde_json::Map<String, serde_json::Value>,
    palette: &serde_json::Map<String, serde_json::Value>,
    layout: &str,
    keybinds: &serde_json::Value,
    gamemode: bool,
) -> serde_json::Value {
    let bool_or = |m: &serde_json::Map<String, serde_json::Value>, k: &str, d: bool| {
        m.get(k).and_then(serde_json::Value::as_bool).unwrap_or(d)
    };
    let i64_or = |m: &serde_json::Map<String, serde_json::Value>, k: &str, d: i64| {
        m.get(k).and_then(serde_json::Value::as_i64).unwrap_or(d)
    };
    let f64_or = |m: &serde_json::Map<String, serde_json::Value>, k: &str, d: f64| {
        m.get(k).and_then(serde_json::Value::as_f64).unwrap_or(d)
    };
    let str_or = |m: &serde_json::Map<String, serde_json::Value>, k: &str, d: &str| {
        m.get(k)
            .and_then(serde_json::Value::as_str)
            .unwrap_or(d)
            .to_string()
    };

    let sync_roundness = bool_or(comp, "syncRoundness", true);
    let mut rounding = if sync_roundness {
        i64_or(theme, "roundness", 16)
    } else {
        i64_or(comp, "rounding", 16)
    };

    let sr_bg_border = theme
        .get("srBg")
        .and_then(|v| v.get("border"))
        .and_then(serde_json::Value::as_array);
    let theme_border_color = sr_bg_border
        .and_then(|a| a.first())
        .and_then(serde_json::Value::as_str)
        .unwrap_or("surfaceBright");
    let theme_border_size = sr_bg_border
        .and_then(|a| a.get(1))
        .and_then(serde_json::Value::as_i64)
        .unwrap_or(0);

    let sync_border_width = bool_or(comp, "syncBorderWidth", false);
    let mut border_size = if sync_border_width {
        theme_border_size
    } else {
        i64_or(comp, "borderSize", 2)
    };

    let sync_border_color = bool_or(comp, "syncBorderColor", false);
    let active_first = comp
        .get("activeBorderColor")
        .and_then(serde_json::Value::as_array)
        .and_then(|a| a.first())
        .and_then(serde_json::Value::as_str)
        .unwrap_or("primary");
    let border_token = if sync_border_color {
        theme_border_color
    } else {
        active_first
    };
    let active_rgba = resolve_color_name(border_token, palette, None, "rgb(87abf8)");

    let inactive_first = comp
        .get("inactiveBorderColor")
        .and_then(serde_json::Value::as_array)
        .and_then(|a| a.first())
        .and_then(serde_json::Value::as_str)
        .unwrap_or("surface");
    let inactive_rgba = resolve_color_name(inactive_first, palette, None, "rgb(272937)");

    let sync_shadow_color = bool_or(comp, "syncShadowColor", false);
    let shadow_token = if sync_shadow_color {
        str_or(theme, "shadowColor", "shadow")
    } else {
        str_or(comp, "shadowColor", "shadow")
    };
    // `compositor.shadowOpacity` (no theme fallback, no sync collapse).
    // The opacity-scaled shadow *color* lives only in the live Lua
    let shadow_opacity = f64_or(comp, "shadowOpacity", 0.5);
    // formats the palette color with its own alpha, so a resolvable token
    // lands as `rgb(rrggbb)` even when `shadowOpacity < 1`.
    let shadow_color = resolve_color_name(&shadow_token, palette, None, "rgba(00000080)");
    let shadow_color_inactive = resolve_color_name(
        &str_or(comp, "shadowColorInactive", "shadow"),
        palette,
        None,
        "rgba(00000080)",
    );

    let mut gaps_in = i64_or(comp, "gapsIn", 2);
    let mut gaps_out = i64_or(comp, "gapsOut", 4);
    let mut active_opacity = f64_or(comp, "activeOpacity", 1.0);
    let mut inactive_opacity = f64_or(comp, "inactiveOpacity", 1.0);
    let mut shadow_enabled = bool_or(comp, "shadowEnabled", true);
    let mut blur_enabled = bool_or(comp, "blurEnabled", true);
    let mut animations_enabled = true;

    if gamemode {
        animations_enabled = false;
        shadow_enabled = false;
        blur_enabled = false;
        active_opacity = 1.0;
        inactive_opacity = 1.0;
        rounding = 0;
        gaps_in = 0;
        gaps_out = 0;
        border_size = 1;
    }

    let bar_position = str_or(bar, "position", "top");
    let sr_bar_bg_opacity = theme
        .get("srBarBg")
        .and_then(|v| v.get("opacity"))
        .and_then(serde_json::Value::as_f64)
        .unwrap_or(0.0);
    let sr_bg_opacity = theme
        .get("srBg")
        .and_then(|v| v.get("opacity"))
        .and_then(serde_json::Value::as_f64)
        .unwrap_or(1.0);

    serde_json::json!({
        "compositor": {
            "gapsIn": gaps_in,
            "gapsOut": gaps_out,
            "borderSize": border_size,
            "rounding": rounding,
            "syncBorderColor": sync_border_color,
            "borderColor": active_rgba,
            "activeBorderColor": [active_rgba],
            "activeBorderAngle": i64_or(comp, "borderAngle", 45),
            "inactiveBorderColor": [inactive_rgba],
            "inactiveBorderAngle": i64_or(comp, "inactiveBorderAngle", 45),
            "activeOpacity": active_opacity,
            "inactiveOpacity": inactive_opacity,
            "shadow": {
                "enabled": shadow_enabled,
                "range": i64_or(comp, "shadowRange", 8),
                "renderPower": i64_or(comp, "shadowRenderPower", 3),
                "sharp": bool_or(comp, "shadowSharp", false),
                "ignoreWindow": bool_or(comp, "shadowIgnoreWindow", true),
                "color": shadow_color,
                "colorInactive": shadow_color_inactive,
                "opacity": shadow_opacity,
                "offset": str_or(comp, "shadowOffset", "0 0"),
                "scale": f64_or(comp, "shadowScale", 1.0),
            },
            "blur": {
                "enabled": blur_enabled,
                "size": i64_or(comp, "blurSize", 4),
                "passes": i64_or(comp, "blurPasses", 2),
                "ignoreOpacity": bool_or(comp, "blurIgnoreOpacity", true),
                "explicitIgnoreAlpha": bool_or(comp, "blurExplicitIgnoreAlpha", false),
                "ignoreAlphaValue": f64_or(comp, "blurIgnoreAlphaValue", 0.2),
                "newOptimizations": bool_or(comp, "blurNewOptimizations", true),
                "xray": bool_or(comp, "blurXray", false),
                "noise": f64_or(comp, "blurNoise", 0.0),
                "contrast": f64_or(comp, "blurContrast", 1.0),
                "brightness": f64_or(comp, "blurBrightness", 1.0),
                "vibrancy": f64_or(comp, "blurVibrancy", 0.0),
                "vibrancyDarkness": f64_or(comp, "blurVibrancyDarkness", 0.0),
                "special": bool_or(comp, "blurSpecial", true),
                "popups": bool_or(comp, "blurPopups", false),
                "popupsIgnorealpha": f64_or(comp, "blurPopupsIgnorealpha", 0.2),
                "inputMethods": bool_or(comp, "blurInputMethods", false),
                "inputMethodsIgnorealpha": f64_or(comp, "blurInputMethodsIgnorealpha", 0.2),
            },
            "animations": {
                "enabled": animations_enabled,
                "workspaceStyle": workspace_animation_style(&bar_position),
            },
        },
        "theme": {
            "srBarBgOpacity": sr_bar_bg_opacity,
            "srBgOpacity": sr_bg_opacity,
            "shadowColor": str_or(theme, "shadowColor", "shadow"),
            "shadowOpacity": f64_or(theme, "shadowOpacity", 0.5),
        },
        "bar": {
            "position": bar_position,
        },
        "layout": layout,
        "keybinds": keybinds,
    })
}

fn toml_str(s: &str) -> String {
    serde_json::to_string(s).unwrap_or_else(|_| "\"\"".to_string())
}

fn fmt_f64(val: f64) -> String {
    if !val.is_finite() {
        return "0.0".to_string();
    }
    if (val - val.trunc()).abs() < 1e-9 {
        format!("{:.1}", val)
    } else {
        format!("{:.2}", val)
    }
}

/// Renders full `axctl.toml` (`[target]`, `[startup]`, `[appearance.*]`, `[general]`, `[[keybinds]]`,
/// `[[layer_rules]]`, `[input.keyboard]`) matching live `~/.local/share/wiredos/axctl.toml`.
pub fn render_axctl_toml(input: &serde_json::Value) -> String {
    let comp = input.get("compositor");
    let gaps_in = comp
        .and_then(|c| c.get("gapsIn"))
        .and_then(serde_json::Value::as_i64)
        .unwrap_or(2);
    let gaps_out = comp
        .and_then(|c| c.get("gapsOut"))
        .and_then(serde_json::Value::as_i64)
        .unwrap_or(4);
    let border_size = comp
        .and_then(|c| c.get("borderSize"))
        .and_then(serde_json::Value::as_i64)
        .unwrap_or(2);
    let active_color = comp
        .and_then(|c| c.get("borderColor"))
        .and_then(serde_json::Value::as_str)
        .unwrap_or("rgb(87abf8)");
    let inactive_color = comp
        .and_then(|c| c.get("inactiveBorderColor"))
        .and_then(serde_json::Value::as_array)
        .and_then(|a| a.first())
        .and_then(serde_json::Value::as_str)
        .unwrap_or("rgb(272937)");
    let rounding = comp
        .and_then(|c| c.get("rounding"))
        .and_then(serde_json::Value::as_i64)
        .unwrap_or(16);
    let active_opacity = comp
        .and_then(|c| c.get("activeOpacity"))
        .and_then(serde_json::Value::as_f64)
        .unwrap_or(1.0);
    let inactive_opacity = comp
        .and_then(|c| c.get("inactiveOpacity"))
        .and_then(serde_json::Value::as_f64)
        .unwrap_or(1.0);

    let blur = comp.and_then(|c| c.get("blur"));
    let blur_enabled = blur
        .and_then(|b| b.get("enabled"))
        .and_then(serde_json::Value::as_bool)
        .unwrap_or(true);
    let blur_size = blur
        .and_then(|b| b.get("size"))
        .and_then(serde_json::Value::as_i64)
        .unwrap_or(4);
    let blur_passes = blur
        .and_then(|b| b.get("passes"))
        .and_then(serde_json::Value::as_i64)
        .unwrap_or(2);

    let shadow = comp.and_then(|c| c.get("shadow"));
    let shadow_enabled = shadow
        .and_then(|s| s.get("enabled"))
        .and_then(serde_json::Value::as_bool)
        .unwrap_or(true);
    let shadow_size = shadow
        .and_then(|s| s.get("range"))
        .and_then(serde_json::Value::as_i64)
        .unwrap_or(8);
    let shadow_color = shadow
        .and_then(|s| s.get("color"))
        .and_then(serde_json::Value::as_str)
        .unwrap_or("rgba(00000080)");

    let anims = comp.and_then(|c| c.get("animations"));
    let anims_enabled = anims
        .and_then(|a| a.get("enabled"))
        .and_then(serde_json::Value::as_bool)
        .unwrap_or(true);
    let bar_pos = input
        .get("bar")
        .and_then(|b| b.get("position"))
        .and_then(serde_json::Value::as_str)
        .unwrap_or("top");
    let workspace_style = anims
        .and_then(|a| a.get("workspaceStyle"))
        .and_then(serde_json::Value::as_str)
        .unwrap_or_else(|| workspace_animation_style(bar_pos));
    let layout = input
        .get("layout")
        .and_then(serde_json::Value::as_str)
        .unwrap_or("");

    let mut out = String::new();
    out.push_str(
        "[target]\nhyprland = \"hyprland.lua\"\nniri = \"niri.kdl\"\nmango = \"mango.conf\"\n\n",
    );
    out.push_str("[startup]\nexec-once = \"wiredos\"\n[appearance]\n\n");
    out.push_str(&format!(
        "[appearance.gaps]\ninner = {gaps_in}\nouter = {gaps_out}\n\n"
    ));
    out.push_str(&format!(
        "[appearance.border]\nwidth = {border_size}\nactive_color = {}\ninactive_color = {}\nrounding = {rounding}\n\n",
        toml_str(active_color),
        toml_str(inactive_color),
    ));
    out.push_str(&format!(
        "[appearance.opacity]\nactive = {}\ninactive = {}\n\n",
        fmt_f64(active_opacity),
        fmt_f64(inactive_opacity),
    ));
    out.push_str(&format!(
        "[appearance.blur]\nenabled = {blur_enabled}\nsize = {blur_size}\npasses = {blur_passes}\n\n"
    ));
    out.push_str(&format!(
        "[appearance.shadow]\nenabled = {shadow_enabled}\nsize = {shadow_size}\ncolor = {}\n\n",
        toml_str(shadow_color),
    ));
    out.push_str(&format!(
        "[appearance.animations]\nenabled = {anims_enabled}\nworkspace_style = {}\n\n",
        toml_str(workspace_style),
    ));
    if !layout.is_empty() {
        out.push_str(&format!("[general]\nlayout = {}\n\n", toml_str(layout)));
    }

    if let Some(kb) = input.get("keybinds") {
        let (batch, _) = build_keybinds_batch(kb, layout, None);
        for bind in batch.binds {
            let mods: Vec<String> = bind.modifiers.iter().map(|m| toml_str(m)).collect();
            out.push_str(&format!(
                "[[keybinds]]\nmodifiers = [{}]\nkey = {}\ndispatcher = {}\nargument = {}\nflags = {}\nenabled = {}\n\n",
                mods.join(", "),
                toml_str(&bind.key),
                toml_str(&bind.dispatcher),
                toml_str(&bind.argument),
                toml_str(&bind.flags),
                bind.enabled,
            ));
        }
    }

    out.push_str(
        "[[layer_rules]]\nnamespace = \"quickshell\"\nignore_alpha = true\nignore_alpha_value = 1.00\n\n\
         [[layer_rules]]\nnamespace = \"selection\"\nno_anim = true\n\n\
         [[layer_rules]]\nnamespace = \"fabric\"\nblur = true\nignore_alpha_value = 0.4\n\n\
         [[layer_rules]]\nnamespace = \"^wiredos(:.*)?$\"\nblur = true\nblur_popups = true\nno_anim = true\nignore_alpha_value = 0.20\n\n\
         [[layer_rules]]\nnamespace = \"^wiredos:wallpaper$\"\nplace_within_backdrop = true\n\n\
         [input]\n[input.keyboard]\nlayouts = \"\"\nvariants = \"\"\n",
    );
    out
}

pub fn write_axctl_toml_atomic(path: &Path, content: &str) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let tmp = path.with_extension("toml.tmp");
    fs::write(&tmp, content.as_bytes())?;
    fs::rename(tmp, path)
}

#[cfg(test)]
#[path = "../../test/compositor_toml/tests.rs"]
mod tests;
