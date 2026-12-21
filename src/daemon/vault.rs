use base64::Engine as _;
use std::ffi::CString;
use std::fs;
use std::io::{Error, ErrorKind, Read, Seek, SeekFrom, Write};
use std::os::fd::{FromRawFd, OwnedFd};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, Instant};

const SYSTEMD_CREDS_VARLINK_SOCKET: &str = "/run/systemd/io.systemd.Credentials";
const KEEPASSXC_TRANSIENT_UNIT: &str = "wiredos-keepassxc.service";

pub fn config_dir() -> PathBuf {
    std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".config")))
        .unwrap_or_else(|| PathBuf::from("/tmp"))
        .join("keepassxc")
}

pub fn db_path() -> PathBuf {
    std::env::var_os("WIREDOS_VAULT_DB_PATH")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            std::env::var_os("HOME")
                .map(|home| PathBuf::from(home).join(".local/share/wiredos/Passwords.kdbx"))
                .unwrap_or_else(|| PathBuf::from("Passwords.kdbx"))
        })
}

fn credential_path() -> PathBuf {
    std::env::var_os("WIREDOS_VAULT_CRED_PATH")
        .map(PathBuf::from)
        .unwrap_or_else(|| config_dir().join(".vault.cred"))
}

fn key_path() -> PathBuf {
    std::env::var_os("WIREDOS_VAULT_KEY_PATH")
        .map(PathBuf::from)
        .unwrap_or_else(|| config_dir().join(".vault.key"))
}

fn build_varlink_decrypt_request(blob: &str) -> Vec<u8> {
    let payload = serde_json::json!({
        "method": "io.systemd.Credentials.Decrypt",
        "parameters": {
            "blob": blob.trim(),
            "scope": "user"
        }
    });
    let mut bytes = serde_json::to_vec(&payload).unwrap_or_default();
    bytes.push(0);
    bytes
}

fn parse_varlink_decrypt_response(raw: &[u8]) -> Result<String, String> {
    let frame = raw.split(|&b| b == 0).next().unwrap_or(raw);
    let doc: serde_json::Value = serde_json::from_slice(frame)
        .map_err(|e| format!("Invalid systemd Credentials response: {e}"))?;
    if let Some(err) = doc.get("error").and_then(serde_json::Value::as_str) {
        return Err(format!("systemd Credentials decrypt error: {err}"));
    }
    let data_b64 = doc
        .get("parameters")
        .and_then(|p| p.get("data"))
        .and_then(serde_json::Value::as_str)
        .ok_or_else(|| "Missing decrypted credential payload".to_string())?;
    let decoded = base64::engine::general_purpose::STANDARD
        .decode(data_b64.trim())
        .map_err(|e| format!("Invalid decrypted credential base64: {e}"))?;
    let text = String::from_utf8_lossy(&decoded).trim().to_string();
    if text.is_empty() {
        return Err("Decrypted vault credential is empty".to_string());
    }
    Ok(text)
}

fn decrypt_credential_via_varlink(socket_path: &Path, blob: &str) -> Result<String, String> {
    let mut stream = UnixStream::connect(socket_path)
        .map_err(|e| format!("Failed to connect systemd Credentials socket: {e}"))?;
    let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(2)));
    let req = build_varlink_decrypt_request(blob);
    stream
        .write_all(&req)
        .map_err(|e| format!("Failed writing systemd Credentials request: {e}"))?;
    stream
        .flush()
        .map_err(|e| format!("Failed flushing systemd Credentials request: {e}"))?;

    let mut response = Vec::with_capacity(512);
    let mut chunk = [0u8; 512];
    loop {
        let n = stream
            .read(&mut chunk)
            .map_err(|e| format!("Failed reading systemd Credentials response: {e}"))?;
        if n == 0 {
            break;
        }
        response.extend_from_slice(&chunk[..n]);
        if chunk[..n].contains(&0) || response.len() > 64 * 1024 {
            break;
        }
    }
    parse_varlink_decrypt_response(&response)
}

