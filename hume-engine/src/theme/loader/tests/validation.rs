//! Palette references and style-field types a theme must get right.

use super::*;

// ── Palette validation ────────────────────────────────────────────────────

#[test]
fn non_hex_palette_value_becomes_a_warning_and_the_scope_referencing_it_too() {
    let dir = TempDir::new().unwrap();
    write_theme(
        dir.path(),
        "badpal",
        r##"
"keyword" = "crimson"

[palette]
crimson = "red"
"##,
    );
    let loaded = load_theme("badpal", &paths(dir.path())).unwrap();

    // The malformed palette entry itself...
    the_warning(
        &loaded,
        |w| matches!(w, ThemeError::BadColor { key, value, .. } if key == "palette.crimson" && value == "red"),
    );
    // ...and, since the entry never made it into the palette, the scope
    // that referenced it by name gets its own cascading warning too: the
    // load doesn't try to guess a colour for a name it just dropped.
    the_warning(
        &loaded,
        |w| matches!(w, ThemeError::BadColor { key, value, .. } if key == "keyword" && value == "crimson"),
    );
    assert_resolves_to_default_style(&loaded, "keyword");
}

/// The cascading warning must not turn into a silent recolor: a malformed
/// palette entry whose name happens to collide with a built-in ANSI name
/// (`blue`, here) must not let a referencing scope fall through to that ANSI
/// color once the palette entry itself is dropped.
#[test]
fn malformed_palette_entry_colliding_with_ansi_name_does_not_fall_through_to_it() {
    let dir = TempDir::new().unwrap();
    write_theme(
        dir.path(),
        "ansi_collision",
        r##"
"function" = "blue"

[palette]
blue = "89b4fa"
"##,
    );
    let loaded = load_theme("ansi_collision", &paths(dir.path())).unwrap();

    the_warning(
        &loaded,
        |w| matches!(w, ThemeError::BadColor { key, value, .. } if key == "palette.blue" && value == "89b4fa"),
    );
    the_warning(
        &loaded,
        |w| matches!(w, ThemeError::BadColor { key, value, .. } if key == "function" && value == "blue"),
    );
    assert_eq!(loaded.warnings.len(), 2);

    let function = loaded
        .theme
        .resolve_by_name(crate::types::Scope("function"));
    assert_ne!(
        function.fg,
        Some(Rgb(0x00, 0x00, 0xee)),
        "must not silently take on ANSI blue once the theme's own 'blue' entry was dropped"
    );
    assert_eq!(function.fg, None);
}

#[test]
fn non_string_palette_value_becomes_a_warning() {
    let dir = TempDir::new().unwrap();
    write_theme(
        dir.path(),
        "intpal",
        r##"
[palette]
crimson = 16711680
"##,
    );
    let loaded = load_theme("intpal", &paths(dir.path())).unwrap();
    let warning = the_warning(&loaded, |w| matches!(w, ThemeError::BadStyleField { .. }));
    match inner(warning) {
        ThemeError::BadStyleField {
            key,
            field,
            expected,
        } => {
            assert_eq!(
                (key.as_str(), field.as_str(), expected.as_str()),
                ("palette", "crimson", "a string")
            );
        }
        other => panic!("expected BadStyleField, got: {other}"),
    }
}

/// The blame belongs to the file whose `[palette]` is malformed, not to the
/// child that happens to reference the name.
#[test]
fn bad_palette_value_in_parent_names_the_parent_file() {
    let dir = TempDir::new().unwrap();
    write_theme(
        dir.path(),
        "palparent",
        r##"
[palette]
crimson = "red"
"##,
    );
    write_theme(
        dir.path(),
        "palchild",
        r##"
inherits = "palparent"
"keyword" = "crimson"
"##,
    );
    let loaded = load_theme("palchild", &paths(dir.path())).unwrap();
    let warning = the_warning(
        &loaded,
        |w| matches!(w, ThemeError::BadColor { key, .. } if key == "palette.crimson"),
    );
    assert_eq!(
        attributed_file(warning).file_name().unwrap(),
        "palparent.toml",
        "the malformed entry is the parent's own, blame it accordingly"
    );
}

