use super::super::*;
use super::{Comments, c_block_comments, html_comments};
use crate::auto_pairs::{DEFAULT_PAIRS, Pair};
use crate::edit::insert::line_indent_range;
use hume_core::{BlockCommentTokens, CommentTokens, LineCommentTokens};
use hume_editing::indent::BreakIndent;
use hume_editing::selection::{EditView, SelectionSet};
use hume_editing::tab_style::{IndentFormat, TabStyle};
use hume_editing::text::BufferText;
use hume_rope::cluster::ClusterStart;
use hume_rope::column::BufferLineCol;
use hume_rope::offset::{CharOffset, ExclusiveRange};
use test_fixtures::assert_state;
use test_fixtures::testing::IntoTestResult;

const HARD_4: IndentFormat = IndentFormat {
    style: TabStyle::Hard,
    width: 4,
};

const SOFT_4: IndentFormat = IndentFormat {
    style: TabStyle::Soft,
    width: 4,
};

/// Test-only stand-in for `arm_autoindent`: treats every current selection's
/// line as owned, as a session that has copied indent onto every cursor's
/// current line would.
fn owns_every_line(text: &BufferText, sels: &SelectionSet) -> Vec<ExclusiveRange<CharOffset>> {
    hume_editing::selection::EditView::bind(text, sels)
        .iter()
        .map(|sel| line_indent_range(text, sel.head().offset()).chars())
        .collect()
}

fn line_break_owning(text: BufferText, sels: SelectionSet) -> Edited {
    let allowed = owns_every_line(&text, &sels);
    break_with(
        text,
        sels,
        LineBreak::AtCursor,
        &allowed,
        &[],
        None,
        &mut Vec::new(),
    )
}

/// Plans and applies one line break with a provider that logs the offset of
/// every split it is asked for and answers `indent`.
fn break_with(
    text: BufferText,
    sels: SelectionSet,
    place: LineBreak,
    allowed: &[ExclusiveRange<CharOffset>],
    pairs: &[Pair],
    indent: Option<BreakIndent>,
    asked: &mut Vec<usize>,
) -> Edited {
    break_in(
        text,
        sels,
        place,
        allowed,
        pairs,
        Comments::None,
        logging(indent, asked),
    )
}

/// [`break_with`] in a language whose line comment tokens are `//` and
/// `///`, with nothing owned and no pairs.
fn break_in_comments(
    text: BufferText,
    sels: SelectionSet,
    place: LineBreak,
    indent: Option<BreakIndent>,
    asked: &mut Vec<usize>,
) -> Edited {
    let tokens = LineCommentTokens::from_strs(&["//", "///"]);
    break_in(
        text,
        sels,
        place,
        &[],
        &[],
        Comments::Tokens(CommentTokens::Line(&tokens)),
        logging(indent, asked),
    )
}

/// An indent provider that logs the offset of every split it is asked for
/// and answers `indent`.
fn logging(
    indent: Option<BreakIndent>,
    asked: &mut Vec<usize>,
) -> impl FnMut(ClusterStart) -> Option<BreakIndent> + '_ {
    move |split| {
        asked.push(split.offset().index());
        indent
    }
}

fn break_in(
    text: BufferText,
    sels: SelectionSet,
    place: LineBreak,
    allowed: &[ExclusiveRange<CharOffset>],
    pairs: &[Pair],
    comments: Comments<'_>,
    indent_at: impl FnMut(ClusterStart) -> Option<BreakIndent>,
) -> Edited {
    let comments = comments.resolve(
        line_break_comment_sites(EditView::bind(&text, &sels)),
        &text,
    );
    let plan = plan_line_breaks(
        EditView::bind(&text, &sels),
        place,
        allowed,
        pairs,
        SOFT_4,
        NewLineIndent::Smart(indent_at),
        &comments,
    );
    apply_line_break_plan(test_fixtures::testing::state(text, sels), plan)
}

/// The comment sites a line break reads for `sels`, in a language with no
/// comment tokens.
fn no_comments(text: &BufferText, sels: &SelectionSet) -> SiteComments {
    line_break_comment_sites(EditView::bind(text, sels)).resolve(text, |_| None)
}

