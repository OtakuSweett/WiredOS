//! Native Polkit `AuthenticationAgent` registered on the shared system D-Bus
//! connection (`crate::shared::dbus::system_connection()`).
//!
//! Connects directly to Polkit's systemd socket-activated helper
//! (`/run/polkit/agent-helper.socket`, Polkit 127+) over a Unix stream socket
//! — no setuid child spawn, no third-party tools — and delivers UI prompts to
//! the GTK main thread via an `EventPipe` (0 Hz while idle).

use crate::shell::event_pipe::EventPipe;
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::net::Shutdown;
use std::os::unix::net::UnixStream;
use std::sync::{Arc, Mutex};
use tokio::sync::oneshot;
use zbus::interface;
use zbus::zvariant::{OwnedValue, Value};

const POLKIT_AGENT_PATH: &str = "/org/wiredos/PolkitAgent";
const POLKIT_HELPER_SOCKET: &str = "/run/polkit/agent-helper.socket";

/// D-Bus errors matching `org.freedesktop.PolicyKit1.Error.*`.
#[derive(Debug, zbus::DBusError)]
#[zbus(prefix = "org.freedesktop.PolicyKit1.Error")]
pub enum PolkitAgentError {
    Failed(String),
    Cancelled(String),
}

/// Events sent from the async D-Bus / helper reader threads to the GTK thread.
#[derive(Debug)]
pub enum PolkitUiEvent {
    Begin {
        cookie: String,
        action_id: String,
        message: String,
        username: String,
    },
    Prompt {
        cookie: String,
        text: String,
        echo: bool,
    },
    Info {
        cookie: String,
        text: String,
    },
    Error {
        cookie: String,
        text: String,
    },
    End {
        cookie: String,
    },
}

/// Active authentication session handle shared between the D-Bus agent and the
/// lazy modal dialog.
struct ActiveSession {
    cookie: String,
    stream: Option<UnixStream>,
    result_tx: Option<oneshot::Sender<Result<(), String>>>,
}

impl ActiveSession {
    fn close_stream(&mut self) {
        if let Some(stream) = self.stream.take() {
            let _ = stream.shutdown(Shutdown::Both);
        }
    }

    fn finish(&mut self, res: Result<(), String>) {
        self.close_stream();
        if let Some(tx) = self.result_tx.take() {
            let _ = tx.send(res);
        }
    }
}

/// Thread-safe handle used by the GTK dialog to reply to or cancel a session.
#[derive(Clone)]
pub struct PolkitController {
    active: Arc<Mutex<Option<ActiveSession>>>,
}

impl PolkitController {
    /// Writes a password/response line to `polkit-agent-helper.socket` and
    /// zeros the local buffer before returning.
    pub fn submit_response(&self, cookie: &str, mut response: String) {
        let mut guard = self.active.lock().ok();
        if let Some(Some(session)) = guard.as_deref_mut()
            && session.cookie == cookie
            && let Some(stream) = session.stream.as_mut()
        {
            let _ = writeln!(stream, "{response}");
            let _ = stream.flush();
        }
        // SAFETY: zeroing the UTF-8 byte buffer of `response` before drop.
        unsafe {
            for b in response.as_bytes_mut() {
                std::ptr::write_volatile(b, 0);
            }
        }
    }

    /// Cancels the active session and resolves the pending D-Bus call with
    /// `org.freedesktop.PolicyKit1.Error.Cancelled`.
    pub fn cancel(&self, cookie: &str) {
        if let Ok(mut guard) = self.active.lock()
            && let Some(mut session) = guard.take()
        {
            if session.cookie == cookie {
                session.finish(Err("cancelled".to_owned()));
            } else {
                *guard = Some(session);
            }
        }
    }
}

struct PolkitAgentIface {
    active: Arc<Mutex<Option<ActiveSession>>>,
    ui_tx: std::sync::mpsc::Sender<PolkitUiEvent>,
    wake: Arc<EventPipe>,
}

impl PolkitAgentIface {
    fn emit(&self, event: PolkitUiEvent) {
        let _ = self.ui_tx.send(event);
        self.wake.notify();
    }
}

