//! The help the `:` line shows as it is typed, without a Tab: the menu of
//! the commands a partly typed name could be, then the help of the command
//! once its name is followed by a space.

use std::borrow::Cow;

use super::*;
use crate::editor::completion::CommandLineHelp;
use hume_grid::Rect;
use pretty_assertions::assert_eq;

/// The live menu's rows, label then doc, or `None` when the line shows no
/// menu.
fn menu_rows(ed: &Editor) -> Option<Vec<(String, Option<String>)>> {
    match ed.state.command_line_help()? {
        CommandLineHelp::Menu { rows, .. } => Some(row_pairs(rows)),
        CommandLineHelp::Command { .. } => None,
    }
}

/// The live menu's rows as text, one row per line: the label, then the doc
/// after ` | `.
fn menu_text(ed: &Editor) -> String {
    rows_text(menu_rows(ed).expect("the line shows the command menu"))
}

/// The usage line of the command help the line shows.
fn usage(ed: &Editor) -> String {
    command_help(ed).expect("the line shows a command's help").0
}

/// The command help's usage line, doc and aliases, or `None` when the line
/// shows no command's help.
fn command_help(ed: &Editor) -> Option<(String, String, Vec<String>)> {
    match ed.state.command_line_help()? {
        CommandLineHelp::Command {
            usage,
            doc,
            aliases,
        } => Some((
            usage,
            doc,
            aliases.into_iter().map(Cow::into_owned).collect(),
        )),
        CommandLineHelp::Menu { .. } => None,
    }
}

// ── The command menu ──────────────────────────────────────────────────────────

