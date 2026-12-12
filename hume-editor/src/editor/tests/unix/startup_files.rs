//! Files named on the command line, and the cursor positions they start at.

use super::file_io::three_line_file;
use super::*;
use crate::cli::PathPosition;
use hume_rope::column::GraphemeCol;
use pretty_assertions::assert_eq;

/// A 1-based `line:col` CLI position.
fn startup_pos(line: usize, col: usize) -> PathPosition {
    PathPosition {
        line: hume_rope::line::ContentLine::from_number(line).unwrap(),
        grapheme_col: GraphemeCol::from_number(col).unwrap(),
    }
}

#[test]
fn settle_places_a_queued_startup_position() {
    // Column 6 (1-based, i.e. grapheme index 5) lands on the 't' of "two".
    let (_f, canonical) = three_line_file();

    let mut ed = open_headless(Some(canonical));
    let bid = ed.focused_buffer_id();

    ed.resize_terminal(80, 24);
    ed.queue_startup_position(bid, startup_pos(2, 6));
    ed.settle();

    assert_eq!(ed.current_view().primary().head().offset(), co(14));
}

/// The other startup-position tests use files that fit on screen, where
/// centring leaves the viewport at the first line. This one needs a file
/// taller than the viewport for the viewport to move.
#[test]
fn settle_centers_the_focused_buffer_on_its_startup_position() {
    let (path, _f) = tall_file();
    let canonical = std::fs::canonicalize(path).unwrap();

    let mut ed = open_headless(Some(canonical));
    let bid = ed.focused_buffer_id();

    ed.resize_terminal(80, 24); // 24 rows -> 23 usable after the statusline
    ed.queue_startup_position(bid, startup_pos(150, 1));
    ed.settle();

    // The centre row is height/2 = 23/2 = 11 and the cursor sits on 0-based
    // buffer line 149 with a 1:1 line-to-row mapping, so the top line is
    // 149 - 11 = 138.
    assert_eq!(
        ed.pane_viewport(ed.view.focused_pane()).top().line,
        hume_rope::line::ContentLine::new(138)
    );
}

/// A drawer opened after the last `resize_terminal` (an `on-buffer-open`
/// hook's, say) takes its rows from the pane, and centring must count them.
#[test]
fn settle_centers_a_startup_position_against_a_drawer_opened_since_the_last_resize() {
    let (path, _f) = tall_file();
    let canonical = std::fs::canonicalize(path).unwrap();

    let mut ed = open_headless(Some(canonical));
    let bid = ed.focused_buffer_id();

    ed.resize_terminal(80, 24);
    ed.execute_typed("ls", None).unwrap();
    ed.queue_startup_position(bid, startup_pos(150, 1));
    ed.settle();

    // `:ls` with one buffer is one row plus the drawer's one top frame row,
    // well under its 35% cap (8 of 24 rows). The pane keeps 24 - 1
    // (statusline) - 2 (drawer) = 21 rows, so the centre row is 21/2 = 10 and
    // the top line is 149 - 10 = 139.
    assert_eq!(
        ed.pane_viewport(ed.view.focused_pane()).top().line,
        hume_rope::line::ContentLine::new(139)
    );
}

#[test]
fn settle_parks_a_startup_position_on_a_non_focused_buffer_without_switching_focus() {
    let f1 = tempfile::NamedTempFile::new().unwrap();
    let f2 = tempfile::NamedTempFile::new().unwrap();
    std::fs::write(f1.path(), "hello\n").unwrap();
    // "alpha\n" (6 chars) then "beta\n" (5 chars): line 2 (0-based) starts
    // at char 11; column 2 (grapheme index 1) lands one grapheme in.
    std::fs::write(f2.path(), "alpha\nbeta\ngamma\n").unwrap();
    let canonical1 = std::fs::canonicalize(f1.path()).unwrap();
    let canonical2 = std::fs::canonicalize(f2.path()).unwrap();

    let mut ed = open_headless(Some(canonical1));
    let focused_bid = ed.focused_buffer_id();
    let extra_bid = ed
        .open_extra_file(&hume_platform::path::AbsolutePath::rooted(&canonical2))
        .unwrap();

    ed.resize_terminal(80, 24);
    ed.queue_startup_position(extra_bid, startup_pos(3, 2));
    ed.settle();

    let pid = ed.view.focused_pane();
    let text = ed.state.buffers.get(extra_bid).text();
    assert_eq!(
        test_fixtures::testing::serialize_state(
            text,
            ed.state.panes.entries.seeded(pid, extra_bid).selections()
        ),
        test_fixtures::testing::serialize_state(
            text,
            &test_fixtures::testing::single(text, test_fixtures::testing::cursor(text, 12))
        ),
        "non-focused buffer's parked pane state must hold the requested position"
    );
    assert_eq!(
        ed.focused_buffer_id(),
        focused_bid,
        "a startup placement on another buffer must not move focus"
    );
    assert_eq!(
        ed.current_view().primary().head().offset(),
        co(0),
        "the focused buffer, which got no placement, must be untouched"
    );
}

#[test]
fn settle_clamps_a_startup_line_past_the_end() {
    let f = tempfile::NamedTempFile::new().unwrap();
    // "line one\n" and "line two\n" are 9 chars each, so the last content
    // line ("last line") starts at char 18, hand counted, distinct from
    // both 0 and any line-999-sized offset, so a wrong clamp (or none)
    // can't coincidentally match.
    std::fs::write(f.path(), "line one\nline two\nlast line\n").unwrap();
    let canonical = std::fs::canonicalize(f.path()).unwrap();

    let mut ed = open_headless(Some(canonical));
    let bid = ed.focused_buffer_id();

    ed.resize_terminal(80, 24);
    ed.queue_startup_position(bid, startup_pos(999, 1));
    ed.settle();

    assert_eq!(
        ed.current_view().primary().head().offset(),
        co(18),
        "a line past the buffer's end must clamp to the last content line, not error"
    );
}

