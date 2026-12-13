use super::*;
use hume_engine::providers::HighlightTier;
use hume_grid::Rect;
use hume_scripting::host::NativeCall;

mod contract;
mod rendering_and_quit;
mod split_inheritance;
mod split_layout;
mod zoom;

/// An editor whose panes were sized by one frame at 80×25.
fn sized_editor(text: &str) -> Editor {
    let mut ed = editor_from(text);
    ed.resize_terminal(80, 25);
    ed
}

/// `a | b | c` on the 80×25 terminal, 26 columns each once the two seams
/// take theirs, focused on `b`.
fn width_split_of_three_focused_on_the_middle() -> (Editor, [PaneId; 3]) {
    let mut ed = sized_editor("-[h]>ello\n");
    let a = ed.view.focused_pane();
    ed.execute_typed("vsplit", None).unwrap();
    let b = ed.view.focused_pane();
    ed.execute_typed("vsplit", None).unwrap();
    let c = ed.view.focused_pane();
    ed.state.focus.set_for_test(&mut ed.view, b);
    pretty_assertions::assert_eq!(widths(&ed, &[a, b, c]), vec![26, 26, 26], "setup");
    (ed, [a, b, c])
}

fn ctrl_p(ed: &mut Editor, ch: char) {
    ed.handle_key(key_ctrl('p'));
    ed.handle_key(key(ch));
}
