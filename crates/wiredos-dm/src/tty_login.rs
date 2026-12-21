//! Serial Experiments Lain / Copland OS futuristic animated native Rust TTY login.
//!
//! Zero external crates (pure `libc` termios + `poll` + `localtime_r` + ANSI
//! 24-bit TrueColor + Unicode box-drawing):
//! - Automatic `strip_ansi_len` alignment (mathematically zero misalignment)
//! - Full-screen animated Wired rain + CRT scanline + hidden fading phrases
//!   referencing Lain, The Wired, `WiredOS`
//! - Single-buffer frame writes (zero flicker, ~12 Hz, stops 100% on login)
//! - < 1 MB RAM, < 5 ms startup, ECHO disabled, immediate volatile zeroize.

use crate::proto::SecretBytes;
use crate::sessions::SessionEntry;
use std::ffi::{CString, c_int};
use std::fs::File;
use std::io::{self, Read, Write};
use std::os::fd::{AsRawFd, FromRawFd};
use std::sync::atomic::{AtomicBool, Ordering};

const INNER_W: usize = 52; // Exact visible columns inside `│ ... │`
const CARD_W: usize = INNER_W + 2;
const CARD_H: usize = 15;
const MAX_VIS_PASS: usize = 24;

static WINCH_FLAG: AtomicBool = AtomicBool::new(false);

extern "C" fn handle_sigwinch(_sig: c_int) {
    WINCH_FLAG.store(true, Ordering::Relaxed);
}

struct SigwinchGuard {
    prev: libc::sigaction,
    installed: bool,
}

impl SigwinchGuard {
    fn install() -> Self {
        WINCH_FLAG.store(false, Ordering::Relaxed);
        let mut sa: libc::sigaction = unsafe { std::mem::zeroed() };
        let mut prev: libc::sigaction = unsafe { std::mem::zeroed() };
        sa.sa_sigaction = handle_sigwinch as *const () as libc::sighandler_t;
        unsafe { libc::sigemptyset(&mut sa.sa_mask) };
        sa.sa_flags = libc::SA_RESTART;
        let ok = unsafe { libc::sigaction(libc::SIGWINCH, &sa, &mut prev) } == 0;
        Self {
            prev,
            installed: ok,
        }
    }

    fn take_resized(&self) -> bool {
        WINCH_FLAG.swap(false, Ordering::Relaxed)
    }
}

impl Drop for SigwinchGuard {
    fn drop(&mut self) {
        if self.installed {
            unsafe {
                let _ = libc::sigaction(libc::SIGWINCH, &self.prev, std::ptr::null_mut());
            }
        }
    }
}

struct AltScreenGuard {
    fd: c_int,
}

impl AltScreenGuard {
    fn enter(tty: &mut File, fd: c_int) -> Self {
        let _ = tty.write_all(b"\x1b[?1049h\x1b[?25l\x1b[48;2;7;5;13m\x1b[2J\x1b[H");
        let _ = tty.flush();
        Self { fd }
    }
}

impl Drop for AltScreenGuard {
    fn drop(&mut self) {
        let seq = b"\x1b[0m\x1b[?25h\x1b[?1049l";
        unsafe {
            let _ = libc::write(self.fd, seq.as_ptr().cast(), seq.len());
        }
    }
}

const HIDDEN_PHRASES: [&str; 14] = [
    "present day, present time",
    "close the world, open the next",
    "are you listening?",
    "wiredos // layer 07",
    "the wired is everywhere",
    "everyone is connected",
    "who are you?",
    "signal detected :: wiredos",
    "i am here. in the wired.",
    "protocol 07 :: copland os",
    "memories are only records",
    "lets all love lain",
    "node::wiredos synchronized",
    "wake up...",
];

pub enum TtyAction {
    /// `session` indexes the discovered session list chosen at the TTY prompt.
    Login {
        user: String,
        password: SecretBytes,
        session: usize,
    },
    Poweroff,
    Reboot,
}

/// Session-cycle delta carried by a key press in raw mode. `first` is the
/// first byte read and `rest` the remaining bytes of its escape sequence
/// (empty for bare control bytes). Encodings accepted (xterm/VT100/rxvt):
/// `Tab`, `→`/`←` (CSI + SS3), `F2` (SS3 Q / CSI 12~), `Shift+F2` (CSI 1;2Q),
/// `Shift+Tab` (CSI Z) and `Shift+←`. `+1` next session, `-1` previous.
pub fn cycle_delta_from_key(first: u8, rest: &[u8]) -> Option<isize> {
    match first {
        0x09 => Some(1),
        0x1b => match rest {
            // `rest` keeps the CSI introducer `[` (or SS3 `O`) after ESC.
            [b'[', b'C'] | [b'O', b'C'] => Some(1),
            [b'[', b'D'] | [b'O', b'D'] => Some(-1),
            [b'O', b'Q'] => Some(1),
            [b'[', b'1', b'2', b'~'] => Some(1),
            // Shift+F2 arrives as `CSI 1;2Q` (xterm app-mode) or `CSI 1;2~`
            // (xterm normal mode / Linux console).
            [b'[', b'1', b';', b'2', b'Q'] | [b'[', b'1', b';', b'2', b'~'] => Some(-1),
            [b'[', b'Z'] => Some(-1),
            [b'[', b'1', b';', b'2', b'D'] => Some(-1),
            _ => None,
        },
        _ => None,
    }
}