#[interface(name = "org.freedesktop.PolicyKit1.AuthenticationAgent")]
impl PolkitAgentIface {
    async fn begin_authentication(
        &self,
        action_id: String,
        message: String,
        _icon_name: String,
        _details: HashMap<String, String>,
        cookie: String,
        identities: Vec<(String, HashMap<String, OwnedValue>)>,
    ) -> Result<(), PolkitAgentError> {
        let username = select_identity_username(&identities).ok_or_else(|| {
            eprintln!("[Polkit] No supported unix-user identity for action={action_id}");
            PolkitAgentError::Failed(
                "No supported unix-user identity for authentication".to_owned(),
            )
        })?;

        eprintln!("[Polkit] BeginAuthentication action={action_id} user={username}");

        let (result_tx, result_rx) = oneshot::channel::<Result<(), String>>();

        // Cancel any stale session before starting a new one.
        if let Ok(mut guard) = self.active.lock()
            && let Some(mut prev) = guard.take()
        {
            let prev_cookie = prev.cookie.clone();
            prev.finish(Err("cancelled".to_owned()));
            self.emit(PolkitUiEvent::End {
                cookie: prev_cookie,
            });
        }

        let mut writer = UnixStream::connect(POLKIT_HELPER_SOCKET).map_err(|e| {
            eprintln!("[Polkit] Failed to connect to {POLKIT_HELPER_SOCKET}: {e}");
            PolkitAgentError::Failed(format!("failed to connect to polkit helper socket: {e}"))
        })?;
        let reader_stream = writer.try_clone().map_err(|e| {
            let _ = writer.shutdown(Shutdown::Both);
            PolkitAgentError::Failed(format!("failed to clone polkit helper socket: {e}"))
        })?;

        // Polkit 127+ socket-activated helper expects `<username>\n<cookie>\n`.
        if let Err(e) = writeln!(writer, "{username}")
            .and_then(|()| writeln!(writer, "{cookie}"))
            .and_then(|()| writer.flush())
        {
            eprintln!("[Polkit] Failed to send handshake to polkit helper socket: {e}");
            let _ = writer.shutdown(Shutdown::Both);
            return Err(PolkitAgentError::Failed(
                "failed to send credentials request to polkit helper".to_owned(),
            ));
        }

        if let Ok(mut guard) = self.active.lock() {
            *guard = Some(ActiveSession {
                cookie: cookie.clone(),
                stream: Some(writer),
                result_tx: Some(result_tx),
            });
        }

        self.emit(PolkitUiEvent::Begin {
            cookie: cookie.clone(),
            action_id,
            message,
            username,
        });

        let active_reader = Arc::clone(&self.active);
        let ui_tx = self.ui_tx.clone();
        let wake = Arc::clone(&self.wake);
        let cookie_reader = cookie.clone();
        std::thread::Builder::new()
            .name("polkit-helper".to_owned())
            .spawn(move || {
                let mut reader = BufReader::new(reader_stream);
                let mut line = String::new();
                let mut outcome: Option<Result<(), String>> = None;

                while reader.read_line(&mut line).is_ok_and(|n| n > 0) {
                    let trimmed = line.trim_end_matches(&['\r', '\n'][..]).to_owned();
                    line.clear();

                    if let Some(prompt) = trimmed.strip_prefix("PAM_PROMPT_ECHO_OFF ") {
                        let _ = ui_tx.send(PolkitUiEvent::Prompt {
                            cookie: cookie_reader.clone(),
                            text: prompt.to_owned(),
                            echo: false,
                        });
                        wake.notify();
                    } else if let Some(prompt) = trimmed.strip_prefix("PAM_PROMPT_ECHO_ON ") {
                        let _ = ui_tx.send(PolkitUiEvent::Prompt {
                            cookie: cookie_reader.clone(),
                            text: prompt.to_owned(),
                            echo: true,
                        });
                        wake.notify();
                    } else if let Some(msg) = trimmed.strip_prefix("PAM_ERROR_MSG ") {
                        eprintln!("[Polkit] Helper error: {msg}");
                        let _ = ui_tx.send(PolkitUiEvent::Error {
                            cookie: cookie_reader.clone(),
                            text: msg.to_owned(),
                        });
                        wake.notify();
                    } else if let Some(msg) = trimmed.strip_prefix("PAM_TEXT_INFO ") {
                        let _ = ui_tx.send(PolkitUiEvent::Info {
                            cookie: cookie_reader.clone(),
                            text: msg.to_owned(),
                        });
                        wake.notify();
                    } else if trimmed == "SUCCESS" {
                        outcome = Some(Ok(()));
                        break;
                    } else if trimmed == "FAILURE" {
                        outcome = Some(Err("Authentication failed".to_owned()));
                        break;
                    }
                }

                let final_res = outcome.unwrap_or_else(|| Err("Authentication failed".to_owned()));
                eprintln!(
                    "[Polkit] Helper finished: {}",
                    if final_res.is_ok() { "ok" } else { "failed" }
                );
                if let Ok(mut guard) = active_reader.lock()
                    && let Some(mut session) = guard.take()
                {
                    if session.cookie == cookie_reader {
                        session.finish(final_res);
                    } else {
                        *guard = Some(session);
                    }
                }
                let _ = ui_tx.send(PolkitUiEvent::End {
                    cookie: cookie_reader,
                });
                wake.notify();
            })
            .map_err(|e| PolkitAgentError::Failed(format!("failed to spawn polkit reader: {e}")))?;

        match result_rx.await {
            Ok(Ok(())) => Ok(()),
            Ok(Err(reason)) if reason == "cancelled" => {
                eprintln!("[Polkit] Authentication cancelled by user");
                Err(PolkitAgentError::Cancelled(
                    "Authentication cancelled".to_owned(),
                ))
            }
            Ok(Err(reason)) => Err(PolkitAgentError::Failed(reason)),
            Err(_) => Err(PolkitAgentError::Failed(
                "polkit session aborted".to_owned(),
            )),
        }
    }

