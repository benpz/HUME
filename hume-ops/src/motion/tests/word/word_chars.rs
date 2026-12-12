//! Configured extra word characters.

use super::*;

#[test]
fn w_treats_extra_word_char_as_part_of_the_word() {
    // With '-' configured as a word char, "foo-bar" is one word: `w` from
    // its start jumps straight past it to "baz", not to the '-' or "bar".
    let ctx = WordCtx::bare(MotionMode::Move).with_chars(WordChars::new("-"));
    assert_state!(
        "-[f]>oo-bar baz\n",
        |(text, sels)| cmd_select_next_word(test_fixtures::testing::state(text, sels), 1, ctx),
        "foo-bar -[baz]>\n"
    );
}

#[test]
fn b_treats_extra_word_char_as_part_of_the_word() {
    let ctx = WordCtx::bare(MotionMode::Move).with_chars(WordChars::new("-"));
    assert_state!(
        "foo-bar -[b]>az\n",
        |(text, sels)| cmd_select_prev_word(test_fixtures::testing::state(text, sels), 1, ctx),
        "-[foo-bar]> baz\n"
    );
}

#[test]
fn w_around_composes_with_extra_word_chars() {
    // `whitespace` (word-selects-whitespace) and `chars` are independent fields
    // on the same ctx, and both apply together.
    let ctx = WordCtx::before(MotionMode::Move).with_chars(WordChars::new("-"));
    assert_state!(
        "-[x]> foo-bar\n",
        |(text, sels)| cmd_select_next_word(test_fixtures::testing::state(text, sels), 1, ctx),
        "x-[ foo-bar]>\n"
    );
}

#[test]
fn uppercase_word_is_unaffected_by_extra_word_chars() {
    // W already merges Word and Punctuation via `is_uppercase_word_boundary`,
    // so a hyphen is already inside the same WORD with or without it also
    // being a configured word char. The result must be identical.
    let with_chars = WordCtx::bare(MotionMode::Move).with_chars(WordChars::new("-"));
    let without_chars = WordCtx::bare(MotionMode::Move);
    assert_state!(
        "-[f]>oo-bar baz\n",
        |(text, sels)| cmd_select_next_uppercase_word(
            test_fixtures::testing::state(text, sels),
            1,
            with_chars
        ),
        "foo-bar -[baz]>\n"
    );
    assert_state!(
        "-[f]>oo-bar baz\n",
        |(text, sels)| cmd_select_next_uppercase_word(
            test_fixtures::testing::state(text, sels),
            1,
            without_chars
        ),
        "foo-bar -[baz]>\n"
    );
}

#[test]
fn word_chars_does_not_split_a_combining_grapheme_cluster() {
    // "café-bar" where é = e + U+0301 (combining acute), '-' configured as a
    // word char. The scan must still step by grapheme boundary and classify
    // only each cluster's leading codepoint: `w` must select "café-bar"
    // whole, not stop at the combining mark or at '-'.
    let ctx = WordCtx::bare(MotionMode::Move).with_chars(WordChars::new("-"));
    assert_state!(
        "-[c]>afe\u{0301}-bar baz\n",
        |(text, sels)| cmd_select_next_word(test_fixtures::testing::state(text, sels), 1, ctx),
        "cafe\u{0301}-bar -[baz]>\n"
    );
}

#[test]
fn extend_word_chars_anchor_ending_in_combining_cluster_stays_whole() {
    // Anchor sits on the trailing combining mark of "café" (part of the
    // hyphenated "café-bar" once '-' is a configured word char). Extending
    // backward must snap to the cluster start before classifying, and must
    // treat the whole hyphenated run as the anchor's unit.
    let ctx = WordCtx::bare(MotionMode::Extend).with_chars(WordChars::new("-"));
    assert_state!(
        "foo <[cafe\u{0301}-bar]- baz\n",
        |(text, sels)| cmd_select_prev_word(test_fixtures::testing::state(text, sels), 1, ctx),
        "<[foo cafe\u{0301}-bar]- baz\n"
    );
}
