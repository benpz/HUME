//! `run-command-as-key!`: a script runs an editor command at its pane as
//! a key press bound to the command would, once the script has returned.
//! Each test compares the outcome with pressing the command's own key.

use super::*;
use hume_core::{BindMode, ConfigOrigin};
use pretty_assertions::assert_eq;

/// An editor on `initial` where `M q` runs a script command that runs
/// `name` as its key would, on the pane the script command got.
fn editor_running_as_key(initial: &str, name: &str) -> Editor {
    let tmp = tempfile::tempdir().unwrap();
    let mut ed = editor_from(initial);
    run(
        &mut ed,
        tmp.path(),
        &format!(
            r#"(define-command! "test/run-as-key" "" (lambda (pane) (run-command-as-key! pane "{name}")))
               (bind-key! 'normal "M q" "test/run-as-key")"#
        ),
    );
    ed
}

/// Press `M q`, settling after each key as the run loop does.
fn run_as_key(ed: &mut Editor) {
    ed.feed_events([key('M'), key('q')]);
}

#[test]
fn a_character_command_reads_its_character_from_the_next_key() {
    let mut ed = editor_running_as_key("-[a]>bcxd\n", "find-forward");
    run_as_key(&mut ed);
    ed.feed_event(key('x'));

    let mut pressed = editor_from("-[a]>bcxd\n");
    pressed.feed_events([key('f'), key('x')]);
    assert_eq!(state(&ed), state(&pressed));
    assert_ne!(state(&ed), "-[a]>bcxd\n");
}

#[test]
fn a_pattern_command_opens_its_prompt() {
    let mut ed = editor_running_as_key("-[a]>bc\n", "search-forward");
    run_as_key(&mut ed);

    let mut pressed = editor_from("-[a]>bc\n");
    pressed.feed_event(key('/'));
    assert_eq!(ed.state.mode(), pressed.state.mode());
    assert!(ed.state.input.minibuf().is_some(), "the / prompt is open");
}

#[test]
fn a_key_only_command_runs() {
    let mut ed = editor_running_as_key("-[a]>bc\n", "pipe");
    run_as_key(&mut ed);

    let mut pressed = editor_from("-[a]>bc\n");
    pressed.feed_event(key('|'));
    assert_eq!(ed.state.mode(), pressed.state.mode());
    assert!(ed.state.input.minibuf().is_some(), "the | prompt is open");
}

#[test]
fn repeat_last_action_repeats_the_last_change() {
    let mut ed = editor_running_as_key("-[a]>bc\n", "repeat-last-action");
    ed.feed_event(key('d'));
    run_as_key(&mut ed);

    let mut pressed = editor_from("-[a]>bc\n");
    pressed.feed_events([key('d'), key('.')]);
    assert_eq!(state(&ed), state(&pressed));
    assert_eq!(state(&ed), "-[c]>\n");
}

#[test]
fn dot_repeats_a_command_run_as_its_key() {
    let mut ed = editor_running_as_key("-[a]>bc\n", "delete");
    run_as_key(&mut ed);
    ed.feed_event(key('.'));

    let mut pressed = editor_from("-[a]>bc\n");
    pressed.feed_events([key('d'), key('.')]);
    assert_eq!(state(&ed), state(&pressed));
    assert_eq!(state(&ed), "-[c]>\n");
}

#[test]
fn extend_mode_extends_a_motion() {
    let mut ed = editor_running_as_key("-[a]>bc\n", "move-right");
    ed.feed_event(key('e'));
    run_as_key(&mut ed);

    let mut pressed = editor_from("-[a]>bc\n");
    pressed.feed_events([key('e'), key('l')]);
    assert_eq!(state(&ed), state(&pressed));
    assert_eq!(state(&ed), "-[ab]>c\n");
}

#[test]
fn a_command_bound_only_as_an_extend_override_runs_without_extending() {
    let mut ed = editor_running_as_key("a-[b]>c\n", "move-left");
    let keymap = &mut ed.state.config.keymap;
    for key in [key('h'), key_left()] {
        keymap.unbind(BindMode::Normal, &[key], ConfigOrigin::User);
    }
    keymap.bind(
        BindMode::Extend,
        &[key('M'), key('M')],
        "move-left".into(),
        false,
        ConfigOrigin::User,
    );
    ed.feed_event(key('e'));
    run_as_key(&mut ed);
    assert_eq!(state(&ed), "-[a]>bc\n");
}

#[test]
fn a_command_bound_also_as_an_extend_override_extends() {
    let mut ed = editor_running_as_key("-[a]>bc\n", "move-right");
    ed.state.config.keymap.bind(
        BindMode::Extend,
        &[key('M'), key('M')],
        "move-right".into(),
        false,
        ConfigOrigin::User,
    );
    ed.feed_event(key('e'));
    run_as_key(&mut ed);
    assert_eq!(state(&ed), "-[ab]>c\n");
}

#[test]
fn a_count_typed_before_the_script_command_does_not_reach_the_run() {
    let mut ed = editor_running_as_key("-[a]>bcdef\n", "move-right");
    ed.feed_event(key('3'));
    run_as_key(&mut ed);
    assert_eq!(state(&ed), "a-[b]>cdef\n");
}

#[test]
fn a_pane_that_lost_focus_runs_nothing_and_says_why() {
    let tmp = tempfile::tempdir().unwrap();
    let mut ed = editor_from("-[a]>bc\n");
    run(
        &mut ed,
        tmp.path(),
        r#"(define-command! "test/run-then-split" "" (lambda (pane)
             (run-command-as-key! pane "delete")
             (call! "pane-vsplit" pane)))"#,
    );
    ed.execute_keymap_command("test/run-then-split", Count::UNTYPED, false);
    ed.settle();
    assert_eq!(state(&ed), "-[a]>bc\n");
    assert!(has_error(&ed, "focused pane"), "{:?}", error_log(&ed));
}

#[test]
fn a_closed_pane_runs_nothing_and_says_why() {
    let tmp = tempfile::tempdir().unwrap();
    let mut ed = editor_from("-[a]>bc\n");
    ed.feed_events([key_ctrl('p'), key('v')]);
    run(
        &mut ed,
        tmp.path(),
        r#"(define-command! "test/run-then-close" "" (lambda (pane)
             (run-command-as-key! pane "delete")
             (call! "pane-close" pane)))"#,
    );
    ed.execute_keymap_command("test/run-then-close", Count::UNTYPED, false);
    ed.settle();
    assert_eq!(state(&ed), "-[a]>bc\n");
    assert!(
        has_error(&ed, "pane has been closed"),
        "{:?}",
        error_log(&ed)
    );
}

#[test]
fn an_unknown_name_raises_at_the_call() {
    let mut ed = editor_running_as_key("-[a]>bc\n", "no-such-command");
    run_as_key(&mut ed);
    assert!(
        has_error(&ed, "unknown command: no-such-command"),
        "{:?}",
        error_log(&ed)
    );
}
