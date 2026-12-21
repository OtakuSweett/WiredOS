//! core/system de WiredOS.

use super::*;

/// (`defaultWiredOSBinds`) — 7 core binds + 11 system binds.
pub(super) fn wiredos_defaults() -> Value {
    json!({
        "launcher": { "modifiers": ["SUPER"], "key": "Super_L", "action": { "id": "wiredos.launcher", "args": {} } },
        "dashboard": { "modifiers": ["SUPER"], "key": "D", "action": { "id": "wiredos.dashboard", "args": {} } },
        "clipboard": { "modifiers": ["SUPER"], "key": "V", "action": { "id": "wiredos.clipboard", "args": {} } },
        "emoji": { "modifiers": ["SUPER"], "key": "PERIOD", "action": { "id": "wiredos.emoji", "args": {} } },
        "notes": { "modifiers": ["SUPER"], "key": "N", "action": { "id": "wiredos.notes", "args": {} } },
        "tmux": { "modifiers": ["SUPER"], "key": "T", "action": { "id": "wiredos.tmux", "args": {} } },
        "wallpapers": { "modifiers": ["SUPER"], "key": "COMMA", "action": { "id": "wiredos.wallpapers", "args": {} } },
        "system": {
            "config": { "modifiers": ["SUPER", "SHIFT"], "key": "C", "action": { "id": "wiredos.config", "args": {} } },
            "lockscreen": { "modifiers": ["SUPER"], "key": "L", "action": { "id": "system.lock", "args": {} } },
            "overview": { "modifiers": ["SUPER"], "key": "TAB", "action": { "id": "wiredos.overview", "args": {} } },
            "powermenu": { "modifiers": ["SUPER"], "key": "ESCAPE", "action": { "id": "wiredos.powermenu", "args": {} } },
            "tools": { "modifiers": ["SUPER"], "key": "S", "action": { "id": "wiredos.tools", "args": {} } },
            "screenshot": { "modifiers": ["SUPER", "SHIFT"], "key": "S", "action": { "id": "wiredos.screenshot", "args": {} } },
            "screenrecord": { "modifiers": ["SUPER", "SHIFT"], "key": "R", "action": { "id": "wiredos.screenrecord", "args": {} } },
            "lens": { "modifiers": ["SUPER", "SHIFT"], "key": "A", "action": { "id": "wiredos.lens", "args": {} } },
            "reload": { "modifiers": ["SUPER", "ALT"], "key": "B", "action": { "id": "wiredos.reload", "args": {} } },
            "bar": { "modifiers": ["SUPER", "SHIFT"], "key": "B", "action": { "id": "wiredos.bar", "args": {} } },
            "quit": { "modifiers": ["SUPER", "CTRL", "ALT"], "key": "B", "action": { "id": "wiredos.quit", "args": {} } }
        }
    })
}

/// verbatim; they ship in the LEGACY action shape and are normalized on load
pub(super) fn default_custom_binds() -> Vec<Value> {
    serde_json::from_str(include_str!("binds_custom_defaults.json")).unwrap_or_default()
}

pub(super) const WIREDOS_CORE_KEYS: &[&str] = &[
    "launcher",
    "dashboard",
    "clipboard",
    "emoji",
    "notes",
    "tmux",
    "wallpapers",
];
pub(super) const WIREDOS_SYSTEM_KEYS: &[&str] = &[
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
    "bar",
];
