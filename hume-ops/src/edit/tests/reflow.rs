use super::super::*;
use super::Comments;
use hume_core::{CommentTokens, LineCommentTokens};
use hume_editing::selection::{EditView, SelectionSet};
use hume_editing::text::BufferText;
use pretty_assertions::assert_eq;
use std::num::NonZeroUsize;
use test_fixtures::assert_state;

/// Reflow at `width` with tab stops every `tab_width` columns, every line
/// seeing `comments`.
fn reflow_with(
    text: BufferText,
    sels: SelectionSet,
    width: usize,
    tab_width: u8,
    comments: Comments<'_>,
) -> Result<Edited, ReflowRefusal> {
    let sites = comments.resolve(reflow_comment_sites(EditView::bind(&text, &sels)), &text);
    let opts = ReflowOpts {
        width: NonZeroUsize::new(width).expect("a test width is positive"),
        tab_width,
    };
    reflow_lines(test_fixtures::testing::state(text, sels), &sites, opts)
}

/// Reflow at `width` in a language without comments.
fn reflow(text: BufferText, sels: SelectionSet, width: usize) -> Edited {
    reflow_with(text, sels, width, 4, Comments::None).expect("the text changes")
}

/// Reflow at `width` in a language whose line comment tokens are `//`,
/// `///` and `//!`.
fn reflow_in_comments(text: BufferText, sels: SelectionSet, width: usize) -> Edited {
    let tokens = LineCommentTokens::from_strs(&["//", "///", "//!"]);
    reflow_with(
        text,
        sels,
        width,
        4,
        Comments::Line(CommentTokens::Line(&tokens)),
    )
    .expect("the text changes")
}

// ── Filling ────────────────────────────────────────────────────────────────

#[test]
fn a_long_line_wraps_at_the_width() {
    assert_state!(
        "-[aaa bbb ccc ddd]>\n",
        |(text, sels)| reflow(text, sels, 7),
        "-[aaa bbb\nccc ddd\n]>"
    );
}

#[test]
fn short_lines_join_up_to_the_width() {
    assert_state!(
        "-[aa\nbb\ncc]>\n",
        |(text, sels)| reflow(text, sels, 10),
        "-[aa bb cc\n]>"
    );
}

#[test]
fn runs_of_spaces_between_words_become_one() {
    assert_state!(
        "-[aa   bb]>\n",
        |(text, sels)| reflow(text, sels, 20),
        "-[aa bb\n]>"
    );
}

#[test]
fn a_word_wider_than_the_width_sits_alone_unbroken() {
    assert_state!(
        "-[aa bbbbbbbbbb cc]>\n",
        |(text, sels)| reflow(text, sels, 5),
        "-[aa\nbbbbbbbbbb\ncc\n]>"
    );
}

#[test]
fn a_no_break_space_does_not_split_a_word() {
    assert_state!(
        "-[aa b\u{a0}b]>\n",
        |(text, sels)| reflow(text, sels, 3),
        "-[aa\nb\u{a0}b\n]>"
    );
}

#[test]
fn wide_characters_count_two_columns() {
    assert_state!(
        "-[日本 語 aa]>\n",
        |(text, sels)| reflow(text, sels, 6),
        "-[日本\n語 aa\n]>"
    );
}

#[test]
fn a_tab_in_the_prefix_advances_to_the_next_tab_stop() {
    // At tab width 4 "\taa bb" spans 9 columns; at 8 it would span 13.
    assert_state!(
        "-[\taa bb cc]>\n",
        |(text, sels)| reflow(text, sels, 9),
        "-[\taa bb\n\tcc\n]>"
    );
}

// ── Paragraphs and prefixes ────────────────────────────────────────────────

#[test]
fn a_blank_line_separates_paragraphs_and_stays() {
    assert_state!(
        "-[aa\nbb\n\ncc\ndd]>\n",
        |(text, sels)| reflow(text, sels, 10),
        "-[aa bb\n\ncc dd\n]>"
    );
}

#[test]
fn a_one_line_paragraph_continues_at_its_own_indent() {
    assert_state!(
        "-[  aa bb cc]>\n",
        |(text, sels)| reflow(text, sels, 7),
        "-[  aa bb\n  cc\n]>"
    );
}

#[test]
fn continuation_lines_take_the_second_lines_indent() {
    assert_state!(
        "-[- aa bb\n  cc dd ee]>\n",
        |(text, sels)| reflow(text, sels, 8),
        "-[- aa bb\n  cc dd\n  ee\n]>"
    );
}

#[test]
fn comment_lines_keep_their_token() {
    assert_state!(
        "-[// aa\n// bb cc dd]>\n",
        |(text, sels)| reflow_in_comments(text, sels, 8),
        "-[// aa bb\n// cc dd\n]>"
    );
}