/// Pure wrap-around cycle of the TTY session selector index (`delta` +1
/// forward, -1 backward). `None` when the list is empty (caller keeps state);
/// an out-of-range `current` is clamped, so it never panics.
pub fn cycle_session_index(current: usize, delta: isize, count: usize) -> Option<usize> {
    if count == 0 {
        return None;
    }
    let cur = current.min(count - 1) as isize;
    let len = count as isize;
    Some((((cur + delta) % len + len) % len) as usize)
}

struct TermiosGuard {
    fd: c_int,
    orig: libc::termios,
}

impl TermiosGuard {
    fn raw_no_echo(fd: c_int) -> io::Result<Self> {
        let mut orig: libc::termios = unsafe { std::mem::zeroed() };
        if unsafe { libc::tcgetattr(fd, &mut orig) } != 0 {
            return Err(io::Error::last_os_error());
        }
        let mut raw = orig;
        raw.c_lflag &= !(libc::ECHO | libc::ICANON | libc::ISIG);
        raw.c_cc[libc::VMIN] = 1;
        raw.c_cc[libc::VTIME] = 0;
        if unsafe { libc::tcsetattr(fd, libc::TCSANOW, &raw) } != 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(Self { fd, orig })
    }
}

impl Drop for TermiosGuard {
    fn drop(&mut self) {
        unsafe {
            let _ = libc::tcsetattr(self.fd, libc::TCSANOW, &self.orig);
        }
    }
}

fn open_tty(vt: u32) -> Result<File, String> {
    let path = format!("/dev/tty{vt}");
    let c_path = CString::new(path.as_str()).map_err(|_| "invalid tty path".to_string())?;
    let fd = unsafe {
        libc::open(
            c_path.as_ptr(),
            libc::O_RDWR | libc::O_NOCTTY | libc::O_CLOEXEC,
        )
    };
    if fd < 0 {
        return Err(format!("open {path}: {}", io::Error::last_os_error()));
    }
    Ok(unsafe { File::from_raw_fd(fd) })
}

fn get_tty_size(fd: c_int) -> (usize, usize) {
    let mut ws: libc::winsize = unsafe { std::mem::zeroed() };
    if unsafe { libc::ioctl(fd, libc::TIOCGWINSZ as _, &mut ws) } == 0
        && ws.ws_col >= (CARD_W + 4) as u16
        && ws.ws_row >= (CARD_H + 4) as u16
    {
        (ws.ws_col as usize, ws.ws_row as usize)
    } else {
        (80, 24)
    }
}

fn local_clock_hms() -> (i32, i32, i32) {
    let now = unsafe { libc::time(std::ptr::null_mut()) };
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    unsafe {
        libc::localtime_r(&now, &mut tm);
    }
    (tm.tm_hour, tm.tm_min, tm.tm_sec)
}

fn poll_readable(fd: c_int, timeout_ms: c_int) -> bool {
    let mut pfd = libc::pollfd {
        fd,
        events: libc::POLLIN,
        revents: 0,
    };
    let rc = unsafe { libc::poll(&mut pfd, 1, timeout_ms) };
    rc > 0 && (pfd.revents & libc::POLLIN) != 0
}

/// Counts exact visible terminal columns ignoring ANSI CSI escape sequences.
/// Drains the bytes of an escape sequence that follow the leading ESC, so
/// sequences split across multiple reads (kernel keyboard events can arrive
/// in fragments) still match completely. Stops at the first quiet gap of
/// ~4 ms or once 6 bytes are buffered (longest sequence we care about).
fn read_escape_seq(tty: &mut File, fd: c_int) -> Vec<u8> {
    let mut buf: Vec<u8> = Vec::with_capacity(8);
    let mut tmp = [0u8; 8];
    while buf.len() < 6 && poll_readable(fd, 4) {
        match tty.read(&mut tmp) {
            Ok(0) | Err(_) => break,
            Ok(k) => buf.extend_from_slice(&tmp[..k]),
        }
    }
    buf
}

fn char_display_width(c: char) -> usize {
    let cp = c as u32;
    // Control chars and combining marks occupy 0 terminal columns.
    if cp < 0x20
        || (0x7f..0xa0).contains(&cp)
        || (0x0300..=0x036f).contains(&cp)
        || (0x1ab0..=0x1aff).contains(&cp)
        || (0x1dc0..=0x1dff).contains(&cp)
        || (0x200b..=0x200f).contains(&cp)
        || (0x20d0..=0x20ff).contains(&cp)
        || (0xfe00..=0xfe0f).contains(&cp)
        || (0xfe20..=0xfe2f).contains(&cp)
    {
        return 0;
    }
    // East Asian Wide / Fullwidth and common wide emoji blocks.
    if (0x1100..=0x115f).contains(&cp)
        || (0x2e80..=0x303e).contains(&cp)
        || (0x3041..=0x33ff).contains(&cp)
        || (0x3400..=0x4dbf).contains(&cp)
        || (0x4e00..=0x9fff).contains(&cp)
        || (0xa000..=0xa4cf).contains(&cp)
        || (0xac00..=0xd7a3).contains(&cp)
        || (0xf900..=0xfaff).contains(&cp)
        || (0xfe30..=0xfe6f).contains(&cp)
        || (0xff01..=0xff60).contains(&cp)
        || (0xffe0..=0xffe6).contains(&cp)
        || (0x1f300..=0x1f64f).contains(&cp)
        || (0x1f900..=0x1f9ff).contains(&cp)
        || (0x20000..=0x2fffd).contains(&cp)
    {
        return 2;
    }
    // ASCII, box-drawing, bullets, Nerd Font PUA glyphs (single-cell on Linux/modern ttys).
    1
}

