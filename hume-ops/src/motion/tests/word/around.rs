//! The around-word variants, covering their whitespace bookend.

use super::*;

//
// These wrap the same select_next_word/select_prev_word motions used above,
// so movement is identical; only the final span differs. Each covers the
// destination word's whitespace bookend: leading preferred, trailing
// fallback when the word is the first on its line (any leading run there is
// indentation, never absorbed) or when there's no leading run at all. EOL is
// never consumed on either side. Used when `word-selects-whitespace` is
// `before` (see `run_native_body`).

#[test]
fn select_next_word_around_leading_basic() {
    // "bar" isn't the first word on its line, so its single leading space is
    // absorbed. The three spaces after "bar" belong to "baz"'s leading run
    // instead, and are left untouched.
    assert_state!(
        "-[f]>oo bar   baz\n",
        |(text, sels)| cmd_select_next_word(
            test_fixtures::testing::state(text, sels),
            1,
            WordCtx::before(MotionMode::Move)
        ),
        "foo-[ bar]>   baz\n"
    );
}

#[test]
fn select_next_word_around_leading_tab() {
    // Tab classifies as Space, so it counts as leading whitespace too.
    assert_state!(
        "-[f]>oo\tbar baz\n",
        |(text, sels)| cmd_select_next_word(
            test_fixtures::testing::state(text, sels),
            1,
            WordCtx::before(MotionMode::Move)
        ),
        "foo-[\tbar]> baz\n"
    );
}

#[test]
fn select_next_word_around_leading_nbsp() {
    // U+00A0 (NBSP) classifies as Space too.
    assert_state!(
        "-[f]>oo\u{00A0}bar baz\n",
        |(text, sels)| cmd_select_next_word(
            test_fixtures::testing::state(text, sels),
            1,
            WordCtx::before(MotionMode::Move)
        ),
        "foo-[\u{00A0}bar]> baz\n"
    );
}

#[test]
fn select_next_word_around_leading_mid_line_before_eol() {
    // "bar" isn't the first word on its line (that's "foo"), so it takes its
    // leading space even though it's also the last word before EOL.
    assert_state!(
        "-[f]>oo bar\n",
        |(text, sels)| cmd_select_next_word(
            test_fixtures::testing::state(text, sels),
            1,
            WordCtx::before(MotionMode::Move)
        ),
        "foo-[ bar]>\n"
    );
}

#[test]
fn select_next_word_around_leading_mid_line_before_punctuation() {
    // Same rule applies regardless of what follows the word.
    assert_state!(
        "-[f]>oo bar,baz\n",
        |(text, sels)| cmd_select_next_word(
            test_fixtures::testing::state(text, sels),
            1,
            WordCtx::before(MotionMode::Move)
        ),
        "foo-[ bar]>,baz\n"
    );
}

#[test]
fn select_next_word_around_punctuation_destination_gets_leading_space() {
    // w can land on a punctuation run just like a word, and it gets the same
    // around treatment.
    assert_state!(
        "-[f]>oo , bar\n",
        |(text, sels)| cmd_select_next_word(
            test_fixtures::testing::state(text, sels),
            1,
            WordCtx::before(MotionMode::Move)
        ),
        "foo-[ ,]> bar\n"
    );
}

#[test]
fn select_next_word_around_first_word_of_line_indented_takes_trailing() {
    // "bar" is the first word on its line. The leading run is indentation
    // and is never absorbed; the trailing space (before "baz") is used
    // instead, same as the un-indented first-word case.
    assert_state!(
        "-[f]>oo\n  bar baz\n",
        |(text, sels)| cmd_select_next_word(
            test_fixtures::testing::state(text, sels),
            1,
            WordCtx::before(MotionMode::Move)
        ),
        "foo\n  -[bar ]>baz\n"
    );
}

