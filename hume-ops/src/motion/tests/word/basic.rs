//! `w`, `b`, `W` and `B` over words, clusters and several cursors.

use super::*;

// ── cmd_select_next_word (w) ──────────────────────────────────────────────

#[test]
fn select_next_word_basic() {
    // From 'h', selects "world" (the next word). Fresh anchor at word start.
    assert_state!(
        "-[h]>ello world\n",
        |(text, sels)| cmd_select_next_word(
            test_fixtures::testing::state(text, sels),
            1,
            WordCtx::bare(MotionMode::Move)
        ),
        "hello -[world]>\n"
    );
}

#[test]
fn select_next_word_from_mid_word() {
    // Cursor in the middle of "hello": still jumps to next word "world".
    assert_state!(
        "hel-[l]>o world\n",
        |(text, sels)| cmd_select_next_word(
            test_fixtures::testing::state(text, sels),
            1,
            WordCtx::bare(MotionMode::Move)
        ),
        "hello -[world]>\n"
    );
}

#[test]
fn select_next_word_from_whitespace() {
    // From the space between words, selects the next word "world".
    assert_state!(
        "hello-[ ]>world\n",
        |(text, sels)| cmd_select_next_word(
            test_fixtures::testing::state(text, sels),
            1,
            WordCtx::bare(MotionMode::Move)
        ),
        "hello -[world]>\n"
    );
}

#[test]
fn select_next_word_crosses_newline() {
    // w crosses the newline and selects the first word on the next line.
    assert_state!(
        "-[h]>ello\nworld\n",
        |(text, sels)| cmd_select_next_word(
            test_fixtures::testing::state(text, sels),
            1,
            WordCtx::bare(MotionMode::Move)
        ),
        "hello\n-[world]>\n"
    );
}

#[test]
fn select_next_word_crosses_multiple_blank_lines() {
    // Multiple blank lines between words: w still reaches the next word.
    assert_state!(
        "-[h]>ello\n\n\nworld\n",
        |(text, sels)| cmd_select_next_word(
            test_fixtures::testing::state(text, sels),
            1,
            WordCtx::bare(MotionMode::Move)
        ),
        "hello\n\n\n-[world]>\n"
    );
}

#[test]
fn select_next_word_at_last_word_is_noop() {
    // Cursor on the last word in the buffer: no-op.
    assert_state!(
        "hello -[world]>\n",
        |(text, sels)| cmd_select_next_word(
            test_fixtures::testing::state(text, sels),
            1,
            WordCtx::bare(MotionMode::Move)
        ),
        "hello -[world]>\n"
    );
}

#[test]
fn select_next_word_at_eof_is_noop() {
    // Cursor on trailing '\n': no-op.
    assert_state!(
        "hello-[\n]>",
        |(text, sels)| cmd_select_next_word(
            test_fixtures::testing::state(text, sels),
            1,
            WordCtx::bare(MotionMode::Move)
        ),
        "hello-[\n]>"
    );
}

#[test]
fn select_next_word_empty_buffer_is_noop() {
    assert_state!(
        "-[\n]>",
        |(text, sels)| cmd_select_next_word(
            test_fixtures::testing::state(text, sels),
            1,
            WordCtx::bare(MotionMode::Move)
        ),
        "-[\n]>"
    );
}

#[test]
fn select_next_word_word_to_punct() {
    // "hello" and "." are different word classes, so w selects ".".
    assert_state!(
        "-[h]>ello.world\n",
        |(text, sels)| cmd_select_next_word(
            test_fixtures::testing::state(text, sels),
            1,
            WordCtx::bare(MotionMode::Move)
        ),
        "hello-[.]>world\n"
    );
}

#[test]
fn select_next_word_punct_to_word() {
    // From ".", the next word class token is "hello".
    assert_state!(
        "-[.]>hello\n",
        |(text, sels)| cmd_select_next_word(
            test_fixtures::testing::state(text, sels),
            1,
            WordCtx::bare(MotionMode::Move)
        ),
        ".-[hello]>\n"
    );
}