fn read_vault_password_from_paths(
    cred_path: &Path,
    plain_key_path: &Path,
    varlink_socket: &Path,
) -> Option<String> {
    if cred_path.exists()
        && let Ok(blob) = fs::read_to_string(cred_path)
        && !blob.trim().is_empty()
        && let Ok(secret) = decrypt_credential_via_varlink(varlink_socket, &blob)
    {
        return Some(secret);
    }
    if plain_key_path.exists()
        && let Ok(content) = fs::read_to_string(plain_key_path)
    {
        let trimmed = content.trim().to_string();
        if !trimmed.is_empty() {
            return Some(trimmed);
        }
    }
    None
}

fn get_vault_password() -> Option<String> {
    read_vault_password_from_paths(
        &credential_path(),
        &key_path(),
        Path::new(SYSTEMD_CREDS_VARLINK_SOCKET),
    )
}

pub fn is_keepassxc_running() -> bool {
    let Ok(connection) = zbus::blocking::Connection::session() else {
        return false;
    };
    let Ok(proxy) = zbus::blocking::Proxy::new(
        &connection,
        "org.freedesktop.DBus",
        "/org/freedesktop/DBus",
        "org.freedesktop.DBus",
    ) else {
        return false;
    };
    proxy
        .call::<_, _, bool>("NameHasOwner", &("org.keepassxc.KeePassXC.MainWindow",))
        .unwrap_or(false)
}

pub fn is_unlocked() -> bool {
    if !is_keepassxc_running() {
        return false;
    }
    let Ok(connection) = zbus::blocking::Connection::session() else {
        return false;
    };
    let Ok(proxy) = zbus::blocking::Proxy::new(
        &connection,
        "org.keepassxc.KeePassXC.MainWindow",
        "/org/freedesktop/secrets/collection/Passwords",
        "org.freedesktop.Secret.Collection",
    ) else {
        return false;
    };
    proxy
        .get_property::<bool>("Locked")
        .map(|locked| !locked)
        .unwrap_or(false)
}

pub fn status() -> serde_json::Value {
    let running = is_keepassxc_running();
    let unlocked = is_unlocked();
    let status_str = if !running {
        "offline"
    } else if unlocked {
        "unlocked"
    } else {
        "locked"
    };
    serde_json::json!({
        "running": running,
        "unlocked": unlocked,
        "status": status_str,
        "db_path": db_path()
    })
}

fn create_secret_memfd(secret: &[u8]) -> std::io::Result<OwnedFd> {
    let name =
        CString::new("wiredos-vault-pw").map_err(|e| Error::new(ErrorKind::InvalidInput, e))?;
    // SAFETY: valid nul-terminated label; returned fd is immediately owned cleanly.
    let raw_fd = unsafe { libc::memfd_create(name.as_ptr(), libc::MFD_CLOEXEC) };
    if raw_fd < 0 {
        return Err(Error::last_os_error());
    }
    // SAFETY: newly created fd with unique ownership.
    let owned = unsafe { OwnedFd::from_raw_fd(raw_fd) };
    let mut file = fs::File::from(owned);
    file.write_all(secret)?;
    file.flush()?;
    file.seek(SeekFrom::Start(0))?;
    Ok(OwnedFd::from(file))
}

fn resolve_keepassxc_binary() -> Result<String, String> {
    let found = gtk4::glib::find_program_in_path("keepassxc")
        .filter(|p| p.is_file())
        .or_else(|| {
            let fallback = PathBuf::from("/usr/bin/keepassxc");
            fallback.is_file().then_some(fallback)
        })
        .ok_or_else(|| "keepassxc binary not found in PATH or /usr/bin".to_string())?;
    Ok(found.to_string_lossy().into_owned())
}

fn keepassxc_argv(exec_path: &str, db: &Path) -> Vec<String> {
    vec![
        exec_path.to_string(),
        "--pw-stdin".to_string(),
        "--minimized".to_string(),
        db.to_string_lossy().into_owned(),
    ]
}