    async fn cancel_authentication(&self, cookie: String) -> Result<(), PolkitAgentError> {
        if let Ok(mut guard) = self.active.lock()
            && let Some(mut session) = guard.take()
        {
            if session.cookie == cookie {
                session.finish(Err("cancelled".to_owned()));
                self.emit(PolkitUiEvent::End { cookie });
            } else {
                *guard = Some(session);
            }
        }
        Ok(())
    }
}

/// Resolves the best `unix-user` identity from Polkit's identity list.
pub fn select_identity_username(
    identities: &[(String, HashMap<String, OwnedValue>)],
) -> Option<String> {
    let current_uid = nix::unistd::Uid::current().as_raw();
    let mut fallback_uid: Option<u32> = None;

    for (kind, details) in identities {
        if kind != "unix-user" {
            continue;
        }
        let Some(val) = details.get("uid") else {
            continue;
        };
        let Ok(uid) = u32::try_from(val) else {
            continue;
        };
        if uid == current_uid {
            return uid_to_username(uid);
        }
        if fallback_uid.is_none() {
            fallback_uid = Some(uid);
        }
    }
    fallback_uid.and_then(uid_to_username)
}

fn uid_to_username(uid: u32) -> Option<String> {
    nix::unistd::User::from_uid(nix::unistd::Uid::from_raw(uid))
        .ok()
        .flatten()
        .map(|u| u.name)
}