#[test]
fn select_next_word_count_2() {
    // count=2: skips "world", selects "foo".
    assert_state!(
        "-[h]>ello world foo\n",
        |(text, sels)| cmd_select_next_word(
            test_fixtures::testing::state(text, sels),
            2,
            WordCtx::bare(MotionMode::Move)
        ),
        "hello world -[foo]>\n"
    );
}

#[test]
fn select_next_word_count_stops_at_last_word() {
    // count=3 but only 2 words remain after cursor, so it stops at "foo".
    assert_state!(
        "-[h]>ello world foo\n",
        |(text, sels)| cmd_select_next_word(
            test_fixtures::testing::state(text, sels),
            3,
            WordCtx::bare(MotionMode::Move)
        ),
        "hello world -[foo]>\n"
    );
}

// ── cmd_select_prev_word (b) ──────────────────────────────────────────────

#[test]
fn select_prev_word_basic() {
    // From "world", selects the previous word "hello".
    assert_state!(
        "hello -[world]>\n",
        |(text, sels)| cmd_select_prev_word(
            test_fixtures::testing::state(text, sels),
            1,
            WordCtx::bare(MotionMode::Move)
        ),
        "-[hello]> world\n"
    );
}

#[test]
fn select_prev_word_from_mid_word() {
    // Cursor in the middle of "world": jumps to previous word "hello".
    assert_state!(
        "hello wor-[l]>d\n",
        |(text, sels)| cmd_select_prev_word(
            test_fixtures::testing::state(text, sels),
            1,
            WordCtx::bare(MotionMode::Move)
        ),
        "-[hello]> world\n"
    );
}

#[test]
fn select_prev_word_from_whitespace() {
    // From the space between words, selects the previous word "hello".
    assert_state!(
        "hello-[ ]>world\n",
        |(text, sels)| cmd_select_prev_word(
            test_fixtures::testing::state(text, sels),
            1,
            WordCtx::bare(MotionMode::Move)
        ),
        "-[hello]> world\n"
    );
}

#[test]
fn select_prev_word_from_punct() {
    // Cursor on the '.' punctuation: selects the preceding word "hello".
    assert_state!(
        "hello-[.]>world\n",
        |(text, sels)| cmd_select_prev_word(
            test_fixtures::testing::state(text, sels),
            1,
            WordCtx::bare(MotionMode::Move)
        ),
        "-[hello]>.world\n"
    );
}

#[test]
fn select_prev_word_from_trailing_newline() {
    // Cursor on the trailing '\n': selects the last word on the line.
    assert_state!(
        "hello world-[\n]>",
        |(text, sels)| cmd_select_prev_word(
            test_fixtures::testing::state(text, sels),
            1,
            WordCtx::bare(MotionMode::Move)
        ),
        "hello -[world]>\n"
    );
}

#[test]
fn select_prev_word_crosses_newline() {
    // b crosses the newline and selects the last word on the previous line.
    assert_state!(
        "hello\n-[world]>\n",
        |(text, sels)| cmd_select_prev_word(
            test_fixtures::testing::state(text, sels),
            1,
            WordCtx::bare(MotionMode::Move)
        ),
        "-[hello]>\nworld\n"
    );
}

#[test]
fn select_prev_word_at_first_word_is_noop() {
    // Cursor on first word: no-op.
    assert_state!(
        "-[hello]> world\n",
        |(text, sels)| cmd_select_prev_word(
            test_fixtures::testing::state(text, sels),
            1,
            WordCtx::bare(MotionMode::Move)
        ),
        "-[hello]> world\n"
    );
}

