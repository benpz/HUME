use super::super::*;
use hume_editing::selection::SelectionSet;
use hume_editing::text::BufferText;
use pretty_assertions::assert_eq;
use test_fixtures::assert_state;

// ── align_selections ──────────────────────────────────────────────────────────

#[test]
fn align_single_selection_noop() {
    // Only the primary: always at target col, no change.
    assert_state!(
        "foo -[=]> 1\n",
        |(text, sels)| align_selections(test_fixtures::testing::state(text, sels), 4),
        "foo -[=]> 1\n"
    );
}

#[test]
fn align_forward_insert_spaces() {
    // Primary '=' at col 4 ("foo ="). Secondary '=' at col 3 ("fo =").
    // One space inserted before secondary to reach col 4.
    assert_state!(
        "foo -{=}> 1\nfo -[=]> 2\n",
        |(text, sels)| align_selections(test_fixtures::testing::state(text, sels), 4),
        "foo -{=}> 1\nfo  -[=]> 2\n"
    );
}

#[test]
fn align_forward_multiple_spaces_inserted() {
    // Primary '=' at col 2 (on line "ab=c"). Secondary '=' at col 0 (on line "=de").
    // Two spaces inserted before secondary to reach col 2.
    // "foo = 1" has no selection, just buffer content.
    assert_state!(
        "foo = 1\nab-{=}>c\n-[=]>de\n",
        |(text, sels)| align_selections(test_fixtures::testing::state(text, sels), 4),
        "foo = 1\nab-{=}>c\n  -[=]>de\n"
    );
}

#[test]
fn align_forward_two_secondaries_insert() {
    // Primary '=' at col 6 (first sel). Both secondaries need spaces.
    // "foobar = 1": primary '=' at col 7
    // "foo = 2":    secondary '=' at col 4, needs 3 spaces
    // "fo = 3":     secondary '=' at col 3, needs 4 spaces
    assert_state!(
        "foobar -{=}> 1\nfoo -[=]> 2\nfo -[=]> 3\n",
        |(text, sels)| align_selections(test_fixtures::testing::state(text, sels), 4),
        "foobar -{=}> 1\nfoo    -[=]> 2\nfo     -[=]> 3\n"
    );
}

#[test]
fn align_forward_remove_spaces() {
    // Line 0 (primary): '=' at col 3 after one space, which stays.
    // Line 1: '=' at col 6 after three spaces, of which two can go, so it
    // reaches col 4 at best. The target is col 4: line 0 gains a space,
    // line 1 loses two.
    assert_state!(
        "fo -{=}> 1\nfoo   -[=]> 2\n",
        |(text, sels)| align_selections(test_fixtures::testing::state(text, sels), 4),
        "fo  -{=}> 1\nfoo -[=]> 2\n"
    );
}

#[test]
fn align_forward_clamped_removal_one_space_left() {
    // Line 0 (primary): '=' at col 2, with no space before it.
    // Line 1: '=' at col 7 after two spaces, of which one can go, so it
    // reaches col 6 at best. The target is col 6: line 0 gains four spaces,
    // line 1 loses one.
    assert_state!(
        "ab-{=}>\nabcde  -[=]>\n",
        |(text, sels)| align_selections(test_fixtures::testing::state(text, sels), 4),
        "ab    -{=}>\nabcde -[=]>\n"
    );
}

#[test]
fn align_clamped_exactly_one_space_available_removes_nothing() {
    // Line 0 (primary): '=' at col 3 after one space, which stays.
    // Line 1: '=' at col 4 after one space, which stays too, so the target
    // is col 4: line 0 gains a space and line 1 is unchanged.
    assert_state!(
        "fo -{=}>\nfoo -[=]>\n",
        |(text, sels)| align_selections(test_fixtures::testing::state(text, sels), 4),
        "fo  -{=}>\nfoo -[=]>\n"
    );
}

#[test]
fn align_bidirectional_insert_and_remove() {
    // Primary (first sel) '=' at col 4.
    // Second sel '=' at col 3: insert 1 space → col 4.
    // Third sel '=' at col 6 with 3 spaces before it: 2 of them go, one
    // stays, col 4.
    assert_state!(
        "foo -{=}>\nfo -[=]>\nfoo   -[=]>\n",
        |(text, sels)| align_selections(test_fixtures::testing::state(text, sels), 4),
        "foo -{=}>\nfo  -[=]>\nfoo -[=]>\n"
    );
}

