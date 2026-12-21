pub const FONT: &str = "Phosphor-Bold";
pub const OVERVIEW: &str = "\u{e5da}";
pub const LAYOUT: &str = "\u{e6d6}";
pub const DWINDLE: &str = "\u{ec24}";
pub const MASTER: &str = "\u{e462}";
pub const SCROLLING: &str = "\u{ed32}";
pub const MONOCLE: &str = "\u{ee50}";
pub const LOCK: &str = "\u{e2fa}";
pub const SUSPEND: &str = "\u{e58e}";
pub const LOGOUT: &str = "\u{e42a}";
pub const REBOOT: &str = "\u{e094}";
pub const SHUTDOWN: &str = "\u{e3da}";
pub const HIBERNATE: &str = "\u{f2dc}";
pub const CARET_LEFT: &str = "\u{e138}";
pub const CARET_RIGHT: &str = "\u{e13a}";
pub const CARET_UP: &str = "\u{e13c}";
pub const CARET_DOWN: &str = "\u{e136}";
pub const CARET_DOUBLE_UP: &str = "\u{e12c}";
pub const CARET_DOUBLE_DOWN: &str = "\u{e126}";
pub const WIDGETS: &str = "\u{eb02}";
pub const TERMINAL_WINDOW: &str = "\u{eae8}";
pub const CLIPBOARD: &str = "\u{e196}";
pub const EMOJI: &str = "\u{e666}";
pub const SHORTCUT: &str = "\u{ed52}";
pub const LAUNCH: &str = "\u{e3fc}";
pub const PIN: &str = "\u{e3e2}";
pub const UNPIN: &str = "\u{e3e4}";
pub const POP_OPEN: &str = "\u{e5de}";
pub const HAND_GRAB: &str = "\u{e57c}";
pub const CPU: &str = "\u{e610}";
pub const GPU: &str = "\u{e612}";
pub const RAM: &str = "\u{e9c4}";
pub const DISK: &str = "\u{e248}";
pub const SSD: &str = "\u{e1de}";
pub const HDD: &str = "\u{e29e}";
pub const TEMPERATURE: &str = "\u{e5cc}";
pub const AT: &str = "\u{e0ac}";
pub const GEAR: &str = "\u{e272}";
pub const GLASS_MINUS: &str = "\u{e30e}";
pub const GLASS_PLUS: &str = "\u{e310}";
pub const CIRCUITRY: &str = "\u{e9c2}";
pub const ROBOT: &str = "\u{e762}";
pub const WIFI_OFF: &str = "\u{e4f2}";
pub const WIFI_NONE: &str = "\u{e4f0}";
pub const WIFI_LOW: &str = "\u{e4ec}";
pub const WIFI_MEDIUM: &str = "\u{e4ee}";
pub const WIFI_HIGH: &str = "\u{e4ea}";
pub const BLUETOOTH: &str = "\u{e0da}";
pub const BLUETOOTH_CONNECTED: &str = "\u{e0dc}";
pub const BLUETOOTH_OFF: &str = "\u{e0de}";
pub const CAFFEINE: &str = "\u{e1c2}";
pub const GAME_MODE: &str = "\u{e26e}";
pub const TOOLBOX: &str = "\u{eca0}";
pub const REGION_SCREENSHOT: &str = "\u{e69a}";
pub const WINDOW_SCREENSHOT: &str = "\u{e1d0}";
pub const FULL_SCREENSHOT: &str = "\u{e626}";
pub const SCREENSHOTS: &str = "\u{e2cc}";
pub const RECORD_SCREEN: &str = "\u{e4da}";
pub const RECORDINGS: &str = "\u{e792}";
pub const BELL: &str = "\u{e0ce}";
pub const BELL_RINGING: &str = "\u{e5e8}";
pub const BELL_Z: &str = "\u{e5ee}";
pub const PLAY: &str = "\u{e3d0}";
pub const PAUSE: &str = "\u{e39e}";
pub const STOP: &str = "\u{e46c}";
pub const PREVIOUS: &str = "\u{e5a4}";
pub const NEXT: &str = "\u{e5a6}";
pub const SHUFFLE: &str = "\u{e422}";
pub const REPEAT: &str = "\u{e3f6}";
pub const REPEAT_ONCE: &str = "\u{e3f8}";
pub const PLAYER: &str = "\u{ecac}";
pub const SPOTIFY: &str = "\u{f04c7}";
pub const FIREFOX: &str = "\u{f0239}";
pub const CHROMIUM: &str = "\u{f268}";
pub const TELEGRAM: &str = "\u{f2c6}";
pub const PLAYER_SYMBOL_FONT: &str = "Symbols Nerd Font";