#[test]
fn select_prev_word_in_first_word_mid_is_noop() {
    // Cursor in the middle of the first word: no previous word, no-op.
    assert_state!(
        "hel-[l]>o world\n",
        |(text, sels)| cmd_select_prev_word(
            test_fixtures::testing::state(text, sels),
            1,
            WordCtx::bare(MotionMode::Move)
        ),
        "hel-[l]>o world\n"
    );
}

#[test]
fn select_prev_word_at_buffer_start_is_noop() {
    assert_state!(
        "-[h]>ello\n",
        |(text, sels)| cmd_select_prev_word(
            test_fixtures::testing::state(text, sels),
            1,
            WordCtx::bare(MotionMode::Move)
        ),
        "-[h]>ello\n"
    );
}

#[test]
fn select_prev_word_empty_buffer_is_noop() {
    assert_state!(
        "-[\n]>",
        |(text, sels)| cmd_select_prev_word(
            test_fixtures::testing::state(text, sels),
            1,
            WordCtx::bare(MotionMode::Move)
        ),
        "-[\n]>"
    );
}

#[test]
fn select_prev_word_count_2() {
    // count=2: from "foo", skips "world", selects "hello".
    assert_state!(
        "hello world -[foo]>\n",
        |(text, sels)| cmd_select_prev_word(
            test_fixtures::testing::state(text, sels),
            2,
            WordCtx::bare(MotionMode::Move)
        ),
        "-[hello]> world foo\n"
    );
}

#[test]
fn select_prev_word_count_overshoots() {
    // count=5 but only 2 words precede "foo", so it stops at "hello" rather than erroring.
    assert_state!(
        "hello world -[foo]>\n",
        |(text, sels)| cmd_select_prev_word(
            test_fixtures::testing::state(text, sels),
            5,
            WordCtx::bare(MotionMode::Move)
        ),
        "-[hello]> world foo\n"
    );
}

// ── WORD variants (W / B) ─────────────────────────────────────────────────

#[test]
#[allow(non_snake_case)]
fn select_next_uppercase_word_skips_punct() {
    // W: "hello.world" is a single WORD, so W selects it entirely.
    assert_state!(
        "-[h]>ello.world bar\n",
        |(text, sels)| cmd_select_next_uppercase_word(
            test_fixtures::testing::state(text, sels),
            1,
            WordCtx::bare(MotionMode::Move)
        ),
        "hello.world -[bar]>\n"
    );
}

#[test]
#[allow(non_snake_case)]
fn select_next_uppercase_word_crosses_newline() {
    // W at end of a line crosses the newline and selects the first WORD on the next line.
    assert_state!(
        "-[h]>ello.world\nbar\n",
        |(text, sels)| cmd_select_next_uppercase_word(
            test_fixtures::testing::state(text, sels),
            1,
            WordCtx::bare(MotionMode::Move)
        ),
        "hello.world\n-[bar]>\n"
    );
}

#[test]
fn select_next_word_stops_at_punct() {
    // w (lowercase): "hello" and "." are separate word-class tokens.
    assert_state!(
        "-[h]>ello.world bar\n",
        |(text, sels)| cmd_select_next_word(
            test_fixtures::testing::state(text, sels),
            1,
            WordCtx::bare(MotionMode::Move)
        ),
        "hello-[.]>world bar\n"
    );
}

#[test]
#[allow(non_snake_case)]
fn select_prev_uppercase_word_skips_punct() {
    // B: from "bar", jumps back over "hello.world" as ONE WORD (the dot is not
    // a WORD boundary), selecting the whole token.
    assert_state!(
        "hello.world -[bar]>\n",
        |(text, sels)| cmd_select_prev_uppercase_word(
            test_fixtures::testing::state(text, sels),
            1,
            WordCtx::bare(MotionMode::Move)
        ),
        "-[hello.world]> bar\n"
    );
}