fn clear_trailing_blanks_owning(text: BufferText, sels: SelectionSet) -> Edited {
    let allowed = owns_every_line(&text, &sels);
    clear_owned_trailing_blanks(test_fixtures::testing::state(text, sels), &allowed)
}

// ── insert_char ───────────────────────────────────────────────────────────

#[test]
fn insert_char_at_cursor_start() {
    // Cursor on 'h'; 'x' inserted before it; cursor advances to 'h'.
    assert_state!(
        "-[h]>ello\n",
        |(text, sels)| insert_char(test_fixtures::testing::state(text, sels), 'x'),
        "x-[h]>ello\n"
    );
}

#[test]
fn insert_char_at_cursor_middle() {
    // Cursor on second 'l' (offset 3); 'x' inserted, cursor on 'l'.
    assert_state!(
        "hel-[l]>o\n",
        |(text, sels)| insert_char(test_fixtures::testing::state(text, sels), 'x'),
        "helx-[l]>o\n"
    );
}

#[test]
fn insert_char_at_cursor_eof() {
    // Cursor at EOF (offset 5); 'x' appended; cursor at new EOF.
    assert_state!(
        "hello-[\n]>",
        |(text, sels)| insert_char(test_fixtures::testing::state(text, sels), 'x'),
        "hellox-[\n]>"
    );
}

#[test]
fn insert_char_into_empty_buffer() {
    assert_state!(
        "-[\n]>",
        |(text, sels)| insert_char(test_fixtures::testing::state(text, sels), 'x'),
        "x-[\n]>"
    );
}

#[test]
fn insert_char_replaces_forward_selection() {
    // Selection anchor=0, head=3 covers 'h','e','l','l' (4 chars).
    // Delete [0,4), insert 'x', cursor at 1.
    assert_state!(
        "-[hell]>o\n",
        |(text, sels)| insert_char(test_fixtures::testing::state(text, sels), 'x'),
        "x-[o]>\n"
    );
}

#[test]
fn insert_char_replaces_selection_grapheme_base() {
    // The selection's last cluster is {e\u{0301}} = é, so typing 'Z' replaces
    // all of "café" and leaves no orphaned accent: "Z x\n", cursor on ' '.
    assert_state!(
        "-[cafe\u{0301}]> x\n",
        |(text, sels)| insert_char(test_fixtures::testing::state(text, sels), 'Z'),
        "Z-[ ]>x\n"
    );
}

#[test]
fn insert_char_replaces_whole_buffer() {
    assert_state!(
        "-[hello]>\n",
        |(text, sels)| insert_char(test_fixtures::testing::state(text, sels), 'x'),
        "x-[\n]>"
    );
}

#[test]
fn insert_char_replaces_backward_selection() {
    // anchor=3, head=0 covers chars 0-3 ('h','e','l','l'): "hell" (4 chars).
    // Delete [0,4), insert 'x' at 0, cursor at 1.
    // Text "hello" → remove "hell" → "o", insert 'x' → "xo".
    assert_state!(
        "<[hell]-o\n",
        |(text, sels)| insert_char(test_fixtures::testing::state(text, sels), 'x'),
        "x-[o]>\n"
    );
}

#[test]
fn insert_char_two_cursors() {
    // Cursors at 0 and 3. Insert 'x' at both positions.
    // Changeset: Insert("x"), Retain(3), Insert("x"), Retain(4).
    // Result: "xfoox bar", cursors at 1 and 5.
    assert_state!(
        "-{f}>oo-[ ]>bar\n",
        |(text, sels)| insert_char(test_fixtures::testing::state(text, sels), 'x'),
        "x-{f}>oox-[ ]>bar\n"
    );
}

#[test]
fn insert_char_unicode() {
    // Insert a multi-byte char (2 bytes in UTF-8, 1 char offset).
    assert_state!(
        "caf-[é]>\n",
        |(text, sels)| insert_char(test_fixtures::testing::state(text, sels), 'à'),
        "cafà-[é]>\n"
    );
}

// ── insert_values ─────────────────────────────────────────────────────────

fn iv(text: BufferText, sels: SelectionSet, values: &[&str]) -> Edited {
    let values: Vec<String> = values.iter().map(|v| v.to_string()).collect();
    let state = test_fixtures::testing::state(text, sels);
    let placed = insert_placed(&values, state.view().len());
    insert_values(state, &placed)
}

