// End-to-end script coverage for `write-register!` / `read-register`.
//
// Distinct from `registers.rs`, which covers the `"<reg>` keymap prefix:
// this file covers the two builtins that read/write the same store
// directly, independent of any yank/delete/paste keypress.

use super::*;
use hume_ops::register::{BLACK_HOLE_REGISTER, KILL_RING_REGISTER};
use hume_platform::dirs::Dirs;

/// `(write-register! "3" (list "hi"))` stores exactly the given list: the
/// same in-memory slot `"3y`/`"3p` read and write.
///
/// The check reads `ed.state.registers` directly. Going through
/// `read-register` would pass even if the builtin wrote somewhere else that
/// `read-register` also reads from.
#[test]
fn write_register_stores_text_for_a_named_register() {
    let tmp = tempfile::tempdir().unwrap();
    let mut ed = editor_from("-[a]>\n");

    eval_with_real_host(
        &mut ed,
        &mut bare_host(&Dirs::none()),
        r#"(write-register! "3" (list "hi"))"#,
        tmp.path(),
    );

    assert_eq!(reg(&ed, '3'), &["hi"]);
}

/// `write-register!` and `read-register` take the macro register `q`.
#[test]
fn scripts_read_and_write_the_macro_register() {
    let tmp = tempfile::tempdir().unwrap();
    let mut ed = editor_from("-[a]>\n");

    let fired = run_probe(
        &mut ed,
        bare_host(&Dirs::none()),
        tmp.path(),
        r#"(begin (write-register! "q" (list "hi"))
                  (and (register-name? "q") (equal? (read-register "q") (list "hi"))))"#,
    );

    assert!(fired);
    assert_eq!(reg(&ed, 'q'), &["hi"]);
}

/// Multiple entries (one per selection) round-trip in order.
#[test]
fn write_register_multi_value_preserves_order() {
    let tmp = tempfile::tempdir().unwrap();
    let mut ed = editor_from("-[a]>\n");

    eval_with_real_host(
        &mut ed,
        &mut bare_host(&Dirs::none()),
        r#"(write-register! "3" (list "a" "b"))"#,
        tmp.path(),
    );

    assert_eq!(reg(&ed, '3'), &["a", "b"]);
}

/// `read-register` on a register written from the Rust side (not through
/// `write-register!`) returns the same list. Proves the builtin reads the
/// real `RegisterSet`, not a private shadow copy.
#[test]
fn read_register_returns_text_written_from_rust() {
    let tmp = tempfile::tempdir().unwrap();
    let mut ed = editor_from("-[a]>\n");
    ed.state.registers.write_text('3', ps(&["hi"]));

    let fired = run_probe(
        &mut ed,
        bare_host(&Dirs::none()),
        tmp.path(),
        r#"(equal? (read-register "3") (list "hi"))"#,
    );
    assert!(
        fired,
        "read-register must return the register's real contents"
    );
}

/// `(write-register! "k" …)` pushes onto the kill ring as `"ky` does.
#[test]
fn write_register_k_pushes_the_ring() {
    let tmp = tempfile::tempdir().unwrap();
    let mut ed = editor_from("-[a]>\n");

    eval_with_real_host(
        &mut ed,
        &mut bare_host(&Dirs::none()),
        r#"(write-register! "k" (list "x"))"#,
        tmp.path(),
    );

    assert_eq!(ed.state.kill_ring.head(), Some(&ps(&["x"])));
}

/// `(write-register! "k" (list ""))` has no text to push, so the ring keeps
/// its head.
#[test]
fn write_register_k_with_empty_text_leaves_the_ring() {
    let tmp = tempfile::tempdir().unwrap();
    let mut ed = editor_from("-[a]>\n");
    seed_ring(&mut ed, &["x"]);

    eval_with_real_host(
        &mut ed,
        &mut bare_host(&Dirs::none()),
        r#"(write-register! "k" (list ""))"#,
        tmp.path(),
    );

    assert_eq!(ed.state.kill_ring.len(), 1);
    assert_eq!(ed.state.kill_ring.head(), Some(&ps(&["x"])));
}

/// `read-register` on `'k'` reads the ring head, round-tripping with the
/// write above.
#[test]
fn read_register_k_reads_ring_head() {
    let tmp = tempfile::tempdir().unwrap();
    let mut ed = editor_from("-[a]>\n");

    let fired = run_probe(
        &mut ed,
        bare_host(&Dirs::none()),
        tmp.path(),
        r#"(write-register! "k" (list "x"))
           (equal? (read-register "k") (list "x"))"#,
    );
    assert!(fired, "read-register \"k\" must read the kill-ring head");
}

/// The black hole discards writes and reads as empty, matching `"bd`/`"bp`.
#[test]
fn write_register_b_discards() {
    let tmp = tempfile::tempdir().unwrap();
    let mut ed = editor_from("-[a]>\n");

    eval_with_real_host(
        &mut ed,
        &mut bare_host(&Dirs::none()),
        r#"(write-register! "b" (list "x"))"#,
        tmp.path(),
    );

    assert!(
        ed.state.registers.read(BLACK_HOLE_REGISTER).is_none(),
        "black-hole writes must be discarded"
    );
}

