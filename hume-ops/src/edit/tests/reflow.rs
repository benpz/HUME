use super::super::*;
use super::{Comments, c_block_comments, html_comments};
use hume_core::{CommentTokens, LineCommentTokens};
use hume_editing::selection::{EditView, SelectionSet};
use hume_editing::text::BufferText;
use pretty_assertions::assert_eq;
use std::num::NonZeroUsize;
use test_fixtures::assert_state;

/// Reflow at `width` with tab stops every 4 columns, every line seeing
/// `comments`.
fn reflow_with(
    text: BufferText,
    sels: SelectionSet,
    width: usize,
    comments: Comments<'_>,
) -> Edited {
    let sites = comments.resolve(reflow_comment_sites(EditView::bind(&text, &sels)), &text);
    let opts = ReflowOpts {
        width: NonZeroUsize::new(width).expect("a test width is positive"),
        tab_width: 4,
    };
    reflow_lines(test_fixtures::testing::state(text, sels), &sites, opts)
}

/// Reflow at `width` in a language without comments.
pub(super) fn reflow(text: BufferText, sels: SelectionSet, width: usize) -> Edited {
    reflow_with(text, sels, width, Comments::None)
}

/// Reflow at `width` in a language whose line comment tokens are `tokens`.
fn reflow_in_tokens(text: BufferText, sels: SelectionSet, width: usize, tokens: &[&str]) -> Edited {
    let tokens = LineCommentTokens::from_strs(tokens);
    reflow_with(
        text,
        sels,
        width,
        Comments::Tokens(CommentTokens::Line(&tokens)),
    )
}