#[test]
fn select_next_word_around_first_word_of_line_indented_no_trailing_is_bare() {
    // "foo" is the first (and only) word on its line, indented, with EOL
    // right after it. Neither side qualifies, so the indentation is kept
    // and the result is bare.
    assert_state!(
        "x\n-[ ]>   foo\n",
        |(text, sels)| cmd_select_next_word(
            test_fixtures::testing::state(text, sels),
            1,
            WordCtx::before(MotionMode::Move)
        ),
        "x\n    -[foo]>\n"
    );
}

#[test]
fn select_next_word_around_eol_never_consumed() {
    // "world" is followed by the trailing '\n' (Eol, not Space) and preceded
    // by the newline that starts its own line (also Eol). Neither side
    // extends. The around variant is a no-op here, same as bare `w`.
    assert_state!(
        "-[h]>ello\nworld\n",
        |(text, sels)| cmd_select_next_word(
            test_fixtures::testing::state(text, sels),
            1,
            WordCtx::before(MotionMode::Move)
        ),
        "hello\n-[world]>\n"
    );
}

#[test]
fn select_next_word_around_at_last_word_is_noop() {
    // Guard: the motion itself is a no-op (already on the last word), so no
    // expansion is attempted even though "world" has a leading space that
    // would otherwise be absorbed.
    assert_state!(
        "hello -[world]>\n",
        |(text, sels)| cmd_select_next_word(
            test_fixtures::testing::state(text, sels),
            1,
            WordCtx::before(MotionMode::Move)
        ),
        "hello -[world]>\n"
    );
}

#[test]
fn select_next_word_around_count_2_expands_only_final_span() {
    // count=2 hops through "world" (which has extra surrounding spaces of
    // its own) on the way to "foo". Only the final landing span gets
    // expanded, not each intermediate hop.
    // "hello   world  foo\n": positions 13-14 are the two spaces before "foo".
    assert_state!(
        "-[h]>ello   world  foo\n",
        |(text, sels)| cmd_select_next_word(
            test_fixtures::testing::state(text, sels),
            2,
            WordCtx::before(MotionMode::Move)
        ),
        "hello   world-[  foo]>\n"
    );
}

#[test]
fn select_next_word_around_second_press_advances_past_first_word() {
    // Forward search always uses `head()` as the origin (see
    // apply_word_select's doc comment), and a leading expansion only ever
    // moves `start`, so `head()` lands on the found word's own last char
    // and the next press's search continues correctly from there. Chains
    // three SEPARATE `w` presses (not a single count=3 call) to pin that down.
    assert_state!(
        "-[o]>ne two three four\n",
        |(text, sels)| {
            let s1 = cmd_select_next_word(
                test_fixtures::testing::state(text, sels),
                1,
                WordCtx::before(MotionMode::Move),
            ); // " two"
            let s2 = cmd_select_next_word(s1, 1, WordCtx::before(MotionMode::Move)); // " three"
            cmd_select_next_word(s2, 1, WordCtx::before(MotionMode::Move)) // " four", not " three" again
        },
        "one two three-[ four]>\n"
    );
}

#[test]
fn select_next_word_around_multi_cursor_adjacent_cursors_stay_disjoint() {
    // Cursor 1 lands on "bar" and absorbs its leading space; cursor 2 lands
    // on "baz" and absorbs *its* leading space (the one right after "bar").
    // The two expanded spans are adjacent but don't overlap, so they stay
    // separate selections rather than merging.
    // "foo bar baz\n": f=0..2,' '=3,b=4..6,' '=7,b=8..10,'\n'=11.
    assert_state!(
        "-{f}>oo -[b]>ar baz\n",
        |(text, sels)| cmd_select_next_word(
            test_fixtures::testing::state(text, sels),
            1,
            WordCtx::before(MotionMode::Move)
        ),
        "foo-{ bar}>-[ baz]>\n"
    );
}

#[test]
fn select_next_word_around_skips_combining_grapheme() {
    // Text: "cafe\u{0301} world\n". The combining acute must not be
    // misread as a word-class char when scanning for the leading space.
    assert_state!(
        "-[c]>afe\u{0301} world\n",
        |(text, sels)| cmd_select_next_word(
            test_fixtures::testing::state(text, sels),
            1,
            WordCtx::before(MotionMode::Move)
        ),
        "cafe\u{0301}-[ world]>\n"
    );
}