fn launch_keepassxc_transient_unit(db: &Path, pass: &str) -> Result<(), String> {
    let exec_path = resolve_keepassxc_binary()?;
    let argv = keepassxc_argv(&exec_path, db);
    let memfd =
        create_secret_memfd(pass.as_bytes()).map_err(|e| format!("memfd_create failed: {e}"))?;

    let connection =
        zbus::blocking::Connection::session().map_err(|e| format!("D-Bus session error: {e}"))?;
    let manager = zbus::blocking::Proxy::new(
        &connection,
        "org.freedesktop.systemd1",
        "/org/freedesktop/systemd1",
        "org.freedesktop.systemd1.Manager",
    )
    .map_err(|e| format!("systemd user D-Bus proxy error: {e}"))?;

    let _ = manager.call::<_, _, ()>("ResetFailedUnit", &(KEEPASSXC_TRANSIENT_UNIT,));

    let env_entries: Vec<String> = vec!["QT_QPA_PLATFORM=wayland".to_string()];
    let exec_entries: Vec<(String, Vec<String>, bool)> = vec![(exec_path, argv, false)];
    let props: Vec<(&str, zbus::zvariant::Value<'_>)> = vec![
        ("Description", "WiredOS KeePassXC Vault".into()),
        ("Type", "exec".into()),
        ("CollectMode", "inactive-or-failed".into()),
        ("Environment", env_entries.into()),
        (
            "StandardInputFileDescriptor",
            zbus::zvariant::Value::Fd(zbus::zvariant::Fd::from(&memfd)),
        ),
        ("ExecStart", exec_entries.into()),
    ];
    let aux: Vec<(String, Vec<(String, zbus::zvariant::Value<'_>)>)> = Vec::new();
    manager
        .call::<_, _, zbus::zvariant::OwnedObjectPath>(
            "StartTransientUnit",
            &(KEEPASSXC_TRANSIENT_UNIT, "replace", props, aux),
        )
        .map_err(|e| format!("Failed to start KeePassXC transient unit: {e}"))?;
    Ok(())
}

pub fn unlock() -> Result<serde_json::Value, String> {
    ensure_keepassxc_fdosecrets_enabled();
    let pass = get_vault_password()
        .ok_or_else(|| "Failed to decrypt/retrieve vault password".to_string())?;
    let db = db_path();

    if is_keepassxc_running() {
        let opened = (|| {
            let connection = zbus::blocking::Connection::session()?;
            let proxy = zbus::blocking::Proxy::new(
                &connection,
                "org.keepassxc.KeePassXC.MainWindow",
                "/keepassxc",
                "org.keepassxc.KeePassXC.MainWindow",
            )?;
            proxy.call::<_, _, ()>(
                "openDatabase",
                &(db.to_string_lossy().as_ref(), pass.as_str()),
            )
        })();
        if opened.is_ok() {
            return Ok(status());
        }
    }

    launch_keepassxc_transient_unit(&db, &pass)?;

    // The transient unit starts KeePassXC asynchronously and the process needs a
    // few seconds to register on D-Bus and unlock the database. Poll until the
    // vault reports unlocked (early-exit) with a generous ceiling so a cold start
    // never returns a misleading "offline" status before KeePassXC has come up.
    let deadline = Instant::now() + Duration::from_secs(8);
    while Instant::now() < deadline {
        if is_unlocked() {
            break;
        }
        thread::sleep(Duration::from_millis(100));
    }
    Ok(status())
}

pub fn lock() -> Result<serde_json::Value, String> {
    if is_keepassxc_running() {
        let connection = zbus::blocking::Connection::session().map_err(|e| e.to_string())?;
        let proxy = zbus::blocking::Proxy::new(
            &connection,
            "org.keepassxc.KeePassXC.MainWindow",
            "/keepassxc",
            "org.keepassxc.KeePassXC.MainWindow",
        )
        .map_err(|e| e.to_string())?;
        proxy
            .call::<_, _, ()>("lockAllDatabases", &())
            .map_err(|e| e.to_string())?;
    }
    Ok(status())
}

fn sync_from_paths(db: &Path, cfg_dir: &Path) -> Result<serde_json::Value, String> {
    if !db.exists() {
        return Err("Database file not found".to_string());
    }
    let backup_dir = cfg_dir.join("backup");
    let _ = fs::create_dir_all(&backup_dir);
    let now = chrono::Local::now().format("%Y%m%d_%H%M%S");
    let target = backup_dir.join(format!("Passwords_{now}.kdbx"));
    fs::copy(db, &target).map_err(|e| format!("Backup copy failed: {e}"))?;
    Ok(serde_json::json!({
        "success": true,
        "backup_path": target.to_string_lossy(),
        "timestamp": now.to_string()
    }))
}

pub fn sync() -> Result<serde_json::Value, String> {
    sync_from_paths(&db_path(), &config_dir())
}

// Vault Secret Service ACL (persistent client permissions, atomic on disk)

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ClientIdentity {
    /// Stable canonical identifier (resolved `/proc/<pid>/exe`, `app_id`, or
    /// persistent client name — never a volatile PID or `:1.xxx` bus name).
    pub stable_id: String,
    pub exe_path: Option<String>,
    pub app_id: Option<String>,
    pub client_name: Option<String>,
}

impl ClientIdentity {
    /// Builds a stable client identity from `/proc/<pid>/exe` (when `pid` is
    /// available), `app_id`, and/or `client_name`. Rejects volatile D-Bus
    /// unique names (`:1.xxx`) and numeric PIDs as stable keys.
    pub fn resolve(
        pid: Option<u32>,
        app_id: Option<&str>,
        client_name: Option<&str>,
    ) -> Option<Self> {
        let exe_path = pid.and_then(resolve_proc_exe);
        Self::from_parts(exe_path, app_id, client_name)
    }

    pub fn from_parts(
        exe_path: Option<String>,
        app_id: Option<&str>,
        client_name: Option<&str>,
    ) -> Option<Self> {
        let clean_exe = exe_path
            .map(|p| p.trim().trim_end_matches(" (deleted)").to_string())
            .filter(|p| !p.is_empty());
        let clean_app_id = app_id
            .map(str::trim)
            .filter(|s| !s.is_empty() && !is_volatile_bus_or_pid(s))
            .map(str::to_string);
        let clean_client = client_name
            .map(str::trim)
            .filter(|s| !s.is_empty() && !is_volatile_bus_or_pid(s))
            .map(str::to_string);

        let stable_id = if let Some(ref exe) = clean_exe {
            format!("exe:{exe}")
        } else if let Some(ref id) = clean_app_id {
            format!("app:{id}")
        } else if let Some(ref name) = clean_client {
            format!("client:{name}")
        } else {
            return None;
        };

        Some(Self {
            stable_id,
            exe_path: clean_exe,
            app_id: clean_app_id,
            client_name: clean_client,
        })
    }
}

fn is_volatile_bus_or_pid(s: &str) -> bool {
    s.starts_with(':') || s.chars().all(|c| c.is_ascii_digit())
}

fn resolve_proc_exe(pid: u32) -> Option<String> {
    let link = fs::read_link(format!("/proc/{pid}/exe")).ok()?;
    let resolved = fs::canonicalize(&link).unwrap_or(link);
    let s = resolved
        .to_string_lossy()
        .trim_end_matches(" (deleted)")
        .to_string();
    (!s.is_empty()).then_some(s)
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum AclScope {
    /// `Allow and remember`: grants access to a specific item in a collection.
    Item { collection: String, item: String },
    /// `Allow all and remember`: grants global access to all items in a collection or `"*"`.
    All { collection: String },
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct AclRule {
    pub identity: ClientIdentity,
    pub scope: AclScope,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PromptDecision {
    AllowOnce,
    AllowAndRemember,
    AllowAllAndRemember,
    Deny,
}

impl PromptDecision {
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "allow_once" | "allowonce" => Some(Self::AllowOnce),
            "allow_and_remember" | "allowandremember" | "allow" => Some(Self::AllowAndRemember),
            "allow_all_and_remember"
            | "allowallandremember"
            | "allow_all_and_future"
            | "allowallandfuture"
            | "allow_all"
            | "allowall" => Some(Self::AllowAllAndRemember),
            "deny" => Some(Self::Deny),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AclCheckResult {
    AllowedSilently,
    PromptRequired,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct PendingSecretRequest {
    pub request_id: u64,
    pub identity: ClientIdentity,
    pub collection: String,
    pub item: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PromptResolution {
    pub request_id: u64,
    pub approved: bool,
}

pub fn default_acl_path() -> PathBuf {
    if let Some(override_path) = std::env::var_os("WIREDOS_VAULT_ACL_PATH") {
        return PathBuf::from(override_path);
    }
    let base = std::env::var_os("XDG_DATA_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| crate::shared::paths::home_dir().join(".local/share"));
    base.join("wiredos/vault_acl.json")
}

#[derive(Debug, Default)]
pub struct VaultAclStore {
    path: PathBuf,
    rules: Vec<AclRule>,
}

impl VaultAclStore {
    pub fn open_default() -> Self {
        Self::open_at(default_acl_path())
    }

    pub fn open_at(path: PathBuf) -> Self {
        let mut store = Self {
            path,
            rules: Vec::new(),
        };
        store.reload();
        store
    }

    pub fn reload(&mut self) {
        let Ok(raw) = fs::read_to_string(&self.path) else {
            return;
        };
        if let Ok(rules) = serde_json::from_str::<Vec<AclRule>>(&raw) {
            self.rules = rules;
        }
    }

    pub fn rules(&self) -> &[AclRule] {
        &self.rules
    }

    pub fn is_authorized(
        &self,
        identity: &ClientIdentity,
        collection: &str,
        item: &str,
    ) -> AclCheckResult {
        let allowed = self.rules.iter().any(|rule| {
            rule.identity.stable_id == identity.stable_id
                && match &rule.scope {
                    AclScope::All { collection: col } => col == "*" || col == collection,
                    AclScope::Item {
                        collection: col,
                        item: it,
                    } => (col == "*" || col == collection) && it == item,
                }
        });
        if allowed {
            AclCheckResult::AllowedSilently
        } else {
            AclCheckResult::PromptRequired
        }
    }

    pub fn grant_and_persist(
        &mut self,
        identity: ClientIdentity,
        scope: AclScope,
    ) -> Result<(), String> {
        let already = self
            .rules
            .iter()
            .any(|r| r.identity.stable_id == identity.stable_id && r.scope == scope);
        if !already {
            if matches!(scope, AclScope::All { ref collection } if collection == "*") {
                self.rules
                    .retain(|r| r.identity.stable_id != identity.stable_id);
            }
            self.rules.push(AclRule { identity, scope });
        }
        self.save_atomic()
    }

    pub fn revoke_identity(&mut self, stable_id: &str) -> Result<bool, String> {
        let before = self.rules.len();
        self.rules.retain(|r| r.identity.stable_id != stable_id);
        let removed = self.rules.len() != before;
        if removed {
            self.save_atomic()?;
        }
        Ok(removed)
    }

    fn save_atomic(&self) -> Result<(), String> {
        use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
        if let Some(parent) = self.path.parent() {
            fs::create_dir_all(parent).map_err(|e| format!("create ACL dir failed: {e}"))?;
        }
        let json = serde_json::to_string_pretty(&self.rules)
            .map_err(|e| format!("serialize ACL failed: {e}"))?;
        let tmp = self.path.with_extension("json.tmp");
        let mut file = fs::OpenOptions::new()
            .create(true)
            .write(true)
            .truncate(true)
            .mode(0o600)
            .open(&tmp)
            .map_err(|e| format!("open temp ACL failed: {e}"))?;
        file.write_all(json.as_bytes())
            .map_err(|e| format!("write temp ACL failed: {e}"))?;
        file.sync_all()
            .map_err(|e| format!("sync temp ACL failed: {e}"))?;
        let _ = fs::set_permissions(&tmp, fs::Permissions::from_mode(0o600));
        fs::rename(&tmp, &self.path).map_err(|e| format!("rename ACL failed: {e}"))?;
        Ok(())
    }
}

#[derive(Debug, Default)]
pub struct VaultPromptQueue {
    #[cfg_attr(not(test), allow(dead_code))]
    next_id: u64,
    pending: Vec<PendingSecretRequest>,
}

impl VaultPromptQueue {
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn enqueue_or_auto_approve(
        &mut self,
        acl: &VaultAclStore,
        identity: ClientIdentity,
        collection: &str,
        item: &str,
    ) -> Result<u64, Box<PendingSecretRequest>> {
        if acl.is_authorized(&identity, collection, item) == AclCheckResult::AllowedSilently {
            return Ok(0);
        }
        self.next_id += 1;
        let req = PendingSecretRequest {
            request_id: self.next_id,
            identity,
            collection: collection.to_string(),
            item: item.to_string(),
        };
        self.pending.push(req.clone());
        Err(Box::new(req))
    }

    #[cfg_attr(not(test), allow(dead_code))]
    pub fn pending_len(&self) -> usize {
        self.pending.len()
    }

    /// Resolves `request_id` with `decision`. When `AllowAllAndRemember` is
    /// chosen, persists global permission for that app immediately and
    /// auto-approves every queued pending request from the same `stable_id`.
    pub fn resolve(
        &mut self,
        acl: &mut VaultAclStore,
        request_id: u64,
        decision: PromptDecision,
    ) -> Result<Vec<PromptResolution>, String> {
        let Some(pos) = self.pending.iter().position(|r| r.request_id == request_id) else {
            return Ok(Vec::new());
        };
        let target = self.pending.remove(pos);
        let mut resolutions = Vec::new();
        match decision {
            PromptDecision::Deny => {
                resolutions.push(PromptResolution {
                    request_id: target.request_id,
                    approved: false,
                });
            }
            PromptDecision::AllowOnce => {
                resolutions.push(PromptResolution {
                    request_id: target.request_id,
                    approved: true,
                });
            }
            PromptDecision::AllowAndRemember => {
                acl.grant_and_persist(
                    target.identity.clone(),
                    AclScope::Item {
                        collection: target.collection.clone(),
                        item: target.item.clone(),
                    },
                )?;
                resolutions.push(PromptResolution {
                    request_id: target.request_id,
                    approved: true,
                });
                let mut i = 0;
                while i < self.pending.len() {
                    let same = self.pending[i].identity.stable_id == target.identity.stable_id
                        && self.pending[i].collection == target.collection
                        && self.pending[i].item == target.item;
                    if same {
                        let extra = self.pending.remove(i);
                        resolutions.push(PromptResolution {
                            request_id: extra.request_id,
                            approved: true,
                        });
                    } else {
                        i += 1;
                    }
                }
            }
            PromptDecision::AllowAllAndRemember => {
                acl.grant_and_persist(
                    target.identity.clone(),
                    AclScope::All {
                        collection: "*".to_string(),
                    },
                )?;
                resolutions.push(PromptResolution {
                    request_id: target.request_id,
                    approved: true,
                });
                let mut i = 0;
                while i < self.pending.len() {
                    if self.pending[i].identity.stable_id == target.identity.stable_id {
                        let extra = self.pending.remove(i);
                        resolutions.push(PromptResolution {
                            request_id: extra.request_id,
                            approved: true,
                        });
                    } else {
                        i += 1;
                    }
                }
            }
        }
        Ok(resolutions)
    }
}

static VAULT_ACL: std::sync::OnceLock<std::sync::Mutex<VaultAclStore>> = std::sync::OnceLock::new();

pub fn init_acl() {
    let store = VAULT_ACL.get_or_init(|| std::sync::Mutex::new(VaultAclStore::open_default()));
    if let Ok(mut guard) = store.lock() {
        guard.reload();
    }
}

pub fn acl_list() -> serde_json::Value {
    let store = VAULT_ACL.get_or_init(|| std::sync::Mutex::new(VaultAclStore::open_default()));
    let rules = store.lock().map(|g| g.rules().to_vec()).unwrap_or_default();
    serde_json::json!({ "rules": rules })
}

pub fn acl_grant(
    pid: Option<u32>,
    app_id: Option<&str>,
    client_name: Option<&str>,
    collection: &str,
    item: Option<&str>,
    allow_all: bool,
) -> Result<serde_json::Value, String> {
    let identity = ClientIdentity::resolve(pid, app_id, client_name)
        .ok_or_else(|| "Unable to resolve stable client identity".to_string())?;
    let scope = if allow_all {
        AclScope::All {
            collection: if collection.trim().is_empty() {
                "*".to_string()
            } else {
                collection.to_string()
            },
        }
    } else {
        AclScope::Item {
            collection: collection.to_string(),
            item: item.unwrap_or_default().to_string(),
        }
    };
    let store = VAULT_ACL.get_or_init(|| std::sync::Mutex::new(VaultAclStore::open_default()));
    let mut guard = store
        .lock()
        .map_err(|_| "Vault ACL lock poisoned".to_string())?;
    guard.grant_and_persist(identity.clone(), scope)?;
    Ok(serde_json::json!({ "granted": true, "stable_id": identity.stable_id }))
}

pub fn acl_check(
    pid: Option<u32>,
    app_id: Option<&str>,
    client_name: Option<&str>,
    collection: &str,
    item: &str,
) -> serde_json::Value {
    let Some(identity) = ClientIdentity::resolve(pid, app_id, client_name) else {
        return serde_json::json!({ "allowed": false });
    };
    let store = VAULT_ACL.get_or_init(|| std::sync::Mutex::new(VaultAclStore::open_default()));
    let allowed = store
        .lock()
        .map(|g| g.is_authorized(&identity, collection, item) == AclCheckResult::AllowedSilently)
        .unwrap_or(false);
    serde_json::json!({ "allowed": allowed, "stable_id": identity.stable_id })
}

pub fn acl_revoke(stable_id: &str) -> Result<serde_json::Value, String> {
    let store = VAULT_ACL.get_or_init(|| std::sync::Mutex::new(VaultAclStore::open_default()));
    let mut guard = store
        .lock()
        .map_err(|_| "Vault ACL lock poisoned".to_string())?;
    let removed = guard.revoke_identity(stable_id)?;
    Ok(serde_json::json!({ "removed": removed }))
}

type PromptEmitter = std::sync::Arc<dyn Fn(PendingSecretRequest) + Send + Sync>;

#[derive(Default)]
struct VaultPromptCoordinator {
    queue: VaultPromptQueue,
    waiters: std::collections::HashMap<u64, tokio::sync::oneshot::Sender<bool>>,
    active_by_app: std::collections::HashMap<String, u64>,
    emitter: Option<PromptEmitter>,
}

static VAULT_COORDINATOR: std::sync::OnceLock<std::sync::Mutex<VaultPromptCoordinator>> =
    std::sync::OnceLock::new();

fn coordinator() -> &'static std::sync::Mutex<VaultPromptCoordinator> {
    VAULT_COORDINATOR.get_or_init(|| std::sync::Mutex::new(VaultPromptCoordinator::default()))
}

fn acl_store() -> &'static std::sync::Mutex<VaultAclStore> {
    VAULT_ACL.get_or_init(|| std::sync::Mutex::new(VaultAclStore::open_default()))
}

pub fn resolve_prompt(
    request_id: u64,
    decision: PromptDecision,
) -> Result<serde_json::Value, String> {
    let (resolutions, next_prompt, emitter) = {
        let mut acl = acl_store()
            .lock()
            .map_err(|_| "Vault ACL lock poisoned".to_string())?;
        let mut coord = coordinator()
            .lock()
            .map_err(|_| "Vault coordinator lock poisoned".to_string())?;
        let stable_id_opt = coord
            .queue
            .pending
            .iter()
            .find(|r| r.request_id == request_id)
            .map(|r| r.identity.stable_id.clone());
        let resolutions = coord.queue.resolve(&mut acl, request_id, decision)?;
        for res in &resolutions {
            if let Some(tx) = coord.waiters.remove(&res.request_id) {
                let _ = tx.send(res.approved);
            }
        }
        let mut next_req = None;
        if let Some(stable_id) = stable_id_opt {
            coord.active_by_app.remove(&stable_id);
            if let Some(next) = coord
                .queue
                .pending
                .iter()
                .find(|r| r.identity.stable_id == stable_id)
                .cloned()
            {
                coord.active_by_app.insert(stable_id, next.request_id);
                next_req = Some(next);
            }
        }
        (resolutions, next_req, coord.emitter.clone())
    };
    if let (Some(req), Some(emit)) = (next_prompt, emitter) {
        emit(req);
    }
    Ok(serde_json::json!({
        "resolved": resolutions.len(),
        "approved": resolutions.iter().filter(|r| r.approved).count(),
    }))
}

pub(crate) fn enable_keepassxc_fdosecrets_in_ini(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len() + 48);
    let mut in_fdo = false;
    let mut saw_fdo = false;
    let mut saw_enabled = false;
    let mut saw_confirm = false;

    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('[') && trimmed.ends_with(']') {
            if in_fdo {
                if !saw_enabled {
                    out.push_str("Enabled=true\n");
                    saw_enabled = true;
                }
                if !saw_confirm {
                    out.push_str("ConfirmAccessItem=false\n");
                    saw_confirm = true;
                }
            }
            in_fdo = trimmed == "[FdoSecrets]";
            if in_fdo {
                saw_fdo = true;
            }
            out.push_str(line);
            out.push('\n');
            continue;
        }
        if in_fdo {
            if trimmed.starts_with("Enabled=") {
                out.push_str("Enabled=true\n");
                saw_enabled = true;
                continue;
            }
            if trimmed.starts_with("ConfirmAccessItem=") {
                out.push_str("ConfirmAccessItem=false\n");
                saw_confirm = true;
                continue;
            }
        }
        out.push_str(line);
        out.push('\n');
    }

    if in_fdo {
        if !saw_enabled {
            out.push_str("Enabled=true\n");
        }
        if !saw_confirm {
            out.push_str("ConfirmAccessItem=false\n");
        }
    } else if !saw_fdo {
        if !out.is_empty() && !out.ends_with('\n') {
            out.push('\n');
        }
        out.push_str("\n[FdoSecrets]\nEnabled=true\nConfirmAccessItem=false\n");
    }

    out
}

/// Ensures KeePassXC's native Freedesktop Secret Service (`[FdoSecrets]`) is
/// enabled so KeePassXC owns `org.freedesktop.secrets` directly without any
/// custom vault replacement in `wiredos-daemon`.
pub fn ensure_keepassxc_fdosecrets_enabled() {
    let ini = config_dir().join("keepassxc.ini");
    let Ok(raw) = fs::read_to_string(&ini) else {
        return;
    };
    let updated = enable_keepassxc_fdosecrets_in_ini(&raw);
    if updated == raw {
        return;
    }
    let tmp = ini.with_extension("ini.tmp");
    if fs::write(&tmp, updated.as_bytes()).is_ok() {
        let _ = fs::rename(&tmp, &ini);
    }
}

#[cfg(test)]
#[path = "../../test/vault/tests.rs"]
mod tests;