#[test]
fn insert_values_gives_each_cursor_its_own_value_when_counts_match() {
    assert_state!(
        "-{h}>ell-[o]>\n",
        |(text, sels)| iv(text, sels, &["AB", "CD"]),
        "AB-{h}>ellCD-[o]>\n"
    );
}

#[test]
fn insert_values_joins_them_at_every_cursor_when_counts_differ() {
    assert_state!(
        "-{h}>ell-[o]>\n",
        |(text, sels)| iv(text, sels, &["A", "B", "C"]),
        "ABC-{h}>ellABC-[o]>\n"
    );
}

#[test]
fn insert_values_joins_them_at_a_single_cursor() {
    assert_state!(
        "-[h]>i\n",
        |(text, sels)| iv(text, sels, &["A", "B"]),
        "AB-[h]>i\n"
    );
}

#[test]
fn insert_values_of_an_empty_list_changes_nothing() {
    assert_state!("-[h]>i\n", |(text, sels)| iv(text, sels, &[]), "-[h]>i\n");
}

#[test]
fn insert_values_leaves_a_cursor_whose_value_is_empty_in_place() {
    assert_state!(
        "-{h}>ell-[o]>\n",
        |(text, sels)| iv(text, sels, &["", "CD"]),
        "-{h}>ellCD-[o]>\n"
    );
}

#[test]
fn insert_values_leaves_a_selection_whose_value_is_empty() {
    assert_state!(
        "-{he}>l-[lo]>\n",
        |(text, sels)| iv(text, sels, &["", "CD"]),
        "-{he}>lCD-[\n]>"
    );
}

#[test]
fn insert_values_replaces_each_selection_with_its_own_value() {
    assert_state!(
        "-{he}>l-[lo]>\n",
        |(text, sels)| iv(text, sels, &["AB", "CD"]),
        "AB-{l}>CD-[\n]>"
    );
}

// ── insert_str ────────────────────────────────────────────────────────────
//
// Bulk-string counterpart of insert_char, used for terminal paste. Mirrors
// insert_char's cases plus multi-char-specific ones (multi-line text,
// grapheme clusters spanning the inserted text, identity on empty string).

#[test]
fn insert_str_at_cursor_start() {
    assert_state!(
        "-[h]>ello\n",
        |(text, sels)| insert_str(test_fixtures::testing::state(text, sels), "xyz"),
        "xyz-[h]>ello\n"
    );
}

#[test]
fn insert_str_at_cursor_eof() {
    assert_state!(
        "hello-[\n]>",
        |(text, sels)| insert_str(test_fixtures::testing::state(text, sels), "xyz"),
        "helloxyz-[\n]>"
    );
}

#[test]
fn insert_str_replaces_forward_selection() {
    // Selection covers "hell" (4 chars); replaced by "xyz".
    assert_state!(
        "-[hell]>o\n",
        |(text, sels)| insert_str(test_fixtures::testing::state(text, sels), "xyz"),
        "xyz-[o]>\n"
    );
}

#[test]
fn insert_str_replaces_backward_selection() {
    assert_state!(
        "<[hell]-o\n",
        |(text, sels)| insert_str(test_fixtures::testing::state(text, sels), "xyz"),
        "xyz-[o]>\n"
    );
}

#[test]
fn insert_str_over_last_line_ending_in_newline_adds_no_blank_line() {
    assert_state!(
        "abc\n-[def\n]>",
        |(text, sels)| insert_str(test_fixtures::testing::state(text, sels), "xyz\n"),
        "abc\nxyz-[\n]>"
    );
}

#[test]
fn insert_str_over_middle_line_ending_in_newline_adds_no_blank_line() {
    assert_state!(
        "abc\n-[def\n]>ghi\n",
        |(text, sels)| insert_str(test_fixtures::testing::state(text, sels), "xyz\n"),
        "abc\nxyz\n-[g]>hi\n"
    );
}

#[test]
fn insert_str_two_cursors() {
    // Cursors at 0 and 3; "xy" inserted at both.
    assert_state!(
        "-{f}>oo-[ ]>bar\n",
        |(text, sels)| insert_str(test_fixtures::testing::state(text, sels), "xy"),
        "xy-{f}>ooxy-[ ]>bar\n"
    );
}