#[test]
fn read_register_b_returns_false() {
    let tmp = tempfile::tempdir().unwrap();
    let mut ed = editor_from("-[a]>\n");

    let fired = run_probe(
        &mut ed,
        bare_host(&Dirs::none()),
        tmp.path(),
        r#"(eq? (read-register "b") #f)"#,
    );
    assert!(fired, "read-register \"b\" must be #f");
}

/// An unwritten register reads as `#f`, same as the black hole.
#[test]
fn read_register_unwritten_returns_false() {
    let tmp = tempfile::tempdir().unwrap();
    let mut ed = editor_from("-[a]>\n");

    let fired = run_probe(
        &mut ed,
        bare_host(&Dirs::none()),
        tmp.path(),
        r#"(eq? (read-register "9") #f)"#,
    );
    assert!(fired, "an unwritten register must read as #f");
}

/// A recorded macro reads as a list of its text, and writing that list back
/// replays the same keys.
#[test]
fn a_recorded_macro_reads_as_its_text_and_writes_back() {
    let tmp = tempfile::tempdir().unwrap();
    let mut ed = editor_from("-[a]>bc\n");
    for k in [key('Q'), key('Q'), key('i'), key('x'), key_esc(), key('Q')] {
        ed.feed_key(k);
    }

    let fired = run_probe(
        &mut ed,
        bare_host(&Dirs::none()),
        tmp.path(),
        r#"(begin (write-register! "q" (read-register "q"))
                  (equal? (read-register "q") (list "ix<esc>")))"#,
    );
    assert!(fired);

    ed.feed_key(key('q'));
    ed.feed_key(key('q'));
    assert_eq!(ed.doc().text().to_string(), "xxabc\n");
}

/// Writing values with no text empties a register: it reads as one never
/// written.
#[test]
fn write_register_with_no_text_empties_the_register() {
    let tmp = tempfile::tempdir().unwrap();
    for values in ["(list)", r#"(list "")"#, r#"(list "" "")"#] {
        let mut ed = editor_from("-[a]>\n");

        let fired = run_probe(
            &mut ed,
            bare_host(&Dirs::none()),
            tmp.path(),
            &format!(
                r#"(write-register! "3" (list "hi"))
                   (write-register! "3" {values})
                   (eq? (read-register "3") #f)"#
            ),
        );

        assert!(fired, "{values}: read-register must answer #f");
        assert!(ed.state.registers.read('3').is_none(), "{values}");
    }
}

/// Writing no text to the clipboard register leaves the system clipboard
/// holding no text, and no copy of the earlier text in memory.
#[test]
fn write_register_with_no_text_empties_the_clipboard() {
    use crate::editor::clipboard::{ClipboardRead, SystemClipboard};
    use hume_ops::register::CLIPBOARD_REGISTER;

    let tmp = tempfile::tempdir().unwrap();
    let mut ed = editor_from("-[a]>\n");
    ed.state.clipboard = SystemClipboard::new_mock();

    let fired = run_probe(
        &mut ed,
        bare_host(&Dirs::none()),
        tmp.path(),
        r#"(write-register! "c" (list "hi"))
           (write-register! "c" (list ""))
           (eq? (read-register "c") #f)"#,
    );

    assert!(fired, "read-register must answer #f");
    assert!(ed.state.registers.read(CLIPBOARD_REGISTER).is_none());
    assert!(
        matches!(ed.state.clipboard.read(), ClipboardRead::Text(text) if text.is_empty()),
        "the system clipboard must hold no text"
    );
}

/// The clipboard register round-trips through the in-process virtual
/// clipboard: real OS clipboard access is neither available nor desired in
/// a unit test.
#[test]
fn clipboard_register_round_trips_through_the_mock_clipboard() {
    let tmp = tempfile::tempdir().unwrap();
    let mut ed = editor_from("-[a]>\n");
    ed.state.clipboard = crate::editor::clipboard::SystemClipboard::new_mock();

    let fired = run_probe(
        &mut ed,
        bare_host(&Dirs::none()),
        tmp.path(),
        r#"(write-register! "c" (list "hi"))
           (equal? (read-register "c") (list "hi"))"#,
    );
    assert!(
        fired,
        "the clipboard register must round-trip through write-register!/read-register"
    );
}

/// `write-register!`/`read-register` are `open`-gated: usable directly at
/// `init.scm` top level, unlike `set-register-prefix!` (`cmd`-gated, needs a
/// command body). `eval_with_real_host` runs `source` as `init.scm`; a
/// `cmd`-gated builtin here would raise "not available during init
/// evaluation" and fail the `.expect("eval_init")` inside it.
#[test]
fn callable_directly_from_init_scm() {
    let tmp = tempfile::tempdir().unwrap();
    let mut ed = editor_from("-[a]>\n");

    eval_with_real_host(
        &mut ed,
        &mut bare_host(&Dirs::none()),
        r#"(write-register! "3" (list "init-value"))"#,
        tmp.path(),
    );

    assert_eq!(reg(&ed, '3'), &["init-value"]);
}

/// Sanity check that `KILL_RING_REGISTER`/`BLACK_HOLE_REGISTER` are the
/// constants this file's `"k"`/`"b"` literals mean. Guards against the
/// string literals above silently drifting from the real register names if
/// they're ever renumbered.
#[test]
fn register_name_literals_match_the_constants() {
    assert_eq!(KILL_RING_REGISTER, 'k');
    assert_eq!(BLACK_HOLE_REGISTER, 'b');
}
