//! `:reflow`.

use super::*;
use pretty_assertions::assert_eq;

#[test]
fn reflow_wraps_at_the_width_it_is_given() {
    let mut ed = editor_from("-[aaa bbb ccc ddd]>\n");
    ed.execute_typed("reflow 7", None).unwrap();
    assert_eq!(state(&ed), "-[aaa bbb\nccc ddd\n]>");
}

#[test]
fn bare_reflow_wraps_at_the_buffers_reflow_width() {
    let mut ed = editor_from("-[aaa bbb ccc ddd]>\n");
    type_cmd(&mut ed, ":set buffer reflow-width=11");
    ed.execute_typed("reflow", None).unwrap();
    assert_eq!(state(&ed), "-[aaa bbb ccc\nddd\n]>");
}

#[test]
fn reflow_rejects_a_width_that_is_not_a_positive_integer() {
    for arg in ["abc", "0", "7 8"] {
        let mut ed = editor_from("-[aaa bbb ccc ddd]>\n");
        let before = state(&ed);
        let err = ed
            .execute_typed(&format!("reflow {arg}"), None)
            .expect_err("the width is not a positive integer");
        assert_eq!(err.message(), format!("invalid width: {arg}"));
        assert_eq!(
            state(&ed),
            before,
            "an argument error must not touch the buffer"
        );
    }
}

#[test]
fn reflow_on_read_only_buffer_is_blocked() {
    let mut ed = editor_from("-[aaa bbb ccc ddd]>\n");
    type_cmd(&mut ed, ":set buffer read-only=true");
    let before = state(&ed);
    let err = ed
        .execute_typed("reflow 7", None)
        .expect_err("a read-only buffer must refuse :reflow");
    assert_eq!(err.message(), read_only_refusal(&ed));
    assert_eq!(state(&ed), before);
}

#[test]
fn reflow_undo_restores_text_and_selections_in_one_step() {
    let mut ed = editor_from("-[aa\nbb]>\n");
    let before = state(&ed);
    submit(&mut ed, "reflow 20");
    assert_eq!(state(&ed), "-[aa bb\n]>");

    ed.handle_key(key('u'));
    assert_eq!(state(&ed), before, "undo must restore text and selections");
    assert!(!ed.doc().can_undo(), ":reflow must record one undo step");
}

#[test]
fn reflow_on_text_that_already_fits_reports_info_and_leaves_buffer_clean() {
    let mut ed = editor_from("-[aa bb\ncc]>\n");
    ed.execute_typed("reflow 5", None)
        .expect("text that already fits is refused, not an error");
    assert_eq!(ed.state.status_msg.text(), Some("already reflowed"));
    assert!(!focused_unsaved(&ed));
    assert!(!ed.doc().can_undo());
}
