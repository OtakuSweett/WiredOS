//! Estado de la vista — handles de widgets de fila/opción/link-preview y el
//! estado reactivo `Inner` (campos `pub(super)` entre módulos).

use super::*;

// View

pub(super) struct OptWidgets {
    pub(super) row: Box,
    pub(super) icon: Label,
    pub(super) label: Label,
}

pub(super) struct RowWidgets {
    pub(super) row: Box,
    pub(super) row_rect: crate::components::StyledRect,
    pub(super) icon_rect: crate::components::StyledRect,
    pub(super) glyph: Label,
    pub(super) title: Option<Label>,
    pub(super) time: Label,
    pub(super) alias_entry: Option<Entry>,
    pub(super) cancel_btn: Option<Box>,
    pub(super) confirm_btn: Option<Box>,
    pub(super) options: Vec<OptWidgets>,
}

#[derive(Clone)]
pub(super) struct CachedLinkPreview {
    pub(super) url: String,
    pub(super) site: String,
    pub(super) title: String,
    pub(super) desc: String,
    pub(super) thumb: Option<gdk::Texture>,
}

pub(super) struct Inner {
    // Widget tree
    pub(super) _search_wrap: crate::components::StyledRect,
    pub(super) _pill: crate::components::StyledRect,
    pub(super) search_entry: Entry,
    pub(super) clear_btn: crate::components::StyledRect,
    pub(super) clear_icon: Label,
    pub(super) clear_label: Label,
    pub(super) list_scrolled: ScrolledWindow,
    pub(super) list_box: Box,
    pub(super) empty_box: Box,
    pub(super) preview_content: Box,
    pub(super) preview_image_wrap: ScrolledWindow,
    pub(super) preview_image: Picture,
    pub(super) preview_video_wrap: ScrolledWindow,
    pub(super) preview_video: gtk4::Video,
    pub(super) preview_img_placeholder: Box,
    pub(super) preview_file_box: Box,
    pub(super) preview_file_name: Label,
    pub(super) preview_text_scroll: ScrolledWindow,
    pub(super) preview_link_box: Box,
    pub(super) preview_link_thumb: Picture,
    pub(super) preview_link_site: Label,
    pub(super) preview_link_title: Label,
    pub(super) preview_link_desc: Label,
    pub(super) preview_link_url: Label,
    pub(super) preview_text: Label,
    pub(super) meta_mime: Label,
    pub(super) meta_size: Label,
    pub(super) meta_date: Label,
    pub(super) meta_checksum: Label,
    pub(super) open_btn: crate::components::StyledRect,
    pub(super) open_glyph: Label,
    pub(super) preview_placeholder: Box,
    // State
    pub(super) source: Vec<ClipItem>,
    pub(super) total: usize,
    pub(super) items: Vec<ClipItem>,
    pub(super) rows: Vec<RowWidgets>,
    pub(super) search_text: String,
    pub(super) selected: i32,
    pub(super) expanded: i32,
    pub(super) option_sel: usize,
    pub(super) has_navigated: bool,
    pub(super) delete_mode: bool,
    pub(super) delete_id: String,
    pub(super) delete_btn: usize,
    pub(super) alias_mode: bool,
    pub(super) alias_id: String,
    pub(super) alias_btn: usize,
    pub(super) new_alias: String,
    pub(super) alias_entry: Option<Entry>,
    pub(super) clear_confirm: bool,
    pub(super) clear_hover: bool,
    pub(super) preview_gen: u64,
    pub(super) preview_id: String,
    pub(super) image_cache: std::collections::HashMap<String, gdk::Texture>,
    pub(super) image_cache_order: std::collections::VecDeque<String>,
    pub(super) content_cache: std::collections::HashMap<String, String>,
    pub(super) content_cache_order: std::collections::VecDeque<String>,
    pub(super) link_cache: std::collections::HashMap<String, CachedLinkPreview>,
    pub(super) link_cache_order: std::collections::VecDeque<String>,
    pub(super) sub: Option<crate::shell::backend::SubscriptionHandle>,
    pub(super) on_backspace_empty: Rc<dyn Fn()>,
    pub(super) on_dismiss: Rc<dyn Fn()>,
}