#[test]
#[allow(non_snake_case)]
fn select_prev_uppercase_word_crosses_newline() {
    // B at the start of a line crosses the newline and selects the last WORD on the previous line.
    assert_state!(
        "hello.world\n-[bar]>\n",
        |(text, sels)| cmd_select_prev_uppercase_word(
            test_fixtures::testing::state(text, sels),
            1,
            WordCtx::bare(MotionMode::Move)
        ),
        "-[hello.world]>\nbar\n"
    );
}

// ── grapheme cluster correctness ──────────────────────────────────────────

#[test]
fn select_next_word_skips_combining_grapheme() {
    // Text: "cafe\u{0301} world\n", graphemes: {c}{a}{f}{e◌́}{ }{w}{o}{r}{l}{d}{\n}
    // The combining codepoint U+0301 (offset 4) must not create a false word
    // boundary inside the grapheme cluster {e◌́}. w selects "world".
    assert_state!(
        "-[c]>afe\u{0301} world\n",
        |(text, sels)| cmd_select_next_word(
            test_fixtures::testing::state(text, sels),
            1,
            WordCtx::bare(MotionMode::Move)
        ),
        "cafe\u{0301} -[world]>\n"
    );
}

#[test]
fn select_prev_word_skips_combining_grapheme() {
    // Text: "cafe\u{0301} world\n", cursor on 'w'.
    // b must step over the combining grapheme {e◌́} as a unit (Word class)
    // and select all of "cafe\u{0301}" as one word.
    assert_state!(
        "cafe\u{0301} -[w]>orld\n",
        |(text, sels)| cmd_select_prev_word(
            test_fixtures::testing::state(text, sels),
            1,
            WordCtx::bare(MotionMode::Move)
        ),
        "-[cafe\u{0301}]> world\n"
    );
}

// ── multi-cursor word motions ──────────────────────────────────────────────

#[test]
fn select_next_word_multi_cursor() {
    // Two cursors: each independently selects the next word from its position.
    // Cursor 1 at 'h'(0): next word is "foo"(6..8).
    // Cursor 2 at 'f'(6): next word is "bar"(10..12).
    assert_state!(
        "-{h}>ello -[f]>oo bar\n",
        |(text, sels)| cmd_select_next_word(
            test_fixtures::testing::state(text, sels),
            1,
            WordCtx::bare(MotionMode::Move)
        ),
        "hello -{foo}> -[bar]>\n"
    );
}

#[test]
fn select_prev_word_multi_cursor() {
    // Two cursors each jump to the previous word independently.
    // Cursor 1 on "hello" (head=8) → prev word "foo" → [0,2].
    // Cursor 2 on "world" (head=14) → prev word "hello" → [4,8].
    // No merging because [0,2] and [4,8] are disjoint.
    assert_state!(
        "foo -{hello}> -[world]> bar\n",
        |(text, sels)| cmd_select_prev_word(
            test_fixtures::testing::state(text, sels),
            1,
            WordCtx::bare(MotionMode::Move)
        ),
        "-{foo}> -[hello]> world bar\n"
    );
}

// ── WORD motions over clusters ────────────────────────────────────────────

#[test]
#[allow(non_snake_case)]
fn select_next_uppercase_word_takes_a_whole_token_of_accented_cjk_and_emoji() {
    assert_state!(
        "-[a]> e\u{301}.\u{6f22}\u{1f600} z\n",
        |(text, sels)| cmd_select_next_uppercase_word(
            test_fixtures::testing::state(text, sels),
            1,
            WordCtx::bare(MotionMode::Move)
        ),
        "a -[e\u{301}.\u{6f22}\u{1f600}]> z\n"
    );
}

#[test]
#[allow(non_snake_case)]
fn select_prev_uppercase_word_takes_a_whole_token_ending_in_a_combining_mark() {
    assert_state!(
        "x.e\u{301} -[b]>\n",
        |(text, sels)| cmd_select_prev_uppercase_word(
            test_fixtures::testing::state(text, sels),
            1,
            WordCtx::bare(MotionMode::Move)
        ),
        "-[x.e\u{301}]> b\n"
    );
}
