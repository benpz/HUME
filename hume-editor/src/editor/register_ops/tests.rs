use super::read_register_text;
use crate::editor::clipboard::SystemClipboard;
use hume_ops::register::{CLIPBOARD_REGISTER, Piece, Pieces, RegisterSet, Shape};

/// Registers after HUME wrote `values` to the clipboard.
fn seeded_registers(values: &[&str]) -> RegisterSet {
    let mut regs = RegisterSet::new();
    regs.write_clipboard(Pieces::of(values.iter().copied()));
    regs
}

fn mock_clipboard(content: &str) -> SystemClipboard {
    let mut cb = SystemClipboard::new_unavailable();
    cb.set_mock_content(content);
    cb
}

#[test]
fn clipboard_in_sync_prefers_structured() {
    let mut regs = seeded_registers(&["a", "b", "c"]);
    let mut cb = mock_clipboard("a\nb\nc");

    let (values, _warn) = read_register_text(&mut regs, &mut cb, CLIPBOARD_REGISTER);
    let values = values.unwrap();
    assert_eq!(values.len(), 3);
    assert_eq!(values[0], "a");
    assert_eq!(values[1], "b");
    assert_eq!(values[2], "c");
}

#[test]
fn clipboard_externally_modified_uses_clipboard() {
    let mut regs = seeded_registers(&["a", "b", "c"]);
    let mut cb = mock_clipboard("xyz");

    let (values, _warn) = read_register_text(&mut regs, &mut cb, CLIPBOARD_REGISTER);
    let values = values.unwrap();
    assert_eq!(values.len(), 1);
    assert_eq!(values[0], "xyz");
}

#[test]
fn clipboard_externally_modified_with_crlf_normalizes() {
    // Text copied from outside HUME can carry any line-ending convention;
    // the value handed back must be LF like every other register.
    let mut regs = seeded_registers(&["a", "b", "c"]);
    let mut cb = mock_clipboard("x\r\ny");

    let (values, _warn) = read_register_text(&mut regs, &mut cb, CLIPBOARD_REGISTER);
    let values = values.unwrap();
    assert_eq!(values.len(), 1);
    assert_eq!(values[0], "x\ny");
}

#[test]
fn clipboard_no_blob_fresh_session_uses_clipboard() {
    let mut regs = RegisterSet::new();
    let mut cb = mock_clipboard("xyz");

    let (values, _warn) = read_register_text(&mut regs, &mut cb, CLIPBOARD_REGISTER);
    let values = values.unwrap();
    assert_eq!(values.len(), 1);
    assert_eq!(values[0], "xyz");
}

// ── write_register blob computation ──────────────────────────────────────

fn write_cb<'a>(
    regs: &'a mut RegisterSet,
    cb: &mut SystemClipboard,
    values: Vec<String>,
) -> &'a RegisterSet {
    super::write_register(regs, cb, CLIPBOARD_REGISTER, Pieces::new(values));
    regs
}

#[test]
fn write_register_linewise_concats_without_extra_newline() {
    // Two linewise values (each ends with '\n'): blob must be their concat,
    // NOT join("\n") which inserts a spurious blank line between them.
    // Expected value is hand-computed, independent of the impl's concat/join.
    let mut regs = RegisterSet::new();
    let mut cb = SystemClipboard::new_unavailable();
    write_cb(&mut regs, &mut cb, vec!["foo\n".into(), "bar\n".into()]);
    assert_eq!(regs.clipboard_blob(), Some("foo\nbar\n"));
}

#[test]
fn write_register_charwise_joins_with_newline() {
    // Charwise values (no trailing '\n'): blob is join("\n").
    let mut regs = RegisterSet::new();
    let mut cb = SystemClipboard::new_unavailable();
    write_cb(&mut regs, &mut cb, vec!["a".into(), "b".into(), "c".into()]);
    assert_eq!(regs.clipboard_blob(), Some("a\nb\nc"));
}

#[test]
fn write_register_read_round_trip_preserves_structure() {
    // End-to-end: write 3 charwise values, then read back, which must return
    // the 3-element Vec, not a flat 1-element blob.
    // Uses the real write_register→blob-stash→read_register_text→blob-compare
    // path; no hand-seeding of clipboard_blob.
    // new_mock(): write() must succeed (Ok) so no warning is emitted and
    // read() returns the stored blob; new_unavailable() would make write()
    // return Err and read() fall through to the register fallback instead.
    let mut regs = RegisterSet::new();
    let mut cb = SystemClipboard::new_mock();
    write_cb(&mut regs, &mut cb, vec!["a".into(), "b".into(), "c".into()]);

    let (values, warn) = read_register_text(&mut regs, &mut cb, CLIPBOARD_REGISTER);
    assert!(warn.is_none());
    let values = values.unwrap();
    assert_eq!(
        values.len(),
        3,
        "round-trip must return 3 structured values"
    );
    assert_eq!(&values[..], &["a", "b", "c"]);
}

#[test]
fn write_register_mixed_linewise_then_charwise_no_double_newline() {
    // Linewise first, charwise second: the separator must NOT be added
    // because the linewise value already ends in '\n'. Expected blob is
    // hand-computed: "foo\n" + "bar" = "foo\nbar" (not "foo\n\nbar").
    let mut regs = RegisterSet::new();
    let mut cb = SystemClipboard::new_unavailable();
    write_cb(&mut regs, &mut cb, vec!["foo\n".into(), "bar".into()]);
    assert_eq!(regs.clipboard_blob(), Some("foo\nbar"));
}

