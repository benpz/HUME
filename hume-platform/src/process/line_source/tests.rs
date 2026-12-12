use std::path::Path;

use super::*;
use crate::wake::no_op_wake;

#[test]
fn splits_multiple_lines_in_one_chunk() {
    let mut s = LineSplitter::new(b'\n');
    assert_eq!(s.push_chunk(b"a\nb\nc\n"), vec!["a", "b", "c"]);
    assert_eq!(s.finish(), None);
}

#[test]
fn carries_a_partial_line_across_chunk_boundary() {
    let mut s = LineSplitter::new(b'\n');
    assert_eq!(s.push_chunk(b"ab"), Vec::<String>::new());
    assert_eq!(s.push_chunk(b"c\nd\n"), vec!["abc", "d"]);
    assert_eq!(s.finish(), None);
}

#[test]
fn carries_across_a_chunk_boundary_that_lands_exactly_on_a_delimiter() {
    let mut s = LineSplitter::new(b'\n');
    assert_eq!(s.push_chunk(b"abc\n"), vec!["abc"]);
    assert_eq!(s.push_chunk(b"def\n"), vec!["def"]);
}

#[test]
fn delimiter_as_first_byte_of_a_later_chunk_still_closes_the_carry() {
    let mut s = LineSplitter::new(b'\n');
    assert_eq!(s.push_chunk(b"abc"), Vec::<String>::new());
    assert_eq!(s.push_chunk(b"\ndef\n"), vec!["abc", "def"]);
}

#[test]
fn nul_mode_preserves_interior_newlines_and_carriage_returns() {
    let mut s = LineSplitter::new(b'\0');
    assert_eq!(s.push_chunk(b"a\r\n\0b\0"), vec!["a\r\n", "b"]);
}

#[test]
fn newline_mode_strips_trailing_carriage_return() {
    let mut s = LineSplitter::new(b'\n');
    assert_eq!(s.push_chunk(b"a\r\nb\r\n"), vec!["a", "b"]);
}

#[test]
fn finish_emits_trailing_unterminated_line() {
    let mut s = LineSplitter::new(b'\n');
    assert_eq!(s.push_chunk(b"a\nb"), vec!["a"]);
    assert_eq!(s.finish(), Some("b".to_string()));
}

#[test]
fn finish_after_a_cleanly_terminated_stream_is_none() {
    let mut s = LineSplitter::new(b'\n');
    assert_eq!(s.push_chunk(b"a\n"), vec!["a"]);
    assert_eq!(s.finish(), None);
}

#[test]
fn interior_empty_lines_are_emitted() {
    let mut s = LineSplitter::new(b'\n');
    assert_eq!(s.push_chunk(b"a\n\nb\n"), vec!["a", "", "b"]);
}

#[test]
fn a_line_past_the_cap_is_truncated_and_the_next_line_is_whole() {
    let mut s = LineSplitter::new(b'\n');
    let half = vec![b'x'; MAX_LINE_BYTES / 2 + 1];
    assert_eq!(s.push_chunk(&half), Vec::<String>::new());
    assert_eq!(s.push_chunk(&half), Vec::<String>::new());
    let lines = s.push_chunk(b"tail\nnext\n");
    assert_eq!(lines.len(), 2);
    assert_eq!(lines[0].len(), MAX_LINE_BYTES);
    assert!(lines[0].bytes().all(|b| b == b'x'));
    assert_eq!(lines[1], "next");
}

#[test]
fn invalid_utf8_is_lossy_replaced_not_dropped() {
    let mut s = LineSplitter::new(b'\n');
    let lines = s.push_chunk(b"\xffbad\n");
    assert_eq!(lines.len(), 1);
    assert!(lines[0].contains('\u{FFFD}'), "got: {:?}", lines[0]);
}

// ── spawn_line_source ─────────────────────────────────────────────────

#[test]
fn spawn_missing_binary_is_io_error() {
    assert!(
        spawn_line_source(
            "definitely-not-a-real-binary-xyz",
            &[],
            Launch::with_process_path(Path::new(".")),
            b'\n',
            no_op_wake()
        )
        .is_err()
    );
}

#[cfg(unix)]
mod unix;
