//! factory `item` + orquestación por sección.

use crate::shell::i18n;
use crate::shell::icons;

use super::model::IndexItem;

mod binds;
mod bluetooth;
mod compositor;
mod effects;
mod mixer;
mod mods;
mod network;
mod shell_system;
mod shell_ui;
mod system;
mod theme;

use binds::push_binds;
use bluetooth::push_bluetooth;
use compositor::push_compositor;
use effects::push_effects;
use mixer::push_mixer;
use mods::push_mods;
use network::push_network;
use shell_system::push_shell_system;
use shell_ui::push_shell_ui;
use system::push_system;
use theme::push_theme;

fn item(
    label: &str,
    keywords: &'static str,
    section: u8,
    sub_section: &'static str,
    sub_label: &str,
    icon: &'static str,
    is_icon: bool,
) -> IndexItem {
    IndexItem {
        label: label.to_owned(),
        keywords,
        section,
        sub_section,
        sub_label: sub_label.to_owned(),
        icon,
        is_icon,
    }
}

/// `Icons.rocket`, `Icons.wrench`, `Icons.videoCamera`,
/// `Icons.magnifyingGlass` and `Icons.signOut` are NOT defined in
// The 1:1 `staticItems` table is a flat data block; `vec_init_then_push`
// would force an unreadable `vec![...]` literal over 137 entries.
#[allow(clippy::vec_init_then_push)]
pub fn static_items() -> Vec<IndexItem> {
    let theme = i18n::t("settings.theme");
    let theme_general = format!("{} > {}", theme, i18n::t("settings.theme.general"));
    let theme_shadow = format!("{} > {}", theme, i18n::t("settings.theme.shadow"));
    let theme_colors = format!("{} > {}", theme, i18n::t("settings.theme.colors"));
    let binds = i18n::t("settings.binds");
    let wiredos = i18n::t("settings.wiredos");
    let binds_wiredos = format!("{} > {}", binds, wiredos);
    let system = i18n::t("settings.system");
    let system_prefixes = format!("{} > {}", system, i18n::t("settings.system.prefixes"));
    let system_weather = format!("{} > {}", system, i18n::t("settings.system.weather"));
    let system_language = format!("{} > {}", system, i18n::t("settings.system.language"));
    let system_performance = format!("{} > {}", system, i18n::t("settings.system.performance"));
    let system_resources = format!("{} > {}", system, i18n::t("settings.system.resources"));
    let system_idle = format!("{} > {}", system, i18n::t("settings.system.idle"));
    let compositor = i18n::t("settings.compositor");
    let comp_axctl = format!(
        "{} > {}",
        compositor,
        i18n::t("settings.compositor.wiredos")
    );
    let shell_bar = format!("{} > {}", wiredos, i18n::t("settings.shell.bar"));
    let shell_notch = format!("{} > {}", wiredos, i18n::t("settings.shell.notch"));
    let shell_workspaces = format!("{} > {}", wiredos, i18n::t("settings.shell.workspaces"));
    let shell_overview = format!("{} > {}", wiredos, i18n::t("settings.shell.overview"));
    let shell_dock = format!("{} > {}", wiredos, i18n::t("settings.shell.dock"));
    let shell_lockscreen = format!("{} > {}", wiredos, i18n::t("settings.shell.lockscreen"));
    let shell_desktop = format!("{} > {}", wiredos, i18n::t("settings.shell.desktop"));
    let shell_system = format!("{} > {}", wiredos, i18n::t("settings.shell.system"));

    let mut items = Vec::with_capacity(137);

    push_mods(&mut items);
    push_network(&mut items);
    push_bluetooth(&mut items);
    push_mixer(&mut items);
    push_effects(&mut items);
    push_theme(
        &mut items,
        &theme,
        &theme_general,
        &theme_shadow,
        &theme_colors,
    );
    push_binds(&mut items, &binds_wiredos);
    push_system(
        &mut items,
        &system,
        &system_prefixes,
        &system_weather,
        &system_language,
        &system_performance,
        &system_resources,
        &system_idle,
    );
    push_compositor(&mut items, &compositor, &comp_axctl);
    push_shell_ui(
        &mut items,
        &shell_bar,
        &shell_notch,
        &shell_workspaces,
        &shell_overview,
    );
    push_shell_system(
        &mut items,
        &shell_dock,
        &shell_lockscreen,
        &shell_desktop,
        &shell_system,
    );
    items
}
