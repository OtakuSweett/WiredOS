//! Catálogo de acciones — puerto 1:1 de `ui/config/KeybindActions.js`: `ActionField` /
//! `ActionMeta` y la tabla `ACTION_CATALOG` (71 entradas).

// Data layer — KeybindActions.js port

/// One editable argument of an action (`KeybindActions.js` `args[]` entries).
pub(super) struct ActionField {
    pub(super) key: &'static str,
    pub(super) label: &'static str,
    pub(super) placeholder: &'static str,
    pub(super) default_value: &'static str,
}

/// One `ACTION_CATALOG` entry (`KeybindActions.js`:31-138).
pub(super) struct ActionMeta {
    pub(super) id: &'static str,
    pub(super) label: &'static str,
    pub(super) category: &'static str,
    pub(super) fields: &'static [ActionField],
    pub(super) hidden: bool,
}

pub(super) const F_DIRECTION_UP: &str = "up/down/left/right";
pub(super) const F_WORKSPACE: &str = "1";

/// `KeybindActions.js`:31-138 — catalog order is load-bearing (the dropdown
/// lists options in this order; `legacy.dispatcher` is hidden and appended
pub(super) const ACTION_CATALOG: &[ActionMeta] = &[
    // WiredOS
    ActionMeta {
        id: "wiredos.launcher",
        label: "Open Launcher",
        category: "WiredOS",
        fields: &[],
        hidden: false,
    },
    ActionMeta {
        id: "wiredos.dashboard",
        label: "Open Dashboard",
        category: "WiredOS",
        fields: &[],
        hidden: false,
    },
    ActionMeta {
        id: "wiredos.assistant",
        label: "Open Assistant",
        category: "WiredOS",
        fields: &[],
        hidden: false,
    },
    ActionMeta {
        id: "wiredos.clipboard",
        label: "Open Clipboard",
        category: "WiredOS",
        fields: &[],
        hidden: false,
    },
    ActionMeta {
        id: "wiredos.emoji",
        label: "Open Emoji",
        category: "WiredOS",
        fields: &[],
        hidden: false,
    },
    ActionMeta {
        id: "wiredos.notes",
        label: "Open Notes",
        category: "WiredOS",
        fields: &[],
        hidden: false,
    },
    ActionMeta {
        id: "wiredos.tmux",
        label: "Open Tmux",
        category: "WiredOS",
        fields: &[],
        hidden: false,
    },
    ActionMeta {
        id: "wiredos.wallpapers",
        label: "Open Wallpapers",
        category: "WiredOS",
        fields: &[],
        hidden: false,
    },
    ActionMeta {
        id: "wiredos.config",
        label: "Open Settings",
        category: "WiredOS",
        fields: &[],
        hidden: false,
    },
    ActionMeta {
        id: "wiredos.overview",
        label: "Open Overview",
        category: "WiredOS",
        fields: &[],
        hidden: false,
    },
    ActionMeta {
        id: "wiredos.bar",
        label: "Toggle Bar",
        category: "WiredOS",
        fields: &[],
        hidden: false,
    },
    ActionMeta {
        id: "wiredos.powermenu",
        label: "Open Power Menu",
        category: "WiredOS",
        fields: &[],
        hidden: false,
    },
    ActionMeta {
        id: "wiredos.tools",
        label: "Open Tools",
        category: "WiredOS",
        fields: &[],
        hidden: false,
    },
    ActionMeta {
        id: "wiredos.screenshot",
        label: "Take Screenshot",
        category: "WiredOS",
        fields: &[],
        hidden: false,
    },
    ActionMeta {
        id: "wiredos.screenrecord",
        label: "Screen Record",
        category: "WiredOS",
        fields: &[],
        hidden: false,
    },
    ActionMeta {
        id: "wiredos.lens",
        label: "Open Lens",
        category: "WiredOS",
        fields: &[],
        hidden: false,
    },
    ActionMeta {
        id: "wiredos.reload",
        label: "Reload WiredOS",
        category: "WiredOS",
        fields: &[],
        hidden: false,
    },
    ActionMeta {
        id: "wiredos.quit",
        label: "Quit WiredOS",
        category: "WiredOS",
        fields: &[],
        hidden: false,
    },
    // Window
    ActionMeta {
        id: "window.close",
        label: "Close Window",
        category: "Window",
        fields: &[],
        hidden: false,
    },
    ActionMeta {
        id: "window.focus",
        label: "Focus Window",
        category: "Window",
        hidden: false,
        fields: &[ActionField {
            key: "direction",
            label: "Direction",
            placeholder: F_DIRECTION_UP,
            default_value: "up",
        }],
    },
    ActionMeta {
        id: "window.move",
        label: "Move Window",
        category: "Window",
        hidden: false,
        fields: &[ActionField {
            key: "direction",
            label: "Direction",
            placeholder: F_DIRECTION_UP,
            default_value: "left",
        }],
    },
    ActionMeta {
        id: "window.drag",
        label: "Drag Window",
        category: "Window",
        fields: &[],
        hidden: false,
    },
    ActionMeta {
        id: "window.resize-drag",
        label: "Resize Window (Drag)",
        category: "Window",
        fields: &[],
        hidden: false,
    },
    ActionMeta {
        id: "window.resize",
        label: "Resize Window",
        category: "Window",
        hidden: false,
        fields: &[ActionField {
            key: "delta",
            label: "Delta",
            placeholder: "50 0",
            default_value: "50 0",
        }],
    },
    ActionMeta {
        id: "window.toggle-float",
        label: "Toggle Floating",
        category: "Window",
        fields: &[],
        hidden: false,
    },
    // Workspace
    ActionMeta {
        id: "workspace.switch",
        label: "Switch Workspace",
        category: "Workspace",
        hidden: false,
        fields: &[ActionField {
            key: "index",
            label: "Workspace",
            placeholder: F_WORKSPACE,
            default_value: "1",
        }],
    },
    ActionMeta {
        id: "workspace.switch-relative",
        label: "Switch Workspace (Relative)",
        category: "Workspace",
        hidden: false,
        fields: &[ActionField {
            key: "offset",
            label: "Offset",
            placeholder: "+1 / -1",
            default_value: "+1",
        }],
    },
    ActionMeta {
        id: "workspace.switch-occupied",
        label: "Switch Occupied Workspace",
        category: "Workspace",
        hidden: false,
        fields: &[ActionField {
            key: "offset",
            label: "Offset",
            placeholder: "+1 / -1",
            default_value: "+1",
        }],
    },
    ActionMeta {
        id: "workspace.move-window",
        label: "Move Window to Workspace",
        category: "Workspace",
        hidden: false,
        fields: &[ActionField {
            key: "index",
            label: "Workspace",
            placeholder: F_WORKSPACE,
            default_value: "1",
        }],
    },
    ActionMeta {
        id: "workspace.move-window-silent",
        label: "Move Window to Workspace (Silent)",
        category: "Workspace",
        hidden: false,
        fields: &[ActionField {
            key: "index",
            label: "Workspace",
            placeholder: F_WORKSPACE,
            default_value: "1",
        }],
    },
    ActionMeta {
        id: "workspace.toggle-special",
        label: "Toggle Special Workspace",
        category: "Workspace",
        fields: &[],
        hidden: false,
    },
    ActionMeta {
        id: "workspace.move-window-special",
        label: "Move Window to Special Workspace",
        category: "Workspace",
        fields: &[],
        hidden: false,
    },
    ActionMeta {
        id: "workspace.move-window-special-silent",
        label: "Move Window to Special Workspace (Silent)",
        category: "Workspace",
        fields: &[],
        hidden: false,
    },
    // Scrolling focus/move (category Window in the JS catalog)
    ActionMeta {
        id: "scrolling.focus",
        label: "Focus",
        category: "Window",
        hidden: false,
        fields: &[ActionField {
            key: "direction",
            label: "Direction",
            placeholder: F_DIRECTION_UP,
            default_value: "up",
        }],
    },
    ActionMeta {
        id: "scrolling.move-window",
        label: "Move Window",
        category: "Window",
        hidden: false,
        fields: &[ActionField {
            key: "direction",
            label: "Direction",
            placeholder: F_DIRECTION_UP,
            default_value: "left",
        }],
    },
    // Monocle
    ActionMeta {
        id: "monocle.focus",
        label: "Cycle Focus",
        category: "Monocle Layout",
        hidden: false,
        fields: &[ActionField {
            key: "direction",
            label: "Direction",
            placeholder: "up/right = next, down/left = prev",
            default_value: "next",
        }],
    },
    ActionMeta {
        id: "monocle.move-window",
        label: "Cycle Window",
        category: "Monocle Layout",
        hidden: false,
        fields: &[ActionField {
            key: "direction",
            label: "Direction",
            placeholder: "up/right = next, down/left = prev",
            default_value: "next",
        }],
    },
    // Scrolling layout
    ActionMeta {
        id: "scrolling.resize-column",
        label: "Resize Column",
        category: "Scrolling Layout",
        hidden: false,
        fields: &[ActionField {
            key: "delta",
            label: "Delta",
            placeholder: "+0.1 / -0.1",
            default_value: "+0.1",
        }],
    },
    ActionMeta {
        id: "scrolling.promote",
        label: "Promote Column",
        category: "Scrolling Layout",
        fields: &[],
        hidden: false,
    },
    ActionMeta {
        id: "scrolling.toggle-fit",
        label: "Toggle Fit",
        category: "Scrolling Layout",
        fields: &[],
        hidden: false,
    },
    ActionMeta {
        id: "scrolling.toggle-full-column",
        label: "Toggle Full Column",
        category: "Scrolling Layout",
        fields: &[],
        hidden: false,
    },
    ActionMeta {
        id: "scrolling.swap-column",
        label: "Swap Column",
        category: "Scrolling Layout",
        hidden: false,
        fields: &[ActionField {
            key: "direction",
            label: "Direction",
            placeholder: "left/right",
            default_value: "left",
        }],
    },
    ActionMeta {
        id: "scrolling.move-column-workspace",
        label: "Move Column to Workspace",
        category: "Scrolling Layout",
        hidden: false,
        fields: &[ActionField {
            key: "index",
            label: "Workspace",
            placeholder: F_WORKSPACE,
            default_value: "1",
        }],
    },
    // Media
    ActionMeta {
        id: "media.play-pause",
        label: "Play/Pause",
        category: "Media",
        fields: &[],
        hidden: false,
    },
    ActionMeta {
        id: "media.play-pause-locked",
        label: "Play/Pause (Locked)",
        category: "Media",
        fields: &[],
        hidden: false,
    },
    ActionMeta {
        id: "media.prev",
        label: "Previous Track",
        category: "Media",
        fields: &[],
        hidden: false,
    },
    ActionMeta {
        id: "media.next",
        label: "Next Track",
        category: "Media",
        fields: &[],
        hidden: false,
    },
    ActionMeta {
        id: "media.stop-locked",
        label: "Stop Playback (Locked)",
        category: "Media",
        fields: &[],
        hidden: false,
    },
    // Audio
    ActionMeta {
        id: "audio.volume-up",
        label: "Volume Up",
        category: "Audio",
        fields: &[],
        hidden: false,
    },
    ActionMeta {
        id: "audio.volume-down",
        label: "Volume Down",
        category: "Audio",
        fields: &[],
        hidden: false,
    },
    ActionMeta {
        id: "audio.mute-toggle",
        label: "Mute Audio",
        category: "Audio",
        fields: &[],
        hidden: false,
    },
    // Brightness
    ActionMeta {
        id: "brightness.up",
        label: "Brightness Up",
        category: "Brightness",
        fields: &[],
        hidden: false,
    },
    ActionMeta {
        id: "brightness.down",
        label: "Brightness Down",
        category: "Brightness",
        fields: &[],
        hidden: false,
    },
    // System
    ActionMeta {
        id: "system.calculator",
        label: "Calculator",
        category: "System",
        fields: &[],
        hidden: false,
    },
    ActionMeta {
        id: "system.lock",
        label: "Lock Session",
        category: "System",
        fields: &[],
        hidden: false,
    },
    ActionMeta {
        id: "system.lock-locked",
        label: "Lock Session (Locked)",
        category: "System",
        fields: &[],
        hidden: false,
    },
    ActionMeta {
        id: "system.dpms-off",
        label: "Display Off",
        category: "System",
        fields: &[],
        hidden: false,
    },
    ActionMeta {
        id: "system.dpms-on",
        label: "Display On",
        category: "System",
        fields: &[],
        hidden: false,
    },
    // Custom
    ActionMeta {
        id: "command.run",
        label: "Run Command",
        category: "Custom",
        hidden: false,
        fields: &[ActionField {
            key: "command",
            label: "Command",
            placeholder: "command to run",
            default_value: "",
        }],
    },
    // Advanced (hidden)
    ActionMeta {
        id: "legacy.dispatcher",
        label: "Legacy Dispatcher",
        category: "Advanced",
        hidden: true,
        fields: &[
            ActionField {
                key: "dispatcher",
                label: "Dispatcher",
                placeholder: "dispatcher",
                default_value: "",
            },
            ActionField {
                key: "argument",
                label: "Argument",
                placeholder: "argument",
                default_value: "",
            },
            ActionField {
                key: "flags",
                label: "Flags",
                placeholder: "flags",
                default_value: "",
            },
        ],
    },
];
