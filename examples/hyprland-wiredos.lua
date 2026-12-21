-- WiredOS Hyprland Lua drop-in configuration (Hyprland 0.57+ modern Lua API)
-- Load non-destructively from ~/.config/hypr/hyprland.lua:
--   dofile(os.getenv("HOME") .. "/.config/hypr/wiredos.lua")
-- No hardcoded usernames, personal paths, or secrets.

local mod = "SUPER"
local home = os.getenv("HOME") or ""
local bin_dir = os.getenv("XDG_BIN_HOME") or (home .. "/.local/bin")
local shell = bin_dir .. "/wiredos-shell"
local daemon = bin_dir .. "/wiredos-daemon"
local helper = bin_dir .. "/wiredos-helper"

-- ── Permissions ───────────────────────────────────────────────────────────────
hl.permission({ binary = shell, type = "screencopy", mode = "allow" })

-- ── Core Shell Keybindings (verified against wiredos-shell / wiredos-daemon) ─
hl.bind(mod .. " + S", hl.dsp.exec_cmd(shell .. " toggle tools"))
hl.bind(mod .. " + D", hl.dsp.exec_cmd(shell .. " toggle dashboard"))
hl.bind("SUPER + Super_L", hl.dsp.exec_cmd(shell .. " toggle launcher"), { release = true })
hl.bind(mod .. " + Space", hl.dsp.exec_cmd(shell .. " toggle launcher"))
hl.bind(mod .. " + TAB", hl.dsp.exec_cmd(shell .. " toggle overview"))
hl.bind(mod .. " + V", hl.dsp.exec_cmd(shell .. " toggle clipboard"))
hl.bind(mod .. " + PERIOD", hl.dsp.exec_cmd(shell .. " run emoji"))
hl.bind(mod .. " + ESCAPE", hl.dsp.exec_cmd(shell .. " toggle powermenu"))
hl.bind(mod .. " + N", hl.dsp.exec_cmd(shell .. " toggle notes"))
hl.bind(mod .. " + SHIFT + N", hl.dsp.exec_cmd(shell .. " toggle notifications"))
hl.bind(mod .. " + ALT + D", hl.dsp.exec_cmd(shell .. " toggle dock"))
hl.bind(mod .. " + P", hl.dsp.exec_cmd(shell .. " toggle presets"))
hl.bind(mod .. " + M", hl.dsp.exec_cmd(shell .. " toggle mirror"))
hl.bind(mod .. " + L", hl.dsp.exec_cmd(shell .. " toggle lockscreen"))
hl.bind(mod .. " + ALT + B", hl.dsp.exec_cmd(shell .. " reload"))
hl.bind(mod .. " + CTRL + ALT + B", hl.dsp.exec_cmd(shell .. " quit"))

-- ── Capture, OCR & QR / Barcode ───────────────────────────────────────────────
hl.bind("Print", hl.dsp.exec_cmd(daemon .. " screenshot region"))
hl.bind(mod .. " + SHIFT + S", hl.dsp.exec_cmd(daemon .. " screenshot region"))
hl.bind("SHIFT + Print", hl.dsp.exec_cmd(daemon .. " screenshot full"))
hl.bind(mod .. " + SHIFT + P", hl.dsp.exec_cmd(daemon .. " screenshot full"))
hl.bind(mod .. " + Print", hl.dsp.exec_cmd(daemon .. " screenshot window"))

-- Unified OCR (auto Latin + Japanese routing) and QR/barcode scanner (safe http(s) auto-open)
hl.bind(mod .. " + SHIFT + O", hl.dsp.exec_cmd(helper .. " ocr --lang auto"))
hl.bind(mod .. " + SHIFT + Q", hl.dsp.exec_cmd(shell .. " region qr"))

-- ── Optional Generic KeePassXC Vault Rules ────────────────────────────────────
hl.window_rule({
    match = {
        class = "^(org\\.keepassxc\\.KeePassXC|keepassxc)$",
        title = "^(KeePassXC|.* [-–—] KeePassXC|.*\\.kdbx.*|.*(Unlock|Desbloquear).*)$",
    },
    workspace = "special:vault silent",
    float = true,
    size = { "78%", "68%" },
    center = true,
})
hl.window_rule({
    match = {
        class = "^(org\\.keepassxc\\.KeePassXC|keepassxc)$",
        title = "(Access|Confirm|Allow)",
    },
    float = true,
    center = true,
    pin = true,
})
hl.bind(mod .. " + K", hl.dsp.toggle_special_workspace("vault"))

-- ── WiredOS Layer Rules (all shell surfaces) ─────────────────────────────────
hl.layer_rule({ match = { namespace = "wiredos-wallpaper" }, no_anim = true })
hl.layer_rule({ match = { namespace = "wiredos-shell-bar" }, no_anim = true, blur = true, ignore_alpha = 0.3 })
hl.layer_rule({ match = { namespace = "wiredos-notch" }, no_anim = true, blur = true, ignore_alpha = 0.2 })
hl.layer_rule({ match = { namespace = "wiredos-notch-host" }, no_anim = true, blur = true, ignore_alpha = 0.2 })
hl.layer_rule({ match = { namespace = "wiredos-dock" }, animation = "slide bottom", blur = true, ignore_alpha = 0.3 })
hl.layer_rule({ match = { namespace = "wiredos-dashboard" }, animation = "popin", blur = true, ignore_alpha = 0.3 })
hl.layer_rule({ match = { namespace = "wiredos-launcher" }, animation = "popin", blur = true, ignore_alpha = 0.3 })
hl.layer_rule({ match = { namespace = "wiredos-tools" }, animation = "popin", blur = true, ignore_alpha = 0.3 })
hl.layer_rule({ match = { namespace = "wiredos-notifications" }, animation = "slide right", blur = true, ignore_alpha = 0.3 })
hl.layer_rule({ match = { namespace = "wiredos-clipboard" }, animation = "popin", blur = true, ignore_alpha = 0.3 })
hl.layer_rule({ match = { namespace = "wiredos-notes" }, animation = "popin", blur = true, ignore_alpha = 0.3 })
hl.layer_rule({ match = { namespace = "wiredos-osd" }, animation = "popin", blur = true, ignore_alpha = 0.3 })
hl.layer_rule({ match = { namespace = "wiredos-overview" }, animation = "fade", blur = true, ignore_alpha = 0.3 })
hl.layer_rule({ match = { namespace = "wiredos-powermenu" }, animation = "popin", blur = true, ignore_alpha = 0.3 })
hl.layer_rule({ match = { namespace = "wiredos-lockscreen" }, animation = "fade", blur = true })
hl.layer_rule({ match = { namespace = "selection" }, animation = "fade" })
