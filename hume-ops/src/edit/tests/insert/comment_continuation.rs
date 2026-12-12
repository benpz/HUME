//! A line break inside a comment continues it.

use super::*;

// ── Comment continuation ──────────────────────────────────────────────

fn comment_break(text: BufferText, sels: SelectionSet) -> Edited {
    break_in_comments(text, sels, LineBreak::AtCursor, None, &mut Vec::new())
}

#[test]
fn line_break_in_a_comment_continues_it() {
    assert_state!(
        "    // ab-[c]>d\n",
        |(text, sels)| comment_break(text, sels),
        "    // ab\n    // -[c]>d\n"
    );
}

#[test]
fn line_break_at_a_comment_lines_end_continues_it() {
    assert_state!(
        "// a-[\n]>",
        |(text, sels)| comment_break(text, sels),
        "// a\n// -[\n]>"
    );
}

#[test]
fn line_break_continues_the_longest_token() {
    assert_state!(
        "/// a-[b]>\n",
        |(text, sels)| comment_break(text, sels),
        "/// a\n/// -[b]>\n"
    );
}

#[test]
fn line_break_copies_the_blanks_after_the_token() {
    assert_state!(
        "//   x-[y]>\n",
        |(text, sels)| comment_break(text, sels),
        "//   x\n//   -[y]>\n"
    );
}

#[test]
fn line_break_copies_the_blanks_after_the_token_up_to_the_cursor() {
    assert_state!(
        "// -[ ]> x\n",
        |(text, sels)| comment_break(text, sels),
        "// \n// -[ ]> x\n"
    );
}

#[test]
fn line_break_right_after_the_token_continues_it_bare() {
    assert_state!(
        "//-[x]>y\n",
        |(text, sels)| comment_break(text, sels),
        "//\n//-[x]>y\n"
    );
}

#[test]
fn line_break_before_the_token_is_plain() {
    assert_state!(
        "  -[/]>/ a\n",
        |(text, sels)| comment_break(text, sels),
        "  \n  -[/]>/ a\n"
    );
}

#[test]
fn line_break_inside_the_token_is_plain() {
    assert_state!(
        "/-[/]> a\n",
        |(text, sels)| comment_break(text, sels),
        "/\n-[/]> a\n"
    );
}

#[test]
fn line_break_in_a_comment_after_code_is_plain() {
    assert_state!(
        "x; // a-[b]>\n",
        |(text, sels)| comment_break(text, sels),
        "x; // a\n-[b]>\n"
    );
}

#[test]
fn line_break_in_a_comment_keeps_its_indent_without_asking() {
    let mut asked = Vec::new();
    assert_state!(
        "    // a-[b]>\n",
        |(text, sels)| break_in_comments(
            text,
            sels,
            LineBreak::AtCursor,
            indent(8, true),
            &mut asked
        ),
        "    // a\n    // -[b]>\n"
    );
    assert!(asked.is_empty(), "asked about {asked:?}");
}

#[test]
fn line_break_over_a_selection_in_a_comment_continues_it() {
    assert_state!(
        "// a-[bc]>d\n",
        |(text, sels)| comment_break(text, sels),
        "// a\n// -[d]>\n"
    );
}

#[test]
fn line_break_continues_each_cursors_comment() {
    assert_state!(
        "// a-{b}>\n/// c-[d]>\n",
        |(text, sels)| comment_break(text, sels),
        "// a\n// -{b}>\n/// c\n/// -[d]>\n"
    );
}

#[test]
fn line_break_above_a_comment_line_copies_its_prefix() {
    assert_state!(
        "  //  -[a]>\n",
        |(text, sels)| break_in_comments(text, sels, LineBreak::AboveLine, None, &mut Vec::new()),
        "  //  -[\n]>  //  a\n"
    );
}

/// [`break_with_tokens`] at the cursor in a language whose one line comment
/// token is `;`.
fn semicolon_break(text: BufferText, sels: SelectionSet) -> Edited {
    let tokens = LineCommentTokens::from_strs(&[";"]);
    break_with_tokens(
        text,
        sels,
        LineBreak::AtCursor,
        CommentTokens::Line(&tokens),
    )
}

#[test]
fn line_break_continues_a_repeated_token_whole() {
    assert_state!(
        ";; a-[b]>\n",
        |(text, sels)| semicolon_break(text, sels),
        ";; a\n;; -[b]>\n"
    );
}

#[test]
fn line_break_inside_a_repeated_token_is_plain() {
    assert_state!(
        ";-[;]> a\n",
        |(text, sels)| semicolon_break(text, sels),
        ";\n-[;]> a\n"
    );
}

/// [`break_in`] at `place` with `comments`, nothing owned and no pairs.
fn break_with_comments(
    text: BufferText,
    sels: SelectionSet,
    place: LineBreak,
    comments: Comments<'_>,
) -> Edited {
    break_in(text, sels, place, &[], &[], comments, |_| None)
}