/// `hume newfile.txt` (the *first* CLI file argument, `Editor::open`'s own
/// `NewBuffer::file_or_new` branch, distinct from `open_extra_file`,
/// which only handles trailing args) must open a new-file buffer instead of
/// exiting on ENOENT.
#[test]
fn startup_with_missing_first_file_opens_new_file_buffer() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("startup_new.txt");

    let ed = open_headless(Some(path.clone()));

    assert_eq!(ed.state.buffers.len(), 1);
    assert!(ed.doc().is_new_file());
    let canonical_dir = std::fs::canonicalize(dir.path()).unwrap();
    assert_eq!(
        ed.doc().path().map(AbsolutePath::as_path),
        Some(canonical_dir.join("startup_new.txt").as_path())
    );
}

/// The editor `hume <args>` starts in `cwd`, with no config.
fn started_with(args: &[&std::ffi::OsStr], cwd: &AbsolutePath) -> Editor {
    start_headless(
        args,
        cwd,
        hume_platform::dirs::Dirs::none(),
        crate::cli::ConfigSource::Skip,
    )
}

#[test]
fn the_first_command_line_file_expands_a_leading_tilde() {
    let cwd = tempfile::tempdir().unwrap();
    let home = hume_platform::dirs::home_dir().expect("HOME must be set for this test");

    let ed = started_with(
        &["~/hume-test-no-such-file-xyz.txt".as_ref()],
        &AbsolutePath::canonicalize(cwd.path()).unwrap(),
    );

    assert_eq!(
        ed.doc().path().map(AbsolutePath::as_path),
        Some(home.join("hume-test-no-such-file-xyz.txt").as_path())
    );
}

#[test]
fn the_first_command_line_file_expands_a_variable() {
    let cwd = tempfile::tempdir().unwrap();
    let home = hume_platform::dirs::home_dir().expect("HOME must be set for this test");

    let ed = started_with(
        &["$HOME/hume-test-no-such-file-xyz.txt".as_ref()],
        &AbsolutePath::canonicalize(cwd.path()).unwrap(),
    );

    assert_eq!(
        ed.doc().path().map(AbsolutePath::as_path),
        Some(home.join("hume-test-no-such-file-xyz.txt").as_path())
    );
}

#[test]
fn a_command_line_file_with_a_non_utf8_name_keeps_that_name() {
    use std::os::unix::ffi::OsStrExt;

    let dir = tempfile::tempdir().unwrap();
    let cwd = AbsolutePath::canonicalize(dir.path()).unwrap();
    std::fs::write(cwd.join("first.txt"), "first\n").unwrap();
    let name = std::ffi::OsStr::from_bytes(b"caf\xe9.txt");

    let ed = started_with(&["first.txt".as_ref(), name], &cwd);

    let named = cwd.join(name);
    assert!(
        ed.state
            .buffers
            .find_by_path(&AbsolutePath::rooted(&named))
            .is_some(),
        "no buffer for {named:?}"
    );
}

/// A missing file under `~` opens a new-file buffer shown under `~`, as
/// `:e` shows it.
#[test]
fn a_command_line_file_under_a_tilde_shows_its_tilde_form() {
    let dir = tempfile::tempdir().unwrap();
    let cwd = AbsolutePath::canonicalize(dir.path()).unwrap();
    std::fs::write(cwd.join("first.txt"), "first\n").unwrap();
    let home = hume_platform::dirs::home_dir().expect("HOME must be set for this test");
    // A missing file resolves through its canonical parent, so the lookup
    // canonicalizes `home` too, for a layout where $HOME is a symlink.
    let canonical_home = std::fs::canonicalize(&home).unwrap();

    let ed = started_with(
        &[
            "first.txt".as_ref(),
            "~/hume-test-no-such-file-xyz.txt".as_ref(),
        ],
        &cwd,
    );

    assert_eq!(ed.state.buffers.len(), 2);
    let display = ed
        .state
        .buffers
        .find_by_path(&AbsolutePath::rooted(
            canonical_home.join("hume-test-no-such-file-xyz.txt"),
        ))
        .map(|bid| ed.state.buffers.get(bid).display_path().unwrap().to_owned());
    assert_eq!(display.as_deref(), Some("~/hume-test-no-such-file-xyz.txt"));
}

/// A command-line file that cannot open is reported under `~` when it lies
/// there, not under the expanded home directory.
#[test]
fn a_command_line_file_that_cannot_open_is_reported_in_its_tilde_form() {
    let dir = tempfile::tempdir().unwrap();
    let cwd = AbsolutePath::canonicalize(dir.path()).unwrap();
    std::fs::write(cwd.join("first.txt"), "first\n").unwrap();
    let home = hume_platform::dirs::home_dir().expect("HOME must be set for this test");

    let ed = started_with(&["first.txt".as_ref(), "~".as_ref()], &cwd);

    let warnings: Vec<String> = ed
        .state
        .message_log
        .entries()
        .filter(|e| e.severity == Severity::Warning)
        .map(|e| e.text.clone())
        .collect();
    assert!(
        warnings.iter().any(|w| w.starts_with("Failed to open ~: ")),
        "got: {warnings:?}"
    );
    assert!(
        !warnings
            .iter()
            .any(|w| w.contains(&home.to_string_lossy().to_string())),
        "got: {warnings:?}"
    );
}