#[test]
fn align_direction_preserved_forward() {
    // Forward selection spans multiple chars; direction preserved after align.
    assert_state!(
        "foo -{== }> 1\nfo -[== ]> 2\n",
        |(text, sels)| align_selections(test_fixtures::testing::state(text, sels), 4),
        "foo -{== }> 1\nfo  -[== ]> 2\n"
    );
}

#[test]
fn align_backward_selection_right_aligns() {
    // Backward selection: anchor = right edge. Primary anchor at col 5.
    // "foo  = 1": primary, backward '=' anchor at col 5.
    // "foo = 2":  secondary, backward '=' anchor at col 4. Insert 1 space.
    assert_state!(
        "foo  <{=}- 1\nfoo <[=]- 2\n",
        |(text, sels)| align_selections(test_fixtures::testing::state(text, sels), 4),
        "foo  <{=}- 1\nfoo  <[=]- 2\n"
    );
}

#[test]
fn align_multiline_passthrough() {
    // Primary '=' at col 4. Single-line secondary '=' at col 3 gets +1 space.
    // Multiline "bar\nbaz" spans two lines and is passed through unchanged, but its
    // buffer positions shift by +1 (the space inserted for the single-line sel).
    assert_state!(
        "foo -{=}>\nfo -[=]>\nfoo -[bar\nbaz]>\n",
        |(text, sels)| align_selections(test_fixtures::testing::state(text, sels), 4),
        "foo -{=}>\nfo  -[=]>\nfoo -[bar\nbaz]>\n"
    );
}

#[test]
fn align_primary_unchanged() {
    // Both '=' already share a column, so nothing changes.
    assert_state!(
        "foo -{=}>\nfoo -[=]>\n",
        |(text, sels)| align_selections(test_fixtures::testing::state(text, sels), 4),
        "foo -{=}>\nfoo -[=]>\n"
    );
}

#[test]
fn align_remove_tab_before_selection() {
    // A tab counts as whitespace in the run before a selection.
    //
    // Buffer " =\n  \t=\n", tab_width 4:
    //   Line 0: ' '+'=', primary '=' at display col 1.
    //   Line 1: ' ',' ','\t','=', secondary '=' at display col 4 (the tab
    //     at position 2 advances only to column 4, `tab_advance(2, 4)`).
    //
    // Removing line 1's removable run (' ', '\t') brings its '=' back from
    // col 4 to col 1, the primary's own column, so the primary never moves.
    let text = BufferText::from(" =\n  \t=\n");
    let sels = SelectionSet::new(
        &text,
        vec![
            test_fixtures::testing::cursor(&text, 1), // primary: '=' col 1
            test_fixtures::testing::cursor(&text, 6), // secondary: '=' col 4
        ],
        0,
    );
    let (new_text, _new_sels, _cs) = test_fixtures::testing::parts(align_selections(
        test_fixtures::testing::state(text, sels),
        4,
    ));
    assert_eq!(
        new_text.to_string(),
        " =\n =\n",
        "cell-accurate compression reaches the primary's own baseline exactly, \
         so the primary itself never has to move"
    );
}

#[test]
fn align_tab_in_removable_run_pads_to_exact_target() {
    // Primary "aa =" has '=' at display col 3. Secondary "a \t=" has '=' at
    // display col 4 (tab_width 4: 'a' col 0→1, ' ' col 1→2, '\t' col 2→4).
    // The run before it keeps its first char, the space, so only the tab
    // can go.
    //
    // The target stays the primary's col 3, since the secondary can reach
    // col 2. Secondary needs to lose 1 cell, but its only removable unit is
    // the whole tab, which frees 2 (col 2→4), one more than needed. Deleting
    // the tab and padding 1 space back lands '=' on col 3, not one column
    // left of it.
    let text = BufferText::from("aa =\na \t=\n");
    let sels = SelectionSet::new(
        &text,
        vec![
            test_fixtures::testing::cursor(&text, 3), // primary: '=' col 3
            test_fixtures::testing::cursor(&text, 8), // secondary: '=' col 4
        ],
        0,
    );
    let (new_text, _new_sels, _cs) = test_fixtures::testing::parts(align_selections(
        test_fixtures::testing::state(text, sels),
        4,
    ));
    assert_eq!(
        new_text.to_string(),
        "aa =\na  =\n",
        "the tab's whole-unit granularity overshoots the exact target by 1 cell; \
         that cell is padded back with a space so '=' lands precisely on col 3"
    );
}

