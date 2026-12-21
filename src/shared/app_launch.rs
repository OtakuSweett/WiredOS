use gtk4::gio::prelude::*;
use serde::{Deserialize, Serialize};

fn default_terminal_binary() -> String {
    "kitty".into()
}

fn default_terminal_command_template() -> String {
    "$TERMINAL -e $COMMAND".into()
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct TerminalConfig {
    #[serde(default = "default_terminal_binary", rename = "terminal")]
    pub binary: String,
    #[serde(default, rename = "terminalAdvanced", alias = "terminal_advanced")]
    pub advanced: bool,
    #[serde(
        default = "default_terminal_command_template",
        rename = "terminalCommand",
        alias = "terminal_command"
    )]
    pub command_template: String,
}

impl Default for TerminalConfig {
    fn default() -> Self {
        Self {
            binary: default_terminal_binary(),
            advanced: false,
            command_template: default_terminal_command_template(),
        }
    }
}

impl TerminalConfig {
    pub fn load() -> Self {
        let path = crate::shared::paths::wiredos_config_dir().join("general.json");
        Self::load_from_path(&path)
    }

    pub fn load_from_path(path: &std::path::Path) -> Self {
        let obj = std::fs::read_to_string(path)
            .ok()
            .and_then(|raw| serde_json::from_str::<serde_json::Value>(&raw).ok())
            .unwrap_or(serde_json::Value::Null);
        let defaults = Self::default();
        Self {
            binary: obj
                .get("terminal")
                .and_then(serde_json::Value::as_str)
                .map(str::to_owned)
                .unwrap_or(defaults.binary),
            advanced: obj
                .get("terminalAdvanced")
                .and_then(serde_json::Value::as_bool)
                .unwrap_or(defaults.advanced),
            command_template: obj
                .get("terminalCommand")
                .and_then(serde_json::Value::as_str)
                .map(str::to_owned)
                .unwrap_or(defaults.command_template),
        }
    }

    pub fn build_commandline(&self, shell_cmd: &str) -> std::io::Result<String> {
        let bin = self.binary.trim();
        if bin.is_empty() {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "TerminalService: no terminal configured. Set Config.general.terminal.",
            ));
        }
        if self.advanced {
            let tpl = if self.command_template.is_empty() {
                "$TERMINAL -e $COMMAND"
            } else {
                self.command_template.as_str()
            };
            Ok(tpl.replace("$TERMINAL", bin).replace("$COMMAND", shell_cmd))
        } else {
            Ok([bin, "-e", "bash", "-c", shell_cmd]
                .into_iter()
                .map(|arg| gtk4::glib::shell_quote(arg).to_string_lossy().into_owned())
                .collect::<Vec<_>>()
                .join(" "))
        }
    }
}

fn sanitize_desktop_exec(exec: &str) -> std::io::Result<String> {
    let args = gtk4::glib::shell_parse_argv(exec).map_err(|error| {
        std::io::Error::new(std::io::ErrorKind::InvalidInput, error.to_string())
    })?;
    let command = args
        .iter()
        .filter(|arg| !arg.to_string_lossy().starts_with('%'))
        .map(|arg| gtk4::glib::shell_quote(arg).to_string_lossy().into_owned())
        .collect::<Vec<_>>()
        .join(" ");
    if command.is_empty() {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "Empty command",
        ));
    }
    Ok(command)
}

fn app_info_from_exec(
    exec: &str,
    application_name: &str,
    needs_terminal: bool,
) -> std::io::Result<gtk4::gio::AppInfo> {
    let commandline = sanitize_desktop_exec(exec)?;
    let flags = if needs_terminal {
        gtk4::gio::AppInfoCreateFlags::NEEDS_TERMINAL
    } else {
        gtk4::gio::AppInfoCreateFlags::NONE
    };
    gtk4::gio::AppInfo::create_from_commandline(&commandline, Some(application_name), flags)
        .map_err(|error| std::io::Error::other(error.to_string()))
}

pub(crate) fn launch_exec(
    exec: &str,
    application_name: &str,
    needs_terminal: bool,
) -> std::io::Result<()> {
    let app_info = app_info_from_exec(exec, application_name, needs_terminal)?;
    launch_app_info(&app_info)
}

fn launch_app_info(app_info: &gtk4::gio::AppInfo) -> std::io::Result<()> {
    let context = gtk4::gio::AppLaunchContext::new();
    context.unsetenv("HL_INITIAL_WORKSPACE_TOKEN");
    app_info
        .launch(&[], Some(&context))
        .map_err(|error| std::io::Error::other(error.to_string()))
}