#[test]
fn an_indented_comment_keeps_its_indent_and_token() {
    assert_state!(
        "-[    // aa bb\n    // cc]>\n",
        |(text, sels)| reflow_in_comments(text, sels, 15),
        "-[    // aa bb cc\n]>"
    );
}

#[test]
fn a_comment_line_holding_only_its_token_separates_paragraphs() {
    assert_state!(
        "-[// aa\n//\n// bb\n// cc]>\n",
        |(text, sels)| reflow_in_comments(text, sels, 20),
        "-[// aa\n//\n// bb cc\n]>"
    );
}

#[test]
fn code_after_a_comment_starts_a_new_paragraph() {
    assert_state!(
        "-[// aa\n// bb\ncc\ndd]>\n",
        |(text, sels)| reflow_in_comments(text, sels, 20),
        "-[// aa bb\ncc dd\n]>"
    );
}

#[test]
fn a_different_comment_token_starts_a_new_paragraph() {
    assert_state!(
        "-[/// aa\n/// bb\n// cc]>\n",
        |(text, sels)| reflow_in_comments(text, sels, 20),
        "-[/// aa bb\n// cc\n]>"
    );
}

/// Reflow at `width` in a language whose one line comment token is `token`.
fn reflow_in_token(text: BufferText, sels: SelectionSet, width: usize, token: &str) -> Edited {
    let tokens = LineCommentTokens::from_strs(&[token]);
    reflow_with(
        text,
        sels,
        width,
        4,
        Comments::Line(CommentTokens::Line(&tokens)),
    )
    .expect("the text changes")
}

#[test]
fn a_repeated_comment_token_joins_lines_whole() {
    assert_state!(
        "-[;; aa\n;; bb]>\n",
        |(text, sels)| reflow_in_token(text, sels, 20, ";"),
        "-[;; aa bb\n]>"
    );
}

#[test]
fn a_repeated_comment_token_starts_every_wrapped_line() {
    assert_state!(
        "-[;; aa bb cc]>\n",
        |(text, sels)| reflow_in_token(text, sels, 6, ";"),
        "-[;; aa\n;; bb\n;; cc\n]>"
    );
}

#[test]
fn a_token_with_its_last_character_repeated_is_kept_whole() {
    assert_state!(
        "-[/// aa bb]>\n",
        |(text, sels)| reflow_in_token(text, sels, 7, "//"),
        "-[/// aa\n/// bb\n]>"
    );
}

/// Reflow at `width` in a language without line comments, every line
/// inside a block comment.
fn reflow_in_block_comment(text: BufferText, sels: SelectionSet, width: usize) -> Edited {
    reflow_with(text, sels, width, 4, Comments::InBlock).expect("the text changes")
}

#[test]
fn block_comment_leader_lines_join_and_wrap_with_the_leader() {
    assert_state!(
        "-[ * aa\n * bb cc]>\n",
        |(text, sels)| reflow_in_block_comment(text, sels, 8),
        "-[ * aa bb\n * cc\n]>"
    );
}

#[test]
fn a_line_holding_only_a_block_comment_leader_separates_paragraphs() {
    assert_state!(
        "-[ * aa\n *\n * bb\n * cc]>\n",
        |(text, sels)| reflow_in_block_comment(text, sels, 20),
        "-[ * aa\n *\n * bb cc\n]>"
    );
}

#[test]
fn a_list_item_after_a_block_comment_leader_wraps_under_its_text() {
    assert_state!(
        "-[ * - aa bb]>\n",
        |(text, sels)| reflow_in_block_comment(text, sels, 8),
        "-[ * - aa\n *   bb\n]>"
    );
}

// ── Lists and quotes ───────────────────────────────────────────────────────

#[test]
fn list_items_stay_apart() {
    assert_state!(
        "-[- aa\n* bb\n+ cc   dd]>\n",
        |(text, sels)| reflow(text, sels, 20),
        "-[- aa\n* bb\n+ cc dd\n]>"
    );
}

#[test]
fn a_one_line_list_item_wraps_under_its_text() {
    assert_state!(
        "-[- aa bb cc]>\n",
        |(text, sels)| reflow(text, sels, 7),
        "-[- aa bb\n  cc\n]>"
    );
}

#[test]
fn numbered_list_items_stay_apart_and_wrap_under_their_text() {
    assert_state!(
        "-[1. aa bb\n2) cc dd]>\n",
        |(text, sels)| reflow(text, sels, 7),
        "-[1. aa\n   bb\n2) cc\n   dd\n]>"
    );
}

#[test]
fn list_items_in_a_comment_stay_apart() {
    assert_state!(
        "-[/// - aa\n/// - bb cc]>\n",
        |(text, sels)| reflow_in_comments(text, sels, 9),
        "-[/// - aa\n/// - bb\n///   cc\n]>"
    );
}

