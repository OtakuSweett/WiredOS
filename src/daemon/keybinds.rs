use crate::shared::hypr_ipc::lua_string;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct KeyCombo {
    pub modifiers: Vec<String>,
    pub key: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ResolvedBind {
    pub modifiers: Vec<String>,
    pub key: String,
    pub dispatcher: String,
    pub argument: String,
    pub flags: String,
    pub enabled: bool,
}

impl Default for ResolvedBind {
    fn default() -> Self {
        Self {
            modifiers: Vec::new(),
            key: String::new(),
            dispatcher: String::new(),
            argument: String::new(),
            flags: String::new(),
            enabled: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct KeybindsBatchPayload {
    pub binds: Vec<ResolvedBind>,
    pub unbinds: Vec<KeyCombo>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedAction {
    pub dispatcher: String,
    pub argument: String,
    pub flags: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct PreviousKeybindsSnapshot {
    pub combos: Vec<KeyCombo>,
}

/// `KeybindActions.js:7-20`: formats relative workspace offsets (`1` -> `"+1"`, `"-1"` -> `"-1"`, `""` -> `"0"`).
pub fn format_offset(value: Option<&str>) -> String {
    let raw = value.unwrap_or("").trim();
    if raw.is_empty() {
        return "0".to_string();
    }
    if raw.starts_with('+') || raw.starts_with('-') {
        return raw.to_string();
    }
    match raw.parse::<i64>() {
        Ok(num) if num >= 0 => format!("+{num}"),
        Ok(num) => num.to_string(),
        Err(_) => raw.to_string(),
    }
}

/// `KeybindActions.js:22-29`: converts direction names to Hyprland single-letter codes.
pub fn direction_to_letter(direction: Option<&str>) -> &'static str {
    match direction.unwrap_or("").trim().to_ascii_lowercase().as_str() {
        "up" | "u" => "u",
        "down" | "d" => "d",
        "left" | "l" => "l",
        "right" | "r" => "r",
        _ => "",
    }
}

/// `KeybindActions.js:177-206` (`resolveAction`).
pub fn resolve_action(action: &serde_json::Value) -> Option<ResolvedAction> {
    let obj = action.as_object()?;
    if let Some(dispatcher) = obj
        .get("dispatcher")
        .and_then(serde_json::Value::as_str)
        .filter(|s| !s.is_empty())
    {
        return Some(ResolvedAction {
            dispatcher: dispatcher.to_string(),
            argument: obj
                .get("argument")
                .and_then(serde_json::Value::as_str)
                .unwrap_or("")
                .to_string(),
            flags: obj
                .get("flags")
                .and_then(serde_json::Value::as_str)
                .unwrap_or("")
                .to_string(),
        });
    }

    let id = obj.get("id").and_then(serde_json::Value::as_str)?;
    let args = obj.get("args").and_then(serde_json::Value::as_object);
    let arg_str = |k: &str| -> Option<&str> {
        args.and_then(|m| m.get(k))
            .and_then(serde_json::Value::as_str)
    };

    let (dispatcher, argument, flags) = match id {
        "wiredos.launcher" => ("exec", "wiredos run launcher".to_string(), "r"),
        "wiredos.dashboard" => ("exec", "wiredos run dashboard".to_string(), ""),
        "wiredos.assistant" => ("exec", "wiredos run assistant".to_string(), ""),
        "wiredos.clipboard" => ("exec", "wiredos run clipboard".to_string(), ""),
        "wiredos.emoji" => ("exec", "wiredos run emoji".to_string(), ""),
        "wiredos.notes" => ("exec", "wiredos run notes".to_string(), ""),
        "wiredos.tmux" => ("exec", "wiredos run tmux".to_string(), ""),
        "wiredos.wallpapers" => ("exec", "wiredos run wallpapers".to_string(), ""),
        "wiredos.config" => ("exec", "wiredos run config".to_string(), ""),
        "wiredos.overview" => ("exec", "wiredos run overview".to_string(), ""),
        "wiredos.bar" => ("exec", "wiredos toggle bar".to_string(), ""),
        "wiredos.powermenu" => ("exec", "wiredos run powermenu".to_string(), ""),
        "wiredos.tools" => ("exec", "wiredos run tools".to_string(), ""),
        "wiredos.screenshot" => ("exec", "wiredos run screenshot".to_string(), ""),
        "wiredos.screenrecord" => ("exec", "wiredos run screenrecord".to_string(), ""),
        "wiredos.lens" => ("exec", "wiredos run lens".to_string(), ""),
        "wiredos.reload" => ("exec", "wiredos reload".to_string(), ""),
        "wiredos.quit" => ("exec", "wiredos quit".to_string(), ""),
        "window.close" => ("killactive", String::new(), ""),
        "window.focus" | "scrolling.focus" => (
            "movefocus",
            direction_to_letter(arg_str("direction")).to_string(),
            "",
        ),
        "window.move" | "scrolling.move-window" => (
            "movewindow",
            direction_to_letter(arg_str("direction")).to_string(),
            "",
        ),
        "window.drag" => ("movewindow", String::new(), "m"),
        "window.resize-drag" => ("resizewindow", String::new(), "m"),
        "window.resize" => (
            "resizeactive",
            arg_str("delta").unwrap_or("").trim().to_string(),
            "",
        ),
        "window.toggle-float" => ("togglefloating", String::new(), ""),
        "workspace.switch" => (
            "workspace",
            arg_str("index").unwrap_or("").trim().to_string(),
            "",
        ),
        "workspace.switch-relative" => ("workspace", format_offset(arg_str("offset")), ""),
        "workspace.switch-occupied" => (
            "workspace",
            format!("e{}", format_offset(arg_str("offset"))),
            "",
        ),
        "workspace.move-window" => (
            "movetoworkspace",
            arg_str("index").unwrap_or("").trim().to_string(),
            "",
        ),
        "workspace.move-window-silent" => (
            "movetoworkspacesilent",
            arg_str("index").unwrap_or("").trim().to_string(),
            "",
        ),
        "workspace.toggle-special" => ("togglespecialworkspace", String::new(), ""),
        "workspace.move-window-special" => ("movetoworkspace", "special".to_string(), ""),
        "workspace.move-window-special-silent" => {
            ("movetoworkspacesilent", "special".to_string(), "")
        }
        "monocle.focus" | "monocle.move-window" => {
            let dir = arg_str("direction").unwrap_or("");
            let arg = if dir == "d" || dir == "l" {
                "cycleprev"
            } else {
                "cyclenext"
            };
            ("cyclenext", arg.to_string(), "")
        }
        "scrolling.resize-column" => (
            "layoutmsg",
            format!("colresize {}", arg_str("delta").unwrap_or("").trim()),
            "",
        ),
        "scrolling.promote" => ("layoutmsg", "promote".to_string(), ""),
        "scrolling.toggle-fit" => ("layoutmsg", "togglefit".to_string(), ""),
        "scrolling.toggle-full-column" => ("layoutmsg", "colresize +conf".to_string(), ""),
        "scrolling.swap-column" => (
            "layoutmsg",
            format!("swapcol {}", direction_to_letter(arg_str("direction"))),
            "",
        ),
        "scrolling.move-column-workspace" => (
            "layoutmsg",
            format!(
                "movecoltoworkspace {}",
                arg_str("index").unwrap_or("").trim()
            ),
            "",
        ),
        "media.play-pause" => ("exec", "playerctl play-pause".to_string(), ""),
        "media.play-pause-locked" => ("exec", "playerctl play-pause".to_string(), "l"),
        "media.prev" => ("exec", "playerctl previous".to_string(), ""),
        "media.next" => ("exec", "playerctl next".to_string(), ""),
        "media.stop-locked" => ("exec", "playerctl stop".to_string(), "l"),
        "audio.volume-up" => (
            "exec",
            "wpctl set-volume -l 1 @DEFAULT_AUDIO_SINK@ 10%+".to_string(),
            "le",
        ),
        "audio.volume-down" => (
            "exec",
            "wpctl set-volume -l 1 @DEFAULT_AUDIO_SINK@ 10%-".to_string(),
            "le",
        ),
        "audio.mute-toggle" => (
            "exec",
            "wpctl set-mute @DEFAULT_AUDIO_SINK@ toggle".to_string(),
            "le",
        ),
        "brightness.up" => ("exec", "wiredos brightness +5".to_string(), "le"),
        "brightness.down" => ("exec", "wiredos brightness -5".to_string(), "le"),
        "system.calculator" => ("exec", "notify-send \"Soon\"".to_string(), ""),
        "system.lock" => ("exec", "loginctl lock-session".to_string(), ""),
        "system.lock-locked" => ("exec", "loginctl lock-session".to_string(), "l"),
        "system.dpms-off" => ("exec", "axctl monitor set-dpms 0 0".to_string(), "l"),
        "system.dpms-on" => ("exec", "axctl monitor set-dpms 0 1".to_string(), "l"),
        "command.run" => (
            "exec",
            arg_str("command").unwrap_or("").trim().to_string(),
            "",
        ),
        "legacy.dispatcher" => {
            return Some(ResolvedAction {
                dispatcher: arg_str("dispatcher").unwrap_or("").to_string(),
                argument: arg_str("argument").unwrap_or("").to_string(),
                flags: arg_str("flags").unwrap_or("").to_string(),
            });
        }
        _ => return None,
    };

    Some(ResolvedAction {
        dispatcher: dispatcher.to_string(),
        argument,
        flags: flags.to_string(),
    })
}

pub fn is_action_compatible_with_layout(action: &serde_json::Value, current_layout: &str) -> bool {
    let Some(layouts) = action.get("layouts").and_then(serde_json::Value::as_array) else {
        return true;
    };
    if layouts.is_empty() {
        return true;
    }
    layouts
        .iter()
        .filter_map(serde_json::Value::as_str)
        .any(|l| l == current_layout)
}

fn parse_key_combo(value: &serde_json::Value) -> KeyCombo {
    let modifiers = value
        .get("modifiers")
        .and_then(serde_json::Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(|v| v.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default();
    let key = value
        .get("key")
        .and_then(serde_json::Value::as_str)
        .unwrap_or("")
        .to_string();
    KeyCombo { modifiers, key }
}

fn make_bind(combo: &KeyCombo, action: &serde_json::Value) -> Option<ResolvedBind> {
    let resolved = resolve_action(action)?;
    Some(ResolvedBind {
        modifiers: combo.modifiers.clone(),
        key: combo.key.clone(),
        dispatcher: resolved.dispatcher,
        argument: resolved.argument,
        flags: resolved.flags,
        enabled: true,
    })
}

pub fn build_keybinds_batch(
    config: &serde_json::Value,
    current_layout: &str,
    previous: Option<&PreviousKeybindsSnapshot>,
) -> (KeybindsBatchPayload, PreviousKeybindsSnapshot) {
    let mut payload = KeybindsBatchPayload::default();
    if let Some(prev) = previous {
        payload.unbinds.extend(prev.combos.iter().cloned());
    }

    let mut next_combos = Vec::new();
    let wiredos = config.get("wiredos");
    let core_keys = [
        "launcher",
        "dashboard",
        "clipboard",
        "emoji",
        "notes",
        "tmux",
        "wallpapers",
    ];
    let system_keys = [
        "overview",
        "powermenu",
        "config",
        "lockscreen",
        "tools",
        "screenshot",
        "screenrecord",
        "lens",
        "reload",
        "quit",
    ];

    let mut process_core_item = |entry: &serde_json::Value| {
        let combo = parse_key_combo(entry);
        payload.unbinds.push(combo.clone());
        next_combos.push(combo.clone());
        let action = entry.get("action").unwrap_or(entry);
        if let Some(bind) = make_bind(&combo, action) {
            payload.binds.push(bind);
        }
    };

    if let Some(wiredos_obj) = wiredos.and_then(serde_json::Value::as_object) {
        for key in core_keys {
            if let Some(entry) = wiredos_obj.get(key) {
                process_core_item(entry);
            }
        }
        if let Some(sys_obj) = wiredos_obj
            .get("system")
            .and_then(serde_json::Value::as_object)
        {
            for key in system_keys {
                if let Some(entry) = sys_obj.get(key).filter(|v| !v.is_null()) {
                    process_core_item(entry);
                }
            }
        }
    }

    if let Some(custom_arr) = config.get("custom").and_then(serde_json::Value::as_array) {
        for bind in custom_arr {
            let enabled = bind
                .get("enabled")
                .and_then(serde_json::Value::as_bool)
                .unwrap_or(true);
            if let (Some(keys), Some(actions)) = (
                bind.get("keys").and_then(serde_json::Value::as_array),
                bind.get("actions").and_then(serde_json::Value::as_array),
            ) {
                let parsed_keys: Vec<KeyCombo> = keys.iter().map(parse_key_combo).collect();
                for combo in &parsed_keys {
                    payload.unbinds.push(combo.clone());
                    next_combos.push(combo.clone());
                }
                if enabled {
                    for combo in &parsed_keys {
                        for action in actions {
                            if is_action_compatible_with_layout(action, current_layout)
                                && let Some(resolved) = make_bind(combo, action)
                            {
                                payload.binds.push(resolved);
                            }
                        }
                    }
                }
            } else {
                let combo = parse_key_combo(bind);
                payload.unbinds.push(combo.clone());
                next_combos.push(combo.clone());
                if enabled {
                    let action = bind.get("action").unwrap_or(bind);
                    if let Some(resolved) = make_bind(&combo, action) {
                        payload.binds.push(resolved);
                    }
                }
            }
        }
    }

    (
        payload,
        PreviousKeybindsSnapshot {
            combos: next_combos,
        },
    )
}

fn format_hl_combo(modifiers: &[String], key: &str) -> Option<String> {
    let trimmed_key = key.trim();
    if trimmed_key.is_empty() {
        return None;
    }
    let mods: Vec<&str> = modifiers
        .iter()
        .map(String::as_str)
        .map(str::trim)
        .filter(|m| !m.is_empty())
        .collect();
    if mods.is_empty() {
        Some(trimmed_key.to_string())
    } else {
        Some(format!("{} + {}", mods.join(" + "), trimmed_key))
    }
}

fn bind_flags_lua(flags: &str) -> Option<String> {
    let mut parts = Vec::new();
    if flags.contains('l') {
        parts.push("locked = true");
    }
    if flags.contains('r') {
        parts.push("release = true");
    }
    if flags.contains('e') {
        parts.push("repeating = true");
    }
    if flags.contains('m') {
        parts.push("mouse = true");
    }
    (!parts.is_empty()).then(|| format!("{{ {} }}", parts.join(", ")))
}

fn dispatcher_to_hl_lua(dispatcher: &str, argument: &str, flags: &str) -> std::io::Result<String> {
    let arg = argument.trim();
    let expr = match dispatcher {
        "exec" => format!("hl.dsp.exec_cmd({})", lua_string(arg)?),
        "killactive" => "hl.dsp.window.close()".to_string(),
        "togglefloating" => "hl.dsp.window.float({ action = \"toggle\" })".to_string(),
        "movefocus" => format!("hl.dsp.focus({{ direction = {} }})", lua_string(arg)?),
        "movewindow" if flags.contains('m') => "hl.dsp.window.drag()".to_string(),
        "movewindow" => format!("hl.dsp.window.move({{ direction = {} }})", lua_string(arg)?),
        "resizewindow" if flags.contains('m') => "hl.dsp.window.resize()".to_string(),
        "workspace" => format!("hl.dsp.focus({{ workspace = {} }})", lua_string(arg)?),
        "movetoworkspace" => {
            format!("hl.dsp.window.move({{ workspace = {} }})", lua_string(arg)?)
        }
        "movetoworkspacesilent" => format!(
            "hl.dsp.window.move({{ workspace = {}, silent = true }})",
            lua_string(arg)?
        ),
        "togglespecialworkspace" => {
            format!("hl.dsp.workspace.toggle_special({})", lua_string(arg)?)
        }
        "cyclenext" => {
            if arg == "cycleprev" || arg == "prev" {
                "hl.dsp.window.cycle_next({ next = false })".to_string()
            } else {
                "hl.dsp.window.cycle_next()".to_string()
            }
        }
        "layoutmsg" => format!("hl.dsp.layout({})", lua_string(arg)?),
        other => {
            if arg.is_empty() {
                format!("hl.dsp.custom({})", lua_string(other)?)
            } else {
                format!(
                    "hl.dsp.custom({}, {})",
                    lua_string(other)?,
                    lua_string(arg)?
                )
            }
        }
    };
    Ok(expr)
}

/// Converts a `KeybindsBatchPayload` into safe Hyprland Lua statements (`hl.unbind` + `hl.bind`).
pub fn build_keybinds_lua_statements(payload: &KeybindsBatchPayload) -> Vec<String> {
    let mut stmts = Vec::new();
    for unbind in &payload.unbinds {
        let Some(combo) = format_hl_combo(&unbind.modifiers, &unbind.key) else {
            continue;
        };
        if let Ok(combo_lit) = lua_string(&combo) {
            stmts.push(format!("if hl.unbind then hl.unbind({combo_lit}) end"));
        }
    }
    for bind in &payload.binds {
        if !bind.enabled || bind.dispatcher.trim().is_empty() {
            continue;
        }
        let Some(combo) = format_hl_combo(&bind.modifiers, &bind.key) else {
            continue;
        };
        let (Ok(combo_lit), Ok(action_expr)) = (
            lua_string(&combo),
            dispatcher_to_hl_lua(&bind.dispatcher, &bind.argument, &bind.flags),
        ) else {
            continue;
        };
        if let Some(opts) = bind_flags_lua(&bind.flags) {
            stmts.push(format!("hl.bind({combo_lit}, {action_expr}, {opts})"));
        } else {
            stmts.push(format!("hl.bind({combo_lit}, {action_expr})"));
        }
    }
    stmts
}

pub fn keybinds_config_path() -> PathBuf {
    std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
        .unwrap_or_else(|| PathBuf::from("/tmp"))
        .join("wiredos/config/keybinds.json")
}

#[cfg(test)]
#[path = "../../test/keybinds/tests.rs"]
mod tests;