/// Counts exact visible terminal columns ignoring ANSI CSI/OSC escape sequences.
fn visible_cols(s: &str) -> usize {
    let mut cols = 0usize;
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\x1b' {
            match chars.peek() {
                Some(&'[') => {
                    chars.next();
                    for sc in chars.by_ref() {
                        if ('@'..='~').contains(&sc) {
                            break;
                        }
                    }
                }
                Some(&']') => {
                    chars.next();
                    while let Some(sc) = chars.next() {
                        if sc == '\x07' {
                            break;
                        }
                        if sc == '\x1b' && chars.peek() == Some(&'\\') {
                            chars.next();
                            break;
                        }
                    }
                }
                _ => {
                    chars.next();
                }
            }
        } else {
            cols += char_display_width(c);
        }
    }
    cols
}

/// Truncates `s` to at most `max_cols` visible columns while preserving ANSI SGR codes.
fn truncate_visible(s: &str, max_cols: usize) -> String {
    let mut out = String::with_capacity(s.len());
    let mut cols = 0usize;
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\x1b' {
            out.push(c);
            match chars.peek() {
                Some(&'[') => {
                    if let Some(bracket) = chars.next() {
                        out.push(bracket);
                    }
                    for sc in chars.by_ref() {
                        out.push(sc);
                        if ('@'..='~').contains(&sc) {
                            break;
                        }
                    }
                }
                Some(&']') => {
                    if let Some(bracket) = chars.next() {
                        out.push(bracket);
                    }
                    while let Some(sc) = chars.next() {
                        out.push(sc);
                        if sc == '\x07' {
                            break;
                        }
                        if sc == '\x1b' && chars.peek() == Some(&'\\') {
                            if let Some(bs) = chars.next() {
                                out.push(bs);
                            }
                            break;
                        }
                    }
                }
                _ => {
                    if let Some(sc) = chars.next() {
                        out.push(sc);
                    }
                }
            }
        } else {
            let w = char_display_width(c);
            if cols + w > max_cols {
                break;
            }
            cols += w;
            out.push(c);
        }
    }
    out
}

fn border_rgb(tick: u64, status: Option<&str>, establishing: bool) -> (u8, u8, u8) {
    if status.is_some() {
        return (247, 118, 142); // Neon crimson error
    }
    if establishing {
        return (115, 218, 202); // Cyber mint link established
    }
    let phase = (tick as f64 * 0.11).sin() * 0.5 + 0.5;
    let r = (199.0 + (125.0 - 199.0) * phase) as u8;
    let g = (146.0 + (207.0 - 146.0) * phase) as u8;
    let b = (234.0 + (255.0 - 234.0) * phase) as u8;
    (r, g, b)
}

fn waveform(tick: u64) -> String {
    const BARS: [&str; 8] = ["▁", "▂", "▃", "▄", "▅", "▆", "▇", "█"];
    let mut s = String::with_capacity(48);
    for i in 0..12usize {
        let v = ((tick as f64 * 0.35 + i as f64 * 0.72).sin() * 0.5 + 0.5) * 7.0;
        let idx = (v.round() as usize).min(7);
        s.push_str(BARS[idx]);
    }
    s
}

fn rain_hash(x: usize, y: usize) -> u32 {
    let mut n = (x as u32).wrapping_mul(374_761_393) ^ (y as u32).wrapping_mul(668_265_263);
    n = (n ^ (n >> 13)).wrapping_mul(1_274_126_177);
    n ^ (n >> 16)
}

struct GhostPhrase {
    text: &'static str,
    x: usize,
    y: usize,
    rgb: (u8, u8, u8),
}

/// Computes up to 2 subtle fading hidden phrases outside the central card.
fn active_ghost_phrases(
    cols: usize,
    rows: usize,
    top: usize,
    tick: u64,
) -> [Option<GhostPhrase>; 2] {
    let build = |slot: u64, upper: bool| -> Option<GhostPhrase> {
        let period = 64u64;
        let age = (tick + slot * 29) % period;
        if age >= 44 {
            return None; // Quiet dark gap between appearances
        }
        let epoch = (tick + slot * 29) / period;
        let h = rain_hash(epoch as usize, slot as usize + 31) as usize;
        let text = HIDDEN_PHRASES[h % HIDDEN_PHRASES.len()];
        let text_len = text.len();
        if text_len + 4 >= cols {
            return None;
        }
        let y_range = if upper {
            top.saturating_sub(1)
        } else {
            rows.saturating_sub(top + CARD_H + 1)
        };
        if y_range == 0 {
            return None;
        }
        let y = if upper {
            h % y_range
        } else {
            top + CARD_H + 1 + (h % y_range)
        };
        let x = (h / 7) % cols.saturating_sub(text_len + 2).max(1);
        // Smooth fade-in (0..10), hold (10..30), fade-out (30..44)
        let alpha = if age < 10 {
            age as f64 / 10.0
        } else if age < 30 {
            1.0
        } else {
            (44 - age) as f64 / 14.0
        };
        let (tr, tg, tb) = if slot.is_multiple_of(2) {
            (185.0, 140.0, 232.0) // Soft Wired mauve
        } else {
            (110.0, 198.0, 235.0) // Soft ghost cyan
        };
        let r = (7.0 + (tr - 7.0) * alpha * 0.72) as u8;
        let g = (5.0 + (tg - 5.0) * alpha * 0.72) as u8;
        let b = (13.0 + (tb - 13.0) * alpha * 0.72) as u8;
        Some(GhostPhrase {
            text,
            x,
            y,
            rgb: (r, g, b),
        })
    };
    [build(0, true), build(1, false)]
}

