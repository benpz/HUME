//! Comments through the key path: `G G`, its refusals, and the language
//! each selection resolves to; Enter, `o` and `O` continuing a comment,
//! `J` joining comment lines, and `:reflow` refilling them.

use super::*;

use hume_core::{
    BlockCommentTokens, ConfigOrigin, LanguageFields, LanguageIdentity, LineCommentTokens,
    WriteOutcome,
};

/// An editor over `src` whose buffer is a language named `name`, with
/// `line` and `block` configured as its comment tokens.
fn editor_in(src: &str, name: &str, line: &[&str], block: &[(&str, &str)]) -> Editor {
    let mut ed = editor_from(src);
    let id = define_language(&mut ed, name, line, block);
    let bid = ed.focused_buffer_id();
    ed.set_buffer_language(bid, Some(id)).expect_open();
    ed
}

/// Register a language named `name` with `line` and `block` configured as
/// its comment tokens, under a scripting host.
fn define_language(
    ed: &mut Editor,
    name: &str,
    line: &[&str],
    block: &[(&str, &str)],
) -> LanguageId {
    super::language::attach_host(ed, "");
    let languages = &mut ed.state.config.languages;
    let (id, _) = languages.register_identity_no_rebuild(
        name,
        LanguageIdentity::default(),
        ConfigOrigin::User,
    );
    let fields = LanguageFields {
        comment_tokens: (!line.is_empty()).then(|| LineCommentTokens::from_strs(line)),
        block_comment_tokens: (!block.is_empty()).then(|| BlockCommentTokens::from_pairs(block)),
        ..LanguageFields::default()
    };
    let outcomes = languages.configure_fields(id, fields, ConfigOrigin::User);
    assert!(
        outcomes
            .iter()
            .all(|&(_, outcome)| outcome == WriteOutcome::Applied),
        "{outcomes:?}"
    );
    id
}

/// The comment tokens every Rust fixture here declares.
const RUST_LINE_TOKENS: &[&str] = &["//", "///"];
const RUST_BLOCK_PAIRS: &[(&str, &str)] = &[("/*", "*/")];

fn rust_editor(src: &str) -> Editor {
    editor_in(src, "rust", RUST_LINE_TOKENS, RUST_BLOCK_PAIRS)
}

fn toggle(ed: &mut Editor) {
    ed.feed_keys([key('G'), key('G')]);
}

#[test]
fn g_g_comments_a_line_and_again_uncomments_it() {
    let mut ed = rust_editor("    -[f]>oo\n");

    toggle(&mut ed);
    assert_eq!(state(&ed), "    // -[f]>oo\n");

    toggle(&mut ed);
    assert_eq!(state(&ed), "    -[f]>oo\n");
}

#[test]
fn a_toggle_is_one_undo_step() {
    let mut ed = rust_editor("-[a]>\n");

    toggle(&mut ed);
    assert_eq!(state(&ed), "// -[a]>\n", "premise: the toggle edits");
    ed.handle_key(key('u'));

    assert_eq!(state(&ed), "-[a]>\n");
    assert!(!ed.doc().can_undo());
}

#[test]
fn dot_repeats_a_toggle() {
    let mut ed = rust_editor("-[a]>\nb\n");

    toggle(&mut ed);
    ed.feed_key(key('j'));
    ed.feed_key(key('.'));

    assert_eq!(ed.doc().text().to_string(), "// a\n// b\n");
}

#[test]
fn a_toggle_exits_extend() {
    let mut ed = rust_editor("-[a]>\n");
    ed.state.input.set_extend(true);

    toggle(&mut ed);

    assert_eq!(ed.state.mode(), Mode::Normal);
    assert_eq!(ed.doc().text().to_string(), "// a\n");
}

#[test]
fn a_selection_over_several_lines_takes_a_block_comment() {
    let mut ed = rust_editor("-[a\nb]>\n");

    toggle(&mut ed);

    assert_eq!(state(&ed), "/* -[a\nb]> */\n");
}

#[test]
fn prefer_line_comments_gives_each_line_a_line_comment() {
    let mut ed = rust_editor("-[a\nb]>\n");
    type_cmd(&mut ed, ":set buffer comment-prefer-line=true");

    toggle(&mut ed);

    assert_eq!(state(&ed), "// -[a\n// b]>\n");
}