#[test]
fn signed_hex_color_becomes_a_warning() {
    let dir = TempDir::new().unwrap();
    write_theme(
        dir.path(),
        "signed",
        r##"
"keyword" = "#+f0000"
"##,
    );
    let loaded = load_theme("signed", &paths(dir.path())).unwrap();
    the_warning(
        &loaded,
        |w| matches!(w, ThemeError::BadColor { value, .. } if value == "#+f0000"),
    );
    assert_resolves_to_default_style(&loaded, "keyword");
}

#[test]
fn empty_nested_scope_table_blocks_fallback() {
    let dir = TempDir::new().unwrap();
    write_theme(
        dir.path(),
        "nested_empty",
        r##"
"ui.cursor" = { fg = "#ffffff" }

[ui.cursor.insert]
"##,
    );
    let theme = load_theme("nested_empty", &paths(dir.path()))
        .unwrap()
        .theme;

    // "ui.cursor.insert" = {} blocks the dot-fallback chain:
    // it must resolve to an empty style, not to "ui.cursor"'s fg.
    let insert = theme.resolve_by_name(crate::types::Scope("ui.cursor.insert"));
    assert_eq!(insert.fg, None);
}

#[test]
fn child_nested_section_overrides_parent_flat_key() {
    let dir = TempDir::new().unwrap();
    write_theme(
        dir.path(),
        "flat_base",
        r##""ui.text" = { fg = "#111111" }"##,
    );
    write_theme(
        dir.path(),
        "nested_child",
        r##"
inherits = "flat_base"

[ui]
text = "#222222"
"##,
    );
    let theme = load_theme("nested_child", &paths(dir.path()))
        .unwrap()
        .theme;

    // Flatten must run before the inherits merge. A nested child override
    // and a flat parent key land on the same merged key ("ui.text"), so the
    // child wins outright rather than by iteration-order luck.
    let text = theme.resolve_by_name(crate::types::Scope("ui.text"));
    assert_eq!(text.fg, Some(Rgb(0x22, 0x22, 0x22)));
}

#[test]
fn nested_underline_table_is_a_style_field() {
    let dir = TempDir::new().unwrap();
    write_theme(
        dir.path(),
        "nested_underline",
        r##"
[ui.text.underline]
color = "#ff0000"
style = "curl"
"##,
    );
    let theme = load_theme("nested_underline", &paths(dir.path()))
        .unwrap()
        .theme;
    let text = theme.resolve_by_name(crate::types::Scope("ui.text"));
    assert_eq!(text.underline, UnderlineStyle::Wavy);
    assert_eq!(text.underline_color, Some(Rgb(0xff, 0, 0)));
}

// ── Strict style-field types ──────────────────────────────────────────────