#[test]
fn line_break_continues_a_block_comment_leader() {
    assert_state!(
        "/*\n * a-[b]>\n",
        |(text, sels)| break_with_comments(text, sels, LineBreak::AtCursor, c_block_comments()),
        "/*\n * a\n * -[b]>\n"
    );
}

#[test]
fn line_break_above_a_block_comment_leader_copies_it() {
    assert_state!(
        "/*\n * -[a]>\n",
        |(text, sels)| break_with_comments(text, sels, LineBreak::AboveLine, c_block_comments()),
        "/*\n * -[\n]> * a\n"
    );
}

#[test]
fn line_break_after_a_star_outside_a_comment_is_plain() {
    assert_state!(
        " * a-[b]>\n",
        |(text, sels)| break_with_comments(text, sels, LineBreak::AtCursor, Comments::None),
        " * a\n -[b]>\n"
    );
}

#[test]
fn line_break_after_a_block_comment_end_is_plain() {
    assert_state!(
        "/*\n */-[\n]>",
        |(text, sels)| break_with_comments(text, sels, LineBreak::AtCursor, c_block_comments()),
        "/*\n */\n -[\n]>"
    );
}

#[test]
fn line_break_after_a_bullet_in_a_comment_whose_start_has_no_star_is_plain() {
    assert_state!(
        "<!--\n* a-[b]>\n",
        |(text, sels)| break_with_comments(text, sels, LineBreak::AtCursor, html_comments()),
        "<!--\n* a\n-[b]>\n"
    );
}

#[test]
fn line_break_above_a_code_line_copies_its_indent() {
    assert_state!(
        "  -[x]>; // a\n",
        |(text, sels)| break_in_comments(text, sels, LineBreak::AboveLine, None, &mut Vec::new()),
        "  -[\n]>  x; // a\n"
    );
}

/// [`break_in`] with `tokens`, nothing owned and no pairs.
fn break_with_tokens(
    text: BufferText,
    sels: SelectionSet,
    place: LineBreak,
    tokens: CommentTokens<'_>,
) -> Edited {
    break_with_comments(text, sels, place, Comments::Tokens(tokens))
}

/// [`break_with_tokens`] with `line` and `block` comment tokens.
fn break_with_both(
    text: BufferText,
    sels: SelectionSet,
    place: LineBreak,
    line: &[&str],
    block: &[(&str, &str)],
) -> Edited {
    let line = LineCommentTokens::from_strs(line);
    let block = BlockCommentTokens::from_pairs(block);
    break_with_tokens(text, sels, place, CommentTokens::Both(&line, &block))
}

/// [`break_with_both`] in CMake, whose `#[[` block opener starts with its
/// `#` line token.
fn cmake_break(text: BufferText, sels: SelectionSet, place: LineBreak) -> Edited {
    break_with_both(text, sels, place, &["#"], &[("#[[", "]]")])
}

/// [`break_with_tokens`] at the cursor in a language whose line comment
/// token is `#`.
fn sh_break(text: BufferText, sels: SelectionSet) -> Edited {
    let line = LineCommentTokens::from_strs(&["#"]);
    break_with_tokens(text, sels, LineBreak::AtCursor, CommentTokens::Line(&line))
}

#[test]
fn line_break_after_a_block_comment_opener_does_not_continue_it() {
    assert_state!(
        "  #[[ a-[\n]>",
        |(text, sels)| cmake_break(text, sels, LineBreak::AtCursor),
        "  #[[ a\n  -[\n]>"
    );
}

#[test]
fn line_break_above_a_block_comment_opener_does_not_continue_it() {
    assert_state!(
        "  #[[ -[a]>\n",
        |(text, sels)| cmake_break(text, sels, LineBreak::AboveLine),
        "  -[\n]>  #[[ a\n"
    );
}

#[test]
fn line_break_continues_a_line_token_longer_than_a_block_opener_prefix() {
    assert_state!(
        "--- a-[\n]>",
        |(text, sels)| break_with_both(
            text,
            sels,
            LineBreak::AtCursor,
            &["--", "---"],
            &[("--[[", "--]]")]
        ),
        "--- a\n--- -[\n]>"
    );
}

#[test]
fn line_break_at_the_end_of_a_shebang_does_not_continue_it() {
    assert_state!(
        "#!/bin/sh-[\n]>",
        |(text, sels)| sh_break(text, sels),
        "#!/bin/sh\n-[\n]>"
    );
}

#[test]
fn line_break_continues_a_comment_starting_with_a_bang_below_the_first_line() {
    assert_state!(
        "x\n#!a-[\n]>",
        |(text, sels)| sh_break(text, sels),
        "x\n#!a\n#-[\n]>"
    );
}

// ── line_break_comment_sites ───────────────────────────────────────────

#[test]
fn line_break_sites_are_the_indent_ends_of_non_blank_lines() {
    let (text, sels) = test_fixtures::testing::parse_state("  a-{b}>\n-[\n]>x\n");
    let sites: Vec<usize> = line_break_comment_sites(EditView::bind(&text, &sels))
        .positions()
        .iter()
        .map(|site| site.offset().index())
        .collect();
    assert_eq!(sites, [2]);
}
