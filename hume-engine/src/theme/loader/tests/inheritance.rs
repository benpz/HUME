//! Theme inheritance, its cycles and its depth limit.

use super::*;

// ── Inheritance ───────────────────────────────────────────────────────────

#[test]
fn inherits_child_overrides_parent() {
    let dir = TempDir::new().unwrap();
    write_theme(
        dir.path(),
        "base",
        r##"
"keyword"   = "#ff0000"
"comment"   = "#888888"
"constant"  = "#abcdef"
"##,
    );
    write_theme(
        dir.path(),
        "child",
        r##"
inherits = "base"
"keyword" = "#00ff00"
"##,
    );

    let theme = load_theme("child", &paths(dir.path())).unwrap().theme;

    // Child overrides "keyword".
    let kw = theme.resolve_by_name(crate::types::Scope("keyword"));
    assert_eq!(kw.fg, Some(Rgb(0, 0xff, 0)));

    // Parent's "comment" and "constant" still present.
    let cm = theme.resolve_by_name(crate::types::Scope("comment"));
    assert_eq!(cm.fg, Some(Rgb(0x88, 0x88, 0x88)));
    let cn = theme.resolve_by_name(crate::types::Scope("constant"));
    assert_eq!(cn.fg, Some(Rgb(0xab, 0xcd, 0xef)));
}

#[test]
fn inherits_child_palette_names_union_with_no_collision() {
    let dir = TempDir::new().unwrap();
    write_theme(
        dir.path(),
        "base2",
        r##"
"keyword" = "red"

[palette]
red = "#ff0000"
"##,
    );
    write_theme(
        dir.path(),
        "child2",
        r##"
inherits = "base2"

"comment" = "blue"

[palette]
blue = "#0000ff"
"##,
    );

    let theme = load_theme("child2", &paths(dir.path())).unwrap().theme;

    // Parent's own palette entry still resolves the parent's scope.
    let kw = theme.resolve_by_name(crate::types::Scope("keyword"));
    assert_eq!(kw.fg, Some(Rgb(0xff, 0, 0)));

    // Child's palette entry resolves the child's own scope. No name
    // collision here; see the tests below for what a collision does.
    let cm = theme.resolve_by_name(crate::types::Scope("comment"));
    assert_eq!(cm.fg, Some(Rgb(0, 0, 0xff)));
}

#[test]
fn inherits_child_scope_override_can_reference_parent_palette_name() {
    let dir = TempDir::new().unwrap();
    write_theme(
        dir.path(),
        "base5",
        r##"
"keyword" = "#888888"

[palette]
accent = "#ff8800"
"##,
    );
    write_theme(
        dir.path(),
        "child5",
        r##"
inherits = "base5"
"keyword" = "accent"
"##,
    );

    let theme = load_theme("child5", &paths(dir.path())).unwrap().theme;

    // Child redeclares "keyword" using "accent", a name only the parent
    // defines. The parent's palette must be visible to the child's own
    // overrides, not just to the scopes the child leaves untouched.
    let kw = theme.resolve_by_name(crate::types::Scope("keyword"));
    assert_eq!(kw.fg, Some(Rgb(0xff, 0x88, 0x00)));
}

#[test]
fn inherits_child_palette_override_reskins_unmodified_parent_scope() {
    let dir = TempDir::new().unwrap();
    write_theme(
        dir.path(),
        "base6",
        r##"
"ui.background" = { bg = "bg0" }

[palette]
bg0 = "#111111"
"##,
    );
    write_theme(
        dir.path(),
        "child6",
        r##"
inherits = "base6"

[palette]
bg0 = "#eeeeee"
"##,
    );

    let theme = load_theme("child6", &paths(dir.path())).unwrap().theme;

    // Child never redeclares "ui.background"; it only overrides "bg0" in
    // its own palette. A Helix-style light/dark variant pair depends on
    // exactly this: reskin the palette, keep every inherited scope's
    // structure untouched.
    let bg = theme.resolve_by_name(crate::types::Scope("ui.background"));
    assert_eq!(bg.bg, Some(Rgb(0xee, 0xee, 0xee)));
}