#[test]
fn align_accounts_for_a_tab_before_the_alignment_point() {
    // Primary "a\tx = 1" at tab_width 4: 'a' (col 0→1), '\t' (col 1→4,
    // `tab_advance(1, 4)`), 'x' (col 4→5), ' ' (col 5→6), so '=' sits at
    // *display* col 6 though it's only the 4th grapheme cluster on the
    // line. Secondary "bb = 2" has no tab, so its grapheme and display
    // columns agree (3). Aligning by grapheme column alone would insert
    // just enough spaces to match column 4, landing secondary's '=' two
    // display columns left of primary's, visibly ragged despite matching
    // grapheme counts. Aligning by display column inserts enough to match
    // column 6, where both actually line up on screen.
    let text = BufferText::from("a\tx = 1\nbb = 2\n");
    let sels = SelectionSet::new(
        &text,
        vec![
            test_fixtures::testing::cursor(&text, 4), // primary: '=' in "a\tx = 1"
            test_fixtures::testing::cursor(&text, 11), // secondary: '=' in "bb = 2"
        ],
        0,
    );
    let (new_text, _new_sels, _cs) = test_fixtures::testing::parts(align_selections(
        test_fixtures::testing::state(text, sels),
        4,
    ));
    assert_eq!(
        new_text.to_string(),
        "a\tx = 1\nbb    = 2\n",
        "secondary's '=' must reach display col 6, matching primary's, not grapheme col 4"
    );
}

#[test]
fn align_two_slots_per_line() {
    // Multi-slot: primary line has 2 selections defining 2 slot targets.
    // Target for slot 1 is derived per-line from baseline + that line's own
    // gap to slot 0, so line 1's wider gap before 'z' costs it a space
    // while line 0's 'b' gains one.
    assert_state!(
        "-{a}> -[b]>\n-[xy]>  -[z]>\n",
        |(text, sels)| align_selections(test_fixtures::testing::state(text, sels), 4),
        "-{a}>  -[b]>\n-[xy]> -[z]>\n"
    );
}

#[test]
fn align_two_slots_overflow_widens_primary() {
    // Multi-slot: another line's wider content forces target[1] past baseline,
    // so spaces are inserted on the primary line too (primary may move).
    assert_state!(
        "-{x}> -[y]>\n-[loooong]> -[z]>\n",
        |(text, sels)| align_selections(test_fixtures::testing::state(text, sels), 4),
        "-{x}>       -[y]>\n-[loooong]> -[z]>\n"
    );
}

#[test]
fn align_two_slots_static_text_between() {
    // Static non-selected text before slot 0 and between slots must
    // set the floor, not the selection edge geometry.
    //
    // Input (each '=' and '//' selected, primary on line 0's '='):
    //   "const foo -[=]> 444; -[//]> foo\n"
    //   "const foobar -[=]> 6757383; -[//]> bar\n"
    //   "const a -[=]> 34; -[//]> a\n"
    let text = BufferText::from(
        "const foo = 444; // foo\nconst foobar = 6757383; // bar\nconst a = 34; // a\n",
    );
    let sels = SelectionSet::new(
        &text,
        vec![
            test_fixtures::testing::cursor(&text, 10), // primary: '=' on line 0
            test_fixtures::testing::cursor(&text, 17), // '//' on line 0
            test_fixtures::testing::cursor(&text, 37), // '=' on line 1
            test_fixtures::testing::cursor(&text, 48), // '//' on line 1
            test_fixtures::testing::cursor(&text, 63), // '=' on line 2
            test_fixtures::testing::cursor(&text, 69), // '//' on line 2
        ],
        0,
    );
    let (new_text, _new_sels, _cs) = test_fixtures::testing::parts(align_selections(
        test_fixtures::testing::state(text, sels),
        4,
    ));
    assert_eq!(
        new_text.to_string(),
        "const foo    = 444;     // foo\nconst foobar = 6757383; // bar\nconst a      = 34;      // a\n",
        "slots must widen to clear the widest line's non-removable content"
    );
}