#[test]
fn insert_str_normalizes_line_endings() {
    // Insert-mode paste and dot-repeat replay both land here, and neither
    // guarantees LF. The builder normalizes every insertion, so no op in
    // this crate has to.
    assert_state!(
        "-[h]>ello\n",
        |(text, sels)| insert_str(test_fixtures::testing::state(text, sels), "x\r\ny"),
        "x\ny-[h]>ello\n"
    );
    assert_state!(
        "-[h]>ello\n",
        |(text, sels)| insert_str(test_fixtures::testing::state(text, sels), "x\ry"),
        "x\ny-[h]>ello\n"
    );
}

#[test]
fn insert_str_unicode_grapheme() {
    // Pasted text itself contains a combining sequence (é = e + combining
    // acute). Cursor lands after the whole pasted span via new_pos(), never
    // mid-cluster.
    assert_state!(
        "caf-[é]>\n",
        |(text, sels)| insert_str(test_fixtures::testing::state(text, sels), "e\u{0301}"),
        "cafe\u{0301}-[é]>\n"
    );
}

#[test]
fn insert_str_multiline() {
    // Pasted text contains an embedded newline; buffer's structural trailing
    // \n is untouched.
    assert_state!(
        "h-[e]>llo\n",
        |(text, sels)| insert_str(test_fixtures::testing::state(text, sels), "X\nY"),
        "hX\nY-[e]>llo\n"
    );
}

#[test]
fn insert_str_empty_is_identity() {
    assert_state!(
        "-[h]>ello\n",
        |(text, sels)| insert_str(test_fixtures::testing::state(text, sels), ""),
        "-[h]>ello\n"
    );
}

// ── insert_tab ────────────────────────────────────────────────────────────

#[test]
fn insert_tab_hard_at_cursor() {
    // Hard tab at col 0 → inserts '\t', cursor stays on the original char.
    assert_state!(
        "-[h]>ello\n",
        |(text, sels)| insert_tab(test_fixtures::testing::state(text, sels), HARD_4),
        "\t-[h]>ello\n"
    );
}

#[test]
fn insert_tab_hard_mid_line() {
    assert_state!(
        "hel-[l]>o\n",
        |(text, sels)| insert_tab(test_fixtures::testing::state(text, sels), HARD_4),
        "hel\t-[l]>o\n"
    );
}

#[test]
fn insert_tab_hard_replaces_selection() {
    // Tab over a selection replaces it, same as typing any char.
    assert_state!(
        "-[hell]>o\n",
        |(text, sels)| insert_tab(test_fixtures::testing::state(text, sels), HARD_4),
        "\t-[o]>\n"
    );
}

#[test]
fn insert_tab_hard_two_cursors() {
    assert_state!(
        "-{f}>oo-[ ]>bar\n",
        |(text, sels)| insert_tab(test_fixtures::testing::state(text, sels), HARD_4),
        "\t-{f}>oo\t-[ ]>bar\n"
    );
}

#[test]
fn insert_tab_soft_at_display_col0_inserts_full_width() {
    // Soft tab at col 0, tw=4 → 4 spaces.
    assert_state!(
        "-[h]>ello\n",
        |(text, sels)| insert_tab(test_fixtures::testing::state(text, sels), SOFT_4),
        "    -[h]>ello\n"
    );
}

#[test]
fn insert_tab_soft_at_display_col2_inserts_two_spaces() {
    // Soft tab at col 2, tw=4 → 2 spaces (to reach next stop at col 4).
    assert_state!(
        "he-[l]>lo\n",
        |(text, sels)| insert_tab(test_fixtures::testing::state(text, sels), SOFT_4),
        "he  -[l]>lo\n"
    );
}

#[test]
fn insert_tab_soft_at_display_col4_inserts_full_width() {
    // Already on a tab stop (col 4) → full tab-width of spaces.
    assert_state!(
        "abcd-[e]>\n",
        |(text, sels)| insert_tab(test_fixtures::testing::state(text, sels), SOFT_4),
        "abcd    -[e]>\n"
    );
}

#[test]
fn insert_tab_soft_after_tab_uses_current_display_col() {
    // "\tx" → cursor after 'x' is at display col 5, tw=4 → 3 spaces to col 8.
    assert_state!(
        "\tx-[y]>\n",
        |(text, sels)| insert_tab(test_fixtures::testing::state(text, sels), SOFT_4),
        "\tx   -[y]>\n"
    );
}