#[test]
#[allow(non_snake_case)]
fn select_next_uppercase_word_around_punct_leading() {
    // W: "foo," is one WORD (punctuation merged in) and isn't "bar"'s own
    // line-start, so "bar" takes its leading space.
    assert_state!(
        "-[f]>oo, bar\n",
        |(text, sels)| cmd_select_next_uppercase_word(
            test_fixtures::testing::state(text, sels),
            1,
            WordCtx::before(MotionMode::Move)
        ),
        "foo,-[ bar]>\n"
    );
}

#[test]
fn select_prev_word_around_first_word_of_buffer_takes_trailing() {
    // "hello" is the first word of the buffer (no leading run is possible),
    // so it falls back to its trailing space (the one before "world").
    assert_state!(
        "hello -[world]>\n",
        |(text, sels)| cmd_select_prev_word(
            test_fixtures::testing::state(text, sels),
            1,
            WordCtx::before(MotionMode::Move)
        ),
        "-[hello ]>world\n"
    );
}

#[test]
fn select_prev_word_around_leading_mid_line() {
    // Plain word-to-word case: b lands on "bar", which isn't the first word
    // on its line, so it takes its leading space.
    assert_state!(
        "foo bar -[b]>az\n",
        |(text, sels)| cmd_select_prev_word(
            test_fixtures::testing::state(text, sels),
            1,
            WordCtx::before(MotionMode::Move)
        ),
        "foo-[ bar]> baz\n"
    );
}

#[test]
fn select_prev_word_around_leading_mid_line_before_punctuation() {
    // Cursor starts on the punctuation right after "bar"; b lands on "bar"
    // directly, which still isn't the first word on its line, so it takes
    // its leading space regardless of what follows.
    assert_state!(
        "foo bar-[,]>baz\n",
        |(text, sels)| cmd_select_prev_word(
            test_fixtures::testing::state(text, sels),
            1,
            WordCtx::before(MotionMode::Move)
        ),
        "foo-[ bar]>,baz\n"
    );
}

#[test]
#[allow(non_snake_case)]
fn select_prev_uppercase_word_around_first_word_of_buffer_takes_trailing() {
    // B: "hello.world" is one WORD and is the first word of the buffer, so
    // it falls back to its trailing space (before "bar").
    assert_state!(
        "hello.world -[bar]>\n",
        |(text, sels)| cmd_select_prev_uppercase_word(
            test_fixtures::testing::state(text, sels),
            1,
            WordCtx::before(MotionMode::Move)
        ),
        "-[hello.world ]>bar\n"
    );
}

#[test]
fn select_prev_word_around_second_press_advances_past_first_word() {
    // `select_prev_word`'s "am I still on the word I just found"
    // check uses `current.start()` as the search origin (not `head()`,
    // which after a *first-word* landing can sit in that word's trailing
    // whitespace, just outside its own bounds; see apply_word_select's doc
    // comment). Chains three presses: the first two land mid-line (leading
    // absorption moves `start`, not `head`, so the bug can't occur there
    // anyway); the third lands on "one", the first word of the buffer, which
    // *does* absorb trailing whitespace into `head`, proving the next press
    // still advances instead of getting stuck re-selecting "one".
    assert_state!(
        "one two three -[f]>our\n",
        |(text, sels)| {
            let s1 = cmd_select_prev_word(
                test_fixtures::testing::state(text, sels),
                1,
                WordCtx::before(MotionMode::Move),
            ); // " three"
            let s2 = cmd_select_prev_word(s1, 1, WordCtx::before(MotionMode::Move)); // " two"
            cmd_select_prev_word(s2, 1, WordCtx::before(MotionMode::Move)) // "one ", not " two" again
        },
        "-[one ]>two three four\n"
    );
}