#[test]
fn align_extras_on_same_line_pass_through() {
    // When a non-primary line has more selections than the primary line (N=1 here),
    // the extra selections (slot >= N) only move with the edits before them;
    // selection count is preserved.
    assert_state!(
        "foo -{x}>\na -[b]> -[c]>\n",
        |(text, sels)| align_selections(test_fixtures::testing::state(text, sels), 4),
        "foo -{x}>\na   -[b]> -[c]>\n"
    );
}

// ── Wide chars, tabs and clusters ─────────────────────────────────────────

#[test]
fn align_measures_a_later_slot_after_padding_pushes_a_tab_to_the_next_stop() {
    // Right-aligning "1" under "1234" fills its line up to the first stop,
    // so the tab after it reaches 8, where "5" already sits: "2" needs no
    // padding.
    assert_state!(
        "<{1}-\t<[2]-\n<[1234]-\t<[5]-\n",
        |(text, sels)| align_selections(test_fixtures::testing::state(text, sels), 4),
        "   <{1}-\t<[2]-\n<[1234]-\t<[5]-\n"
    );
}

#[test]
fn align_measures_a_later_slot_after_a_tab_absorbs_the_padding() {
    // Right-aligning "1" under "12" adds one space, which the tab after it
    // absorbs: "2" and "5" both stay on column 4.
    assert_state!(
        "<{1}-\t<[2]-\n<[12]-\t<[5]-\n",
        |(text, sels)| align_selections(test_fixtures::testing::state(text, sels), 4),
        " <{1}-\t<[2]-\n<[12]-\t<[5]-\n"
    );
}

#[test]
fn align_counts_a_wide_char_as_two_columns() {
    // '=' after "漢" sits at col 2; '=' after "a" at col 1 needs one space.
    assert_state!(
        "\u{6f22}-{=}>1\na-[=]>2\n",
        |(text, sels)| align_selections(test_fixtures::testing::state(text, sels), 4),
        "\u{6f22}-{=}>1\na -[=]>2\n"
    );
}

#[test]
fn align_counts_a_combining_cluster_as_one_column() {
    // "e◌́" is one column, so "e◌́=" and "a=" are already aligned.
    assert_state!(
        "e\u{301}-{=}>1\na-[=]>2\n",
        |(text, sels)| align_selections(test_fixtures::testing::state(text, sels), 4),
        "e\u{301}-{=}>1\na-[=]>2\n"
    );
}

#[test]
fn align_measures_a_tab_before_a_wide_char_by_display_column() {
    // "\t漢=" puts '=' at col 6 with tab_width 4; "abcdef=" at col 6: aligned.
    assert_state!(
        "\t\u{6f22}-{=}>1\nabcdef-[=]>2\n",
        |(text, sels)| align_selections(test_fixtures::testing::state(text, sels), 4),
        "\t\u{6f22}-{=}>1\nabcdef-[=]>2\n"
    );
}

#[test]
fn align_keeps_the_whitespace_a_previous_selection_covers() {
    // On the second line the first selection ends on a space, so the run
    // before the second slot starts after it: one space of that run stays
    // and one goes, and both lines end with their slots on columns 1 and 4.
    assert_state!(
        "-{a}>  -[b]>\nc-[x ]>  -[d]>\n",
        |(text, sels)| align_selections(test_fixtures::testing::state(text, sels), 4),
        " -{a}>  -[b]>\nc-[x ]> -[d]>\n"
    );
}

// ── Whitespace at a selection's ends and tabs inside it ───────────────────

#[test]
fn align_keeps_a_tab_inside_a_moved_selection_at_its_width() {
    // "a\tb" moves two columns, so its tab, 3 columns wide at col 1, would
    // shrink to 1 at col 3: it becomes 3 spaces and 'b' lands on col 6.
    assert_state!(
        "abcdef<{x}-\n<[a\tb]-\n",
        |(text, sels)| align_selections(test_fixtures::testing::state(text, sels), 4),
        "abcdef<{x}-\n  <[a   b]-\n"
    );
}