fn bg_glyph(x: usize, y: usize, tick: u64, rows: usize) -> (&'static str, (u8, u8, u8)) {
    const GLYPHS: [&str; 16] = [
        "0", "1", ":", "|", ".", "+", "*", "x", "·", "╌", "╎", "╱", "╲", "/", "\\", "·",
    ];
    let scan_y = (tick as usize) % rows.max(1);
    let is_scan = y == scan_y;

    if x.is_multiple_of(3) {
        let speed = 1 + (rain_hash(x, 7) as usize % 2);
        let head =
            ((tick as usize * speed) + (rain_hash(x, 19) as usize % (rows + 12))) % (rows + 12);
        if y <= head && head - y < 8 {
            let trail = head - y;
            let ch =
                GLYPHS[(rain_hash(x, y.wrapping_add(tick as usize / 2)) as usize) % GLYPHS.len()];
            let col = if trail == 0 {
                (170, 225, 255)
            } else if trail <= 2 {
                (155, 108, 210)
            } else if trail <= 5 {
                (92, 56, 138)
            } else {
                (44, 28, 68)
            };
            return (ch, col);
        }
    }

    if is_scan {
        return ("─", (48, 34, 72));
    }
    if x.is_multiple_of(6) && y.is_multiple_of(4) {
        return ("·", (34, 24, 52));
    }
    (" ", (7, 5, 13))
}

struct FrameState<'a> {
    cols: usize,
    rows: usize,
    user: &'a str,
    pass_len: usize,
    tick: u64,
    status: Option<&'a str>,
    establishing: bool,
    /// Discovered sessions shown below the card (numbered list + badges).
    sessions: &'a [SessionEntry],
    /// Index of the currently selected session inside `sessions`.
    selected: usize,
}

fn push_card_row(out: &mut String, br: u8, bg_c: u8, bb: u8, content: &str) {
    let clipped = truncate_visible(content, INNER_W);
    let vis_len = visible_cols(&clipped);
    let trail = INNER_W.saturating_sub(vis_len);
    out.push_str(&format!(
        "\x1b[48;2;10;8;18m\x1b[38;2;{br};{bg_c};{bb}m│\x1b[48;2;10;8;18m{clipped}{}\x1b[48;2;10;8;18m\x1b[38;2;{br};{bg_c};{bb}m│",
        " ".repeat(trail)
    ));
}

fn render_frame(tty: &mut File, st: &FrameState<'_>, full_clear: bool) {
    let out = render_frame_to_string(st, full_clear);
    let _ = tty.write_all(out.as_bytes());
    let _ = tty.flush();
}