// ── Cycle detection ───────────────────────────────────────────────────────

#[test]
fn cycle_is_detected() {
    let dir = TempDir::new().unwrap();
    write_theme(dir.path(), "a", r#"inherits = "b""#);
    write_theme(dir.path(), "b", r#"inherits = "a""#);

    let err = load_theme("a", &paths(dir.path()))
        .err()
        .expect("expected an Err result");
    assert!(
        matches!(inner(&err), ThemeError::Cycle { .. }),
        "expected Cycle error, got: {err}"
    );
}

/// A config-dir theme that shadows a bundled theme of the same name must
/// still be able to `inherits` it: the shadowed (lower-priority) copy is a
/// distinct file, not the shadowing one itself.
#[test]
fn shadowing_theme_can_inherit_the_theme_it_shadows() {
    let shadowing_dir = TempDir::new().unwrap();
    let shadowed_dir = TempDir::new().unwrap();

    write_theme(
        shadowing_dir.path(),
        "gruvbox",
        r##"
inherits = "gruvbox"

[palette]
bg0 = "#eeeeee"
"##,
    );
    write_theme(
        shadowed_dir.path(),
        "gruvbox",
        r##"
"ui.background" = { bg = "bg0" }

[palette]
bg0 = "#111111"
"##,
    );

    let search_paths = vec![
        shadowing_dir.path().to_path_buf(),
        shadowed_dir.path().to_path_buf(),
    ];
    let theme = load_theme("gruvbox", &search_paths)
        .unwrap_or_else(|e| panic!("expected the shadowed file to resolve as parent, got: {e}"))
        .theme;

    let bg = theme.resolve_by_name(crate::types::Scope("ui.background"));
    assert_eq!(bg.bg, Some(Rgb(0xee, 0xee, 0xee)));
}

// ── Max depth ─────────────────────────────────────────────────────────────

#[test]
fn max_depth_is_detected() {
    let dir = TempDir::new().unwrap();
    // Chain: t0 → t1 → … → t9 (10 levels, exceeds MAX_DEPTH=8)
    for i in 0..=9usize {
        let content = if i < 9 {
            format!("inherits = \"t{}\"", i + 1)
        } else {
            r##""keyword" = "#ff0000""##.to_owned()
        };
        write_theme(dir.path(), &format!("t{i}"), &content);
    }

    let err = load_theme("t0", &paths(dir.path()))
        .err()
        .expect("expected an Err result");
    assert!(
        matches!(inner(&err), ThemeError::MaxDepth { .. }),
        "expected MaxDepth error, got: {err}"
    );
}

/// The other side of the limit: a chain as deep as `MAX_DEPTH` must load.
#[test]
fn chain_at_exactly_max_depth_loads() {
    let dir = TempDir::new().unwrap();
    // d0 inherits d1 … d8 defines the scope: d8 is loaded at depth
    // MAX_DEPTH (8), the deepest level allowed.
    for i in 0..=MAX_DEPTH {
        let content = if i < MAX_DEPTH {
            format!("inherits = \"d{}\"", i + 1)
        } else {
            r##""keyword" = "#ff0000""##.to_owned()
        };
        write_theme(dir.path(), &format!("d{i}"), &content);
    }

    let theme = load_theme("d0", &paths(dir.path()))
        .unwrap_or_else(|e| panic!("a chain of exactly MAX_DEPTH must load, got: {e}"))
        .theme;
    assert_eq!(
        theme.resolve_by_name(crate::types::Scope("keyword")).fg,
        Some(Rgb(0xff, 0, 0))
    );
}

/// A theme naming itself has no lower-priority file to fall through to, so
/// the search exhausts every candidate and reports the cycle rather than
/// recursing until `MAX_DEPTH`.
#[test]
fn self_inherits_is_a_cycle() {
    let dir = TempDir::new().unwrap();
    write_theme(dir.path(), "loop", r#"inherits = "loop""#);

    let err = load_theme("loop", &paths(dir.path()))
        .err()
        .expect("expected an Err result");
    assert!(
        matches!(inner(&err), ThemeError::Cycle { name } if name == "loop"),
        "expected Cycle naming loop, got: {err}"
    );
}