#[test]
#[allow(non_snake_case)]
fn select_prev_uppercase_word_around_second_press_advances_past_first_word() {
    // Same case as select_prev_word_around_second_press_advances_past_first_word,
    // for B: "three.x" is one WORD (punctuation merged in).
    assert_state!(
        "one two three.x -[f]>our\n",
        |(text, sels)| {
            let s1 = cmd_select_prev_uppercase_word(
                test_fixtures::testing::state(text, sels),
                1,
                WordCtx::before(MotionMode::Move),
            ); // " three.x"
            let s2 = cmd_select_prev_uppercase_word(s1, 1, WordCtx::before(MotionMode::Move)); // " two"
            cmd_select_prev_uppercase_word(s2, 1, WordCtx::before(MotionMode::Move)) // "one ", not " two" again
        },
        "-[one ]>two three.x four\n"
    );
}

#[test]
fn select_word_around_w_then_b_round_trip() {
    // w lands on "two" (leading-absorbed: " two", head on "o"); b then
    // searches from `start()` (the leading space), skips it, and steps back
    // to "one", the first word of the buffer, which falls back to trailing
    // absorption ("one ", head on the trailing space). Confirms the two
    // directions compose correctly across a leading-vs-trailing unit switch.
    assert_state!(
        "-[o]>ne two three four\n",
        |(text, sels)| {
            let s1 = cmd_select_next_word(
                test_fixtures::testing::state(text, sels),
                1,
                WordCtx::before(MotionMode::Move),
            ); // " two"
            cmd_select_prev_word(s1, 1, WordCtx::before(MotionMode::Move)) // "one ", back to start
        },
        "-[one ]>two three four\n"
    );
}

#[test]
fn select_word_around_b_then_w_round_trip() {
    // b from inside "two" steps back to "one" (first word of buffer,
    // trailing-absorbed: "one ", head on the trailing space). w then
    // searches from that space (`head()`), finds "two" again, and takes its
    // leading space, proving forward search isn't fooled by a head sitting
    // on whitespace left behind by a first-word backward landing.
    assert_state!(
        "one -[t]>wo three four\n",
        |(text, sels)| {
            let s1 = cmd_select_prev_word(
                test_fixtures::testing::state(text, sels),
                1,
                WordCtx::before(MotionMode::Move),
            ); // "one "
            cmd_select_next_word(s1, 1, WordCtx::before(MotionMode::Move)) // " two", not stuck on "one"
        },
        "one-[ two]> three four\n"
    );
}

#[test]
fn select_prev_word_around_at_buffer_start_is_noop() {
    // Guard: no previous word exists, so no-op, no expansion attempted.
    assert_state!(
        "-[h]>ello\n",
        |(text, sels)| cmd_select_prev_word(
            test_fixtures::testing::state(text, sels),
            1,
            WordCtx::before(MotionMode::Move)
        ),
        "-[h]>ello\n"
    );
}

#[test]
fn extend_select_next_word_around_grows_with_anchor_unit() {
    // Extend mode honors word-selects-whitespace: the anchor's unit ("bar",
    // not first on its line, takes its leading space) is kept whole as the
    // selection grows forward to the target word's own end. No trailing
    // whitespace is pulled in.
    assert_state!(
        "foo -[b]>ar baz\n",
        |(text, sels)| cmd_select_next_word(
            test_fixtures::testing::state(text, sels),
            1,
            WordCtx::before(MotionMode::Extend)
        ),
        "foo-[ bar baz]>\n"
    );
}

#[test]
fn extend_select_prev_word_around_grows_backward_onto_leading_whitespace() {
    // Growing backward, the target word's own leading space is absorbed
    // into `head`: the selection can legitimately start on whitespace.
    assert_state!(
        "foo bar -[b]>az\n",
        |(text, sels)| cmd_select_prev_word(
            test_fixtures::testing::state(text, sels),
            1,
            WordCtx::before(MotionMode::Extend)
        ),
        "foo<[ bar baz]-\n"
    );
}

