//! Word motions in Extend mode, growing and shrinking from the anchor.

use super::*;

// ── extend_select word motions (anchor-unit grow/shrink) ──────────────────

#[test]
fn extend_select_prev_word_keeps_anchor_edge() {
    // The anchor `)` belongs to the word "),": the `,` stays unselected.
    assert_state!(
        "foo bar <[(something here)]-, and there\n",
        |(text, sels)| cmd_select_prev_word(
            test_fixtures::testing::state(text, sels),
            1,
            WordCtx::bare(MotionMode::Extend)
        ),
        "foo <[bar (something here)]-, and there\n"
    );
}

#[test]
fn extend_select_next_word_from_cursor() {
    // From a collapsed cursor at 'h', the anchor's word is "hello" (0,4).
    // select_next_word from head=0 finds "world" (6,10), which lies beyond
    // the anchor's word, so the selection grows to cover both.
    assert_state!(
        "-[h]>ello world foo\n",
        |(text, sels)| cmd_select_next_word(
            test_fixtures::testing::state(text, sels),
            1,
            WordCtx::bare(MotionMode::Extend)
        ),
        "-[hello world]> foo\n"
    );
}

#[test]
fn extend_select_next_word_grows_selection() {
    // Start with "world" selected via `w` (anchor=6,head=10); extend-w finds
    // "foo" (12,14), beyond the anchor's own word "world", so it grows.
    assert_state!(
        "-[h]>ello world foo\n",
        |(text, sels)| {
            let s1 = cmd_select_next_word(
                test_fixtures::testing::state(text, sels),
                1,
                WordCtx::bare(MotionMode::Move),
            ); // selects "world" (6,10)
            cmd_select_next_word(s1, 1, WordCtx::bare(MotionMode::Extend)) // grows to "world foo"
        },
        "hello -[world foo]>\n"
    );
}

#[test]
fn extend_select_prev_word_extends_backward() {
    // Start with "world" selected via `w` (anchor=6,head=10); extend-b finds
    // "hello" (0,4), behind the anchor's word, so the selection grows
    // backward, flipping to a backward selection (head=0, anchor=10) while
    // still covering both words in full.
    assert_state!(
        "-[h]>ello world\n",
        |(text, sels)| {
            let s1 = cmd_select_next_word(
                test_fixtures::testing::state(text, sels),
                1,
                WordCtx::bare(MotionMode::Move),
            ); // selects "world" (6,10)
            cmd_select_prev_word(s1, 1, WordCtx::bare(MotionMode::Extend)) // grows backward to "hello world"
        },
        "<[hello world]-\n"
    );
}

#[test]
fn extend_select_prev_word_from_multi_word_selection() {
    // From a multi-word selection "-[bar baz]>" (anchor=4, head=10), extend-b
    // searches from the head (10, inside "baz") and finds "bar" (the word
    // immediately before "baz"), which is exactly the anchor's own word
    // ("bar", 4..6). Target == anchor unit, so the selection shrinks back to
    // just "bar" rather than growing to include "foo".
    //
    // "foo bar baz\n": f=0,o=1,o=2,' '=3,b=4,a=5,r=6,' '=7,b=8,a=9,z=10,'\n'=11
    assert_state!(
        "foo -[bar baz]>\n",
        |(text, sels)| cmd_select_prev_word(
            test_fixtures::testing::state(text, sels),
            1,
            WordCtx::bare(MotionMode::Extend)
        ),
        "foo -[bar]> baz\n"
    );
}

#[test]
fn extend_select_next_word_at_buffer_end_is_noop() {
    // From a selection covering the only word in the buffer, extend-w finds
    // no next word (only '\n' remains) and leaves the selection unchanged.
    assert_state!(
        "-[hello]>\n",
        |(text, sels)| cmd_select_next_word(
            test_fixtures::testing::state(text, sels),
            1,
            WordCtx::bare(MotionMode::Extend)
        ),
        "-[hello]>\n"
    );
}

#[test]
fn extend_select_prev_word_at_buffer_start_is_noop() {
    // The selection starts at pos 0; there is no previous word. Noop.
    assert_state!(
        "-[hello]> world\n",
        |(text, sels)| cmd_select_prev_word(
            test_fixtures::testing::state(text, sels),
            1,
            WordCtx::bare(MotionMode::Extend)
        ),
        "-[hello]> world\n"
    );
}

