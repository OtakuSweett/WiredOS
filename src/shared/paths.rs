use std::ffi::CStr;
use std::os::unix::ffi::OsStringExt;
use std::path::PathBuf;

pub fn home_dir() -> PathBuf {
    if let Some(home) = std::env::var_os("HOME") {
        return PathBuf::from(home);
    }

    let uid = unsafe { libc::getuid() };
    let mut record = unsafe { std::mem::zeroed::<libc::passwd>() };
    let mut result = std::ptr::null_mut();
    let mut buffer = vec![0u8; 16 * 1024];
    let status = unsafe {
        libc::getpwuid_r(
            uid,
            &raw mut record,
            buffer.as_mut_ptr().cast(),
            buffer.len(),
            &raw mut result,
        )
    };
    if status == 0 && !result.is_null() && !record.pw_dir.is_null() {
        let path = unsafe { CStr::from_ptr(record.pw_dir) };
        return std::ffi::OsString::from_vec(path.to_bytes().to_vec()).into();
    }

    std::env::temp_dir().join(format!("wiredos-{uid}"))
}

pub fn wiredos_config_dir() -> PathBuf {
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .filter(|v| !v.is_empty())
        .map_or_else(|| home_dir().join(".config"), PathBuf::from);
    base.join("wiredos/config")
}

/// Resolves the sibling `wiredos-helper` binary next to the current executable,
/// falling back to `wiredos-helper` on `PATH`.
pub fn helper_binary() -> PathBuf {
    if let Ok(exe) = std::env::current_exe()
        && let Some(dir) = exe.parent()
    {
        let sibling = dir.join("wiredos-helper");
        if sibling.is_file() {
            return sibling;
        }
    }
    PathBuf::from("wiredos-helper")
}