fn render_frame_to_string(st: &FrameState<'_>, full_clear: bool) -> String {
    let FrameState {
        cols,
        rows,
        user,
        pass_len,
        tick,
        status,
        establishing,
        sessions,
        selected,
    } = *st;

    let top = rows.saturating_sub(CARD_H) / 2;
    let left = cols.saturating_sub(CARD_W) / 2;
    let right_start = (left + CARD_W).min(cols);
    let (br, bg_c, bb) = border_rgb(tick, status, establishing);

    let (hh, mm, ss) = local_clock_hms();
    let clock = format!("{hh:02}:{mm:02}:{ss:02}");
    let wave = waveform(tick);
    let user_trim = truncate_visible(user, 18);

    let vis_pass = pass_len.min(MAX_VIS_PASS);
    let bullets = "•".repeat(vis_pass);
    let pass_pad = " ".repeat(MAX_VIS_PASS.saturating_sub(vis_pass));
    let cursor = if (tick / 4).is_multiple_of(2) {
        "\x1b[38;2;220;185;248m█"
    } else {
        "\x1b[38;2;125;207;255m▓"
    };
    let dot = if (tick / 6).is_multiple_of(2) {
        "\x1b[38;2;115;218;202m●"
    } else {
        "\x1b[38;2;199;146;234m●"
    };

    let tagline = if tick % 47 == 0 || tick % 47 == 1 {
        "P r 3 s e n t   D @ y  //  P r e s e n t   T 1 m e"
    } else {
        "present day  //  present time  //  the wired"
    };

    let ghosts = active_ghost_phrases(cols, rows, top, tick);
    let mut out = String::with_capacity(cols * rows * 4 + 2048);
    out.push_str("\x1b[?25l");
    if full_clear {
        out.push_str("\x1b[48;2;7;5;13m\x1b[2J");
    }
    out.push_str("\x1b[H");

    let paint_bg_span = |buf: &mut String, y: usize, x0: usize, x1: usize| {
        let start = x0.min(cols);
        let end = x1.min(cols);
        if start >= end {
            return;
        }
        buf.push_str("\x1b[48;2;7;5;13m");
        for x in start..end {
            // Check if a hidden ghost phrase occupies (x, y)
            let mut ghost_hit = None;
            for g in ghosts.iter().flatten() {
                if y == g.y && x >= g.x && x < g.x + g.text.len() {
                    ghost_hit = Some((g.text.as_bytes()[x - g.x] as char, g.rgb));
                    break;
                }
            }
            if let Some((ch, (cr, cg, cb))) = ghost_hit {
                buf.push_str(&format!("\x1b[38;2;{cr};{cg};{cb}m{ch}"));
            } else {
                let (ch, (cr, cg, cb)) = bg_glyph(x, y, tick, rows);
                if ch == " " {
                    buf.push(' ');
                } else {
                    buf.push_str(&format!("\x1b[38;2;{cr};{cg};{cb}m{ch}"));
                }
            }
        }
    };

    // Compact centered help line painted *inside* the row budget (never after column `cols`).
    let help_raw =
        "\x1b[38;2;102;92;128m[F2/Tab] sesión  [Enter] entrar  [Ctrl+R] reiniciar  [Ctrl+P] apagar";
    let help = truncate_visible(help_raw, cols);
    let help_vis = visible_cols(&help);
    let help_left = cols.saturating_sub(help_vis) / 2;
    let help_right = (help_left + help_vis).min(cols);

    for y in 0..rows {
        if y < top {
            paint_bg_span(&mut out, y, 0, cols);
        } else if y == top + CARD_H {
            paint_bg_span(&mut out, y, 0, help_left);
            out.push_str("\x1b[48;2;7;5;13m");
            out.push_str(&help);
            paint_bg_span(&mut out, y, help_right, cols);
        } else if y > top + CARD_H {
            paint_bg_span(&mut out, y, 0, cols);
        } else {
            paint_bg_span(&mut out, y, 0, left);
            let card_row = y - top;
            match card_row {
                0 => {
                    out.push_str(&format!(
                        "\x1b[48;2;10;8;18m\x1b[38;2;{br};{bg_c};{bb}m╭{}╮",
                        "─".repeat(INNER_W)
                    ));
                }
                1 => {
                    let left_part =
                        format!("  {dot} \x1b[1;38;2;220;185;248mCOPLAND OS // NAVI\x1b[22m");
                    let right_part = format!("\x1b[38;2;125;207;255m{clock}  ");
                    let gap = INNER_W
                        .saturating_sub(visible_cols(&left_part) + visible_cols(&right_part));
                    let content = format!("{left_part}{}{right_part}", " ".repeat(gap));
                    push_card_row(&mut out, br, bg_c, bb, &content);
                }
                2 => {
                    let content = format!("  \x1b[38;2;130;116;158m{tagline}");
                    push_card_row(&mut out, br, bg_c, bb, &content);
                }
                3 | 7 => {
                    out.push_str(&format!(
                        "\x1b[48;2;10;8;18m\x1b[38;2;{br};{bg_c};{bb}m├{}┤",
                        "─".repeat(INNER_W)
                    ));
                }
                4 => {
                    // Selected session (name · badge), clipped to exact column budget so card width never moves.
                    let sess = sessions
                        .get(selected)
                        .map(|s| format!("{} · {}", s.name, s.badge()))
                        .unwrap_or_else(|| "ninguna".to_string());
                    let prefix = "  \x1b[38;2;120;108;146mlayer   \x1b[38;2;125;207;255m07\x1b[38;2;90;78;112m · \x1b[38;2;120;108;146msession  \x1b[38;2;228;220;245m";
                    let sess_budget = INNER_W.saturating_sub(visible_cols(prefix) + 2);
                    let sess_clipped = truncate_visible(&sess, sess_budget);
                    let content = format!("{prefix}{sess_clipped}");
                    push_card_row(&mut out, br, bg_c, bb, &content);
                }
                5 => {
                    let content = format!(
                        "  \x1b[38;2;120;108;146mnode    \x1b[1;38;2;220;185;248m{user_trim}\x1b[22m"
                    );
                    push_card_row(&mut out, br, bg_c, bb, &content);
                }
                6 => {
                    let content = format!(
                        "  \x1b[38;2;120;108;146msignal  \x1b[38;2;125;207;255m{wave}\x1b[38;2;90;78;112m · \x1b[38;2;115;218;202mSYNC:OK"
                    );
                    push_card_row(&mut out, br, bg_c, bb, &content);
                }
                8 | 10 | 12 => {
                    push_card_row(&mut out, br, bg_c, bb, "");
                }
                9 => {
                    let content = format!(
                        "    \x1b[38;2;130;116;158mKEY ▸  \x1b[38;2;{br};{bg_c};{bb}m[\x1b[38;2;220;185;248m {bullets}{cursor}{pass_pad} \x1b[38;2;{br};{bg_c};{bb}m]"
                    );
                    push_card_row(&mut out, br, bg_c, bb, &content);
                }
                11 => {
                    if establishing {
                        let content = "    \x1b[1;38;2;115;218;202mLINK ESTABLISHED // ENTERING WIRED...\x1b[22m";
                        push_card_row(&mut out, br, bg_c, bb, content);
                    } else if let Some(msg) = status {
                        let m = truncate_visible(msg, 42);
                        let content = format!("    \x1b[1;38;2;247;118;142m✖ {m}\x1b[22m");
                        push_card_row(&mut out, br, bg_c, bb, &content);
                    } else {
                        let content =
                            "    \x1b[38;2;112;100;136mno matter where you go, everyone is wired";
                        push_card_row(&mut out, br, bg_c, bb, content);
                    }
                }
                13 => {
                    let content =
                        "\x1b[38;2;102;92;128m  [enter] connect · [ctrl+r] reboot · [ctrl+p] off";
                    push_card_row(&mut out, br, bg_c, bb, content);
                }
                14 => {
                    out.push_str(&format!(
                        "\x1b[48;2;10;8;18m\x1b[38;2;{br};{bg_c};{bb}m╰{}╯",
                        "─".repeat(INNER_W)
                    ));
                }
                _ => {}
            }
            paint_bg_span(&mut out, y, right_start, cols);
        }
        if y + 1 < rows {
            out.push_str("\r\n");
        }
    }

    out.push_str("\x1b[0m");
    out
}