#[test]
fn align_keeps_a_tab_when_a_selection_moves_a_whole_tab_stop() {
    // "ab\tc" moves four columns, so its tab keeps its width.
    assert_state!(
        "abcdefgh<{x}-\n<[ab\tc]-\n",
        |(text, sels)| align_selections(test_fixtures::testing::state(text, sels), 4),
        "abcdefgh<{x}-\n    <[ab\tc]-\n"
    );
}

#[test]
fn align_pads_after_a_selected_leading_tab() {
    // The selected tab is whitespace before the text "b": the padding goes
    // after it, so it cannot absorb the padding.
    assert_state!(
        "abcdef<{x}-\na<[\tb]-\n",
        |(text, sels)| align_selections(test_fixtures::testing::state(text, sels), 4),
        "abcdef<{x}-\na<[\t  b]-\n"
    );
}

#[test]
fn align_right_aligns_the_text_before_a_selected_trailing_space() {
    // The right edge of "= " is '=' on col 4, one short of the primary's.
    assert_state!(
        "foo  <{=}- 1\nfoo <[= ]-2\n",
        |(text, sels)| align_selections(test_fixtures::testing::state(text, sels), 4),
        "foo  <{=}- 1\nfoo  <[= ]-2\n"
    );
}

#[test]
fn align_leaves_a_selection_of_only_whitespace_out_of_the_slots() {
    // The selected space has no text, so the '=' after it is the line's
    // first slot.
    assert_state!(
        "foo -{=}>\n-[ ]>f -[=]>\n",
        |(text, sels)| align_selections(test_fixtures::testing::state(text, sels), 4),
        "foo -{=}>\n-[ ]>f  -[=]>\n"
    );
}

#[test]
fn align_measures_a_later_slot_across_a_selection_of_only_whitespace() {
    // On the second line "b" sits on column 4, past the selected space
    // between the slots: one space takes it to the primary's column 5.
    assert_state!(
        "-{a}>    -[b]>\n-[a]> -[ ]> -[b]>\n",
        |(text, sels)| align_selections(test_fixtures::testing::state(text, sels), 4),
        "-{a}>    -[b]>\n-[a]> -[ ]>  -[b]>\n"
    );
}

#[test]
fn align_removes_blanks_a_selection_covers_before_its_text() {
    // The second line's '=' sits on col 4 after three selected spaces: the
    // first stays and two go, so it reaches col 2 and the primary moves there.
    assert_state!(
        "a-{=}>\na-[   =]>\n",
        |(text, sels)| align_selections(test_fixtures::testing::state(text, sels), 4),
        "a -{=}>\na-[ =]>\n"
    );
}

#[test]
fn align_removes_a_run_that_starts_before_the_selection() {
    // Four spaces before '=', two of them selected: the first stays and
    // three go, so the selection is left covering '=' alone on col 2.
    assert_state!(
        "a-{=}>\na  -[  =]>\n",
        |(text, sels)| align_selections(test_fixtures::testing::state(text, sels), 4),
        "a -{=}>\na -[=]>\n"
    );
}

#[test]
fn align_removes_no_break_spaces_from_the_run() {
    // The run before '=' is a space and two no-break spaces: the space
    // stays and both no-break spaces go.
    assert_state!(
        "a-{=}>\na \u{a0}\u{a0}-[=]>\n",
        |(text, sels)| align_selections(test_fixtures::testing::state(text, sels), 4),
        "a -{=}>\na -[=]>\n"
    );
}

#[test]
fn align_leaves_a_selected_ideographic_space_out_of_the_text() {
    // The ideographic space is two columns wide and no part of the text, so
    // '=' aligns from col 3 and the primary's moves there from col 2.
    assert_state!(
        "ab-{=}>\na-[\u{3000}=]>\n",
        |(text, sels)| align_selections(test_fixtures::testing::state(text, sels), 4),
        "ab -{=}>\na-[\u{3000}=]>\n"
    );
}

#[test]
fn align_with_a_multiline_primary_changes_nothing() {
    // The primary ends on a line that holds another selection, which must
    // not become the baseline.
    assert_state!(
        "a<{b\nc}- -[d]>\nxy -[e]>\n",
        |(text, sels)| align_selections(test_fixtures::testing::state(text, sels), 4),
        "a<{b\nc}- -[d]>\nxy -[e]>\n"
    );
}
