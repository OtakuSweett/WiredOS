use super::{
    build_varlink_decrypt_request, create_secret_memfd, keepassxc_argv,
    parse_varlink_decrypt_response, read_vault_password_from_paths, sync_from_paths,
};
use base64::Engine as _;
use std::fs;
use std::io::Read;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

fn unique_temp_dir(label: &str) -> std::path::PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!("wiredos-{label}-{nanos}"));
    fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn formats_varlink_decrypt_request_and_decodes_base64_secret() {
    let req = build_varlink_decrypt_request("  AQID  \n");
    assert_eq!(req.last().copied(), Some(0));
    let json: serde_json::Value = serde_json::from_slice(&req[..req.len() - 1]).unwrap();
    assert_eq!(json["method"], "io.systemd.Credentials.Decrypt");
    assert_eq!(json["parameters"]["blob"], "AQID");
    assert_eq!(json["parameters"]["scope"], "user");

    let encoded = base64::engine::general_purpose::STANDARD.encode("hunter2\n");
    let resp = format!("{{\"parameters\":{{\"data\":\"{encoded}\"}}}}\0");
    assert_eq!(
        parse_varlink_decrypt_response(resp.as_bytes()).unwrap(),
        "hunter2"
    );

    let err = b"{\"error\":\"io.systemd.Credentials.BadScope\"}\0";
    assert!(parse_varlink_decrypt_response(err).is_err());
}

#[test]
fn secret_memfd_rewinds_and_reads_exact_password_bytes() {
    let fd = create_secret_memfd(b"vault-pass-123").unwrap();
    let mut file = fs::File::from(fd);
    let mut read_back = String::new();
    file.read_to_string(&mut read_back).unwrap();
    assert_eq!(read_back, "vault-pass-123");
}

#[test]
fn key_file_fallback_and_keepass_argv_match_contract() {
    let dir = unique_temp_dir("vault-fallback");
    let cred = dir.join("missing.cred");
    let key = dir.join(".vault.key");
    fs::write(&key, "  fallback-key\n").unwrap();
    let pw = read_vault_password_from_paths(&cred, &key, Path::new("/nonexistent.sock"));
    assert_eq!(pw.as_deref(), Some("fallback-key"));
    assert_eq!(
        keepassxc_argv("/usr/bin/keepassxc", Path::new("/home/u/Passwords.kdbx")),
        vec![
            "/usr/bin/keepassxc",
            "--pw-stdin",
            "--minimized",
            "/home/u/Passwords.kdbx",
        ]
    );
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn sync_creates_timestamped_kdbx_backup() {
    let dir = unique_temp_dir("vault-sync");
    let db = dir.join("Passwords.kdbx");
    fs::write(&db, b"kdbx-bytes").unwrap();
    let out = sync_from_paths(&db, &dir).unwrap();
    assert_eq!(out["success"], true);
    let backup = Path::new(out["backup_path"].as_str().unwrap());
    assert!(backup.exists());
    assert_eq!(fs::read(backup).unwrap(), b"kdbx-bytes");
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn client_identity_rejects_volatile_bus_names_and_pids() {
    assert!(super::ClientIdentity::from_parts(None, Some(":1.423"), Some("98123")).is_none());
    let id = super::ClientIdentity::from_parts(
        Some("/opt/discord/Discord (deleted)".to_string()),
        Some("discord"),
        Some(":1.423"),
    )
    .unwrap();
    assert_eq!(id.stable_id, "exe:/opt/discord/Discord");
}

#[test]
fn allow_and_remember_persists_across_reload_and_allow_all_drains_queue() {
    let dir = unique_temp_dir("vault-acl");
    let acl_path = dir.join("vault_acl.json");
    let discord = super::ClientIdentity::from_parts(
        Some("/opt/discord/Discord".to_string()),
        Some("discord"),
        Some("Discord"),
    )
    .unwrap();

    let mut store = super::VaultAclStore::open_at(acl_path.clone());
    let mut queue = super::VaultPromptQueue::default();

    // Queue 16 repeated requests from Discord before user answers the first.
    let mut req_ids = Vec::new();
    for i in 0..16 {
        let err = queue
            .enqueue_or_auto_approve(&store, discord.clone(), "Passwords", &format!("token-{i}"))
            .unwrap_err();
        req_ids.push(err.request_id);
    }
    assert_eq!(queue.pending_len(), 16);

    // User clicks "Allow and remember" on token-0 only.
    let res0 = queue
        .resolve(
            &mut store,
            req_ids[0],
            super::PromptDecision::AllowAndRemember,
        )
        .unwrap();
    assert_eq!(res0.len(), 1);
    assert!(res0[0].approved);
    assert_eq!(queue.pending_len(), 15);

    // Reloading from disk remembers token-0 silently, but not token-1 yet.
    let reloaded = super::VaultAclStore::open_at(acl_path.clone());
    assert_eq!(
        reloaded.is_authorized(&discord, "Passwords", "token-0"),
        super::AclCheckResult::AllowedSilently
    );
    assert_eq!(
        reloaded.is_authorized(&discord, "Passwords", "token-1"),
        super::AclCheckResult::PromptRequired
    );

    // User clicks "Allow all and remember" on token-1 -> drains all 15 queued requests.
    let res_all = queue
        .resolve(
            &mut store,
            req_ids[1],
            super::PromptDecision::AllowAllAndRemember,
        )
        .unwrap();
    assert_eq!(res_all.len(), 15);
    assert!(res_all.iter().all(|r| r.approved));
    assert_eq!(queue.pending_len(), 0);

    // Reloading from disk after daemon restart silently approves future Discord secrets.
    let reloaded_after = super::VaultAclStore::open_at(acl_path);
    assert_eq!(
        reloaded_after.is_authorized(&discord, "Passwords", "any-future-secret"),
        super::AclCheckResult::AllowedSilently
    );
    assert_eq!(
        super::PromptDecision::parse("allow_all_and_future"),
        Some(super::PromptDecision::AllowAllAndRemember)
    );
    assert_eq!(
        super::PromptDecision::parse("allow_all_and_remember"),
        Some(super::PromptDecision::AllowAllAndRemember)
    );
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn vault_enables_keepassxc_fdosecrets_without_hijacking_dbus_name() {
    let updated = super::enable_keepassxc_fdosecrets_in_ini(
        "[General]\nSingleInstance=true\n[FdoSecrets]\nConfirmAccessItem=true\nEnabled=false\n[GUI]\nDark=true\n",
    );
    assert!(updated.contains("Enabled=true"));
    assert!(updated.contains("ConfirmAccessItem=false"));
    assert!(!updated.contains("Enabled=false"));

    let added = super::enable_keepassxc_fdosecrets_in_ini("[General]\nSingleInstance=true\n");
    assert!(added.contains("[FdoSecrets]\nEnabled=true\nConfirmAccessItem=false\n"));

    let src = include_str!("../../src/daemon/vault.rs");
    let prod = src.split("#[cfg(test)]").next().unwrap_or(src);
    assert!(!prod.contains("NativeSecretService"));
    assert!(!prod.contains("appExit"));
}