#[test]
fn extend_select_prev_word_around_shrinks_to_anchor_unit() {
    // The target ("bar") is the anchor's own word, so it collapses to the
    // anchor's unit (" bar"), not further.
    assert_state!(
        "foo-[ bar baz]>\n",
        |(text, sels)| cmd_select_prev_word(
            test_fixtures::testing::state(text, sels),
            1,
            WordCtx::before(MotionMode::Extend)
        ),
        "foo-[ bar]> baz\n"
    );
}

#[test]
fn extend_select_word_around_round_trip_across_anchor() {
    // "a b c\n": extend-w from "b" grows onto "c" (anchor unit " b", target
    // raw "c") → "a-[ b c]>". extend-b walks back to the anchor's own unit,
    // collapsing → "a-[ b]> c". A second extend-b walks past the anchor and
    // out the other side, flipping direction → "<[a b]- c". The final
    // extend-w crosses back and collapses to the anchor's own unit again.
    assert_state!(
        "a -[b]> c\n",
        |(text, sels)| {
            let s1 = cmd_select_next_word(
                test_fixtures::testing::state(text, sels),
                1,
                WordCtx::before(MotionMode::Extend),
            );
            let s2 = cmd_select_prev_word(s1, 1, WordCtx::before(MotionMode::Extend));
            let s3 = cmd_select_prev_word(s2, 1, WordCtx::before(MotionMode::Extend));
            cmd_select_next_word(s3, 1, WordCtx::before(MotionMode::Extend))
        },
        "a-[ b]> c\n"
    );
}

#[test]
fn extend_select_prev_word_around_backward_edge_excludes_indentation() {
    // Growing backward onto "one", the first word of its (indented) line:
    // its leading run is indentation and is never absorbed into `head`.
    assert_state!(
        "  one -[t]>wo\n",
        |(text, sels)| cmd_select_prev_word(
            test_fixtures::testing::state(text, sels),
            1,
            WordCtx::before(MotionMode::Extend)
        ),
        "  <[one two]-\n"
    );
}

#[test]
fn extend_select_next_word_around_whitespace_anchor_without_adjacent_word() {
    // The anchor sits on indentation at the very start of the buffer. No
    // word is adjacent to that run, so word_unit_at returns None and the
    // anchor unit falls back to the bare whitespace position (must not
    // panic). The extend still reaches "foo" on the next line.
    assert_state!(
        "-[ ]> \nfoo\n",
        |(text, sels)| cmd_select_next_word(
            test_fixtures::testing::state(text, sels),
            1,
            WordCtx::before(MotionMode::Extend)
        ),
        "-[  \nfoo]>\n"
    );
}

#[test]
fn extend_select_next_word_around_chained_grows_past_two_words() {
    // Two separate extend-w presses grow the selection past "two" onto
    // "three", re-resolving the (unchanged) anchor unit each time.
    assert_state!(
        "-[o]>ne two three\n",
        |(text, sels)| {
            let s1 = cmd_select_next_word(
                test_fixtures::testing::state(text, sels),
                1,
                WordCtx::before(MotionMode::Extend),
            ); // "-[one two]>"
            cmd_select_next_word(s1, 1, WordCtx::before(MotionMode::Extend))
        },
        "-[one two three]>\n"
    );
}

#[test]
fn extend_select_prev_word_around_keeps_anchor_edge() {
    // The anchor `)` belongs to the word "),", whose unit takes the space
    // after it. The selection grows only on the head's side.
    assert_state!(
        "foo bar <[(something here)]-, and there\n",
        |(text, sels)| cmd_select_prev_word(
            test_fixtures::testing::state(text, sels),
            1,
            WordCtx::before(MotionMode::Extend)
        ),
        "foo<[ bar (something here)]-, and there\n"
    );
}

#[test]
fn extend_select_next_word_around_keeps_anchor_edge() {
    // The anchor `(`'s unit takes the space before it. The selection grows
    // only on the head's side.
    assert_state!(
        "foo bar -[(something here)]>, and there\n",
        |(text, sels)| cmd_select_next_word(
            test_fixtures::testing::state(text, sels),
            1,
            WordCtx::before(MotionMode::Extend)
        ),
        "foo bar -[(something here), and]> there\n"
    );
}