/// Reflow at `width` in a language whose line comment tokens are `//`,
/// `///` and `//!`.
fn reflow_in_comments(text: BufferText, sels: SelectionSet, width: usize) -> Edited {
    reflow_in_tokens(text, sels, width, &["//", "///", "//!"])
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

#[test]
fn a_repeated_comment_token_joins_lines_whole() {
    assert_state!(
        "-[;; aa\n;; bb]>\n",
        |(text, sels)| reflow_in_tokens(text, sels, 20, &[";"]),
        "-[;; aa bb\n]>"
    );
}

#[test]
fn a_repeated_comment_token_starts_every_wrapped_line() {
    assert_state!(
        "-[;; aa bb cc]>\n",
        |(text, sels)| reflow_in_tokens(text, sels, 6, &[";"]),
        "-[;; aa\n;; bb\n;; cc\n]>"
    );
}

#[test]
fn a_token_with_its_last_character_repeated_is_kept_whole() {
    assert_state!(
        "-[/// aa bb]>\n",
        |(text, sels)| reflow_in_tokens(text, sels, 7, &["//"]),
        "-[/// aa\n/// bb\n]>"
    );
}

/// Reflow at `width` in a language whose only comments are `/* */` blocks.
fn reflow_in_block_comment(text: BufferText, sels: SelectionSet, width: usize) -> Edited {
    reflow_with(text, sels, width, c_block_comments())
}

#[test]
fn block_comment_leader_lines_join_and_wrap_with_the_leader() {
    assert_state!(
        "/*\n-[ * aa\n * bb cc]>\n",
        |(text, sels)| reflow_in_block_comment(text, sels, 8),
        "/*\n-[ * aa bb\n * cc\n]>"
    );
}

#[test]
fn a_line_holding_only_a_block_comment_leader_separates_paragraphs() {
    assert_state!(
        "/*\n-[ * aa\n *\n * bb\n * cc]>\n",
        |(text, sels)| reflow_in_block_comment(text, sels, 20),
        "/*\n-[ * aa\n *\n * bb cc\n]>"
    );
}

#[test]
fn a_list_item_after_a_block_comment_leader_wraps_under_its_text() {
    assert_state!(
        "/*\n-[ * - aa bb]>\n",
        |(text, sels)| reflow_in_block_comment(text, sels, 8),
        "/*\n-[ * - aa\n *   bb\n]>"
    );
}

#[test]
fn star_lines_under_a_line_of_text_in_a_comment_stay_list_items() {
    assert_state!(
        "/*\n   Notes:\n-[   * aa\n   * bb]>\n*/\n",
        |(text, sels)| reflow_in_block_comment(text, sels, 20),
        "/*\n   Notes:\n-[   * aa\n   * bb]>\n*/\n"
    );
}

#[test]
fn bullets_in_a_comment_whose_start_has_no_star_stay_list_items() {
    assert_state!(
        "<!--\n-[* aa\n* bb]>\n-->\n",
        |(text, sels)| reflow_with(text, sels, 20, html_comments()),
        "<!--\n-[* aa\n* bb]>\n-->\n"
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
fn a_number_of_nine_digits_marks_a_list_item() {
    assert_state!(
        "-[aa\n123456789. bb]>\n",
        |(text, sels)| reflow(text, sels, 40),
        "-[aa\n123456789. bb]>\n"
    );
}

#[test]
fn a_number_of_ten_digits_is_text() {
    assert_state!(
        "-[aa\n1234567890. bb]>\n",
        |(text, sels)| reflow(text, sels, 40),
        "-[aa 1234567890. bb\n]>"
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
fn a_heading_marker_never_starts_a_wrapped_line() {
    assert_state!(
        "-[aaaa # bb]>\n",
        |(text, sels)| reflow(text, sels, 5),
        "-[aaaa #\nbb\n]>"
    );
}

#[test]
fn a_heading_separates_paragraphs_and_stays() {
    assert_state!(
        "-[## Title\naa\nbb]>\n",
        |(text, sels)| reflow(text, sels, 20),
        "-[## Title\naa bb\n]>"
    );
}

#[test]
fn a_heading_wider_than_the_width_stays_whole() {
    assert_state!(
        "-[# aa bb cc]>\n",
        |(text, sels)| reflow(text, sels, 5),
        "-[# aa bb cc]>\n"
    );
}

#[test]
fn seven_hashes_are_not_a_heading() {
    assert_state!(
        "-[aa\n####### bb]>\n",
        |(text, sels)| reflow(text, sels, 20),
        "-[aa ####### bb\n]>"
    );
}

#[test]
fn a_word_starting_with_a_comment_token_never_starts_a_wrapped_line() {
    assert_state!(
        "-[aaaa #123]>\n",
        |(text, sels)| reflow_in_tokens(text, sels, 5, &["#"]),
        "-[aaaa #123]>\n"
    );
}

#[test]
fn a_word_never_repeats_a_comment_marker_written_without_a_blank() {
    assert_state!(
        "-[//aa bb /cc]>\n",
        |(text, sels)| reflow_in_tokens(text, sels, 7, &["//"]),
        "-[//aa\n//bb /cc\n]>"
    );
}

#[test]
fn a_word_never_lengthens_a_comment_marker_written_without_a_blank() {
    assert_state!(
        "-[//aa bb !cc]>\n",
        |(text, sels)| reflow_in_comments(text, sels, 7),
        "-[//aa\n//bb !cc\n]>"
    );
}

#[test]
fn a_dash_before_a_no_break_space_never_starts_a_wrapped_line() {
    assert_state!(
        "-[aaaa -\u{a0}b]>\n",
        |(text, sels)| reflow(text, sels, 5),
        "-[aaaa -\u{a0}b]>\n"
    );
}

#[test]
fn a_quote_marker_word_never_starts_a_wrapped_line() {
    assert_state!(
        "-[aa bb > cc]>\n",
        |(text, sels)| reflow(text, sels, 5),
        "-[aa\nbb >\ncc\n]>"
    );
}

#[test]
fn a_numbered_marker_word_never_starts_a_wrapped_line() {
    assert_state!(
        "-[aa bb 1. cc]>\n",
        |(text, sels)| reflow(text, sels, 5),
        "-[aa\nbb 1.\ncc\n]>"
    );
}

#[test]
fn a_tab_between_words_splits_them() {
    assert_state!(
        "-[aa\tbb]>\n",
        |(text, sels)| reflow(text, sels, 3),
        "-[aa\nbb\n]>"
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
fn a_primary_in_an_unchanged_region_after_a_changed_one_stays_primary() {
    assert_state!(
        "-{aa bb}>\n-[c]>c\n",
        |(text, sels)| reflow(text, sels, 2),
        "-{aa\nbb\n}>-[c]>c\n"
    );
}

#[test]
fn text_that_already_fits_comes_back_unchanged() {
    let (text, sels) = test_fixtures::testing::parse_state("-[aa bb\ncc]>\n");
    assert!(
        reflow_with(text, sels, 5, Comments::None)
            .changes()
            .is_identity()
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
fn a_cursor_reads_only_its_own_line() {
    assert_eq!(reflow_sites("a\n  -[b]>\nc\n"), [4]);
}