#[test]
fn extend_select_next_word_multi_cursor() {
    // Two cursors each independently grow toward the next word beyond their
    // own anchor's word. Because select_next_word skips the word under the
    // cursor and returns the *following* word, each cursor grows to include
    // the word after its current one.
    //
    // "foo bar baz qux\n": f=0..2,' '=3,b=4..6,' '=7,b=8..10,' '=11,q=12..14
    // cursor1 at 'f'(0): anchor unit "foo"(0,2); select_next_word(head=0) → "bar"(4,6) → grows to "foo bar".
    // cursor2 at 'b'(8): anchor unit "baz"(8,10); select_next_word(head=8) → "qux"(12,14) → grows to "baz qux".
    // Results (0,6) and (8,14) are disjoint, so no merge.
    assert_state!(
        "-{f}>oo bar -[b]>az qux\n",
        |(text, sels)| cmd_select_next_word(
            test_fixtures::testing::state(text, sels),
            1,
            WordCtx::bare(MotionMode::Extend)
        ),
        "-{foo bar}> -[baz qux]>\n"
    );
}

// ── extend_select word motions: shrink-on-reversal scenario ──────────────
//
// Walks the exact sequence a user gets pressing Ctrl-w / Ctrl-b repeatedly
// on "a b c" with "b" selected: grow forward, shrink back to "b", cross the
// anchor to grow backward (flipping direction), then cross back to shrink
// forward to "b" again. "a b c\n": a=0,' '=1,b=2,' '=3,c=4,'\n'=5.

#[test]
fn word_shrink_scenario_step1_grows_forward() {
    assert_state!(
        "a -[b]> c\n",
        |(text, sels)| cmd_select_next_word(
            test_fixtures::testing::state(text, sels),
            1,
            WordCtx::bare(MotionMode::Extend)
        ),
        "a -[b c]>\n"
    );
}

#[test]
fn word_shrink_scenario_step2_shrinks_to_anchor_word() {
    // select_prev_word from head=4 (inside "c") lands back on "b", the
    // anchor's own word, so the selection shrinks rather than growing past it.
    assert_state!(
        "a -[b c]>\n",
        |(text, sels)| cmd_select_prev_word(
            test_fixtures::testing::state(text, sels),
            1,
            WordCtx::bare(MotionMode::Extend)
        ),
        "a -[b]> c\n"
    );
}

#[test]
fn word_shrink_scenario_step3_crosses_anchor_flips_backward() {
    // select_prev_word from head=2 (inside "b") lands on "a", behind the
    // anchor's word, so the selection grows backward, flipping direction.
    assert_state!(
        "a -[b]> c\n",
        |(text, sels)| cmd_select_prev_word(
            test_fixtures::testing::state(text, sels),
            1,
            WordCtx::bare(MotionMode::Extend)
        ),
        "<[a b]- c\n"
    );
}

#[test]
fn word_shrink_scenario_step4_crosses_back_shrinks_forward() {
    // select_next_word from head=0 (inside "a") lands back on "b", the
    // anchor's own word, so the selection shrinks back to "b" and re-flips
    // to forward.
    assert_state!(
        "<[a b]- c\n",
        |(text, sels)| cmd_select_next_word(
            test_fixtures::testing::state(text, sels),
            1,
            WordCtx::bare(MotionMode::Extend)
        ),
        "a -[b]> c\n"
    );
}

// ── extend_select word motions: no truncation across the anchor ──────────
//
// Same round trip with multi-char words, to prove a word is never partially
// cut when the motion crosses the anchor: only ever included or excluded
// whole. "aaa bbb ccc\n": a=0..2,' '=3,b=4..6,' '=7,c=8..10,'\n'=11.

#[test]
fn word_no_truncation_grows_forward() {
    assert_state!(
        "aaa -[bbb]> ccc\n",
        |(text, sels)| cmd_select_next_word(
            test_fixtures::testing::state(text, sels),
            1,
            WordCtx::bare(MotionMode::Extend)
        ),
        "aaa -[bbb ccc]>\n"
    );
}

