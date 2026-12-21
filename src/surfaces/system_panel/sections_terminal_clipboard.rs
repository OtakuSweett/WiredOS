//! Secciones terminal y clipboard.

use super::*;

pub(super) fn build_terminal(ui: &Rc<Ui>, content: &Box) {
    let column = Box::new(Orientation::Vertical, 8);
    column.set_hexpand(true);
    // Literal header + description (lines 916-933).
    column.append(&section_header("Terminal"));
    column.append(&description_label(
        "WiredOS uses your terminal to launch the tmux manager and to show update progress.",
        true,
    ));

    // Terminal selector (lines 935-946): `bg` variant, trims on commit.
    let terminal_row = text_row(
        "Terminal",
        &general_string("terminal", "kitty"),
        "foot, kitty, ghostty, alacritty, wezterm…",
        "bg",
        Rc::new(|new_value| {
            let trimmed = new_value.trim().to_string();
            if trimmed != general_string("terminal", "kitty") {
                write_general("terminal", Value::String(trimmed));
            }
        }),
    );
    column.append(&terminal_row);

    // Advanced options card (lines 948-1009).
    let card = StyledRect::new("pane");
    card.set_radius(styling_radius(-2));
    card.overlay.set_hexpand(true);
    let adv_column = Box::new(Orientation::Vertical, 8);
    adv_column.set_margin_start(12);
    adv_column.set_margin_end(12);
    adv_column.set_margin_top(12);
    adv_column.set_margin_bottom(12);

    let advanced = general_bool("terminalAdvanced", false);
    let advanced_row = checkbox_toggle_row(
        "Advanced options",
        "Use a custom command template for terminals that don't accept the standard `-e` flag",
        advanced,
        Rc::new({
            let ui = Rc::clone(ui);
            move |checked| {
                if checked != general_bool("terminalAdvanced", false) {
                    write_general("terminalAdvanced", Value::Bool(checked));
                    // The conditional column below is `visible:`-bound —
                    rebuild(&ui);
                }
            }
        }),
    );
    adv_column.append(&advanced_row);

    if advanced {
        let conditional = Box::new(Orientation::Vertical, 8);
        conditional.set_hexpand(true);
        conditional.append(&description_label(
            "$TERMINAL is replaced by the value above. $COMMAND is the full bash command WiredOS wants to run.",
            true,
        ));
        conditional.append(&text_row(
            "Open with",
            &general_string("terminalCommand", "$TERMINAL -e $COMMAND"),
            "$TERMINAL -e $COMMAND",
            "bg",
            Rc::new(|new_value| {
                if new_value != general_string("terminalCommand", "$TERMINAL -e $COMMAND") {
                    write_general("terminalCommand", Value::String(new_value));
                }
            }),
        ));
        let examples = text_label(
            "Examples: \"$TERMINAL -e $COMMAND\" · \"gnome-terminal -- $COMMAND\" · \"konsole -e $COMMAND\"",
            &ui_font(),
            font_size(-3),
            None,
            &theme_common::resolve_color("overSurfaceVariant"),
        );
        examples.set_halign(gtk4::Align::Start);
        examples.set_xalign(0.0);
        examples.set_wrap(true);
        examples.set_opacity(0.7);
        conditional.append(&examples);
        adv_column.append(&conditional);
    }

    card.set_child(&adv_column);
    column.append(&card.overlay);
    content.append(&column);
}

pub(super) fn build_clipboard(_ui: &Rc<Ui>, content: &Box) {
    let column = Box::new(Orientation::Vertical, 8);
    column.set_hexpand(true);
    // Literal header + description (lines 1021-1038).
    column.append(&section_header("Clipboard"));
    column.append(&description_label(
        "History is capped at 50 items and stored encrypted. Images are kept inside the database.",
        true,
    ));

    // tmpfs card (lines 1040-1066).
    let card = StyledRect::new("pane");
    card.set_radius(styling_radius(-2));
    card.overlay.set_hexpand(true);
    let clip_column = Box::new(Orientation::Vertical, 8);
    clip_column.set_margin_start(12);
    clip_column.set_margin_end(12);
    clip_column.set_margin_top(12);
    clip_column.set_margin_bottom(12);
    let tmpfs = clipboard_tmpfs();
    clip_column.append(&checkbox_toggle_row(
        "Move to /tmp",
        "Unpinned history lives in tmpfs and is wiped on reboot. Pinned items stay in the local share.",
        tmpfs,
        Rc::new(move |checked| {
            if checked == clipboard_tmpfs() {
                return;
            }
            write_clipboard_tmpfs(checked);
        }),
    ));
    card.set_child(&clip_column);
    column.append(&card.overlay);

    // Bottom spacing inside the section (lines 1068-1072).
    let spacer = Box::new(Orientation::Horizontal, 0);
    spacer.set_size_request(-1, 16);
    spacer.set_hexpand(true);
    column.append(&spacer);

    content.append(&column);
}