#[test]
fn insert_tab_soft_measures_a_later_cursor_against_the_line_the_deletion_left() {
    // The first selection spans into line 1 and leaves "x" + 3 spaces + "d" on
    // one line, so the cursor on "e" sits at display col 5 and needs 3 spaces,
    // though "e" is at col 2 of its own line in the original text.
    assert_state!(
        "x-{ab\nc}>d-[e]>\n",
        |(text, sels)| insert_tab(test_fixtures::testing::state(text, sels), SOFT_4),
        "x   -{d}>   -[e]>\n"
    );
}

#[test]
fn insert_tab_soft_tab_width_8() {
    // tw=8 at col 0 → 8 spaces.
    assert_state!(
        "-[h]>i\n",
        |(text, sels)| insert_tab(
            test_fixtures::testing::state(text, sels),
            IndentFormat {
                style: TabStyle::Soft,
                width: 8
            }
        ),
        "        -[h]>i\n"
    );
}

#[test]
fn insert_tab_soft_replaces_selection() {
    // Soft tab over a selection: delete selection, insert spaces for the
    // cursor's column (which is the selection start).
    assert_state!(
        "-[hell]>o\n",
        |(text, sels)| insert_tab(test_fixtures::testing::state(text, sels), SOFT_4),
        "    -[o]>\n"
    );
}

#[test]
fn insert_tab_soft_two_cursors_different_lines() {
    // Two cursors on different lines: each column is independent.
    // Line 0: cursor on 'c' (col 2) → 2 spaces to reach col 4.
    // Line 1: cursor on 'z' (col 2) → 2 spaces to reach col 4.
    assert_state!(
        "ab-{c}>\nxy-[z]>\n",
        |(text, sels)| insert_tab(test_fixtures::testing::state(text, sels), SOFT_4),
        "ab  -{c}>\nxy  -[z]>\n"
    );
}

#[test]
fn insert_tab_soft_two_cursors_same_line() {
    // Two cursors on the SAME line: cursor 1's effective column accounts for
    // the spaces cursor 0 already inserted, so it aligns to the correct stop.
    //
    // "abc xyz\n": cursor 0 on 'c' (col 2), cursor 1 on 'z' (col 6). tw=4.
    // Cursor 0: col 2 → 2 spaces to reach col 4. display_col_shift = +2.
    // Cursor 1: original col 6 + shift 2 = effective col 8. 8 is a tab stop,
    //           so a full tw=4 spaces to reach col 12.
    // After cursor 0's 2 spaces, 'z' sits at col 8; next stop = 12;
    // spaces needed = 4.
    assert_state!(
        "ab-{c}> xy-[z]>\n",
        |(text, sels)| insert_tab(test_fixtures::testing::state(text, sels), SOFT_4),
        "ab  -{c}> xy    -[z]>\n"
    );
}

#[test]
fn insert_tab_soft_two_cursors_same_line_not_on_stop() {
    // Both cursors on the same line; cursor 0 is NOT at col 0, so cursor 1's
    // effective col is not a multiple of tw. Verifies the arithmetic mid-stop.
    //
    // "abcde fgh\n": cursor 0 on 'd' (col 3), cursor 1 on 'h' (col 8). tw=4.
    // Cursor 0: col 3 → 1 space to reach col 4. display_col_shift = +1.
    // Cursor 1: original col 8 + shift 1 = effective col 9. Next stop = 12.
    //           Spaces = 12 - 9 = 3.
    // After cursor 0's 1 space, 'h' is at col 9; next stop at col 12;
    // spaces needed = 3.
    assert_state!(
        "abc-{d}>e fg-[h]>\n",
        |(text, sels)| insert_tab(test_fixtures::testing::state(text, sels), SOFT_4),
        "abc -{d}>e fg   -[h]>\n"
    );
}

#[test]
fn insert_tab_soft_expands_a_tab_between_cursors_from_the_stop_the_first_left() {
    // "a\tx": cursor 0 on the tab (col 1) gets 3 spaces and so ends on col 4.
    // The tab then runs from col 4 to col 8, where cursor 1 sits and gets a
    // full 4. Measured against the original text the tab would end at col 4.
    assert_state!(
        "a-{\t}>-[x]>\n",
        |(text, sels)| insert_tab(test_fixtures::testing::state(text, sels), SOFT_4),
        "a   -{\t}>    -[x]>\n"
    );
}