#[test]
fn word_no_truncation_shrinks_to_unit() {
    // Shrinks from "bbb ccc" back to just "bbb". "ccc" is dropped whole, not
    // trimmed to a single char.
    assert_state!(
        "aaa -[bbb ccc]>\n",
        |(text, sels)| cmd_select_prev_word(
            test_fixtures::testing::state(text, sels),
            1,
            WordCtx::bare(MotionMode::Extend)
        ),
        "aaa -[bbb]> ccc\n"
    );
}

#[test]
fn word_no_truncation_crossing_anchor_keeps_word_whole() {
    // From "bbb" alone, extend-b crosses the anchor into "aaa". The anchor's
    // word "bbb" stays fully selected (not cut down to one char) even though
    // the selection direction flips to backward.
    assert_state!(
        "aaa -[bbb]> ccc\n",
        |(text, sels)| cmd_select_prev_word(
            test_fixtures::testing::state(text, sels),
            1,
            WordCtx::bare(MotionMode::Extend)
        ),
        "<[aaa bbb]- ccc\n"
    );
}

#[test]
fn word_no_truncation_shrink_back_after_cross() {
    assert_state!(
        "<[aaa bbb]- ccc\n",
        |(text, sels)| cmd_select_next_word(
            test_fixtures::testing::state(text, sels),
            1,
            WordCtx::bare(MotionMode::Extend)
        ),
        "aaa -[bbb]> ccc\n"
    );
}

// ── extend_select word motions: flip redirects the extend ────────────────
//
// Flipping a selection (`Ctrl-e` / `o`) swaps anchor and head, and the
// anchor's word is re-derived from the new anchor on the next press, so
// flip hands the "fixed" end to the other side of the selection.

#[test]
fn word_extend_after_flip_shrinks_to_new_anchor_word() {
    // Flipped "b c": anchor on 'c'(4), head on 'b'(2). Extend-w's target from
    // the head is "c", the new anchor's own word, so the selection collapses
    // to it. Without the flip the same press is a no-op (no word after "c").
    assert_state!(
        "a <[b c]-\n",
        |(text, sels)| cmd_select_next_word(
            test_fixtures::testing::state(text, sels),
            1,
            WordCtx::bare(MotionMode::Extend)
        ),
        "a b -[c]>\n"
    );
}

#[test]
fn word_extend_backward_after_flip_grows_over_old_span() {
    // Same flipped start: extend-b's target "a" lies behind the new anchor's
    // word "c", so the selection grows backward from "c" over everything.
    // Without the flip the same press shrinks to "b" instead.
    assert_state!(
        "a <[b c]-\n",
        |(text, sels)| cmd_select_prev_word(
            test_fixtures::testing::state(text, sels),
            1,
            WordCtx::bare(MotionMode::Extend)
        ),
        "<[a b c]-\n"
    );
}

#[test]
fn extend_select_next_uppercase_word_unit_spans_punctuation() {
    // Under `W` rules, "foo-bar" is a single WORD unit (punctuation merges
    // with the adjacent word class). The anchor's unit is computed with the
    // same uppercase boundary fn, so it spans the whole hyphenated word, not
    // just "foo". "foo-bar baz\n": f=0,o=1,o=2,-=3,b=4,a=5,r=6,' '=7,b=8..10.
    assert_state!(
        "-[f]>oo-bar baz\n",
        |(text, sels)| cmd_select_next_uppercase_word(
            test_fixtures::testing::state(text, sels),
            1,
            WordCtx::bare(MotionMode::Extend)
        ),
        "-[foo-bar baz]>\n"
    );
}

// ── extend_select word motions: count > 1 within a single press ──────────
//
// `apply_word_select_extend`'s loop re-derives the anchor's unit and moves
// from the *current* head on every iteration (not just once at entry), so a
// count > 1 press must behave exactly like pressing the same key `count`
// times in a row. The loop is a separate path from a single step, so it
// needs its own coverage beyond count=1.

#[test]
fn extend_select_next_word_count_2_grows_two_words_forward() {
    // Each of the 2 iterations grows forward from the previous head, keeping
    // the same anchor unit ("foo") throughout, with no flip involved.
    // "foo bar baz qux\n": f=0..2,' '=3,b=4..6,' '=7,b=8..10,' '=11,q=12..14.
    assert_state!(
        "-[foo]> bar baz qux\n",
        |(text, sels)| cmd_select_next_word(
            test_fixtures::testing::state(text, sels),
            2,
            WordCtx::bare(MotionMode::Extend)
        ),
        "-[foo bar baz]> qux\n"
    );
}