/// The menu lists what the name could be as soon as it is typed, and
/// inserts or selects nothing.
#[test]
fn typing_a_command_name_lists_the_commands_it_could_be() {
    let mut ed = editor_from("-[h]>ello\n");
    command_line(&mut ed, "w");
    insta::assert_snapshot!(menu_text(&ed), @r"
    write (w) | Write changes to disk.
    write-all (wa) | Write all modified buffers to disk.
    write-quit (wq) | Write changes and quit.
    ");
    assert_eq!(minibuf_input(&ed), "w");
    assert!(
        ed.state.input.minibuf_completion().is_none(),
        "no Tab session"
    );
}

/// A name typed whole keeps its own row, first, so its doc stays in view.
#[test]
fn a_name_typed_whole_keeps_its_row() {
    let mut ed = editor_from("-[h]>ello\n");
    command_line(&mut ed, "write");
    insta::assert_snapshot!(menu_text(&ed), @r"
    write (w) | Write changes to disk.
    write-all (wa) | Write all modified buffers to disk.
    write-quit (wq) | Write changes and quit.
    ");
}

#[test]
fn a_bare_colon_shows_no_menu() {
    let mut ed = editor_from("-[h]>ello\n");
    command_line(&mut ed, "");
    assert_eq!(menu_rows(&ed), None);
}

#[test]
fn a_name_no_command_starts_shows_no_menu() {
    let mut ed = editor_from("-[h]>ello\n");
    command_line(&mut ed, "zzz");
    assert_eq!(menu_rows(&ed), None);
}

/// `:42` jumps to a line: it names no command.
#[test]
fn a_line_number_shows_no_menu() {
    let mut ed = editor_from("-[h]>ello\n");
    command_line(&mut ed, "42");
    assert_eq!(menu_rows(&ed), None);
}

/// The `|` line reads a shell command, not a typed command's name.
#[test]
fn the_shell_line_shows_no_menu() {
    let mut ed = editor_from("-[h]>ello\n");
    ed.handle_key(key('|'));
    ed.handle_key(key('w'));
    assert!(ed.state.minibuf().is_some(), "the `|` line is open");
    assert_eq!(menu_rows(&ed), None);
}

/// A key that closes a Tab session leaves the live menu, read from the line
/// as it now is.
#[test]
fn typing_after_tab_shows_the_live_menu_of_the_new_name() {
    let mut ed = editor_from("-[h]>ello\n");
    command_line(&mut ed, "w");
    ed.handle_key(key_tab());
    assert_eq!(minibuf_input(&ed), "write");
    ed.handle_key(key('-'));
    assert!(ed.state.input.minibuf_completion().is_none());
    insta::assert_snapshot!(menu_text(&ed), @r"
    write-all (wa) | Write all modified buffers to disk.
    write-quit (wq) | Write changes and quit.
    ");
}

// ── The command's help ────────────────────────────────────────────────────────

/// Past the name, the menu gives way to the command's help: how it is
/// typed, what it does, and its aliases.
#[test]
fn typing_past_a_command_name_shows_its_help() {
    let mut ed = editor_from("-[h]>ello\n");
    command_line(&mut ed, "write ");
    let (usage, doc, aliases) = command_help(&ed).expect("the line shows `:write`'s help");
    insta::assert_snapshot!(usage, @":write[!] [<path>]");
    assert_eq!(doc, "Write changes to disk.");
    assert_eq!(aliases, ["w"]);
    assert_eq!(menu_rows(&ed), None);
}

/// An alias shows the help of the command it names, the `!` and the
/// argument included.
#[test]
fn an_alias_shows_the_help_of_its_command() {
    let mut ed = editor_from("-[h]>ello\n");
    command_line(&mut ed, "w! /tmp/x");
    insta::assert_snapshot!(usage(&ed), @":write[!] [<path>]");
}

/// A `!` ends the name, so the help shows as it does past a space.
#[test]
fn a_bang_after_the_name_shows_its_help() {
    let mut ed = editor_from("-[h]>ello\n");
    command_line(&mut ed, "write!");
    insta::assert_snapshot!(usage(&ed), @":write[!] [<path>]");
}

#[test]
fn an_unknown_name_shows_no_help() {
    let mut ed = editor_from("-[h]>ello\n");
    command_line(&mut ed, "zzz ");
    assert!(ed.state.command_line_help().is_none());
}

// ── On screen ─────────────────────────────────────────────────────────────────

/// The menu is drawn above the command line while the name is typed, and
/// goes with the line.
#[test]
fn the_menu_is_drawn_while_the_name_is_typed() {
    let mut ed = open_headless(None);
    ed.feed_key(key(':'));
    ed.feed_key(key('w'));
    frame(&mut ed, 40, 10);
    assert!(ed.state.views.minibuf_completion.read().is_some());

    ed.feed_key(key_esc());
    frame(&mut ed, 40, 10);
    assert!(ed.state.views.minibuf_completion.read().is_none());
}

#[test]
fn the_menu_renders_above_the_command_line() {
    let mut ed = open_headless(None);
    ed.view.theme = crate::testing::build_snapshot_theme();
    ed.feed_key(key(':'));
    ed.feed_key(key('w'));
    let snap = render_snapshot::render_to_styled_string(&mut ed, Rect::new(0, 0, 40, 10));
    insta::assert_snapshot!(snap);
}

/// The help box is drawn past the name, in place of the menu.
#[test]
fn the_help_is_drawn_past_the_name() {
    let mut ed = open_headless(None);
    for ch in ":write ".chars() {
        ed.feed_key(key(ch));
    }
    frame(&mut ed, 60, 12);
    assert!(ed.state.views.command_help.read().is_some());
    assert!(ed.state.views.minibuf_completion.read().is_none());
}

/// Tab on the argument opens its completion menu, which takes the help's
/// place while it is open.
#[test]
fn an_argument_completion_menu_hides_the_help() {
    let mut ed = open_headless(None);
    for ch in ":set ".chars() {
        ed.feed_key(key(ch));
    }
    ed.feed_key(key_tab());
    assert!(
        ed.state.input.minibuf_completion().is_some(),
        "Tab opened a menu"
    );
    frame(&mut ed, 60, 12);
    assert!(ed.state.views.minibuf_completion.read().is_some());
    assert!(ed.state.views.command_help.read().is_none());
}

#[test]
fn the_help_renders_above_the_command_line() {
    let mut ed = open_headless(None);
    ed.view.theme = crate::testing::build_snapshot_theme();
    for ch in ":write ".chars() {
        ed.feed_key(key(ch));
    }
    // Tall enough for the whole help: a box is at most a third of the
    // screen's height, as a hover popup is.
    let snap = render_snapshot::render_to_styled_string(&mut ed, Rect::new(0, 0, 40, 24));
    insta::assert_snapshot!(snap);
}