async fn resolve_session_id(conn: &zbus::Connection) -> Option<String> {
    if let Ok(id) = std::env::var("XDG_SESSION_ID")
        && !id.trim().is_empty()
    {
        return Some(id);
    }
    let proxy = zbus::Proxy::new(
        conn,
        "org.freedesktop.login1",
        "/org/freedesktop/login1",
        "org.freedesktop.login1.Manager",
    )
    .await
    .ok()?;
    if let Ok(session_path) = proxy
        .call::<_, _, zbus::zvariant::OwnedObjectPath>("GetSessionByPID", &(std::process::id(),))
        .await
        && let Ok(session_proxy) = zbus::Proxy::new(
            conn,
            "org.freedesktop.login1",
            session_path,
            "org.freedesktop.login1.Session",
        )
        .await
        && let Ok(id) = session_proxy.get_property::<String>("Id").await
        && !id.trim().is_empty()
    {
        return Some(id);
    }
    // Fallback for processes running inside `systemd --user` (outside any
    // logind session scope): resolve the user's graphical `Display` session.
    let uid = nix::unistd::Uid::current().as_raw();
    let user_path: zbus::zvariant::OwnedObjectPath = proxy.call("GetUser", &(uid,)).await.ok()?;
    let user_proxy = zbus::Proxy::new(
        conn,
        "org.freedesktop.login1",
        user_path,
        "org.freedesktop.login1.User",
    )
    .await
    .ok()?;
    let (session_id, _path): (String, zbus::zvariant::OwnedObjectPath) =
        user_proxy.get_property("Display").await.ok()?;
    (!session_id.trim().is_empty()).then_some(session_id)
}

fn current_locale() -> String {
    std::env::var("LC_ALL")
        .or_else(|_| std::env::var("LANG"))
        .ok()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| "en_US.UTF-8".to_owned())
}

/// Starts the native Polkit `AuthenticationAgent` on the shared Tokio runtime
/// and shared system D-Bus connection. Returns `(event_rx, controller)`.
pub fn start_polkit_agent(
    wake: EventPipe,
) -> (std::sync::mpsc::Receiver<PolkitUiEvent>, PolkitController) {
    let (ui_tx, ui_rx) = std::sync::mpsc::channel();
    let active = Arc::new(Mutex::new(None));
    let controller = PolkitController {
        active: Arc::clone(&active),
    };
    let wake = Arc::new(wake);

    crate::shared::dbus::spawn_watcher(async move {
        let Ok(conn) = crate::shared::dbus::system_connection().await else {
            eprintln!("[Polkit] Failed to connect to system D-Bus");
            return;
        };

        let iface = PolkitAgentIface {
            active,
            ui_tx,
            wake,
        };
        if let Err(e) = conn.object_server().at(POLKIT_AGENT_PATH, iface).await {
            eprintln!("[Polkit] Failed to export AuthenticationAgent: {e}");
            return;
        }

        let Some(session_id) = resolve_session_id(&conn).await else {
            eprintln!("[Polkit] Could not resolve logind session id; agent not registered");
            return;
        };

        let mut subject_details: HashMap<&str, Value<'_>> = HashMap::new();
        subject_details.insert("session-id", Value::from(session_id.as_str()));
        let subject = ("unix-session", subject_details);
        let locale = current_locale();

        let Ok(authority) = zbus::Proxy::new(
            &conn,
            "org.freedesktop.PolicyKit1",
            "/org/freedesktop/PolicyKit1/Authority",
            "org.freedesktop.PolicyKit1.Authority",
        )
        .await
        else {
            eprintln!("[Polkit] Failed to create Authority proxy");
            return;
        };

        match authority
            .call::<_, _, ()>(
                "RegisterAuthenticationAgent",
                &(subject, locale.as_str(), POLKIT_AGENT_PATH),
            )
            .await
        {
            Ok(()) => {
                eprintln!("[Polkit] Native AuthenticationAgent registered (session={session_id})");
            }
            Err(e) => {
                eprintln!("[Polkit] RegisterAuthenticationAgent failed: {e}");
            }
        }
    });

    (ui_rx, controller)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn selects_current_unix_user_identity() {
        let uid = nix::unistd::Uid::current().as_raw();
        let mut details = HashMap::new();
        details.insert("uid".to_owned(), OwnedValue::from(uid));
        let identities = vec![("unix-user".to_owned(), details)];
        let name = select_identity_username(&identities);
        assert!(name.is_some());
    }

    #[test]
    fn ignores_non_unix_user_identities() {
        let identities = vec![("unix-group".to_owned(), HashMap::new())];
        assert!(select_identity_username(&identities).is_none());
    }
}