#[test]
fn write_register_charwise_piece_ending_in_newline_gets_no_extra_separator() {
    let mut regs = RegisterSet::new();
    let mut cb = SystemClipboard::new_unavailable();
    let values = Pieces::of([
        Piece::new("bc\n", Shape::Charwise),
        Piece::new("ef\n", Shape::Charwise),
    ]);
    super::write_register(&mut regs, &mut cb, CLIPBOARD_REGISTER, Some(values));
    assert_eq!(regs.clipboard_blob(), Some("bc\nef\n"));
}

#[test]
fn write_register_mixed_charwise_then_linewise_inserts_one_newline() {
    // Charwise first, linewise second: separator IS added because the
    // charwise value does not end in '\n'. Expected blob is hand-computed:
    // "bar" + '\n' + "foo\n" = "bar\nfoo\n" (not "bar\nfoo\n" via join either,
    // but the distinction matters for the linewise→charwise order above).
    let mut regs = RegisterSet::new();
    let mut cb = SystemClipboard::new_unavailable();
    write_cb(&mut regs, &mut cb, vec!["bar".into(), "foo\n".into()]);
    assert_eq!(regs.clipboard_blob(), Some("bar\nfoo\n"));
}

// ── OSC 52 backend ───────────────────────────────────────────────────────

#[test]
fn osc52_write_queues_blob_without_warning() {
    let mut regs = RegisterSet::new();
    let mut cb = SystemClipboard::osc52();
    let warn = super::write_register(
        &mut regs,
        &mut cb,
        CLIPBOARD_REGISTER,
        Some(Pieces::of(["a", "b"])),
    );
    assert!(warn.is_none());
    assert_eq!(cb.take_pending_osc52().as_deref(), Some("a\nb"));
    assert_eq!(cb.take_pending_osc52(), None);
}

#[test]
fn osc52_read_returns_in_memory_pieces_without_warning() {
    let mut regs = RegisterSet::new();
    let mut cb = SystemClipboard::osc52();
    write_cb(&mut regs, &mut cb, vec!["a".into(), "b".into()]);

    let (values, warn) = read_register_text(&mut regs, &mut cb, CLIPBOARD_REGISTER);
    assert!(warn.is_none());
    assert_eq!(&values.unwrap()[..], &["a", "b"]);
}

#[test]
fn osc52_read_with_empty_mirror_is_none_without_warning() {
    let mut regs = RegisterSet::new();
    let mut cb = SystemClipboard::osc52();

    let (values, warn) = read_register_text(&mut regs, &mut cb, CLIPBOARD_REGISTER);
    assert!(values.is_none());
    assert!(warn.is_none());
}

#[test]
fn unavailable_write_warns_and_queues_osc52() {
    let mut regs = RegisterSet::new();
    let mut cb = SystemClipboard::new_unavailable();
    let warn = super::write_register(
        &mut regs,
        &mut cb,
        CLIPBOARD_REGISTER,
        Some(Pieces::of(["x"])),
    );
    assert!(warn.is_some());
    assert_eq!(cb.take_pending_osc52().as_deref(), Some("x"));
}

#[test]
fn unavailable_emptying_write_warns_without_a_kept_copy() {
    let mut regs = RegisterSet::new();
    let mut cb = SystemClipboard::new_unavailable();
    let warn = super::write_register(&mut regs, &mut cb, CLIPBOARD_REGISTER, None);
    insta::assert_snapshot!(warn.unwrap_or_default(), @"system clipboard unavailable (The selected clipboard is not supported with the current system configuration.), emptied through the terminal (OSC 52)");
    assert_eq!(cb.take_pending_osc52().as_deref(), Some(""));
}

#[test]
fn text_a_failed_write_leaves_on_the_clipboard_is_not_taken_in() {
    let mut regs = RegisterSet::new();
    let mut cb = SystemClipboard::new_unavailable();
    cb.set_read_only_content("X");
    super::write_register(
        &mut regs,
        &mut cb,
        CLIPBOARD_REGISTER,
        Some(Pieces::of(["a"])),
    );
    assert_eq!(super::take_in_clipboard(&mut regs, &mut cb), Ok(None));
}

#[test]
fn a_register_read_of_the_written_text_makes_the_leftover_text_new_again() {
    let mut regs = RegisterSet::new();
    let mut cb = SystemClipboard::new_unavailable();
    cb.set_read_only_content("X");
    super::write_register(
        &mut regs,
        &mut cb,
        CLIPBOARD_REGISTER,
        Some(Pieces::of(["a"])),
    );

    // The terminal sets the text the native write could not.
    cb.set_read_only_content("a");
    let (values, _warn) = read_register_text(&mut regs, &mut cb, CLIPBOARD_REGISTER);
    assert_eq!(&values.unwrap()[..], &["a"]);

    cb.set_read_only_content("X");
    assert_eq!(
        super::take_in_clipboard(&mut regs, &mut cb),
        Ok(Some(Pieces::of(["X"])))
    );
}
