use futures_util::StreamExt;
use serde::Serialize;
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};
use zbus::MatchRule;

static IDLE_INHIBITOR: OnceLock<Mutex<Option<zbus::zvariant::OwnedFd>>> = OnceLock::new();

/// TTL de la caché de perfiles de energía. El tick de métricas de la barra
/// consulta el estado cada 1s; abrir una conexión D-Bus nueva por tick era
/// churn puro (conexión + auth + call fallido cuando el servicio no existe).
/// 5s es imperceptible para un selector de perfiles y reduce 5× las conexiones.
const PROFILE_CACHE_TTL_SECS: u64 = 5;

static PROFILE_CACHE: OnceLock<Mutex<Option<(std::time::Instant, PowerProfileState)>>> =
    OnceLock::new();

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct PowerProfileState {
    pub available: bool,
    pub backend: String,
    pub profile: String,
    pub profiles: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LogoutAction {
    UwsmStop,
    HyprlandExit,
    SwayExit,
    NiriQuit,
    LogindTerminate,
}

pub fn resolve_logout_action_from_env(
    uwsm_finalize: Option<&str>,
    uwsm_active: bool,
    hypr_sig: Option<&str>,
    sway_sock: Option<&str>,
    niri_sock: Option<&str>,
) -> LogoutAction {
    if uwsm_finalize.is_some_and(|v| !v.trim().is_empty()) || uwsm_active {
        LogoutAction::UwsmStop
    } else if hypr_sig.is_some_and(|v| !v.trim().is_empty()) {
        LogoutAction::HyprlandExit
    } else if sway_sock.is_some_and(|v| !v.trim().is_empty()) {
        LogoutAction::SwayExit
    } else if niri_sock.is_some_and(|v| !v.trim().is_empty()) {
        LogoutAction::NiriQuit
    } else {
        LogoutAction::LogindTerminate
    }
}

pub fn resolve_logout_action() -> LogoutAction {
    let uwsm_finalize = std::env::var("UWSM_FINALIZE_VARNAMES").ok();
    let uwsm_active = std::process::Command::new("uwsm")
        .args(["check", "is-active"])
        .status()
        .is_ok_and(|s| s.success());
    let hypr_sig = std::env::var("HYPRLAND_INSTANCE_SIGNATURE").ok();
    let sway_sock = std::env::var("SWAYSOCK").ok();
    let niri_sock = std::env::var("NIRI_SOCKET").ok();
    resolve_logout_action_from_env(
        uwsm_finalize.as_deref(),
        uwsm_active,
        hypr_sig.as_deref(),
        sway_sock.as_deref(),
        niri_sock.as_deref(),
    )
}

fn execute_logout_action(action: LogoutAction) -> std::io::Result<()> {
    match action {
        LogoutAction::UwsmStop => {
            let status = std::process::Command::new("uwsm").arg("stop").status()?;
            if status.success() {
                Ok(())
            } else {
                Err(std::io::Error::other(format!(
                    "uwsm stop exited with status {status}"
                )))
            }
        }
        LogoutAction::HyprlandExit => {
            let sig = std::env::var("HYPRLAND_INSTANCE_SIGNATURE")
                .map_err(|_| std::io::Error::other("HYPRLAND_INSTANCE_SIGNATURE unset"))?;
            let xdg = std::env::var("XDG_RUNTIME_DIR").unwrap_or_else(|_| "/tmp".to_string());
            let sock = format!("{xdg}/hypr/{sig}/.socket.sock");
            use std::io::Write;
            let mut stream = std::os::unix::net::UnixStream::connect(&sock)?;
            stream.write_all(b"dispatch exit")?;
            stream.flush()
        }
        LogoutAction::SwayExit => {
            let status = std::process::Command::new("swaymsg").arg("exit").status()?;
            if status.success() {
                Ok(())
            } else {
                Err(std::io::Error::other(format!(
                    "swaymsg exit exited with status {status}"
                )))
            }
        }
        LogoutAction::NiriQuit => {
            let status = std::process::Command::new("niri")
                .args(["msg", "action", "quit", "--skip-confirmation"])
                .status()?;
            if status.success() {
                Ok(())
            } else {
                Err(std::io::Error::other(format!(
                    "niri quit exited with status {status}"
                )))
            }
        }
        LogoutAction::LogindTerminate => {
            let connection = zbus::blocking::Connection::system().map_err(bus_error)?;
            let proxy = zbus::blocking::Proxy::new(
                &connection,
                "org.freedesktop.login1",
                "/org/freedesktop/login1",
                "org.freedesktop.login1.Manager",
            )
            .map_err(bus_error)?;
            let session_path: zbus::zvariant::OwnedObjectPath = proxy
                .call("GetSessionByPID", &(std::process::id(),))
                .map_err(bus_error)?;
            let session_proxy = zbus::blocking::Proxy::new(
                &connection,
                "org.freedesktop.login1",
                session_path,
                "org.freedesktop.login1.Session",
            )
            .map_err(bus_error)?;
            session_proxy
                .call::<_, _, ()>("Terminate", &())
                .map_err(bus_error)
        }
    }
}

pub struct PowerManager;

impl PowerManager {
    pub fn set_inhibit(enabled: bool) -> std::io::Result<()> {
        let inhibitor = IDLE_INHIBITOR.get_or_init(|| Mutex::new(None));
        let mut inhibitor = inhibitor
            .lock()
            .map_err(|_| std::io::Error::other("idle inhibitor lock poisoned"))?;
        if !enabled {
            *inhibitor = None;
            return Ok(());
        }
        if inhibitor.is_some() {
            return Ok(());
        }

        let connection = zbus::blocking::Connection::system().map_err(bus_error)?;
        let proxy = zbus::blocking::Proxy::new(
            &connection,
            "org.freedesktop.login1",
            "/org/freedesktop/login1",
            "org.freedesktop.login1.Manager",
        )
        .map_err(bus_error)?;
        let fd = proxy
            .call(
                "Inhibit",
                &(
                    "idle:sleep:handle-lid-switch",
                    "WiredOS",
                    "Caffeine active",
                    "block",
                ),
            )
            .map_err(bus_error)?;
        *inhibitor = Some(fd);
        Ok(())
    }

    pub fn execute(action: &str) -> std::io::Result<()> {
        let connection = zbus::blocking::Connection::system().map_err(bus_error)?;
        let proxy = zbus::blocking::Proxy::new(
            &connection,
            "org.freedesktop.login1",
            "/org/freedesktop/login1",
            "org.freedesktop.login1.Manager",
        )
        .map_err(bus_error)?;

        match action {
            "logout" | "exit" => execute_logout_action(resolve_logout_action()),
            "lock" => {
                let session_path: zbus::zvariant::OwnedObjectPath = proxy
                    .call("GetSessionByPID", &(std::process::id(),))
                    .map_err(bus_error)?;
                let session_proxy = zbus::blocking::Proxy::new(
                    &connection,
                    "org.freedesktop.login1",
                    session_path,
                    "org.freedesktop.login1.Session",
                )
                .map_err(bus_error)?;
                session_proxy
                    .call::<_, _, ()>("Lock", &())
                    .map_err(bus_error)
            }
            "suspend" => proxy
                .call::<_, _, ()>("Suspend", &(true,))
                .map_err(bus_error),
            "hibernate" => proxy
                .call::<_, _, ()>("Hibernate", &(true,))
                .map_err(bus_error),
            "reboot" => proxy
                .call::<_, _, ()>("Reboot", &(true,))
                .map_err(bus_error),
            "shutdown" | "poweroff" => proxy
                .call::<_, _, ()>("PowerOff", &(true,))
                .map_err(bus_error),
            _ => Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                format!("Unknown power action: {}", action),
            )),
        }
    }

    /// Estado de perfiles con caché TTL (ver `PROFILE_CACHE_TTL_SECS`).
    /// El tick de 1s de la barra y los selectores comparten una única
    /// conexión D-Bus cada 5s en vez de una por llamada.
    pub fn read_power_profiles_state() -> PowerProfileState {
        let cache = PROFILE_CACHE.get_or_init(|| Mutex::new(None));
        if let Ok(guard) = cache.lock()
            && let Some((at, cached)) = guard.as_ref()
            && at.elapsed().as_secs() < PROFILE_CACHE_TTL_SECS
        {
            return cached.clone();
        }
        let state = Self::fetch_power_profiles_state();
        if let Ok(mut guard) = cache.lock() {
            *guard = Some((std::time::Instant::now(), state.clone()));
        }
        state
    }

    /// Consulta sin caché: conexión D-Bus nueva + fallback ACPI. Usada por el
    /// watcher de señales (cada `PropertiesChanged` debe leer estado fresco).
    fn fetch_power_profiles_state() -> PowerProfileState {
        if let Ok(conn) = zbus::blocking::Connection::system()
            && let Ok(proxy) = zbus::blocking::Proxy::new(
                &conn,
                "org.freedesktop.UPower.PowerProfiles",
                "/org/freedesktop/UPower/PowerProfiles",
                "org.freedesktop.UPower.PowerProfiles",
            )
        {
            let active = proxy
                .get_property::<String>("ActiveProfile")
                .ok()
                .filter(|s| !s.is_empty());
            let profiles = proxy
                .get_property::<Vec<HashMap<String, zbus::zvariant::OwnedValue>>>("Profiles")
                .ok()
                .map(|rows| {
                    rows.into_iter()
                        .filter_map(|m| {
                            m.get("Profile")
                                .and_then(|v| <&str>::try_from(v).ok().map(str::to_owned))
                        })
                        .filter(|s| !s.is_empty())
                        .collect::<Vec<_>>()
                })
                .unwrap_or_default();
            if let Some(cur) = active {
                let list = if profiles.is_empty() {
                    vec![
                        "power-saver".to_owned(),
                        "balanced".to_owned(),
                        "performance".to_owned(),
                    ]
                } else {
                    profiles
                };
                return PowerProfileState {
                    available: true,
                    backend: "powerprofiles".to_owned(),
                    profile: cur,
                    profiles: list,
                };
            }
        }

        let raw = std::fs::read_to_string("/sys/firmware/acpi/platform_profile").ok();
        let choices = std::fs::read_to_string("/sys/firmware/acpi/platform_profile_choices")
            .map(|s| parse_acpi_profile_choices(&s))
            .unwrap_or_default();
        if let Some(active_raw) = raw {
            let active = normalize_profile_name(&active_raw);
            let list = if choices.is_empty() {
                vec![
                    "power-saver".to_owned(),
                    "balanced".to_owned(),
                    "performance".to_owned(),
                ]
            } else {
                choices
            };
            return PowerProfileState {
                available: true,
                backend: "acpi".to_owned(),
                profile: active,
                profiles: list,
            };
        }

        PowerProfileState {
            available: false,
            backend: String::new(),
            profile: "balanced".to_owned(),
            profiles: Vec::new(),
        }
    }

    pub fn set_power_profile(profile: &str) -> std::io::Result<()> {
        if !matches!(profile, "power-saver" | "balanced" | "performance") {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "unknown power profile",
            ));
        }
        if let Ok(connection) = zbus::blocking::Connection::system()
            && connection
                .call_method(
                    Some("org.freedesktop.UPower.PowerProfiles"),
                    "/org/freedesktop/UPower/PowerProfiles",
                    Some("org.freedesktop.DBus.Properties"),
                    "Set",
                    &(
                        "org.freedesktop.UPower.PowerProfiles",
                        "ActiveProfile",
                        zbus::zvariant::Value::new(profile),
                    ),
                )
                .is_ok()
        {
            invalidate_profile_cache();
            return Ok(());
        }

        // Fallback to ACPI `/sys/firmware/acpi/platform_profile` when available.
        let acpi_path = std::path::Path::new("/sys/firmware/acpi/platform_profile");
        if acpi_path.exists() {
            let choices = std::fs::read_to_string("/sys/firmware/acpi/platform_profile_choices")
                .unwrap_or_default();
            let target = if profile == "power-saver"
                && choices.split_whitespace().any(|c| c == "low-power")
                && !choices.split_whitespace().any(|c| c == "power-saver")
            {
                "low-power"
            } else {
                profile
            };
            return match std::fs::write(acpi_path, format!("{target}\n")) {
                Ok(()) => {
                    invalidate_profile_cache();
                    Ok(())
                }
                Err(e) => Err(e),
            };
        }

        Err(std::io::Error::new(
            std::io::ErrorKind::NotFound,
            "no power profile backend available",
        ))
    }

    pub fn spawn_powerprofile_watcher<F>(on_change: F)
    where
        F: Fn(PowerProfileState) + Send + Sync + 'static,
    {
        crate::shared::dbus::spawn_watcher(async move {
            let Ok(conn) = crate::shared::dbus::system_connection().await else {
                return;
            };
            let Ok(rule) = MatchRule::builder()
                .msg_type(zbus::message::Type::Signal)
                .interface("org.freedesktop.DBus.Properties")
                .and_then(|b| b.member("PropertiesChanged"))
                .and_then(|b| b.path("/org/freedesktop/UPower/PowerProfiles"))
                .and_then(|b| b.add_arg("org.freedesktop.UPower.PowerProfiles"))
                .map(|b| b.build())
            else {
                return;
            };
            let Ok(proxy) = zbus::fdo::DBusProxy::new(&conn).await else {
                return;
            };
            if proxy.add_match_rule(rule).await.is_err() {
                return;
            }
            let mut stream = zbus::MessageStream::from(&conn);
            while let Some(Ok(_)) = stream.next().await {
                let next = Self::fetch_power_profiles_state();
                on_change(next);
            }
        });
    }
}

pub fn normalize_profile_name(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed == "low-power" {
        "power-saver".to_owned()
    } else if !trimmed.is_empty() {
        trimmed.to_owned()
    } else {
        "balanced".to_owned()
    }
}

pub fn parse_acpi_profile_choices(raw: &str) -> Vec<String> {
    raw.split_whitespace().map(normalize_profile_name).collect()
}

fn bus_error(error: zbus::Error) -> std::io::Error {
    std::io::Error::other(error.to_string())
}

/// Vacía la caché TTL de perfiles tras un cambio de perfil (D-Bus Set o
/// escritura ACPI) para que la siguiente lectura refleje el nuevo estado.
fn invalidate_profile_cache() {
    if let Some(cache) = PROFILE_CACHE.get()
        && let Ok(mut guard) = cache.lock()
    {
        *guard = None;
    }
}

#[cfg(test)]
#[path = "../../test/power/tests.rs"]
mod tests;
