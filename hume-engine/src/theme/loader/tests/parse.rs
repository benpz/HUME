//! Parsing a theme file: modifiers, underline styles and nested sections.

use super::*;

// ── parse_theme ───────────────────────────────────────────────────────────

#[test]
fn parse_theme_handles_palette_indirection() {
    let toml = r##"
"ui.cursor" = { fg = "black", bg = "white" }
"ui.virtual" = { fg = "dark_gray" }

[palette]
black     = "#000000"
white     = "#ffffff"
dark_gray = "#808080"
"##;
    let theme = super::parse_theme(toml).unwrap().theme;

    let cursor = theme.resolve_by_name(crate::types::Scope("ui.cursor"));
    // Expected colors derived directly from palette hex values.
    assert_eq!(cursor.fg, Some(Rgb(0x00, 0x00, 0x00)));
    assert_eq!(cursor.bg, Some(Rgb(0xff, 0xff, 0xff)));

    let virt = theme.resolve_by_name(crate::types::Scope("ui.virtual"));
    assert_eq!(virt.fg, Some(Rgb(0x80, 0x80, 0x80)));
}

#[test]
fn parse_theme_rejects_inherits() {
    let toml = r#"inherits = "base""#;
    // With empty search_paths, `load_raw_recursive("base", &[], …)` must fail NotFound.
    let err = super::parse_theme(toml)
        .err()
        .expect("expected Err for inherits in embedded theme");
    assert!(
        matches!(inner(&err), ThemeError::NotFound { .. }),
        "expected NotFound, got: {err}"
    );
}

// ── Modifiers and underline styles ────────────────────────────────────────

#[test]
fn multiple_modifiers_parse_correctly() {
    let dir = TempDir::new().unwrap();
    write_theme(
        dir.path(),
        "mods",
        r##"
"keyword" = { fg = "#ffffff", modifiers = ["bold", "italic"] }
"##,
    );
    let theme = load_theme("mods", &paths(dir.path())).unwrap().theme;
    let kw = theme.resolve_by_name(crate::types::Scope("keyword"));
    // Expected: Modifiers::BOLD | Modifiers::ITALIC (constructed independently)
    let expected = Modifiers::BOLD | Modifiers::ITALIC;
    assert_eq!(kw.modifiers, expected);
}

#[test]
fn underline_style_is_parsed() {
    let dir = TempDir::new().unwrap();
    write_theme(
        dir.path(),
        "underline",
        r##"
"keyword" = { fg = "#ffffff", underline = "curl" }
"comment" = { fg = "#888888", underline = "line" }
"##,
    );
    let theme = load_theme("underline", &paths(dir.path())).unwrap().theme;
    let kw = theme.resolve_by_name(crate::types::Scope("keyword"));
    let cm = theme.resolve_by_name(crate::types::Scope("comment"));
    assert_eq!(kw.underline, UnderlineStyle::Wavy);
    assert_eq!(cm.underline, UnderlineStyle::Solid);
}

// ── Full Helix modifier set ───────────────────────────────────────────────

#[test]
fn all_modifiers_parse_correctly() {
    let dir = TempDir::new().unwrap();
    write_theme(
        dir.path(),
        "all_mods",
        r##"
"keyword" = { modifiers = ["bold","italic","crossed_out","dim","reversed","hidden","slow_blink","rapid_blink"] }
"##,
    );
    let theme = load_theme("all_mods", &paths(dir.path())).unwrap().theme;
    let kw = theme.resolve_by_name(crate::types::Scope("keyword"));
    let expected = Modifiers::BOLD
        | Modifiers::ITALIC
        | Modifiers::STRIKETHROUGH
        | Modifiers::DIM
        | Modifiers::REVERSED
        | Modifiers::HIDDEN
        | Modifiers::SLOW_BLINK
        | Modifiers::RAPID_BLINK;
    assert_eq!(kw.modifiers, expected);
}

#[test]
fn underlined_modifier_maps_to_solid() {
    let dir = TempDir::new().unwrap();
    write_theme(
        dir.path(),
        "underlined_mod",
        r##"
"keyword" = { fg = "#ffffff", modifiers = ["underlined"] }
"##,
    );
    let theme = load_theme("underlined_mod", &paths(dir.path()))
        .unwrap()
        .theme;
    let kw = theme.resolve_by_name(crate::types::Scope("keyword"));
    assert_eq!(kw.underline, UnderlineStyle::Solid);
    assert_eq!(kw.modifiers, Modifiers::empty());
}

#[test]
fn underline_key_wins_over_underlined_modifier() {
    let dir = TempDir::new().unwrap();
    write_theme(
        dir.path(),
        "underline_priority",
        r##"
"keyword" = { underline = "curl", modifiers = ["underlined"] }
"##,
    );
    let theme = load_theme("underline_priority", &paths(dir.path()))
        .unwrap()
        .theme;
    let kw = theme.resolve_by_name(crate::types::Scope("keyword"));
    assert_eq!(kw.underline, UnderlineStyle::Wavy);
}

// ── Nested TOML section headers ───────────────────────────────────────────

