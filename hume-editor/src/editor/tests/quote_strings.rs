// Editor-level tests for the quote pair `m i`/`m a` with a quote and `m s`
// select: a string literal the buffer's grammar parses, by its own
// delimiters, and elsewhere quotes paired on the line with a backslash rule. Requires
// the `rust`, `python`, `html`, `markdown` and `markdown.inline` grammar
// fixtures: run scripts/fetch-test-grammars.sh.

use super::injections_editor::marked_markdown_editor;
use super::structural::grammar_editor;
use super::*;

/// The `rust` grammar, with only its highlight query, attached to the
/// marker-DSL `source`, its initial parse drained.
fn rust_editor(source: &str) -> Editor {
    grammar_editor("rust", "tree_sitter_rust", &[], source)
}

#[test]
fn around_quote_in_plain_text_skips_a_backslash_escaped_quote() {
    let mut ed = editor_from("foo = 'surrounded -[w]>ith \\' character'\n");
    type_chars(&mut ed, "ma'");
    assert_eq!(state(&ed), "foo = -['surrounded with \\' character']>\n");
}

#[test]
fn around_quote_in_a_raw_string_closes_on_the_quote_after_a_backslash() {
    let mut ed = rust_editor("fn f() {\n    let s = r\"-[C]>:\\\"; let t = \"x\";\n}\n");
    type_chars(&mut ed, "ma\"");
    assert_eq!(
        state(&ed),
        "fn f() {\n    let s = r-[\"C:\\\"]>; let t = \"x\";\n}\n"
    );
}

#[test]
fn surround_select_in_a_raw_string_selects_its_own_quotes() {
    let mut ed = rust_editor("fn f() {\n    let s = r\"-[C]>:\\\"; let t = \"x\";\n}\n");
    type_chars(&mut ed, "ms\"");
    assert_eq!(
        state(&ed),
        "fn f() {\n    let s = r-{\"}>C:\\-[\"]>; let t = \"x\";\n}\n"
    );
}

#[test]
fn around_quote_in_a_raw_string_with_hashes_keeps_a_quote_inside() {
    let mut ed = rust_editor("fn f() {\n    let s = r#\"-[x]>\"y\"#;\n}\n");
    type_chars(&mut ed, "ma\"");
    assert_eq!(state(&ed), "fn f() {\n    let s = r#-[\"x\"y\"]>#;\n}\n");
}

/// The `python` grammar, with only its highlight query, attached to the
/// marker-DSL `source`, its initial parse drained.
fn python_editor(source: &str) -> Editor {
    grammar_editor("python", "tree_sitter_python", &[], source)
}

#[test]
fn inner_quote_in_a_triple_quoted_string_selects_its_content() {
    let mut ed = python_editor("s = \"\"\"a-[b]>c\"\"\"\n");
    type_chars(&mut ed, "mi\"");
    assert_eq!(state(&ed), "s = \"\"\"-[abc]>\"\"\"\n");
}

#[test]
fn around_quote_in_a_triple_quoted_string_selects_all_its_quotes() {
    let mut ed = python_editor("s = \"\"\"a-[b]>c\"\"\"\n");
    type_chars(&mut ed, "ma\"");
    assert_eq!(state(&ed), "s = -[\"\"\"abc\"\"\"]>\n");
}

#[test]
fn surround_select_in_a_triple_quoted_string_selects_each_run_of_quotes() {
    let mut ed = python_editor("s = \"\"\"a-[b]>c\"\"\"\n");
    type_chars(&mut ed, "ms\"");
    assert_eq!(state(&ed), "s = -{\"\"\"}>abc-[\"\"\"]>\n");
}

#[test]
fn inner_quote_on_a_docstring_s_middle_line_selects_its_lines() {
    let mut ed = python_editor("def f():\n    \"\"\"\n    -[d]>oc\n    \"\"\"\n");
    type_chars(&mut ed, "mi\"");
    assert_eq!(
        state(&ed),
        "def f():\n    \"\"\"-[\n    doc\n    ]>\"\"\"\n"
    );
}

#[test]
fn around_quote_in_a_python_raw_string_keeps_a_quote_after_a_backslash() {
    let mut ed = python_editor("pat = r\"\\\"(.-[*]>?)\\\"\"\n");
    type_chars(&mut ed, "ma\"");
    assert_eq!(state(&ed), "pat = r-[\"\\\"(.*?)\\\"\"]>\n");
}

#[test]
fn around_quote_in_a_grammar_string_takes_its_own_quotes_after_a_backslash() {
    let mut ed = grammar_editor(
        "html",
        "tree_sitter_html",
        &[],
        "<p title='-[a]>\\'b'></p>\n",
    );
    type_chars(&mut ed, "ma'");
    assert_eq!(state(&ed), "<p title=-['a\\']>b'></p>\n");
}

#[test]
fn around_quote_in_a_fence_of_an_unparsed_language_uses_the_backslash_rule() {
    let mut ed = marked_markdown_editor("```sh\necho \"-[a]>\\\"b\"\n```\n");
    type_chars(&mut ed, "ma\"");
    assert_eq!(state(&ed), "```sh\necho -[\"a\\\"b\"]>\n```\n");
}

#[test]
fn around_quote_in_two_fences_takes_each_fence_s_own_rule() {
    let mut ed = marked_markdown_editor(
        "```sh\necho \"-[a]>\\\"b\"\n```\n\n```rust\nfn f() { let s = r\"-{C}>:\\\"; }\n```\n",
    );
    type_chars(&mut ed, "ma\"");
    assert_eq!(
        state(&ed),
        "```sh\necho -[\"a\\\"b\"]>\n```\n\n```rust\nfn f() { let s = r-{\"C:\\\"}>; }\n```\n"
    );
}

#[test]
fn around_quote_extending_past_a_line_break_reads_the_next_line_s_strings() {
    let mut ed = rust_editor("fn f() {\n    let s = -[1;\n]>\"ab\";\n}\n");
    ed.handle_key(key('e'));
    type_chars(&mut ed, "ma\"");
    assert_eq!(state(&ed), "fn f() {\n    let s = -[1;\n\"ab\"]>;\n}\n");
}

#[test]
fn around_quote_reads_the_strings_of_each_cursor_s_line() {
    let mut ed = rust_editor(
        "fn f() {\n    let a = r\"-[C]>:\\\"; let b = \"x\";\n    let c = 0;\n    let d = r\"-{D}>:\\\"; let e = \"y\";\n}\n",
    );
    type_chars(&mut ed, "ma\"");
    assert_eq!(
        state(&ed),
        "fn f() {\n    let a = r-[\"C:\\\"]>; let b = \"x\";\n    let c = 0;\n    let d = r-{\"D:\\\"}>; let e = \"y\";\n}\n"
    );
}
