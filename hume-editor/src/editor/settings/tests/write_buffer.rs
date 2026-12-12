//! Writing a buffer override.

use super::*;

#[test]
fn set_buffer_tab_width() {
    let global = default_settings();
    let ov = buffer("indent-width", "8").unwrap();
    assert_eq!(ov.indent_width(&global), 8);
}

#[test]
fn set_buffer_tab_style() {
    let global = default_settings();
    let ov = buffer("indent-style", "soft").unwrap();
    assert_eq!(ov.indent_style(&global), TabStyle::Soft);
}

#[test]
fn set_buffer_wrap_mode() {
    let global = default_settings();
    let ov = buffer("wrap-mode", "none").unwrap();
    assert_eq!(ov.wrap_mode(&global), WrapMode::None);
}

#[test]
fn set_buffer_line_number_style() {
    let global = default_settings();
    let ov = buffer("gutter-line-numbers", "absolute").unwrap();
    assert_eq!(
        ov.gutter_line_numbers(&global),
        hume_engine::builtins::line_number::LineNumberStyle::Absolute,
    );
}

#[test]
fn set_buffer_auto_pairs() {
    let global = default_settings();
    let ov = buffer("insert-auto-pairs", "false").unwrap();
    let (enabled, _) = ov.auto_pairs_ref(&global);
    assert!(!enabled);
}

#[test]
fn set_buffer_select_inserted_text() {
    let global = default_settings();
    let ov = buffer("insert-select-on-exit", "false").unwrap();
    assert!(!ov.insert_select_on_exit(&global));
}

#[test]
fn set_buffer_prefer_line_comments() {
    let global = default_settings();
    let ov = buffer("comment-prefer-line", "true").unwrap();
    assert!(ov.comment_prefer_line(&global));
}

#[test]
fn set_buffer_reflow_width() {
    let global = default_settings();
    assert_eq!(global.reflow_width.get(), 80);
    let ov = buffer("reflow-width", "72").unwrap();
    assert_eq!(ov.reflow_width(&global).get(), 72);
    assert!(buffer("reflow-width", "0").is_err());
}

#[test]
fn set_buffer_word_selects_whitespace() {
    let global = default_settings();
    let ov = buffer("word-selects-whitespace", "after").unwrap();
    assert_eq!(
        ov.word_selects_whitespace(&global),
        WordSelectsWhitespace::After
    );
}

#[test]
fn set_buffer_word_chars() {
    let global = default_settings();
    let ov = buffer("word-chars", "-").unwrap();
    assert_eq!(ov.word_chars(&global), "-");
}

#[test]
fn set_buffer_indent_guides() {
    let global = default_settings();
    let ov = buffer("indent-guides", "false").unwrap();
    assert!(!ov.indent_guides(&global));
}

#[test]
fn set_buffer_context_enabled() {
    let global = default_settings();
    let ov = buffer("context-enabled", "false").unwrap();
    assert!(!ov.context_enabled(&global));
}

#[test]
fn set_buffer_whitespace_space() {
    let global = default_settings();
    let ov = buffer("whitespace-space", "all").unwrap();
    assert_eq!(ov.whitespace(&global).space, WhitespaceRender::All);
}

#[test]
fn set_buffer_whitespace_tab() {
    let global = default_settings();
    let ov = buffer("whitespace-tab", "trailing").unwrap();
    assert_eq!(ov.whitespace(&global).tab, WhitespaceRender::Trailing);
}

#[test]
fn set_buffer_whitespace_newline() {
    let global = default_settings();
    let ov = buffer("whitespace-newline", "all").unwrap();
    assert!(ov.whitespace(&global).newline);
}

#[test]
fn set_buffer_whitespace_fields_are_independent() {
    // Overriding one sub-field leaves the others resolved from global,
    // even when the global has non-default values.
    let mut global = default_settings();
    global.whitespace.tab = WhitespaceRender::Trailing;
    let ov = buffer("whitespace-space", "all").unwrap();
    let ws = ov.whitespace(&global);
    assert_eq!(ws.space, WhitespaceRender::All); // from buffer override
    assert_eq!(ws.tab, WhitespaceRender::Trailing); // inherited from global
    assert!(!ws.newline); // inherited from global (default: off)
}

#[test]
fn set_global_whitespace_invalid_value_errors() {
    assert!(global("whitespace-space", "bogus").is_err());
    assert!(global("whitespace-tab", "bogus").is_err());
    assert!(global("whitespace-newline", "bogus").is_err());
}

#[test]
fn set_buffer_whitespace_invalid_value_errors() {
    assert!(buffer("whitespace-space", "bogus").is_err());
    assert!(buffer("whitespace-tab", "bogus").is_err());
    assert!(buffer("whitespace-newline", "bogus").is_err());
}

#[test]
fn set_global_tab_width_propagates_to_unoverridden_buffer() {
    let mut global = default_settings();
    let ov = BufferOverrides::default();
    write_global_for_test("indent-width", &text("2"), &mut global, ConfigOrigin::User).unwrap();
    // Text has no override, so it inherits the new global value.
    assert_eq!(ov.indent_width(&global), 2);
}

#[test]
fn set_global_tab_style_propagates_to_unoverridden_buffer() {
    let mut global = default_settings();
    let ov = BufferOverrides::default();
    write_global_for_test(
        "indent-style",
        &text("soft"),
        &mut global,
        ConfigOrigin::User,
    )
    .unwrap();
    assert_eq!(ov.indent_style(&global), TabStyle::Soft);
}

#[test]
fn apply_statusline_wrong_section_count_errors() {
    let mut s = default_settings();
    // Two pipes required; one pipe produces only two parts.
    assert!(
        write_global_for_test(
            "statusline",
            &text("Mode|Position"),
            &mut s,
            ConfigOrigin::User
        )
        .is_err()
    );
    // Three pipes / four sections produce four parts, also rejected.
    assert!(
        write_global_for_test(
            "statusline",
            &text("Mode|Position|Cwd|Extra"),
            &mut s,
            ConfigOrigin::User
        )
        .is_err()
    );
}

#[test]
fn apply_statusline_unknown_element_name_errors() {
    let mut s = default_settings();
    assert!(
        write_global_for_test(
            "statusline",
            &text("NotAnElement||"),
            &mut s,
            ConfigOrigin::User
        )
        .is_err()
    );
}

#[test]
fn apply_statusline_empty_element_name_errors() {
    let mut s = default_settings();
    let err = write_global_for_test(
        "statusline",
        &text("Mode,,FileName||"),
        &mut s,
        ConfigOrigin::User,
    )
    .unwrap_err();
    assert!(err.contains("empty element name"), "got: {err}");
    assert!(
        write_global_for_test("statusline", &text("Mode,||"), &mut s, ConfigOrigin::User).is_err(),
        "a trailing comma leaves an empty name too"
    );
}

#[test]
fn value_names_offer_true_and_false_for_every_bool_field() {
    let names = |key| {
        SettingKey::named(key)
            .and_then(SettingKey::global)
            .unwrap()
            .value_names()
    };
    for key in [
        "mouse",
        "mouse-select",
        "popup-border",
        "pane-dividers",
        "insert-auto-pairs",
        "insert-select-on-exit",
        "comment-prefer-line",
        "indent-guides",
    ] {
        assert_eq!(
            names(key),
            ["true", "false"],
            "'{key}' should be a bool setting"
        );
    }
    for key in [
        "indent-style",
        "wrap-mode",
        "scroll-margin",
        "whitespace-newline",
    ] {
        assert_ne!(
            names(key),
            ["true", "false"],
            "'{key}' should not be a bool setting"
        );
    }
}
