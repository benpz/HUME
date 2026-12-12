use super::*;
use pretty_assertions::assert_eq;

// ── find_by_path — Windows `\\?\` verbatim-prefix normalization ───────────────
//
// A buffer path is an `AbsolutePath`, which drops a verbatim drive prefix
// (`\\?\C:\…`), so a lookup by the plain form finds the buffer. A verbatim
// UNC path keeps its prefix.

#[test]
fn find_by_path_matches_verbatim_prefixed_stored_path_against_a_plain_query() {
    let ed = editor_with_path("hello\n", std::path::Path::new(r"\\?\C:\tmp\foo.txt"));
    let bid = ed.focused_buffer_id();

    let found = ed
        .state
        .buffers
        .find_by_path(&AbsolutePath::rooted(r"C:\tmp\foo.txt"));
    assert_eq!(
        found,
        Some(bid),
        "a plain-form query must dedup-match a \\\\?\\-stored path"
    );
}

#[test]
fn find_by_path_leaves_verbatim_unc_paths_alone() {
    // `\\?\UNC\…` (verbatim network share) is not equivalent to a plain
    // `\\server\share\…` form: `AbsolutePath` keeps its prefix, so these
    // two remain distinct buffers.
    let ed = editor_with_path(
        "hello\n",
        std::path::Path::new(r"\\?\UNC\server\share\foo.txt"),
    );

    let found = ed
        .state
        .buffers
        .find_by_path(&AbsolutePath::rooted(r"\\server\share\foo.txt"));
    assert_eq!(
        found, None,
        "a verbatim UNC path must not match its plain-UNC form"
    );
}
