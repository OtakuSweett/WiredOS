use super::items;
use crate::shell::i18n;

#[test]
fn items_match_powermenu_qml_order_actions_and_i18n_tooltips() {
    let specs = items();
    let actions: Vec<&str> = specs.iter().map(|s| s.action).collect();
    assert_eq!(
        actions,
        vec!["lock", "suspend", "hibernate", "exit", "reboot", "shutdown"]
    );
    assert_eq!(i18n::t_for_lang("en", specs[0].tooltip_key), "Lock Session");
    assert_eq!(i18n::t_for_lang("en", specs[3].tooltip_key), "Exit WiredOS");
    assert_eq!(i18n::t_for_lang("es", specs[5].tooltip_key), "Apagar");
}