/// the four player-app icons (`spotify`, `firefox`, `chromium`, `telegram`),
/// whose values are wrapped in `<font face='Symbols Nerd Font Mono'>…</font>`
/// four glyphs and `Phosphor-Bold` (`FONT`) for everything else, so cairo
/// (`draw_phosphor_icon`) and CSS font chains resolve each glyph the same way
pub fn glyph_font(glyph: &str) -> &'static str {
    if glyph == SPOTIFY || glyph == FIREFOX || glyph == CHROMIUM || glyph == TELEGRAM {
        return PLAYER_SYMBOL_FONT;
    }
    let mut chars = glyph.chars();
    if let (Some(ch), None) = (chars.next(), chars.next()) {
        let is_known_phosphor = glyph == HIBERNATE
            || glyph == ROBOT
            || glyph == RECORDINGS
            || glyph == BALANCED
            || glyph == BATTERY_FULL
            || glyph == BATTERY_HIGH
            || glyph == BATTERY_MEDIUM
            || glyph == BATTERY_LOW;
        let cp = ch as u32;
        if !is_known_phosphor
            && ((0xE700..=0xE7FF).contains(&cp)
                || (0xF000..=0xF8FF).contains(&cp)
                || (0x23FB..=0x23FE).contains(&cp))
        {
            return PLAYER_SYMBOL_FONT;
        }
    }
    FONT
}

