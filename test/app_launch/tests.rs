use super::{app_info_from_exec, sanitize_desktop_exec};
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
#[allow(dead_code)]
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

#[allow(dead_code)]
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

#[test]
fn preserves_quoted_arguments_and_drops_unused_desktop_file_codes() {
    assert_eq!(
        sanitize_desktop_exec("browser --profile 'Work Profile' %U").unwrap(),
        "'browser' '--profile' 'Work Profile'"
    );
}

#[test]
fn builds_a_native_gio_app_info_without_running_the_command() {
    let app = app_info_from_exec("browser --profile 'Work Profile'", "Browser", false).unwrap();
    assert_eq!(app.name(), "Browser");
}

#[test]
fn accepts_dock_terminal_commands_with_explicit_arguments() {
    let app = app_info_from_exec("kitty -e yazi", "Files", false).unwrap();
    assert_eq!(app.name(), "Files");
}

#[test]
fn creates_escaped_uris_for_paths_opened_by_the_tools_menu() {
    let path = "/tmp/Screenshots & recordings";
    let uri = super::file_uri(path);
    assert!(uri.starts_with("file:///tmp/"));
    assert!(uri.contains("%20"));
    assert_eq!(
        gtk4::gio::File::for_uri(&uri)
            .path()
            .unwrap()
            .to_string_lossy(),
        path
    );
}

#[test]
fn terminal_service_commandline_matches_qml_standard_and_advanced_modes() {
    use super::TerminalConfig;

    let default_cfg = TerminalConfig::default();
    assert_eq!(default_cfg.binary, "kitty");
    assert!(!default_cfg.advanced);
    assert_eq!(default_cfg.command_template, "$TERMINAL -e $COMMAND");

    let std_cmd = default_cfg
        .build_commandline("echo 100% && pacman -Syu")
        .unwrap();
    let argv: Vec<String> = gtk4::glib::shell_parse_argv(&std_cmd)
        .unwrap()
        .into_iter()
        .map(|s| s.to_string_lossy().into_owned())
        .collect();
    assert_eq!(
        argv,
        vec!["kitty", "-e", "bash", "-c", "echo 100% && pacman -Syu"]
    );

    let adv_cfg = TerminalConfig {
        binary: "foot".into(),
        advanced: true,
        command_template: "$TERMINAL --title=Update sh -c '$COMMAND'".into(),
    };
    assert_eq!(
        adv_cfg.build_commandline("echo hi").unwrap(),
        "foot --title=Update sh -c 'echo hi'"
    );

    let empty_cfg = TerminalConfig {
        binary: "".into(),
        ..TerminalConfig::default()
    };
    assert!(empty_cfg.build_commandline("ls").is_err());
}

#[test]
fn uri_validation_rejects_malformed_and_dispatch_routes_worker_to_gtk_main_thread() {
    use super::{UriDispatchMode, choose_uri_dispatch_mode, open_uri, validate_uri};

    assert!(validate_uri("").is_err());
    assert!(validate_uri("   ").is_err());
    assert!(validate_uri("https://example.com/\nbad").is_err());
    assert!(validate_uri("not a url").is_err());
    assert!(open_uri("not a url").is_err());
    assert_eq!(
        validate_uri("  https://lens.google.com/uploadbyurl?url=https%3A%2F%2Fqu.ax%2Fa.png  ")
            .unwrap(),
        "https://lens.google.com/uploadbyurl?url=https%3A%2F%2Fqu.ax%2Fa.png"
    );

    assert_eq!(
        choose_uri_dispatch_mode(true, true),
        UriDispatchMode::GtkMainThread
    );
    assert_eq!(
        choose_uri_dispatch_mode(true, false),
        UriDispatchMode::GtkWorkerToMainThread
    );
    assert_eq!(
        choose_uri_dispatch_mode(false, false),
        UriDispatchMode::PortalOrGio
    );
}