#[test]
fn a_list_item_after_text_starts_a_new_paragraph() {
    assert_state!(
        "-[aa\nbb\n- cc\ndd]>\n",
        |(text, sels)| reflow(text, sels, 20),
        "-[aa bb\n- cc dd\n]>"
    );
}

#[test]
fn quoted_lines_join_as_a_quote() {
    assert_state!(
        "-[> aa\n> bb\n> cc dd]>\n",
        |(text, sels)| reflow(text, sels, 8),
        "-[> aa bb\n> cc dd\n]>"
    );
}

#[test]
fn a_change_of_quote_depth_starts_a_new_paragraph() {
    assert_state!(
        "-[> aa\n> > bb\n>> cc]>\n",
        |(text, sels)| reflow(text, sels, 20),
        "-[> aa\n> > bb cc\n]>"
    );
}

#[test]
fn a_line_holding_only_a_quote_marker_separates_paragraphs() {
    assert_state!(
        "-[> aa\n>\n> bb\n> cc]>\n",
        |(text, sels)| reflow(text, sels, 20),
        "-[> aa\n>\n> bb cc\n]>"
    );
}

#[test]
fn a_greater_than_sign_followed_by_text_is_not_a_quote() {
    assert_state!(
        "-[aa\n>= bb]>\n",
        |(text, sels)| reflow(text, sels, 20),
        "-[aa >= bb\n]>"
    );
}

#[test]
fn a_spaced_dash_never_starts_a_wrapped_line() {
    assert_state!(
        "-[aa bb - cc]>\n",
        |(text, sels)| reflow(text, sels, 5),
        "-[aa\nbb -\ncc\n]>"
    );
}

#[test]
fn a_form_feed_does_not_split_a_word() {
    assert_state!(
        "-[aa\u{c}bb cc]>\n",
        |(text, sels)| reflow(text, sels, 3),
        "-[aa\u{c}bb\ncc\n]>"
    );
}

// ── Selections ─────────────────────────────────────────────────────────────

#[test]
fn a_cursor_reflows_only_its_own_line() {
    assert_state!(
        "aa\n-[b]>b cc\ndd\n",
        |(text, sels)| reflow(text, sels, 2),
        "aa\n-[bb\ncc\n]>dd\n"
    );
}

#[test]
fn two_selections_reflow_as_two_regions() {
    assert_state!(
        "-{aa\nbb}>\ncc\n-[dd\nee]>\n",
        |(text, sels)| reflow(text, sels, 20),
        "-{aa bb\n}>cc\n-[dd ee\n]>"
    );
}

#[test]
fn selections_sharing_a_line_reflow_as_one_region() {
    assert_state!(
        "-{a}>a b-[b]>\n",
        |(text, sels)| reflow(text, sels, 2),
        "-[aa\nbb\n]>"
    );
}

#[test]
fn a_region_that_already_fits_keeps_its_selection() {
    assert_state!(
        "-{a}>a\n-[bb cc]>\n",
        |(text, sels)| reflow(text, sels, 2),
        "-{a}>a\n-[bb\ncc\n]>"
    );
}

#[test]
fn text_that_already_fits_is_refused() {
    // Applying an identity edit would still record an undo step and mark a
    // clean buffer modified.
    let (text, sels) = test_fixtures::testing::parse_state("-[aa bb\ncc]>\n");
    assert_eq!(
        reflow_with(text, sels, 5, 4, Comments::None).err(),
        Some(ReflowRefusal::AlreadyReflowed)
    );
}

// ── reflow_comment_sites ───────────────────────────────────────────────────

/// The char offsets of the sites `marked`'s selections read a token at.
fn reflow_sites(marked: &str) -> Vec<usize> {
    let (text, sels) = test_fixtures::testing::parse_state(marked);
    reflow_comment_sites(EditView::bind(&text, &sels))
        .positions()
        .iter()
        .map(|site| site.offset().index())
        .collect()
}

#[test]
fn a_selection_reads_every_line_it_touches_at_its_indent_end() {
    assert_eq!(reflow_sites("-[a\n  b]>\nc\n"), [0, 4]);
}

#[test]
fn only_a_leader_candidate_is_asked_whether_it_lies_in_a_comment() {
    let (text, sels) = test_fixtures::testing::parse_state("-[aa\n * bb\n *x\n */\n// cc]>\n");
    let tokens = LineCommentTokens::from_strs(&["//"]);
    let mut asked = Vec::new();
    reflow_comment_sites(EditView::bind(&text, &sels)).resolve(
        &text,
        |_| Some(CommentTokens::Line(&tokens)),
        |site| {
            asked.push(site.offset().index());
            true
        },
    );
    assert_eq!(asked, [4]);
}

#[test]
fn a_cursor_reads_only_its_own_line() {
    assert_eq!(reflow_sites("a\n  -[b]>\nc\n"), [4]);
}
