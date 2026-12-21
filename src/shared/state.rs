use serde_json::{Map, Value};
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

static TEMP_SEQUENCE: AtomicU64 = AtomicU64::new(0);

pub fn states_path() -> PathBuf {
    let root = std::env::var_os("XDG_STATE_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| crate::shared::paths::home_dir().join(".local/state"));
    root.join("wiredos/states.json")
}

pub fn get() -> io::Result<Value> {
    get_at(&states_path())
}

pub fn set(key: &str, value: Value) -> io::Result<Value> {
    set_at(&states_path(), key, value)
}

pub fn merge(data: Value) -> io::Result<Value> {
    merge_at(&states_path(), data)
}

pub fn clear() -> io::Result<Value> {
    clear_at(&states_path())
}

pub fn parse_systray_hidden(value: Option<&Value>) -> Vec<String> {
    value
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|v| v.as_str().map(str::to_owned))
                .collect()
        })
        .unwrap_or_default()
}

/// Tanda 2 deviation (user request): persisted drag order of the overflow
/// popup; same string-array shape as `systrayHidden`.
pub fn parse_systray_order(value: Option<&Value>) -> Vec<String> {
    parse_systray_hidden(value)
}

fn get_at(path: &Path) -> io::Result<Value> {
    let _lock = StateLock::acquire(path)?;
    load(path)
}

fn set_at(path: &Path, key: &str, value: Value) -> io::Result<Value> {
    if key.is_empty() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "state key cannot be empty",
        ));
    }
    let _lock = StateLock::acquire(path)?;
    let mut state = load(path)?;
    let object = state.as_object_mut().ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::InvalidData,
            "state document must contain a JSON object",
        )
    })?;
    object.insert(key.to_owned(), value.clone());
    save_atomic(path, &state)?;
    Ok(value)
}

fn merge_at(path: &Path, data: Value) -> io::Result<Value> {
    let incoming = data.as_object().ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::InvalidInput,
            "state update must contain a JSON object",
        )
    })?;
    let _lock = StateLock::acquire(path)?;
    let mut state = load(path)?;
    let current = state.as_object_mut().ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::InvalidData,
            "state document must contain a JSON object",
        )
    })?;
    current.extend(incoming.clone());
    save_atomic(path, &state)?;
    Ok(state)
}

fn clear_at(path: &Path) -> io::Result<Value> {
    let _lock = StateLock::acquire(path)?;
    let empty = Value::Object(Map::new());
    save_atomic(path, &empty)?;
    Ok(empty)
}

fn load(path: &Path) -> io::Result<Value> {
    let mut contents = Vec::new();
    match File::open(path) {
        Ok(mut file) => file.read_to_end(&mut contents)?,
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            return Ok(Value::Object(Map::new()));
        }
        Err(error) => return Err(error),
    };
    let state: Value = serde_json::from_slice(&contents)
        .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
    if !state.is_object() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "state document must contain a JSON object",
        ));
    }
    Ok(state)
}

fn save_atomic(path: &Path, state: &Value) -> io::Result<()> {
    let parent = path
        .parent()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "state path has no parent"))?;
    fs::create_dir_all(parent)?;
    let file_name = path
        .file_name()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "state path has no filename"))?;
    let mut temp_name = std::ffi::OsString::from(".");
    temp_name.push(file_name);
    temp_name.push(format!(
        ".{}.{}.tmp",
        std::process::id(),
        TEMP_SEQUENCE.fetch_add(1, Ordering::Relaxed)
    ));
    let temp_path = parent.join(temp_name);
    let bytes = serde_json::to_vec(state).map_err(io::Error::other)?;
    let mut temp = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&temp_path)?;
    if let Err(error) = temp.write_all(&bytes).and_then(|()| temp.sync_all()) {
        let _ = fs::remove_file(&temp_path);
        return Err(error);
    }
    drop(temp);
    if let Err(error) = fs::rename(&temp_path, path) {
        let _ = fs::remove_file(&temp_path);
        return Err(error);
    }
    File::open(parent)?.sync_all()
}

struct StateLock(File);

impl StateLock {
    fn acquire(path: &Path) -> io::Result<Self> {
        let parent = path.parent().ok_or_else(|| {
            io::Error::new(io::ErrorKind::InvalidInput, "state path has no parent")
        })?;
        fs::create_dir_all(parent)?;
        let mut lock_name = path
            .file_name()
            .ok_or_else(|| {
                io::Error::new(io::ErrorKind::InvalidInput, "state path has no filename")
            })?
            .to_os_string();
        lock_name.push(".lock");
        let lock = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .mode(0o600)
            .open(parent.join(lock_name))?;
        // SAFETY: `lock` owns a valid descriptor and remains alive while held.
        if unsafe { libc::flock(std::os::fd::AsRawFd::as_raw_fd(&lock), libc::LOCK_EX) } < 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(Self(lock))
    }
}

impl Drop for StateLock {
    fn drop(&mut self) {
        // SAFETY: the descriptor is valid for the lifetime of this guard.
        unsafe {
            libc::flock(std::os::fd::AsRawFd::as_raw_fd(&self.0), libc::LOCK_UN);
        }
    }
}

#[cfg(test)]
#[path = "../../test/state/tests.rs"]
mod tests;
