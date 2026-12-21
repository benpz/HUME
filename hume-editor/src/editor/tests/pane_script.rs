// `focus-pane!` and `buffer-panes`'s `#:active-tab` through a
// real editor's panes and tabs.

use super::*;
use hume_engine::pipeline::Direction;

/// Runs `body` from a `:go` command whose `pane` is the focused pane.
fn go(ed: &mut Editor, body: &str) {
    let tmp = tempfile::tempdir().unwrap();
    run(
        ed,
        tmp.path(),
        &format!(r#"(define-typed-command! "go" "" (lambda (pane) {body}))"#),
    );
    type_cmd(ed, ":go");
    ed.settle();
}

#[test]
fn focus_pane_focuses_the_pane_it_is_given() {
    let mut ed = editor_from("-[a]>bc\n");
    let bid = ed.focused_buffer_id();
    let first = ed.view.focused_pane();
    let second = ed.split_onto(bid, Direction::Horizontal);
    ed.state.focus.set_for_test(&mut ed.view, first);

    go(&mut ed, "(focus-pane! (cadr (buffer-panes pane)))");

    assert_eq!(ed.view.focused_pane(), second);
}

#[test]
fn focus_pane_switches_to_the_tab_holding_the_pane() {
    let mut ed = editor_from("-[a]>bc\n");
    let home_tab = ed.state.tabs.current();
    ed.execute_typed("tabnew", None).unwrap();
    let other_tab = ed.state.tabs.current();
    let other_pane = ed.view.focused_pane();
    ed.execute_typed("tabprev", None).unwrap();
    assert_eq!(
        ed.state.tabs.current(),
        home_tab,
        "setup: back on the first tab"
    );

    go(&mut ed, "(focus-pane! (cadr (buffer-panes pane)))");

    assert_eq!(ed.state.tabs.current(), other_tab);
    assert_eq!(ed.view.focused_pane(), other_pane);
}

#[test]
fn buffer_panes_with_active_tab_leaves_out_other_tabs() {
    let mut ed = editor_from("-[a]>bc\n");
    let bid = ed.focused_buffer_id();
    ed.execute_typed("tabnew", None).unwrap();
    ed.execute_typed("tabprev", None).unwrap();
    let home = ed.view.focused_pane();
    ed.split_onto(bid, Direction::Horizontal);
    ed.state.focus.set_for_test(&mut ed.view, home);
    let tmp = tempfile::tempdir().unwrap();

    let counts = log_probe(
        &mut ed,
        tmp.path(),
        r#"(string-append (number->string (length (buffer-panes pane)))
                          " "
                          (number->string (length (buffer-panes pane #:active-tab #t))))"#,
    );

    assert_eq!(counts, "3 2", "three panes in all, two in the active tab");
}
