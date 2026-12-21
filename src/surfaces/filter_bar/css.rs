//! el CSS viva en su fichero `css.rs` (convención de dashboard/, overview/ y
//! lockscreen/).

use std::sync::OnceLock;

static FILTER_BAR_CSS_INIT: OnceLock<()> = OnceLock::new();

pub(super) fn ensure_filter_bar_css() {
    FILTER_BAR_CSS_INIT.get_or_init(|| {
        let css = "\
scrolledwindow.fb-scroll scrollbar {
    opacity: 0;
    min-width: 0;
    min-height: 0;
    margin: 0;
    padding: 0;
}
";
        let provider = gtk4::CssProvider::new();
        provider.load_from_data(css);
        crate::theme::add_css_provider(&provider, gtk4::STYLE_PROVIDER_PRIORITY_APPLICATION);
    });
}
