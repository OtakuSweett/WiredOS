use super::*;

#[test]
fn extract_note_title_strips_html_and_prefers_explicit_title() {
    assert_eq!(
        extract_note_title("Untitled Note", "<h1>Untitled Note</h1><p></p>"),
        "Untitled Note"
    );
    assert_eq!(
        extract_note_title("<h1>Untitled Note</h1><p></p>", ""),
        "Untitled Note"
    );
    assert_eq!(
        extract_note_title("", "<h1>My Title</h1><p>Body</p>"),
        "My Title Body"
    );
    assert_eq!(
        extract_note_title("", "# Markdown Title\nBody"),
        "Markdown Title"
    );
    assert_eq!(extract_note_title("", "<p></p>"), "Untitled");
}