pub fn show_establishing(vt: u32, user: &str) {
    if let Ok(mut tty) = open_tty(vt) {
        let (cols, rows) = get_tty_size(tty.as_raw_fd());
        render_frame(
            &mut tty,
            &FrameState {
                cols,
                rows,
                user,
                pass_len: 0,
                tick: 1,
                status: None,
                establishing: true,
                sessions: &[],
                selected: 0,
            },
            false,
        );
    }
}

pub fn prompt_login(
    vt: u32,
    default_user: &str,
    status: Option<&str>,
    sessions: &[SessionEntry],
    selected: usize,
) -> Result<TtyAction, String> {
    let mut tty = open_tty(vt)?;
    let fd = tty.as_raw_fd();
    let _guard = TermiosGuard::raw_no_echo(fd).map_err(|e| format!("termios: {e}"))?;
    let _alt = AltScreenGuard::enter(&mut tty, fd);
    let winch = SigwinchGuard::install();
    let (mut cols, mut rows) = get_tty_size(fd);

    let mut pass: Vec<u8> = Vec::with_capacity(64);
    let mut byte = [0u8; 1];
    let mut tick: u64 = 0;
    let mut cur_status = status;
    // Session cycling (`F2`/`Tab`/`→`/`←`/`Shift+Tab`) stays available while
    // typing the password; the chosen index rides along on `TtyAction::Login`.
    let mut selected = selected.min(sessions.len().saturating_sub(1));

    render_frame(
        &mut tty,
        &FrameState {
            cols,
            rows,
            user: default_user,
            pass_len: pass.len(),
            tick,
            status: cur_status,
            establishing: false,
            sessions,
            selected,
        },
        true,
    );

    loop {
        if !poll_readable(fd, 85) {
            // Re-query TTY dimensions on SIGWINCH or early-boot fbcon resize
            // so the greeter always fills 100% of the screen cleanly.
            let (nc, nr) = get_tty_size(fd);
            let resized = winch.take_resized() || nc != cols || nr != rows;
            if resized {
                cols = nc;
                rows = nr;
            }
            tick = tick.wrapping_add(1);
            render_frame(
                &mut tty,
                &FrameState {
                    cols,
                    rows,
                    user: default_user,
                    pass_len: pass.len(),
                    tick,
                    status: cur_status,
                    establishing: false,
                    sessions,
                    selected,
                },
                resized,
            );
            continue;
        }

        match tty.read(&mut byte) {
            Ok(0) => {
                crate::proto::zeroize(&mut pass);
                return Err("tty EOF".to_string());
            }
            Ok(_) => {
                cur_status = None;
                match byte[0] {
                    b'\r' | b'\n' => {
                        if !pass.is_empty() {
                            return Ok(TtyAction::Login {
                                user: default_user.to_string(),
                                password: SecretBytes::new(pass),
                                session: selected,
                            });
                        }
                    }
                    0x7f | 0x08 => {
                        if let Some(last) = pass.last_mut() {
                            unsafe { std::ptr::write_volatile(last, 0) };
                        }
                        pass.pop();
                    }
                    0x12 => {
                        crate::proto::zeroize(&mut pass);
                        let _ = tty.write_all(b"\x1b[48;2;0;0;0m\x1b[2J\x1b[H\x1b[?25l");
                        let _ = tty.flush();
                        return Ok(TtyAction::Reboot);
                    }
                    0x10 => {
                        crate::proto::zeroize(&mut pass);
                        let _ = tty.write_all(b"\x1b[48;2;0;0;0m\x1b[2J\x1b[H\x1b[?25l");
                        let _ = tty.flush();
                        return Ok(TtyAction::Poweroff);
                    }
                    0x03 | 0x15 => {
                        crate::proto::zeroize(&mut pass);
                        pass.clear();
                    }
                    0x09 => {
                        if let Some(next) = cycle_session_index(selected, 1, sessions.len()) {
                            selected = next;
                        }
                    }
                    0x1b => {
                        let seq = read_escape_seq(&mut tty, fd);
                        // Journal evidence: consoles/keyboards vary in how
                        // function keys arrive; hex-only (never password bytes).
                        eprintln!("wiredos-dm: tty escape seq: {:02x?}", seq);
                        if let Some(delta) = cycle_delta_from_key(byte[0], &seq)
                            && let Some(next) = cycle_session_index(selected, delta, sessions.len())
                        {
                            selected = next;
                        }
                    }
                    b if b < 0x20 => {
                        // Unhandled control byte (e.g. a function key the
                        // console maps oddly): hex for diagnosis only.
                        eprintln!("wiredos-dm: tty ctrl byte: {b:#04x}");
                    }
                    b if (0x20..=0x7e).contains(&b) && pass.len() < 1024 => {
                        pass.push(b);
                    }
                    _ => {}
                }
                let (nc, nr) = get_tty_size(fd);
                let resized = winch.take_resized() || nc != cols || nr != rows;
                if resized {
                    cols = nc;
                    rows = nr;
                }
                tick = tick.wrapping_add(1);
                render_frame(
                    &mut tty,
                    &FrameState {
                        cols,
                        rows,
                        user: default_user,
                        pass_len: pass.len(),
                        tick,
                        status: None,
                        establishing: false,
                        sessions,
                        selected,
                    },
                    resized,
                );
            }
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(e) => {
                crate::proto::zeroize(&mut pass);
                return Err(format!("tty read: {e}"));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sessions::{SessionEntry, SessionType};

    fn entry(id: &str, name: &str, kind: SessionType, uwsm: bool) -> SessionEntry {
        SessionEntry {
            id: id.into(),
            name: name.into(),
            comment: String::new(),
            exec: vec!["/usr/bin/true".into()],
            desktop_names: name.into(),
            session_type: kind,
            uwsm,
        }
    }

    fn sample() -> Vec<SessionEntry> {
        vec![
            entry(
                "hyprland-uwsm",
                "Hyprland (uwsm)",
                SessionType::Wayland,
                true,
            ),
            entry("hyprland", "Hyprland", SessionType::Wayland, false),
            entry("niri", "niri", SessionType::Wayland, false),
            entry("x11", "X11 session", SessionType::X11, false),
        ]
    }

    #[test]
    fn tty_session_cycle_wraps_and_handles_edge_lists() {
        // Empty list: nothing to select.
        assert_eq!(cycle_session_index(0, 1, 0), None);
        assert_eq!(cycle_session_index(0, -1, 0), None);
        // Single session: stays put in both directions.
        assert_eq!(cycle_session_index(0, 1, 1), Some(0));
        assert_eq!(cycle_session_index(0, -1, 1), Some(0));
        // Forward/backward wrap-around.
        assert_eq!(cycle_session_index(3, 1, 4), Some(0));
        assert_eq!(cycle_session_index(0, -1, 4), Some(3));
        // Plain steps.
        assert_eq!(cycle_session_index(1, 1, 4), Some(2));
        assert_eq!(cycle_session_index(1, -1, 4), Some(0));
        // Delta larger than the list length still wraps.
        assert_eq!(cycle_session_index(0, 9, 4), Some(1));
        assert_eq!(cycle_session_index(0, -9, 4), Some(3));
        // Stale out-of-range index clamps to the last row, then cycles (never
        // panics): 9 -> 3, +1 wraps to 0; -1 lands on 2.
        assert_eq!(cycle_session_index(9, 1, 4), Some(0));
        assert_eq!(cycle_session_index(9, -1, 4), Some(2));
    }

    #[test]
    fn tty_cycle_delta_accepts_documented_key_encodings() {
        // Tab -> next.
        assert_eq!(cycle_delta_from_key(0x09, &[]), Some(1));
        // Right arrow (CSI C / SS3 C) and F2 (SS3 Q / CSI 12~) -> next.
        assert_eq!(cycle_delta_from_key(0x1b, b"[C"), Some(1));
        assert_eq!(cycle_delta_from_key(0x1b, b"OC"), Some(1));
        assert_eq!(cycle_delta_from_key(0x1b, b"OQ"), Some(1));
        assert_eq!(cycle_delta_from_key(0x1b, b"[12~"), Some(1));
        // Left arrow (CSI D / SS3 D), Shift+Tab (CSI Z), Shift+F2 (CSI 1;2Q),
        // Shift+Left (CSI 1;2D) -> previous.
        assert_eq!(cycle_delta_from_key(0x1b, b"[D"), Some(-1));
        assert_eq!(cycle_delta_from_key(0x1b, b"OD"), Some(-1));
        assert_eq!(cycle_delta_from_key(0x1b, b"[Z"), Some(-1));
        assert_eq!(cycle_delta_from_key(0x1b, b"[1;2Q"), Some(-1));
        assert_eq!(cycle_delta_from_key(0x1b, b"[1;2~"), Some(-1));
        assert_eq!(cycle_delta_from_key(0x1b, b"[1;2D"), Some(-1));
        // Unknown sequences / bare bytes are ignored.
        assert_eq!(cycle_delta_from_key(0x1b, b"[A"), None);
        assert_eq!(cycle_delta_from_key(0x1b, b""), None);
        assert_eq!(cycle_delta_from_key(b'a', &[]), None);
        assert_eq!(cycle_delta_from_key(b'\r', &[]), None);
    }

    #[test]
    fn tty_frame_renders_session_in_card_help_and_selection() {
        let sessions = sample();
        let mk = |cols: usize, rows: usize, selected: usize| FrameState {
            cols,
            rows,
            user: "alice",
            pass_len: 0,
            tick: 3,
            status: None,
            establishing: false,
            sessions: &sessions,
            selected,
        };

        let frame = render_frame_to_string(&mk(80, 24, 1), false);
        // The session lives inside the card's `session` row (bright fg =
        // 38;2;228;220;245), not the old hardcoded `uwsm/hyprland`.
        assert!(frame.contains("245mHyprland · Wayland"));
        assert!(!frame.contains("uwsm/hyprland"));
        // No separate numbered list/picker anymore (user ask).
        assert!(!frame.contains("[0] "));
        assert!(!frame.contains("[3] "));
        // Compact help line mentions the cycling keys.
        assert!(frame.contains("[F2/Tab] sesión"));
        assert!(frame.contains("[Enter] entrar"));
        // Single `▸` glyph: the card's fixed "KEY ▸" row only.
        assert_eq!(frame.matches('▸').count(), 1);

        // Cycling the index moves the card's session row.
        let frame3 = render_frame_to_string(&mk(80, 24, 3), false);
        assert!(frame3.contains("245mX11 session · X11"));
        assert!(!frame3.contains("245mHyprland · Wayland"));
    }

    fn strip_ansi(s: &str) -> String {
        let mut out = String::with_capacity(s.len());
        let mut chars = s.chars().peekable();
        while let Some(c) = chars.next() {
            if c == '\x1b' {
                match chars.peek() {
                    Some(&'[') => {
                        chars.next();
                        for sc in chars.by_ref() {
                            if ('@'..='~').contains(&sc) {
                                break;
                            }
                        }
                    }
                    Some(&']') => {
                        chars.next();
                        while let Some(sc) = chars.next() {
                            if sc == '\x07' {
                                break;
                            }
                            if sc == '\x1b' && chars.peek() == Some(&'\\') {
                                chars.next();
                                break;
                            }
                        }
                    }
                    _ => {
                        chars.next();
                    }
                }
            } else {
                out.push(c);
            }
        }
        out
    }

    fn card_border_coords(frame: &str) -> Vec<(usize, usize, usize)> {
        let body = frame.strip_suffix("\x1b[0m").unwrap_or(frame);
        body.split("\r\n")
            .enumerate()
            .filter_map(|(row, line)| {
                let plain = strip_ansi(line);
                let chars: Vec<char> = plain.chars().collect();
                let left = chars
                    .iter()
                    .position(|c| matches!(c, '╭' | '├' | '╰' | '│'))?;
                let right = chars
                    .iter()
                    .rposition(|c| matches!(c, '╮' | '┤' | '╯' | '│'))?;
                Some((row, left, right - left + 1))
            })
            .collect()
    }

    #[test]
    fn visible_cols_ignores_ansi_and_counts_utf8() {
        assert_eq!(visible_cols("\x1b[1;38;2;220;185;248mhello\x1b[0m"), 5);
        assert_eq!(visible_cols("\x1b]0;window title\x07ok"), 2);
        assert_eq!(visible_cols("╭───╮"), 5);
        // Combining accent adds 0 columns; Nerd Font PUA counts as 1 cell.
        assert_eq!(visible_cols("e\u{0301}"), 1);
        assert_eq!(visible_cols("\u{f015} home"), 6);
        assert_eq!(truncate_visible("\x1b[31mabcdef\x1b[0m", 3), "\x1b[31mabc");
    }

    #[test]
    fn frame_keeps_fixed_row_col_width_across_sessions_and_errors() {
        let sessions = vec![
            entry("niri", "niri", SessionType::Wayland, false),
            entry(
                "very-long-session",
                "Extremely Long Wayland Compositor Session Name v99",
                SessionType::Wayland,
                true,
            ),
        ];
        for (cols, rows) in [(80, 24), (120, 40)] {
            let short = render_frame_to_string(
                &FrameState {
                    cols,
                    rows,
                    user: "alice",
                    pass_len: 0,
                    tick: 5,
                    status: None,
                    establishing: false,
                    sessions: &sessions,
                    selected: 0,
                },
                false,
            );
            let long = render_frame_to_string(
                &FrameState {
                    cols,
                    rows,
                    user: "alice",
                    pass_len: 12,
                    tick: 5,
                    status: None,
                    establishing: false,
                    sessions: &sessions,
                    selected: 1,
                },
                false,
            );
            let err = render_frame_to_string(
                &FrameState {
                    cols,
                    rows,
                    user: "alice",
                    pass_len: 0,
                    tick: 5,
                    status: Some("ACCESS DENIED // SIGNAL LOST — EXTRA LONG MESSAGE"),
                    establishing: false,
                    sessions: &sessions,
                    selected: 1,
                },
                false,
            );

            // Every single line has exact visual width == `cols` (no line-wrap/scroll).
            for frame in [&short, &long, &err] {
                let body = frame.strip_suffix("\x1b[0m").unwrap_or(frame);
                let lines: Vec<&str> = body.split("\r\n").collect();
                assert_eq!(lines.len(), rows);
                for (y, line) in lines.iter().enumerate() {
                    assert_eq!(
                        visible_cols(line),
                        cols,
                        "row {y} overflowed/underflowed on {cols}x{rows}"
                    );
                }
                assert!(!frame.contains("\x1b[2J"));
            }

            // Card borders stay at the exact same (row, col, width) across all states.
            let coords_short = card_border_coords(&short);
            let coords_long = card_border_coords(&long);
            let coords_err = card_border_coords(&err);
            assert_eq!(coords_short.len(), CARD_H);
            assert_eq!(coords_short, coords_long);
            assert_eq!(coords_short, coords_err);
            for &(_, left, width) in &coords_short {
                assert_eq!(left, (cols - CARD_W) / 2);
                assert_eq!(width, CARD_W);
            }
        }
    }
}