#[test]
fn insert_tab_soft_tab_width_1() {
    // Minimum tab width: every column is a stop, so exactly one space is
    // inserted regardless of the cursor's column.
    assert_state!(
        "-[h]>i\n",
        |(text, sels)| insert_tab(
            test_fixtures::testing::state(text, sels),
            IndentFormat {
                style: TabStyle::Soft,
                width: 1
            }
        ),
        " -[h]>i\n"
    );
    assert_state!(
        "he-[l]>lo\n",
        |(text, sels)| insert_tab(
            test_fixtures::testing::state(text, sels),
            IndentFormat {
                style: TabStyle::Soft,
                width: 1
            }
        ),
        "he -[l]>lo\n"
    );
}

// ── insert_char edge cases ────────────────────────────────────────────────

#[test]
fn insert_char_newline() {
    // Inserting '\n' is mechanically identical to any other char: it goes
    // before the cursor character, cursor stays on the original char (now shifted).
    assert_state!(
        "-[h]>ello\n",
        |(text, sels)| insert_char(test_fixtures::testing::state(text, sels), '\n'),
        "\n-[h]>ello\n"
    );
}

// ── Clusters, wide chars and unicode indent ───────────────────────────────

#[test]
fn line_break_copies_a_space_and_combining_mark_indent_whole() {
    assert_state!(
        " \u{301}-[x]>\n",
        |(text, sels)| break_with(
            text,
            sels,
            LineBreak::AtCursor,
            &[],
            &[],
            None,
            &mut Vec::new()
        ),
        " \u{301}\n \u{301}-[x]>\n"
    );
}

#[test]
fn line_break_copies_a_non_breaking_space_indent() {
    assert_state!(
        "\u{a0}\u{3000}-[x]>\n",
        |(text, sels)| break_with(
            text,
            sels,
            LineBreak::AtCursor,
            &[],
            &[],
            None,
            &mut Vec::new()
        ),
        "\u{a0}\u{3000}\n\u{a0}\u{3000}-[x]>\n"
    );
}

#[test]
fn above_line_copies_a_non_breaking_space_indent() {
    assert_state!(
        "\u{a0}-[b]>ar\n",
        |(text, sels)| break_with(
            text,
            sels,
            LineBreak::AboveLine,
            &[],
            &[],
            None,
            &mut Vec::new()
        ),
        "\u{a0}-[\n]>\u{a0}bar\n"
    );
}

#[test]
fn insert_tab_soft_counts_a_wide_char_as_two_columns() {
    // Cursor after one 2-cell CJK char sits at display col 2: two spaces to col 4.
    assert_state!(
        "\u{6f22}-[x]>\n",
        |(text, sels)| insert_tab(test_fixtures::testing::state(text, sels), SOFT_4),
        "\u{6f22}  -[x]>\n"
    );
}

#[test]
fn insert_tab_soft_counts_a_combining_cluster_as_one_column() {
    assert_state!(
        "e\u{301}-[x]>\n",
        |(text, sels)| insert_tab(test_fixtures::testing::state(text, sels), SOFT_4),
        "e\u{301}   -[x]>\n"
    );
}

#[test]
fn line_break_over_the_last_line_adds_no_blank_line() {
    assert_state!(
        "abc\n-[def\n]>",
        |(text, sels)| line_break_owning(text, sels),
        "abc\n-[\n]>"
    );
}

#[test]
fn line_break_over_an_indented_last_line_keeps_the_indent() {
    assert_state!(
        "  abc\n  -[def\n]>",
        |(text, sels)| line_break_owning(text, sels),
        "  abc\n  \n  -[\n]>"
    );
}

#[test]
fn line_break_over_a_middle_selection_lands_after_it() {
    assert_state!(
        "abc\n-[def\n]>ghi\n",
        |(text, sels)| line_break_owning(text, sels),
        "abc\n\n-[g]>hi\n"
    );
}

fn indent(width: u32, after_token: bool) -> Option<BreakIndent> {
    Some(BreakIndent {
        width: BufferLineCol::new(width),
        after_token,
    })
}

mod comment_continuation;
mod line_break;