#[test]
fn nested_section_header_becomes_dotted_scope() {
    let dir = TempDir::new().unwrap();
    write_theme(
        dir.path(),
        "nested",
        r##"
[ui]
text = "#d0d0d0"
"##,
    );
    let theme = load_theme("nested", &paths(dir.path())).unwrap().theme;

    let text = theme.resolve_by_name(crate::types::Scope("ui.text"));
    assert_eq!(text.fg, Some(Rgb(0xd0, 0xd0, 0xd0)));
    assert_eq!(theme.default_style().fg, Some(Rgb(0xd0, 0xd0, 0xd0)));

    // A container-only "ui" table emits nothing for itself, so it stays out of
    // the dot-fallback chain and an unset ui.* scope falls through to
    // `default` rather than to an empty style.
    let other = theme.resolve_by_name(crate::types::Scope("ui.other"));
    assert_eq!(other, theme.default_style());
}

#[test]
fn nested_section_header_style_table() {
    let dir = TempDir::new().unwrap();
    write_theme(
        dir.path(),
        "nested_cursor",
        r##"
[ui.cursor]
fg = "#ffffff"
bg = "#000000"
"##,
    );
    let theme = load_theme("nested_cursor", &paths(dir.path()))
        .unwrap()
        .theme;
    let cursor = theme.resolve_by_name(crate::types::Scope("ui.cursor"));
    assert_eq!(cursor.fg, Some(Rgb(0xff, 0xff, 0xff)));
    assert_eq!(cursor.bg, Some(Rgb(0, 0, 0)));
}

/// A table that carries a style field is that scope's style, so a scalar
/// sibling in it is a misspelled style attribute, not a child scope. There is
/// no way to tell `text = "#fff"` here from `underline_style = "curl"`, and
/// reading it as a child silently invents a scope nothing resolves. The child
/// meaning stays available: write `"ui.text"` as its own key. Warned and
/// dropped, not fatal: the scope's own `fg` still loads.
#[test]
fn scalar_sibling_of_a_style_field_is_an_unknown_attribute() {
    let dir = TempDir::new().unwrap();
    write_theme(
        dir.path(),
        "nested_mix",
        r##"
[ui]
fg = "#aaaaaa"
text = "#ffffff"
"##,
    );
    let loaded = load_theme("nested_mix", &paths(dir.path())).unwrap();
    the_warning(
        &loaded,
        |w| matches!(w, ThemeError::BadStyleField { key, field, .. } if key == "ui" && field == "text"),
    );
    let ui = loaded.theme.resolve_by_name(crate::types::Scope("ui"));
    assert_eq!(ui.fg, Some(Rgb(0xaa, 0xaa, 0xaa)));
}

/// Warned and dropped rather than failing the whole load: one typo in a
/// hand-authored theme must not cost the rest of an otherwise-good file.
#[test]
fn misspelled_style_attribute_names_itself_not_a_phantom_scope() {
    let dir = TempDir::new().unwrap();
    write_theme(
        dir.path(),
        "typo",
        r##"
"keyword" = { fg = "#ff0000", underline_style = "curl" }
"##,
    );
    let loaded = load_theme("typo", &paths(dir.path())).unwrap();
    the_warning(
        &loaded,
        |w| matches!(w, ThemeError::BadStyleField { key, field, .. } if key == "keyword" && field == "underline_style"),
    );
    let kw = loaded.theme.resolve_by_name(crate::types::Scope("keyword"));
    assert_eq!(kw.fg, Some(Rgb(0xff, 0, 0)));
}

/// A table with no style field of its own is a pure container, so its scalar
/// entries stay child scopes (the shorthand-string form of a section header).
#[test]
fn scalar_child_of_a_container_table_is_still_a_scope() {
    let dir = TempDir::new().unwrap();
    write_theme(
        dir.path(),
        "container",
        r##"
[ui]
text = "#ffffff"
"##,
    );
    let theme = load_theme("container", &paths(dir.path())).unwrap().theme;
    let text = theme.resolve_by_name(crate::types::Scope("ui.text"));
    assert_eq!(text.fg, Some(Rgb(0xff, 0xff, 0xff)));
}

/// A table child alongside a style field is unambiguous (`[ui.cursor]` with
/// `fg` plus `[ui.cursor.match]` beneath it) and must keep working.
#[test]
fn table_child_alongside_a_style_field_is_still_a_scope() {
    let dir = TempDir::new().unwrap();
    write_theme(
        dir.path(),
        "table_child",
        r##"
[ui.cursor]
fg = "#ffffff"

[ui.cursor.match]
fg = "#ff0000"
"##,
    );
    let theme = load_theme("table_child", &paths(dir.path())).unwrap().theme;
    assert_eq!(
        theme.resolve_by_name(crate::types::Scope("ui.cursor")).fg,
        Some(Rgb(0xff, 0xff, 0xff))
    );
    assert_eq!(
        theme
            .resolve_by_name(crate::types::Scope("ui.cursor.match"))
            .fg,
        Some(Rgb(0xff, 0x00, 0x00))
    );
}

/// A document may name one scope both ways at once. TOML sees two distinct
/// keys, so it isn't a duplicate-key error and the loader has to pick. The
/// flat key wins, and this pins that: the alternative is an accident of
/// whether the `toml` crate's `preserve_order` feature happens to be on.
#[test]
fn a_flat_key_beats_a_section_header_for_the_same_scope() {
    let dir = TempDir::new().unwrap();
    write_theme(
        dir.path(),
        "collide",
        r##""ui.text" = "#111111"

[ui]
text = "#222222"
"##,
    );
    let theme = load_theme("collide", &paths(dir.path())).unwrap().theme;
    assert_eq!(
        theme.resolve_by_name(crate::types::Scope("ui.text")).fg,
        Some(Rgb(0x11, 0x11, 0x11)),
    );
}
