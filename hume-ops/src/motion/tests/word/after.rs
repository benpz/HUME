//! The after-side variants, which prefer the whitespace after the word.

use super::*;

//
// Trailing run preferred, up to the line break; the leading run is the
// fallback when there is no trailing one, and indentation is never taken.

#[test]
fn select_next_word_after_takes_trailing_run() {
    assert_state!(
        "-[f]>oo bar   baz\n",
        |(text, sels)| cmd_select_next_word(
            test_fixtures::testing::state(text, sels),
            1,
            WordCtx::after(MotionMode::Move)
        ),
        "foo -[bar   ]>baz\n"
    );
}

#[test]
fn select_next_word_after_takes_nbsp_and_tab_runs() {
    assert_state!(
        "-[f]>oo bar\u{00A0}\tbaz\n",
        |(text, sels)| cmd_select_next_word(
            test_fixtures::testing::state(text, sels),
            1,
            WordCtx::after(MotionMode::Move)
        ),
        "foo -[bar\u{00A0}\t]>baz\n"
    );
}

#[test]
fn select_next_word_after_word_ending_in_combining_mark() {
    assert_state!(
        "-[f]>oo bare\u{301} baz\n",
        |(text, sels)| cmd_select_next_word(
            test_fixtures::testing::state(text, sels),
            1,
            WordCtx::after(MotionMode::Move)
        ),
        "foo -[bare\u{301} ]>baz\n"
    );
}

#[test]
fn select_next_word_after_takes_spaces_before_line_break() {
    assert_state!(
        "-[f]>oo bar  \nbaz\n",
        |(text, sels)| cmd_select_next_word(
            test_fixtures::testing::state(text, sels),
            1,
            WordCtx::after(MotionMode::Move)
        ),
        "foo -[bar  ]>\nbaz\n"
    );
}

#[test]
fn select_next_word_after_last_word_falls_back_to_leading() {
    assert_state!(
        "-[f]>oo bar\n",
        |(text, sels)| cmd_select_next_word(
            test_fixtures::testing::state(text, sels),
            1,
            WordCtx::after(MotionMode::Move)
        ),
        "foo-[ bar]>\n"
    );
}

#[test]
fn select_next_word_after_before_punctuation_falls_back_to_leading() {
    assert_state!(
        "-[f]>oo bar.\n",
        |(text, sels)| cmd_select_next_word(
            test_fixtures::testing::state(text, sels),
            1,
            WordCtx::after(MotionMode::Move)
        ),
        "foo-[ bar]>.\n"
    );
}

#[test]
fn select_next_word_after_lone_indented_word_stays_bare() {
    // The only run beside "bar" is its line's indentation.
    assert_state!(
        "-[x]>\n  bar\n",
        |(text, sels)| cmd_select_next_word(
            test_fixtures::testing::state(text, sels),
            1,
            WordCtx::after(MotionMode::Move)
        ),
        "x\n  -[bar]>\n"
    );
}

#[test]
fn select_next_word_after_twice_walks_from_trailing_head() {
    // The first press leaves the head on "bar"'s trailing space; the second
    // still reaches "baz".
    assert_state!(
        "-[f]>oo bar baz qux\n",
        |(text, sels)| {
            let s1 = cmd_select_next_word(
                test_fixtures::testing::state(text, sels),
                1,
                WordCtx::after(MotionMode::Move),
            );
            cmd_select_next_word(s1, 1, WordCtx::after(MotionMode::Move))
        },
        "foo bar -[baz ]>qux\n"
    );
}

#[test]
#[allow(non_snake_case)]
fn select_next_uppercase_word_after_takes_trailing_run() {
    assert_state!(
        "-[f]>oo bar.x baz\n",
        |(text, sels)| cmd_select_next_uppercase_word(
            test_fixtures::testing::state(text, sels),
            1,
            WordCtx::after(MotionMode::Move)
        ),
        "foo -[bar.x ]>baz\n"
    );
}

#[test]
fn select_prev_word_after_takes_trailing_run() {
    assert_state!(
        "foo bar -[b]>az\n",
        |(text, sels)| cmd_select_prev_word(
            test_fixtures::testing::state(text, sels),
            1,
            WordCtx::after(MotionMode::Move)
        ),
        "foo -[bar ]>baz\n"
    );
}

#[test]
fn select_prev_word_after_twice_walks_back_through_distinct_words() {
    assert_state!(
        "a foo bar -[b]>az\n",
        |(text, sels)| {
            let s1 = cmd_select_prev_word(
                test_fixtures::testing::state(text, sels),
                1,
                WordCtx::after(MotionMode::Move),
            );
            cmd_select_prev_word(s1, 1, WordCtx::after(MotionMode::Move))
        },
        "a -[foo ]>bar baz\n"
    );
}

