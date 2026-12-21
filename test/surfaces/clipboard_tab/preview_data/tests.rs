use super::*;

#[test]
fn classifies_media_code_html_and_links() {
    assert_eq!(classify_path("/tmp/anim.GIF"), Some(PreviewKind::Gif));
    assert_eq!(classify_path("/tmp/clip.mp4"), Some(PreviewKind::Video));
    assert_eq!(classify_path("/tmp/song.opus"), Some(PreviewKind::Audio));
    assert_eq!(classify_path("/tmp/index.html"), Some(PreviewKind::Html));
    assert_eq!(
        classify_path("/tmp/main.rs"),
        Some(PreviewKind::Code("Rust"))
    );
    assert_eq!(
        classify_text("https://youtube.com/watch?v=dQw4w9WgXcQ", true),
        PreviewKind::Link
    );
    assert_eq!(
        classify_text("<!DOCTYPE html><html><body>Hi</body></html>", false),
        PreviewKind::Html
    );
    assert_eq!(
        classify_text("{\"a\": 1}", false),
        PreviewKind::Code("JSON")
    );
}

#[test]
fn pango_highlighter_escapes_xml_entities() {
    let html = "<div class=\"a\">&test</div>";
    let markup = highlight_code_pango(html, true);
    assert!(markup.contains("&lt;div"));
    assert!(markup.contains("&amp;test"));
    assert!(!markup.contains("<div>"));
}

#[test]
fn hex_dump_formats_binary_bytes() {
    let dump = format_hex_dump(b"\x7fELF\x02\x01");
    assert!(dump.starts_with("0000: 7f 45 4c 46 02 01"));
    assert!(dump.contains(".ELF.."));
}
