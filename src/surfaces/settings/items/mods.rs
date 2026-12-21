use super::*;

pub(super) fn push_mods(items: &mut Vec<IndexItem>) {
    items.push(item(
        "Mods",
        "extensions plugins modifications packages",
        9,
        "",
        "",
        icons::PUZZLE_PIECE,
        true,
    ));
    items.push(item(
        "Install mod",
        "add local directory archive git repository source",
        9,
        "",
        "Mods",
        icons::PUZZLE_PIECE,
        true,
    ));
    items.push(item(
        "Rollback generation",
        "restore recover previous failed",
        9,
        "",
        "Mods",
        icons::ARROW_COUNTER_CLOCKWISE,
        true,
    ));
}
