use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::Path;

/// `<linux/rfkill.h>` `RFKILL_TYPE_WLAN`.
pub const RFKILL_TYPE_WLAN: u8 = 1;
/// `<linux/rfkill.h>` `RFKILL_TYPE_BLUETOOTH`.
pub const RFKILL_TYPE_BLUETOOTH: u8 = 2;
/// `<linux/rfkill.h>` `RFKILL_OP_CHANGE_ALL`.
pub const RFKILL_OP_CHANGE_ALL: u8 = 3;
/// V1 `struct rfkill_event` byte size (`idx: u32, type: u8, op: u8, soft: u8, hard: u8`).
pub const RFKILL_EVENT_SIZE_V1: usize = 8;

/// Encodes an 8-byte `<linux/rfkill.h>` `RFKILL_OP_CHANGE_ALL` event.
pub fn encode_change_all_event(kind: u8, blocked: bool) -> [u8; RFKILL_EVENT_SIZE_V1] {
    let soft = u8::from(blocked);
    [0, 0, 0, 0, kind, RFKILL_OP_CHANGE_ALL, soft, 0]
}

/// Applies a kernel rfkill soft-block (`blocked = true`) or unblock (`blocked = false`)
/// to all switches of `kind` by writing a native `rfkill_event` to `/dev/rfkill`.
pub fn set_type_blocked(kind: u8, blocked: bool) -> io::Result<()> {
    set_type_blocked_at(Path::new("/dev/rfkill"), kind, blocked)
}

fn set_type_blocked_at(dev_path: &Path, kind: u8, blocked: bool) -> io::Result<()> {
    let payload = encode_change_all_event(kind, blocked);
    let mut file = OpenOptions::new().write(true).open(dev_path)?;
    file.write_all(&payload)
}

/// Checks `/sys/class/rfkill` entries matching `sys_type` (`"bluetooth"` or `"wlan"`).
/// Returns `Some(true)` if any entry is unblocked (`soft == 0`), `Some(false)` if entries
/// exist and all are blocked, or `None` when no matching entries exist.
pub fn is_type_unblocked(sys_type: &str) -> Option<bool> {
    is_type_unblocked_in(Path::new("/sys/class/rfkill"), sys_type)
}

fn is_type_unblocked_in(root: &Path, sys_type: &str) -> Option<bool> {
    let entries = fs::read_dir(root).ok()?;
    let mut found = false;
    for entry in entries.flatten() {
        let path = entry.path();
        let kind_matches = fs::read_to_string(path.join("type"))
            .map(|k| k.trim() == sys_type)
            .unwrap_or(false);
        if !kind_matches {
            continue;
        }
        found = true;
        if fs::read_to_string(path.join("state"))
            .map(|s| s.trim() == "1")
            .unwrap_or(false)
        {
            return Some(true);
        }
    }
    found.then_some(false)
}

#[cfg(test)]
#[path = "../../test/rfkill/tests.rs"]
mod tests;