pub const CLOCK: &str = "\u{e19a}";
pub const TIMER: &str = "\u{e492}";
pub const SPEAKER_SLASH: &str = "\u{e45a}";
pub const SPEAKER_X: &str = "\u{e45c}";
pub const SPEAKER_NONE: &str = "\u{e44e}";
pub const SPEAKER_LOW: &str = "\u{e44c}";
pub const SPEAKER_HIGH: &str = "\u{e44a}";
pub const MIC: &str = "\u{e326}";
pub const MIC_SLASH: &str = "\u{e328}";
pub const LIGHTNING: &str = "\u{e2de}";
pub const PLUG: &str = "\u{eb5c}";
pub const POWER_SAVE: &str = "\u{e2da}";
pub const POWER: &str = "";
pub const BALANCED: &str = "\u{e750}";
pub const PERFORMANCE: &str = "\u{e3fe}";
pub const KEYBOARD: &str = "\u{e2d8}";
pub const ARROW_UP: &str = "\u{e08e}";
pub const ARROW_DOWN: &str = "\u{e03e}";
pub const ARROW_LEFT: &str = "\u{e058}";
pub const ARROW_RIGHT: &str = "\u{e06c}";
pub const ACCEPT: &str = "\u{e182}";
pub const CANCEL: &str = "\u{e4f6}";
pub const PLUS: &str = "\u{e3d4}";
pub const MINUS: &str = "\u{e32a}";
pub const ALERT: &str = "\u{e4e0}";
pub const EDIT: &str = "\u{e3b2}";
pub const TRASH: &str = "\u{e4a6}";
pub const COPY: &str = "\u{e1ca}";
pub const IMAGE: &str = "\u{e2ca}";
pub const BROOM: &str = "\u{ec54}";
pub const XEYES: &str = "\u{e442}";
pub const INFO: &str = "\u{e2ce}";
pub const SUN: &str = "\u{e472}";
pub const MOON: &str = "\u{e330}";
pub const USER: &str = "\u{e4c2}";
pub const SPINNER_GAP: &str = "\u{e66c}";
pub const CIRCLE_NOTCH: &str = "\u{eb44}";
pub const FILE: &str = "\u{e230}";
pub const NOTE: &str = "\u{e348}";
pub const LINK: &str = "\u{e2e2}";
pub const GLOBE: &str = "\u{e288}";
pub const CACTUS: &str = "\u{e918}";
pub const SYNC: &str = "\u{e094}";
pub const PICKER: &str = "\u{e568}";
pub const TEXT_T: &str = "\u{e48a}";
pub const QR_CODE: &str = "\u{e3e6}";
pub const WEBCAM: &str = "\u{e9b2}";
pub const WEBCAM_SLASH: &str = "\u{ecdc}";
pub const FLIP_X: &str = "\u{ed6a}";
pub const CROP: &str = "\u{e1d4}";
pub const ARROWS_OUT: &str = "\u{e0a2}";
pub const ALIGN_LEFT: &str = "\u{e484}";
pub const ALIGN_CENTER: &str = "\u{e480}";
pub const ALIGN_RIGHT: &str = "\u{e486}";
pub const ALIGN_JUSTIFY: &str = "\u{e482}";
pub const MARKDOWN: &str = "\u{e508}";
pub const FADERS: &str = "\u{e228}";
pub const PAINT_BRUSH: &str = "\u{e590}";
pub const ARROW_COUNTER_CLOCKWISE: &str = "\u{e038}";
pub const ARROW_FAT_LINES_DOWN: &str = "\u{e524}";
pub const ARROWS_OUT_CARDINAL: &str = "\u{e0a4}";
pub const DOTS_NINE: &str = "\u{e1fc}";
pub const HEART: &str = "\u{e2a8}";
pub const ARROW_SQUARE_OUT: &str = "\u{e5de}";
pub const CIRCLE_HALF: &str = "\u{e18c}";
pub const CIRCLE: &str = "\u{e18a}";
pub const RANGE: &str = "\u{eb06}";
pub const HEADPHONES: &str = "\u{e2a6}";
pub const MOUSE: &str = "\u{e33a}";
pub const PHONE: &str = "\u{e3b8}";
pub const WATCH: &str = "\u{e4e6}";
pub const GAMEPAD: &str = "\u{e26e}";
pub const PRINTER: &str = "\u{e3dc}";
pub const CAMERA: &str = "\u{e10e}";
pub const SPEAKER: &str = "\u{ea08}";
pub const BATTERY_FULL: &str = "\u{e7c4}";
pub const BATTERY_HIGH: &str = "\u{e7c2}";
pub const BATTERY_MEDIUM: &str = "\u{e7c0}";
pub const BATTERY_LOW: &str = "\u{e7be}";
pub const BATTERY_EMPTY: &str = "\u{e0ca}";
pub const BATTERY_CHARGING: &str = "\u{e0bc}";
pub const WAVEFORM: &str = "\u{e802}";
pub const SPARKLE: &str = "\u{e6a2}";
pub const ETHERNET: &str = "\u{edde}";
pub const SHIELD_CHECK: &str = "\u{e40c}";
pub const SHIELD: &str = "\u{e40a}";
pub const COMPOSITOR: &str = "\u{e0f6}";
pub const APERTURE: &str = "\u{e00a}";
pub const MAGIC_WAND: &str = "\u{e6b6}";
pub const GOOGLE: &str = "\u{e292}";
pub const PUZZLE_PIECE: &str = "\u{e596}";

pub const PALETTE: &str = PAINT_BRUSH;
pub const CORNERS_OUT: &str = ARROWS_OUT;
pub const DROP: &str = SPARKLE;
pub const ARROWS_OUT_SIMPLE: &str = ARROWS_OUT;
pub const SQUARES_FOUR: &str = LAYOUT;
pub const MAP_PIN: &str = GLOBE;
pub const THERMOMETER: &str = TEMPERATURE;
pub const WINDOWS_LOGO: &str = TERMINAL_WINDOW;
pub const FRAME_CORNERS: &str = CROP;

#[cfg(test)]
#[path = "../../test/icons/tests.rs"]
mod tests;
