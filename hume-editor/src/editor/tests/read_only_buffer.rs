//! A read-only buffer, a view or one locked with `:ro`: every text change
//! is refused with the read-only message, and selections still move.

use super::*;
use pretty_assertions::assert_eq;

/// `-[ab]> cd\n` with `ab` yanked, in each kind of read-only buffer: a view
/// and a scratch buffer locked with `:ro`.
fn read_only_editors() -> [(&'static str, Editor); 2] {
    let mut locked = editor_from("-[ab]> cd\n");
    locked.execute_typed("ro", None).unwrap();
    [
        ("view", read_only_editor_from("-[ab]> cd\n")),
        ("locked", locked),
    ]
    .map(|(kind, mut ed)| {
        type_chars(&mut ed, "y");
        assert_eq!(state(&ed), "-[ab]> cd\n", "{kind} setup");
        (kind, ed)
    })
}

#[test]
fn every_normal_mode_edit_is_refused() {
    let cases = [
        ("delete", vec![key('d')]),
        ("change", vec![key('c')]),
        ("replace", vec![key('r'), key('x')]),
        ("paste", vec![key('p')]),
        ("undo", vec![key('u')]),
        ("redo", vec![key('U')]),
        ("insert", vec![key('i')]),
        ("increment", vec![key_ctrl('a')]),
        ("indent", vec![key('>')]),
        ("unindent", vec![key('<')]),
        ("join", vec![key('J')]),
        ("align", vec![key('&')]),
        ("surround", vec![key('m'), key('w'), key('(')]),
        (
            "pipe",
            "|sort".chars().map(key).chain([key_enter()]).collect(),
        ),
    ];
    for (what, keys) in cases {
        for (kind, mut ed) in read_only_editors() {
            for &k in &keys {
                ed.handle_key(k);
            }
            assert_eq!(state(&ed), "-[ab]> cd\n", "{kind}: {what}");
            assert_eq!(ed.state.mode(), Mode::Normal, "{kind}: {what}");
            assert_eq!(status(&ed), read_only_refusal(&ed), "{kind}: {what}");
        }
    }
}

#[test]
fn every_edit_command_is_refused() {
    for name in [
        "delete-char-forward",
        "make-text-uppercase",
        "delete-word-backward",
    ] {
        for (kind, mut ed) in read_only_editors() {
            call(&mut ed, name);
            assert_eq!(state(&ed), "-[ab]> cd\n", "{kind}: {name}");
            assert_eq!(status(&ed), read_only_refusal(&ed), "{kind}: {name}");
        }
    }
}

#[test]
fn a_terminal_paste_is_refused() {
    for (kind, mut ed) in read_only_editors() {
        ed.feed_paste("xy");
        assert_eq!(state(&ed), "-[ab]> cd\n", "{kind}");
        assert_eq!(status(&ed), read_only_refusal(&ed), "{kind}");
    }
}

#[test]
fn paste_text_raises_the_read_only_refusal() {
    for (kind, mut ed) in read_only_editors() {
        let tmp = tempfile::tempdir().unwrap();
        run(
            &mut ed,
            tmp.path(),
            r#"(define-command! "probe" "" (lambda (pane) (paste-text! pane "xy")))"#,
        );
        call(&mut ed, "probe");
        assert_eq!(state(&ed), "-[ab]> cd\n", "{kind}");
        let refusal = read_only_refusal(&ed);
        assert!(
            has_error(&ed, &refusal),
            "{kind}: the refusal reaches the script as an error: {}",
            ed.state.message_log.format_for_display()
        );
    }
}

/// A macro records on a read-only buffer, and replaying it repeats its
/// motions.
#[test]
fn a_macro_of_motions_records_and_replays() {
    for ((kind, mut moved), (_, mut ed)) in read_only_editors().into_iter().zip(read_only_editors())
    {
        type_chars(&mut moved, "l");
        let after_one = state(&moved);
        type_chars(&mut moved, "l");
        let after_two = state(&moved);

        type_chars(&mut ed, "QQlQ");
        assert_eq!(state(&ed), after_one, "{kind}: recording runs the motion");
        type_chars(&mut ed, "qq");
        ed.drain_replay_queue();
        assert_eq!(state(&ed), after_two, "{kind}: replay repeats it");
    }
}

/// Replaying a macro that edits refuses its edit, as typing it would.
#[test]
fn replaying_an_editing_macro_is_refused() {
    for (kind, mut ed) in read_only_editors() {
        type_chars(&mut ed, "QQdQ");
        ed.state.status_msg.clear();
        let before = state(&ed);

        type_chars(&mut ed, "qq");
        ed.drain_replay_queue();

        assert_eq!(state(&ed), before, "{kind}");
        assert_eq!(status(&ed), read_only_refusal(&ed), "{kind}");
    }
}