#[test]
fn a_read_only_buffer_refuses_the_toggle() {
    let mut ed = rust_editor("-[a]>\n");
    ed.report(Severity::Warning, "test message");
    ed.execute_typed("messages", None).unwrap();
    assert!(ed.doc().is_read_only());
    let before = ed.doc().text().to_string();

    toggle(&mut ed);

    assert_eq!(ed.doc().text().to_string(), before);
    assert_eq!(status(&ed), read_only_refusal(&ed));
}

#[test]
fn a_buffer_without_a_language_refuses_the_toggle() {
    let mut ed = editor_from("-[a]>\n");

    toggle(&mut ed);

    assert_eq!(state(&ed), "-[a]>\n");
    assert_eq!(
        ed.state.status_msg.text(),
        Some("No comment tokens: buffer has no language")
    );
}

#[test]
fn a_language_without_comment_tokens_refuses_the_toggle() {
    let mut ed = editor_in("-[a]>\n", "plain", &[], &[]);

    toggle(&mut ed);

    assert_eq!(state(&ed), "-[a]>\n");
    assert_eq!(
        ed.state.status_msg.text(),
        Some("No comment tokens for language 'plain'")
    );
}

#[test]
fn a_span_holding_the_block_end_refuses_the_toggle_without_line_comments() {
    let mut ed = editor_in("-[a <!-- x -->\nb]>\n", "html", &[], &[("<!--", "-->")]);

    toggle(&mut ed);

    assert_eq!(state(&ed), "-[a <!-- x -->\nb]>\n");
    assert_eq!(
        ed.state.status_msg.text(),
        Some("Cannot comment: the text already holds the block comment end '-->'")
    );
}

#[test]
fn enter_in_a_comment_continues_it() {
    let mut ed = rust_editor("    // a-[b]>\n");

    ed.feed_keys([key('i'), key_enter()]);

    assert_eq!(state(&ed), "    // a\n    // -[b]>\n");
}

#[test]
fn o_on_a_comment_line_continues_it() {
    let mut ed = rust_editor("/// -[a]>\n");

    ed.feed_key(key('o'));

    assert_eq!(state(&ed), "/// a\n/// -[\n]>");
}

#[test]
fn shift_o_on_a_comment_line_continues_it_above() {
    let mut ed = rust_editor("  // -[a]>\n");

    ed.feed_key(key('O'));

    assert_eq!(state(&ed), "  // -[\n]>  // a\n");
}

#[test]
fn esc_on_an_untouched_continued_comment_drops_the_blank_after_its_token() {
    let mut ed = rust_editor("    // a-[\n]>");

    ed.feed_keys([key('i'), key_enter(), key_esc()]);

    assert_eq!(ed.doc().text().to_string(), "    // a\n    //\n");
}

#[test]
fn enter_on_an_untouched_continued_comment_drops_the_blank_after_its_token() {
    let mut ed = rust_editor("// a-[\n]>");

    ed.feed_keys([key('i'), key_enter(), key_enter()]);

    assert_eq!(state(&ed), "// a\n//\n// -[\n]>");
}

#[test]
fn esc_keeps_a_continued_comment_with_typed_text() {
    let mut ed = rust_editor("// a-[\n]>");

    ed.feed_keys([key('i'), key_enter(), key('b'), key(' '), key_esc()]);

    assert_eq!(ed.doc().text().to_string(), "// a\n// b \n");
}

#[test]
fn j_drops_the_joined_comment_lines_token_in_one_undo_step() {
    let mut ed = rust_editor("// -[a]>\n// b\n");

    ed.feed_key(key('J'));
    assert_eq!(state(&ed), "// a-[ ]>b\n");

    ed.handle_key(key('u'));
    assert_eq!(ed.doc().text().to_string(), "// a\n// b\n");
    assert!(!ed.doc().can_undo());
}

#[test]
fn without_a_language_j_keeps_the_comment_token_quietly() {
    let mut ed = editor_from("// -[a]>\n// b\n");

    ed.feed_key(key('J'));

    assert_eq!(state(&ed), "// a-[ ]>// b\n");
    assert_eq!(ed.state.status_msg.text(), None);
}

#[test]
fn without_a_language_enter_is_a_plain_break_quietly() {
    let mut ed = editor_from("// a-[b]>\n");

    ed.feed_keys([key('i'), key_enter()]);

    assert_eq!(state(&ed), "// a\n-[b]>\n");
    assert_eq!(ed.state.status_msg.text(), None);
}