pub(crate) fn exec_terminal_detached(shell_cmd: &str) -> std::io::Result<()> {
    let cfg = TerminalConfig::load();
    let commandline = cfg.build_commandline(shell_cmd)?;
    let app_info = gtk4::gio::AppInfo::create_from_commandline(
        &commandline,
        Some(cfg.binary.trim()),
        gtk4::gio::AppInfoCreateFlags::NONE,
    )
    .map_err(|error| std::io::Error::other(error.to_string()))?;
    launch_app_info(&app_info)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum UriDispatchMode {
    GtkMainThread,
    GtkWorkerToMainThread,
    PortalOrGio,
}

pub(crate) fn choose_uri_dispatch_mode(
    gtk_initialized: bool,
    is_main_thread: bool,
) -> UriDispatchMode {
    if !gtk_initialized {
        UriDispatchMode::PortalOrGio
    } else if is_main_thread {
        UriDispatchMode::GtkMainThread
    } else {
        UriDispatchMode::GtkWorkerToMainThread
    }
}

pub(crate) fn validate_uri(uri: &str) -> std::io::Result<String> {
    let trimmed = uri.trim();
    if trimmed.is_empty() || trimmed.chars().any(char::is_control) {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "Invalid or empty URI",
        ));
    }
    let parsed = gtk4::glib::Uri::parse(trimmed, gtk4::glib::UriFlags::NONE).map_err(|error| {
        std::io::Error::new(std::io::ErrorKind::InvalidInput, error.to_string())
    })?;
    if parsed.scheme().is_empty() {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "URI is missing a scheme",
        ));
    }
    Ok(trimmed.to_owned())
}

fn launch_via_gtk_uri_launcher(uri: &str) {
    let owned = uri.to_owned();
    let launcher = gtk4::UriLauncher::new(&owned);
    launcher.launch(
        None::<&gtk4::Window>,
        gtk4::gio::Cancellable::NONE,
        move |res| {
            if let Err(err) = res {
                eprintln!(
                    "[WiredOS] UriLauncher failed for {owned}: {err}; falling back to GAppInfo"
                );
                if let Err(gio_err) = gtk4::gio::AppInfo::launch_default_for_uri(
                    &owned,
                    None::<&gtk4::gio::AppLaunchContext>,
                ) {
                    eprintln!("[WiredOS] GAppInfo fallback failed for {owned}: {gio_err}");
                }
            }
        },
    );
}

fn open_uri_via_portal(uri: &str) -> std::io::Result<()> {
    let conn = zbus::blocking::Connection::session()
        .map_err(|error| std::io::Error::other(error.to_string()))?;
    let options: std::collections::HashMap<&str, zbus::zvariant::Value<'_>> =
        std::collections::HashMap::new();
    let _: zbus::zvariant::OwnedObjectPath = conn
        .call_method(
            Some("org.freedesktop.portal.Desktop"),
            "/org/freedesktop/portal/desktop",
            Some("org.freedesktop.portal.OpenURI"),
            "OpenURI",
            &("", uri, options),
        )
        .map_err(|error| std::io::Error::other(error.to_string()))?
        .body()
        .deserialize()
        .map_err(|error| std::io::Error::other(error.to_string()))?;
    Ok(())
}

pub(crate) fn open_uri(uri: &str) -> std::io::Result<()> {
    let valid = validate_uri(uri)?;
    let ctx = gtk4::glib::MainContext::default();
    match choose_uri_dispatch_mode(gtk4::is_initialized(), ctx.is_owner()) {
        UriDispatchMode::GtkMainThread => {
            launch_via_gtk_uri_launcher(&valid);
            Ok(())
        }
        UriDispatchMode::GtkWorkerToMainThread => {
            ctx.invoke(move || {
                launch_via_gtk_uri_launcher(&valid);
            });
            Ok(())
        }
        UriDispatchMode::PortalOrGio => {
            if !valid.starts_with("file://") && open_uri_via_portal(&valid).is_ok() {
                return Ok(());
            }
            gtk4::gio::AppInfo::launch_default_for_uri(&valid, None::<&gtk4::gio::AppLaunchContext>)
                .map_err(|error| std::io::Error::other(error.to_string()))
        }
    }
}

pub(crate) fn file_uri(path: &str) -> String {
    gtk4::gio::File::for_path(path).uri().to_string()
}

#[cfg(test)]
#[path = "../../test/app_launch/tests.rs"]
mod tests;