#[test]
fn non_string_fg_becomes_a_warning() {
    let dir = TempDir::new().unwrap();
    write_theme(dir.path(), "bad_fg", r#""keyword" = { fg = 42 }"#);
    let loaded = load_theme("bad_fg", &paths(dir.path())).unwrap();
    assert_bad_style_field(
        &loaded,
        "keyword",
        "fg",
        "a string",
        ResolvedStyle::default(),
    );
}

#[test]
fn non_string_bg_becomes_a_warning() {
    let dir = TempDir::new().unwrap();
    write_theme(dir.path(), "bad_bg", r#""keyword" = { bg = 42 }"#);
    let loaded = load_theme("bad_bg", &paths(dir.path())).unwrap();
    assert_bad_style_field(
        &loaded,
        "keyword",
        "bg",
        "a string",
        ResolvedStyle::default(),
    );
}

#[test]
fn non_array_modifiers_becomes_a_warning() {
    let dir = TempDir::new().unwrap();
    write_theme(
        dir.path(),
        "bad_mods_type",
        r##""keyword" = { fg = "#ffffff", modifiers = "bold" }"##,
    );
    let loaded = load_theme("bad_mods_type", &paths(dir.path())).unwrap();
    assert_bad_style_field(
        &loaded,
        "keyword",
        "modifiers",
        "an array",
        ResolvedStyle {
            fg: Some(Rgb(0xff, 0xff, 0xff)),
            ..Default::default()
        },
    );
}

#[test]
fn non_string_modifier_item_becomes_a_warning() {
    let dir = TempDir::new().unwrap();
    write_theme(
        dir.path(),
        "bad_mod_item",
        r##""keyword" = { modifiers = ["bold", 7] }"##,
    );
    let loaded = load_theme("bad_mod_item", &paths(dir.path())).unwrap();
    assert_bad_style_field(
        &loaded,
        "keyword",
        "modifiers",
        "an array of strings",
        ResolvedStyle {
            modifiers: Modifiers::BOLD,
            ..Default::default()
        },
    );
}

#[test]
fn non_string_underline_becomes_a_warning() {
    let dir = TempDir::new().unwrap();
    write_theme(
        dir.path(),
        "bad_underline_type",
        r##""keyword" = { fg = "#ffffff", underline = 7 }"##,
    );
    let loaded = load_theme("bad_underline_type", &paths(dir.path())).unwrap();
    assert_bad_style_field(
        &loaded,
        "keyword",
        "underline",
        "a string or a table",
        ResolvedStyle {
            fg: Some(Rgb(0xff, 0xff, 0xff)),
            ..Default::default()
        },
    );
}

#[test]
fn non_string_underline_color_becomes_a_warning() {
    let dir = TempDir::new().unwrap();
    write_theme(
        dir.path(),
        "bad_uline_color",
        r##""keyword" = { underline = { color = 7 } }"##,
    );
    let loaded = load_theme("bad_uline_color", &paths(dir.path())).unwrap();
    assert_bad_style_field(
        &loaded,
        "keyword",
        "underline.color",
        "a string",
        ResolvedStyle::default(),
    );
}

/// A bad *colour* under `underline` names the field, so its sentence differs
/// from a bad `fg`/`bg`'s on the same scope.
#[test]
fn bad_underline_color_names_the_field_it_came_from() {
    let dir = TempDir::new().unwrap();
    write_theme(
        dir.path(),
        "bad_uline_hex",
        r##""keyword" = { fg = "#ff0000", underline = { color = "nope", style = "curl" } }"##,
    );
    let loaded = load_theme("bad_uline_hex", &paths(dir.path())).unwrap();
    let warning = the_warning(&loaded, |w| matches!(w, ThemeError::BadColor { .. }));
    assert!(
        warning.to_string().contains("underline.color"),
        "the warning must say which field carried the bad colour: {warning}"
    );
    // The rest of the style still applies: one bad field doesn't discard it.
    let kw = loaded.theme.resolve_by_name(crate::types::Scope("keyword"));
    assert_eq!(kw.fg, Some(Rgb(0xff, 0, 0)));
    assert_eq!(kw.underline, UnderlineStyle::Wavy);
}

#[test]
fn non_string_underline_style_becomes_a_warning() {
    let dir = TempDir::new().unwrap();
    write_theme(
        dir.path(),
        "bad_uline_style",
        r##""keyword" = { underline = { style = 7 } }"##,
    );
    let loaded = load_theme("bad_uline_style", &paths(dir.path())).unwrap();
    assert_bad_style_field(
        &loaded,
        "keyword",
        "underline.style",
        "a string",
        ResolvedStyle::default(),
    );
}

/// A scope value that is neither a string nor a table has no style to build,
/// for instance the shape Helix's `rainbow = [...]` bracket array takes.
#[test]
fn non_string_non_table_scope_value_becomes_a_warning() {
    let dir = TempDir::new().unwrap();
    write_theme(dir.path(), "bad_scope", r#""keyword" = 42"#);
    let loaded = load_theme("bad_scope", &paths(dir.path())).unwrap();
    the_warning(
        &loaded,
        |w| matches!(w, ThemeError::BadScopeValue { key, .. } if key == "keyword"),
    );
    assert_resolves_to_default_style(&loaded, "keyword");
}

#[test]
fn malformed_toml_is_a_parse_error_naming_its_file() {
    let dir = TempDir::new().unwrap();
    write_theme(dir.path(), "syntax", "\"keyword\" = \n");
    let err = load_theme("syntax", &paths(dir.path()))
        .err()
        .expect("expected an Err result for malformed TOML");
    assert!(
        matches!(inner(&err), ThemeError::Parse(_)),
        "expected Parse, got: {err}"
    );
    assert_eq!(
        attributed_file(&err).file_name().unwrap(),
        "syntax.toml",
        "a parse error must name the file that failed to parse"
    );
}