#[test]
fn reflow_keeps_the_languages_comment_token_on_each_line() {
    let mut ed = rust_editor("-[// aa\n// bb cc dd]>\n");

    ed.execute_typed("reflow 8", None).unwrap();

    assert_eq!(state(&ed), "-[// aa bb\n// cc dd\n]>");
}

#[test]
fn reflow_never_starts_a_wrapped_line_with_the_languages_comment_token() {
    let mut ed = editor_in("-[Fix the crash, see #123]>\n", "git-commit", &["#"], &[]);

    ed.execute_typed("reflow 20", None).unwrap();

    assert_eq!(state(&ed), "-[Fix the crash,\nsee #123\n]>");
}

/// [`rust_editor`] with the rust fixture grammar attached and its first
/// parse drained, so the tree is current.
fn rust_grammar_editor(src: &str) -> Editor {
    test_fixtures::require_grammars(&["rust"]);
    let mut ed = editor_from(src);
    let rust = define_language(&mut ed, "rust", RUST_LINE_TOKENS, RUST_BLOCK_PAIRS);
    attach_fixture_grammar(&mut ed, "rust", "tree_sitter_rust");
    let bid = ed.focused_buffer_id();
    ed.set_buffer_language(bid, Some(rust)).expect_open();
    ed.reparse_stale_buffers();
    assert!(
        ed.doc().current_layers().is_some(),
        "premise: the buffer has a current tree"
    );
    ed
}

#[test]
fn enter_in_a_block_comment_continues_its_leader() {
    let mut ed = rust_grammar_editor("/*\n * a-[b]>\n */\n");

    ed.feed_keys([key('i'), key_enter()]);

    assert_eq!(state(&ed), "/*\n * a\n * -[b]>\n */\n");
}

#[test]
fn j_in_a_block_comment_drops_the_joined_lines_leader() {
    let mut ed = rust_grammar_editor("/*\n * -[a]>\n * b\n */\n");

    ed.feed_key(key('J'));

    assert_eq!(state(&ed), "/*\n * a-[ ]>b\n */\n");
}

#[test]
fn reflow_in_a_block_comment_keeps_the_leader_on_each_line() {
    let mut ed = rust_grammar_editor("/*\n-[ * aa bb cc]>\n */\n");

    ed.execute_typed("reflow 8", None).unwrap();

    assert_eq!(state(&ed), "/*\n-[ * aa bb\n * cc\n]> */\n");
}

#[test]
fn j_keeps_a_star_that_starts_a_line_of_code() {
    let mut ed = rust_grammar_editor("const Z: i32 = -[x]>\n    * y;\n");

    ed.feed_key(key('J'));

    assert_eq!(state(&ed), "const Z: i32 = x-[ ]>* y;\n");
}

#[test]
fn j_keeps_the_star_of_a_bullet_in_a_block_comment_without_leaders() {
    let mut ed = rust_grammar_editor("/*\n   Notes-[:]>\n   * first\n*/\n");

    ed.feed_key(key('J'));

    assert_eq!(state(&ed), "/*\n   Notes:-[ ]>* first\n*/\n");
}

#[test]
fn enter_continues_a_leader_in_a_buffer_without_a_grammar() {
    let mut ed = rust_editor("/*\n * a-[b]>\n */\n");

    ed.feed_keys([key('i'), key_enter()]);

    assert_eq!(state(&ed), "/*\n * a\n * -[b]>\n */\n");
}

#[test]
fn o_continues_a_leader_in_a_block_comment_edited_since_the_last_parse() {
    let mut ed = rust_grammar_editor("-[x]>\n/*\n * a\n */\n");
    ed.doc_mut().overrides.indent_smart = Some(false);
    ed.feed_keys([key('i'), key('y'), key_esc()]);
    let generation = ed.doc().text().generation();
    let syn = ed.doc().syntax.as_ref().expect("a rust buffer has syntax");
    assert!(
        !syn.is_current(generation),
        "premise: the tree is behind the text"
    );

    ed.feed_keys([key('j'), key('j'), key('o')]);

    assert_eq!(ed.doc().text().to_string(), "yx\n/*\n * a\n * \n */\n");
}