#[test]
#[allow(non_snake_case)]
fn select_prev_uppercase_word_after_takes_trailing_run() {
    assert_state!(
        "foo bar.x -[b]>az\n",
        |(text, sels)| cmd_select_prev_uppercase_word(
            test_fixtures::testing::state(text, sels),
            1,
            WordCtx::after(MotionMode::Move)
        ),
        "foo -[bar.x ]>baz\n"
    );
}

#[test]
fn extend_select_next_word_after_grows_with_anchor_unit() {
    // The anchor's unit is "bar " (its trailing space), kept whole as the
    // selection grows onto "baz".
    assert_state!(
        "foo -[b]>ar baz\n",
        |(text, sels)| cmd_select_next_word(
            test_fixtures::testing::state(text, sels),
            1,
            WordCtx::after(MotionMode::Extend)
        ),
        "foo -[bar baz]>\n"
    );
}

#[test]
fn extend_select_prev_word_after_grows_backward_with_target_trailing_run() {
    // The anchor's unit is " baz" (last word, leading fallback); the target
    // "bar" takes its trailing space, which that unit already starts after.
    assert_state!(
        "foo bar -[b]>az\n",
        |(text, sels)| cmd_select_prev_word(
            test_fixtures::testing::state(text, sels),
            1,
            WordCtx::after(MotionMode::Extend)
        ),
        "foo <[bar baz]-\n"
    );
}

#[test]
fn extend_select_prev_word_after_shrinks_to_anchor_unit() {
    assert_state!(
        "foo -[bar baz]>\n",
        |(text, sels)| cmd_select_prev_word(
            test_fixtures::testing::state(text, sels),
            1,
            WordCtx::after(MotionMode::Extend)
        ),
        "foo -[bar ]>baz\n"
    );
}

#[test]
fn extend_select_prev_word_after_from_trailing_run_steps_back() {
    // The head sits on "bar"'s trailing space. The previous word is the one
    // before "bar", not "bar" again.
    assert_state!(
        "foo -[bar ]>baz\n",
        |(text, sels)| cmd_select_prev_word(
            test_fixtures::testing::state(text, sels),
            1,
            WordCtx::after(MotionMode::Extend)
        ),
        "<[foo bar ]-baz\n"
    );
}

#[test]
fn extend_select_prev_word_after_twice_keeps_anchor_word() {
    // After the first press the anchor sits on "baz"'s trailing space. The
    // anchor's word is still "baz", so "qux" never joins the selection.
    assert_state!(
        "foo bar -[b]>az qux\n",
        |(text, sels)| {
            let s1 = cmd_select_prev_word(
                test_fixtures::testing::state(text, sels),
                1,
                WordCtx::after(MotionMode::Extend),
            );
            cmd_select_prev_word(s1, 1, WordCtx::after(MotionMode::Extend))
        },
        "<[foo bar baz ]-qux\n"
    );
}

#[test]
fn extend_select_next_word_after_takes_target_trailing_run() {
    // The target "baz" takes its trailing space, the same span Move `w`
    // lands on.
    assert_state!(
        "foo -[b]>ar baz qux\n",
        |(text, sels)| cmd_select_next_word(
            test_fixtures::testing::state(text, sels),
            1,
            WordCtx::after(MotionMode::Extend)
        ),
        "foo -[bar baz ]>qux\n"
    );
}

#[test]
fn extend_select_next_word_around_from_leading_run_shrinks_to_anchor_unit() {
    // The head sits on "bar"'s leading space. The next word is the one after
    // "bar", which is the anchor's own word.
    assert_state!(
        "foo<[ bar baz]-\n",
        |(text, sels)| cmd_select_next_word(
            test_fixtures::testing::state(text, sels),
            1,
            WordCtx::before(MotionMode::Extend)
        ),
        "foo bar-[ baz]>\n"
    );
}

#[test]
fn extend_select_next_word_around_onto_indented_line_takes_trailing_run() {
    // "baz" starts an indented line, so it takes its trailing space, the
    // same span Move `w` lands on.
    assert_state!(
        "foo -[b]>ar\n  baz qux\n",
        |(text, sels)| cmd_select_next_word(
            test_fixtures::testing::state(text, sels),
            1,
            WordCtx::before(MotionMode::Extend)
        ),
        "foo-[ bar\n  baz ]>qux\n"
    );
}
