use super::super::testing::*;
use super::*;
use hume_platform::path::AbsolutePath;

// ── complete_command ────────────────────────────────────────────────────
//
// `complete_command` is a `MatchKind::Delegated` source: it filters and
// orders its own candidates, and the `:` line's session keeps that order.

/// The insert texts `complete_command` answers for a command name typed as
/// `typed`, with the span it replaces.
fn command_names(typed: &str) -> (std::ops::Range<usize>, Vec<String>) {
    let (reg, store, dir) = make_ctx_parts();
    let cwd = AbsolutePath::rooted(dir.path());
    let ctx = ctx(&reg, &store, &cwd);
    let (span, items) = complete_command(&MinibufArg::new(typed, 0, typed.len()), &ctx);
    (span, items.into_iter().map(|c| c.insert_text).collect())
}

#[test]
fn command_completer_on_an_empty_name_returns_every_canonical_name() {
    let (span, names) = command_names("");
    assert_eq!(span, 0..0);
    assert!(names.iter().any(|n| n == "quit"));
    assert!(names.iter().any(|n| n == "write"));
}

/// `:` Tab completion offers only typed commands: an editor (key-bindable)
/// command's name must never appear, even though it's a real registered
/// name. See `registry/mod.rs`'s module doc.
#[test]
fn command_completer_excludes_editor_commands() {
    let (_, names) = command_names("");
    for editor_cmd in ["select-next-word", "move-left", "clear-search"] {
        assert!(
            !names.iter().any(|n| n == editor_cmd),
            "{editor_cmd} is an editor command and must not appear in : completion"
        );
    }
}

#[test]
fn command_completer_sorted_ascending_without_duplicates() {
    let (_, names) = command_names("");
    let mut sorted = names.clone();
    sorted.sort_unstable();
    sorted.dedup();
    assert_eq!(names, sorted, "must be sorted ascending with no duplicates");
}

/// An alias finds its command but is never a candidate of its own.
#[test]
fn command_completer_inserts_canonical_names_only() {
    let (span, names) = command_names("w");
    assert_eq!(span, 0..1);
    assert_eq!(names, ["write", "write-all", "write-quit"]);
}

/// A prefix in another case matches, and the name keeps its own spelling.
#[test]
fn command_completer_ignores_the_case_of_the_typed_name() {
    let (_, names) = command_names("RELO");
    assert_eq!(names, ["reload-config"]);
}

// ── complete_buffer_name ───────────────────────────────────────────────
//
// A `MatchKind::String` source: it returns the whole universe of open
// buffers, and the session filters it.

#[test]
fn buffer_name_completer_lists_open_buffers_by_basename_full_path_insert_text() {
    let mut ev = ev();
    let (reg, mut store, dir) = make_ctx_parts();
    let id = make_id(&mut ev);
    store.open(id, buf_with_path("/tmp/foo.txt"));
    let cwd = AbsolutePath::rooted(dir.path());
    let ctx = ctx(&reg, &store, &cwd);
    let items = complete_buffer_name(&ctx);
    let path = AbsolutePath::rooted("/tmp/foo.txt").display().to_string();
    let item = items
        .iter()
        .find(|c| c.insert_text == path)
        .expect("foo.txt must appear");
    assert_eq!(&*item.label, "foo.txt");
}

#[test]
fn buffer_name_completer_scratch_buffer() {
    let mut ev = ev();
    let (reg, mut store, dir) = make_ctx_parts();
    let id = make_id(&mut ev);
    store.open(id, make_buf()); // no path → scratch
    let cwd = AbsolutePath::rooted(dir.path());
    let ctx = ctx(&reg, &store, &cwd);
    let items = complete_buffer_name(&ctx);
    assert!(items.iter().any(|c| c.insert_text == "*scratch*"));
}

#[test]
fn buffer_name_completer_duplicate_basename_adds_parent_suffix() {
    let mut ev = ev();
    let (reg, mut store, dir) = make_ctx_parts();
    let id1 = make_id(&mut ev);
    let id2 = make_id(&mut ev);
    let id3 = make_id(&mut ev);
    store.open(id1, buf_with_path("/a/foo.txt"));
    store.open(id2, buf_with_path("/b/foo.txt"));
    store.open(id3, buf_with_path("/tmp/bar.txt"));
    let cwd = AbsolutePath::rooted(dir.path());
    let ctx = ctx(&reg, &store, &cwd);

    let items = complete_buffer_name(&ctx);
    assert_eq!(items.len(), 3);

    // The two foo.txt entries must have parent-dir suffixes in their label.
    let foo_entries: Vec<&str> = items
        .iter()
        .filter(|c| c.label.contains("foo.txt"))
        .map(|c| c.label.as_ref())
        .collect();
    assert_eq!(foo_entries.len(), 2, "both foo.txt entries must appear");
    assert!(
        foo_entries.iter().all(|d| d.contains('(')),
        "duplicate basenames must include a parent-dir suffix: {foo_entries:?}"
    );

    // The unique bar.txt entry must NOT have a suffix.
    let bar_entry = items
        .iter()
        .find(|c| c.label.contains("bar.txt"))
        .expect("bar.txt must appear");
    assert!(
        !bar_entry.label.contains('('),
        "unique basename must not have a suffix: {}",
        bar_entry.label
    );

    // Insert text is always the full path.
    for path in ["/a/foo.txt", "/b/foo.txt", "/tmp/bar.txt"] {
        let path = AbsolutePath::rooted(path).display().to_string();
        assert!(
            items.iter().any(|c| c.insert_text == path),
            "{path} must be an insert text"
        );
    }
}
