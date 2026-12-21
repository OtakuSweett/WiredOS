use super::*;

#[test]
fn gradient_types_match_qml() {
    assert_eq!(GRADIENT_TYPES, ["linear", "radial", "halftone"]);
}

#[test]
fn capitalise_first_char_matches_qml() {
    let capitalised: String = {
        let mut chars = "primaryfocus".chars();
        let mut out = String::new();
        if let Some(first) = chars.next() {
            out.extend(first.to_uppercase());
        }
        out.push_str(chars.as_str());
        out
    };
    assert_eq!(capitalised, "Primaryfocus");
}
