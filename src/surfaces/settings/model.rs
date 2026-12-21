//! Tipos de datos del índice de ajustes: entrada de sidebar
//! (`SectionMeta`) y entrada del índice (`IndexItem`).

#[derive(Clone)]
pub struct SectionMeta {
    pub label: String,
    /// Phosphor glyph when `is_icon`, otherwise an image path (WiredOS SVG).
    pub icon: String,
    pub is_icon: bool,
    pub section: u8,
}

#[derive(Clone)]
pub struct IndexItem {
    pub label: String,
    pub keywords: &'static str,
    pub section: u8,
    pub sub_section: &'static str,
    pub sub_label: String,
    pub icon: &'static str,
    pub is_icon: bool,
}