#[test]
fn extend_select_next_word_count_2_flips_then_continues_forward() {
    // Start already flipped backward over "b c" (anchor on 'c'=4, head on
    // 'b'=2), the shape a prior extend-b press across the anchor leaves
    // behind. A count=2 extend-w press must, within a *single* dispatch:
    // iteration 1: motion from head=2 lands on "c", the anchor's own word,
    //   so the selection collapses (flips forward) to just "c" (matches the
    //   single-press behavior in `word_extend_after_flip_shrinks_to_new_anchor_word`);
    // iteration 2: motion from the new head=4 lands on "d", beyond the
    //   anchor's word, so the selection grows forward to "c d".
    // "a b c d e\n": a=0,' '=1,b=2,' '=3,c=4,' '=5,d=6,' '=7,e=8,'\n'=9.
    assert_state!(
        "a <[b c]- d e\n",
        |(text, sels)| cmd_select_next_word(
            test_fixtures::testing::state(text, sels),
            2,
            WordCtx::bare(MotionMode::Extend)
        ),
        "a b -[c d]> e\n"
    );
}

// ── extend_select word motions: anchor inside a combining grapheme cluster ─
//
// `anchor_unit` re-derives the anchor's word on every press from the
// position the anchor currently holds: the start of the word's last cluster
// after a backward grow, which for a word ending in a combining sequence is a
// multi-codepoint cluster.

#[test]
fn extend_select_next_word_anchor_ending_in_combining_cluster_stays_whole() {
    // "café" = c,a,f,e,´(U+0301 combining acute); the last two codepoints
    // form one grapheme cluster. The anchor sits on that cluster (7), what a
    // backward-crossing extend leaves as the anchor when its word ends in a
    // combining sequence.
    //
    // The cluster classifies by its base char: the combining mark alone
    // classifies as `Punctuation`, so reading it would truncate the
    // selection to "foo café-[´ bar]>" and lose "café" as a whole word.
    assert_state!(
        "foo <[cafe\u{0301}]- bar\n",
        |(text, sels)| cmd_select_next_word(
            test_fixtures::testing::state(text, sels),
            1,
            WordCtx::bare(MotionMode::Extend)
        ),
        "foo -[cafe\u{0301} bar]>\n"
    );
}

#[test]
fn extend_select_prev_word_anchor_ending_in_combining_cluster_stays_whole() {
    // Same cluster, opposite direction: anchor still on the accented
    // cluster (7), extend-b should grow backward to include "foo" while keeping
    // "café" whole rather than treating the accent as a separate unit.
    assert_state!(
        "foo <[cafe\u{0301}]- bar\n",
        |(text, sels)| cmd_select_prev_word(
            test_fixtures::testing::state(text, sels),
            1,
            WordCtx::bare(MotionMode::Extend)
        ),
        "<[foo cafe\u{0301}]- bar\n"
    );
}

#[test]
fn extend_select_next_word_whitespace_anchor_is_single_position() {
    // When the anchor sits on whitespace, its "unit" is just that one
    // position (not a word). Growing toward the next word doesn't try to
    // preserve or extend the whitespace run.
    assert_state!(
        "a -[ ]> b\n",
        |(text, sels)| cmd_select_next_word(
            test_fixtures::testing::state(text, sels),
            1,
            WordCtx::bare(MotionMode::Extend)
        ),
        "a -[  b]>\n"
    );
}

#[test]
fn extend_select_prev_word_multi_cursor_shrink_causes_merge() {
    // Two selections ("bar" and a cursor on "baz") each shrink-cross their
    // own anchor backward toward "foo"/"bar" respectively. The results
    // overlap ([0,6] and [4,10]), so `map`'s merge unifies them into one
    // selection spanning "foo bar baz".
    // "foo bar baz\n": f=0..2,' '=3,b=4..6,' '=7,b=8..10,'\n'=11.
    assert_state!(
        "foo -{bar}> -[b]>az\n",
        |(text, sels)| cmd_select_prev_word(
            test_fixtures::testing::state(text, sels),
            1,
            WordCtx::bare(MotionMode::Extend)
        ),
        "<[foo bar baz]-\n"
    );
}
