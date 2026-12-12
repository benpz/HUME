//! Line breaks: Enter, `o`, `O`, and the indent and trailing blanks they leave.

use super::*;

// ── Line break at the cursor (Enter, `o`) ──────────────────────────

#[test]
fn newline_indent_copies_tab_indent() {
    // "\tfoo" cursor on 'f' → new line gets "\t", cursor on 'f' (new line).
    assert_state!(
        "\t-[f]>oo\n",
        |(text, sels)| line_break_owning(text, sels),
        "\t\n\t-[f]>oo\n"
    );
}

#[test]
fn newline_indent_copies_space_indent() {
    // "    bar" cursor on 'b' → new line gets "    ".
    assert_state!(
        "    -[b]>ar\n",
        |(text, sels)| line_break_owning(text, sels),
        "    \n    -[b]>ar\n"
    );
}

#[test]
fn newline_indent_no_indent_on_bare_line() {
    // "foo" cursor on 'o' (last char) → new line bare.
    assert_state!(
        "fo-[o]>\n",
        |(text, sels)| line_break_owning(text, sels),
        "fo\n-[o]>\n"
    );
}

#[test]
fn newline_indent_at_line_start_no_indent_before_cursor() {
    // "foo\n" cursor on 'f' (line start, no indent before cursor) → new line
    // is bare, original 'f' moves to new line.
    assert_state!(
        "-[f]>oo\n",
        |(text, sels)| line_break_owning(text, sels),
        "\n-[f]>oo\n"
    );
}

#[test]
fn newline_indent_mid_line_preserves_content_before_cursor() {
    // "\tfoo" cursor on 'o' (mid content) → content before cursor stays on
    // old line; new line gets indent; cursor on 'o'.
    assert_state!(
        "\tfo-[o]>\n",
        |(text, sels)| line_break_owning(text, sels),
        "\tfo\n\t-[o]>\n"
    );
}

#[test]
fn newline_indent_mixed_indent() {
    // "\t  x" cursor on 'x' → new line gets "\t  ".
    assert_state!(
        "\t  -[x]>\n",
        |(text, sels)| line_break_owning(text, sels),
        "\t  \n\t  -[x]>\n"
    );
}

#[test]
fn newline_indent_replaces_selection() {
    // Selection over "foo" in "\tfoo\n": delete selection, insert "\n" + indent.
    // Cursor lands on the structural trailing '\n' (the retained original).
    assert_state!(
        "\t-[foo]>\n",
        |(text, sels)| line_break_owning(text, sels),
        "\t\n\t-[\n]>"
    );
}

#[test]
fn newline_indent_second_line() {
    // "a\n\tb\n" cursor on 'b' (line 1, indented) → new line gets "\t".
    assert_state!(
        "a\n\t-[b]>\n",
        |(text, sels)| line_break_owning(text, sels),
        "a\n\t\n\t-[b]>\n"
    );
}

#[test]
fn newline_indent_two_cursors_different_indents() {
    // Two cursors on differently-indented lines get their own indent.
    // Line 0 "  a" (cursor on 'a'), line 1 "\tb" (cursor on 'b').
    assert_state!(
        "  -{a}>\n\t-[b]>\n",
        |(text, sels)| line_break_owning(text, sels),
        "  \n  -{a}>\n\t\n\t-[b]>\n"
    );
}

#[test]
fn newline_indent_cursor_on_structural_newline() {
    // Cursor on the structural '\n' of an indented line ("  x\n"): the '\n'
    // is retained, a new line is opened after it with the line's indent
    // copied across, and the cursor lands on the new line's '\n'. Mirrors
    // `insert_char` behaviour for a cursor on the structural newline.
    assert_state!(
        "  x-[\n]>",
        |(text, sels)| line_break_owning(text, sels),
        "  x\n  -[\n]>"
    );
}

#[test]
fn newline_indent_replaces_multi_line_selection() {
    // Selection spans "ab\n\txy" in "\tab\n\txy\n": the whole span is deleted,
    // then a '\n' + the source line's indent ("\t") is inserted at the
    // selection's start. With the retained leading '\t' and the trailing
    // structural '\n', the buffer collapses to "\t\n\t\n" and the cursor ends
    // on that final '\n', the same "land on the structural '\n'" rule as the
    // single-line selection case.
    assert_state!(
        "\t-[ab\n\txy]>\n",
        |(text, sels)| line_break_owning(text, sels),
        "\t\n\t-[\n]>"
    );
}

#[test]
fn newline_indent_trims_blank_line_on_second_enter() {
    // Cursor on the structural '\n' of a blank, auto-indented line ("  \n"):
    // vim autoindent parity: that whitespace is vacated (not carried
    // forward) before opening a fresh indented line below it.
    assert_state!(
        "x\n  -[\n]>",
        |(text, sels)| line_break_owning(text, sels),
        "x\n\n  -[\n]>"
    );
}

#[test]
fn newline_indent_trims_blank_line_cursor_mid_whitespace() {
    // Collapsed cursor anywhere within a blank line's whitespace (not just
    // at its end) still triggers the trim. The whole line is judged blank,
    // not just the region before the cursor.
    assert_state!(
        "x\n -[ ]> \n",
        |(text, sels)| line_break_owning(text, sels),
        "x\n\n   -[\n]>"
    );
}

#[test]
fn newline_indent_trim_blank_false_preserves_pre_existing_blank_line() {
    // Empty `allowed`: the first Enter on a line that was already blank
    // before this insert session touched it (nothing has armed a record for
    // it yet) leaves the pre-existing whitespace alone; only the *new* line
    // gets a copied indent, same as the non-blank-line case.
    assert_state!(
        "x\n  -[\n]>",
        |(text, sels)| break_with(
            text,
            sels,
            LineBreak::AtCursor,
            &[],
            &[],
            None,
            &mut Vec::new()
        ),
        "x\n  \n  -[\n]>"
    );
}

#[test]
fn newline_indent_two_cursors_same_blank_line_each_open_a_line() {
    // Two collapsed cursors on the same whitespace-only line: both vacate the
    // line and each opens its own indented line.
    assert_state!(
        "-{ }> -[ ]>\n",
        |(text, sels)| line_break_owning(text, sels),
        "\n   -{\n}>   -[\n]>"
    );
}

#[test]
fn newline_indent_two_cursors_second_on_blank_line_newline() {
    // The second cursor sits on the blank line's structural '\n'. Both
    // cursors vacate "  \n" and each opens its own line with the copied
    // indent.
    assert_state!(
        "-{ }> -[\n]>",
        |(text, sels)| line_break_owning(text, sels),
        "\n  -{\n}>  -[\n]>"
    );
}

// ── Line break above the line (`O`) ──────────────────────────────────

#[test]
fn above_line_copies_tab_indent() {
    // "\tfoo" cursor on 'f' → blank indented line inserted above it, cursor
    // on that line's own '\n'.
    assert_state!(
        "\t-[f]>oo\n",
        |(text, sels)| break_with(
            text,
            sels,
            LineBreak::AboveLine,
            &[],
            &[],
            None,
            &mut Vec::new()
        ),
        "\t-[\n]>\tfoo\n"
    );
}

#[test]
fn above_line_copies_space_indent() {
    assert_state!(
        "    -[b]>ar\n",
        |(text, sels)| break_with(
            text,
            sels,
            LineBreak::AboveLine,
            &[],
            &[],
            None,
            &mut Vec::new()
        ),
        "    -[\n]>    bar\n"
    );
}

#[test]
fn above_line_no_indent_on_bare_line() {
    assert_state!(
        "fo-[o]>\n",
        |(text, sels)| break_with(
            text,
            sels,
            LineBreak::AboveLine,
            &[],
            &[],
            None,
            &mut Vec::new()
        ),
        "-[\n]>foo\n"
    );
}

#[test]
fn above_line_second_line_leaves_first_untouched() {
    // Indent comes from the selection's own line, not the buffer's first
    // line: "foo" (no indent) stays untouched above the new blank line.
    assert_state!(
        "foo\n\t-[b]>ar\n",
        |(text, sels)| break_with(
            text,
            sels,
            LineBreak::AboveLine,
            &[],
            &[],
            None,
            &mut Vec::new()
        ),
        "foo\n\t-[\n]>\tbar\n"
    );
}

#[test]
fn above_line_two_cursors_different_indents() {
    assert_state!(
        "\t-{a}>\n  -[b]>\n",
        |(text, sels)| break_with(
            text,
            sels,
            LineBreak::AboveLine,
            &[],
            &[],
            None,
            &mut Vec::new()
        ),
        "\t-{\n}>\ta\n  -[\n]>  b\n"
    );
}

// ── Line breaks with automatic indentation off ────────────────────────────

/// Plans and applies one line break with automatic indentation off, with
/// the default auto-pairs in effect.
fn break_unindented(
    text: BufferText,
    sels: SelectionSet,
    place: LineBreak,
    allowed: &[ExclusiveRange<CharOffset>],
) -> Edited {
    let plan = plan_line_breaks(
        EditView::bind(&text, &sels),
        place,
        allowed,
        DEFAULT_PAIRS,
        SOFT_4,
        NewLineIndent::<fn(ClusterStart) -> Option<BreakIndent>>::LeftMargin,
        &no_comments(&text, &sels),
    );
    apply_line_break_plan(test_fixtures::testing::state(text, sels), plan)
}

#[test]
fn unindented_line_break_mid_line_moves_the_rest_to_the_left_margin() {
    assert_state!(
        "\tfo-[o]>\n",
        |(text, sels)| break_unindented(text, sels, LineBreak::AtCursor, &[]),
        "\tfo\n-[o]>\n"
    );
}

#[test]
fn unindented_line_break_at_the_end_of_an_indented_line_opens_a_bare_line() {
    assert_state!(
        "  x-[\n]>",
        |(text, sels)| break_unindented(text, sels, LineBreak::AtCursor, &[]),
        "  x\n-[\n]>"
    );
}

#[test]
fn unindented_line_break_keeps_a_blank_lines_whitespace_it_does_not_own() {
    assert_state!(
        "x\n  -[\n]>",
        |(text, sels)| break_unindented(text, sels, LineBreak::AtCursor, &[]),
        "x\n  \n-[\n]>"
    );
}

#[test]
fn unindented_line_break_vacates_a_blank_lines_owned_whitespace() {
    assert_state!(
        "x\n  -[\n]>",
        |(text, sels)| {
            let allowed = owns_every_line(&text, &sels);
            break_unindented(text, sels, LineBreak::AtCursor, &allowed)
        },
        "x\n\n-[\n]>"
    );
}

#[test]
fn unindented_line_break_between_a_pair_does_not_open_a_block() {
    assert_state!(
        "  f() {-[}]>\n",
        |(text, sels)| break_unindented(text, sels, LineBreak::AtCursor, &[]),
        "  f() {\n-[}]>\n"
    );
}

#[test]
fn unindented_line_breaks_at_cursors_on_several_lines() {
    assert_state!(
        "  -{a}>\n\t-[b]>\n",
        |(text, sels)| break_unindented(text, sels, LineBreak::AtCursor, &[]),
        "  \n-{a}>\n\t\n-[b]>\n"
    );
}

#[test]
fn unindented_line_breaks_at_cursors_on_one_line() {
    assert_state!(
        "\ta-{b}>c-[d]>\n",
        |(text, sels)| break_unindented(text, sels, LineBreak::AtCursor, &[]),
        "\ta\n-{b}>c\n-[d]>\n"
    );
}

#[test]
fn unindented_line_break_replaces_a_selection_with_a_bare_break() {
    assert_state!(
        "  a-[bc]>d\n",
        |(text, sels)| break_unindented(text, sels, LineBreak::AtCursor, &[]),
        "  a\n-[d]>\n"
    );
}

#[test]
fn unindented_line_break_over_a_selection_to_the_line_end() {
    assert_state!(
        "\t-[foo]>\n",
        |(text, sels)| break_unindented(text, sels, LineBreak::AtCursor, &[]),
        "\t\n-[\n]>"
    );
}

#[test]
fn unindented_above_line_on_line_zero_opens_an_empty_line() {
    assert_state!(
        "\t-[f]>oo\n",
        |(text, sels)| break_unindented(text, sels, LineBreak::AboveLine, &[]),
        "-[\n]>\tfoo\n"
    );
}

#[test]
fn unindented_above_line_below_line_zero_opens_an_empty_line() {
    assert_state!(
        "foo\n\t-[b]>ar\n",
        |(text, sels)| break_unindented(text, sels, LineBreak::AboveLine, &[]),
        "foo\n-[\n]>\tbar\n"
    );
}

#[test]
fn unindented_above_line_at_cursors_on_several_lines() {
    assert_state!(
        "\t-{a}>\n  -[b]>\n",
        |(text, sels)| break_unindented(text, sels, LineBreak::AboveLine, &[]),
        "-{\n}>\ta\n-[\n]>  b\n"
    );
}

// ── owned_trailing_blanks_at (autoindent ownership containment) ──────────
//
// `line_break_owning`/`clear_trailing_blanks_owning` above cover
// the common case: a session that owns exactly its cursor's current line. These exercise the containment check itself: what
// changes ownership once a session's record and the buffer diverge.

#[test]
fn owned_trailing_blanks_rejects_whitespace_typed_past_owned_end() {
    // Buffer "x\n  \n": line 1 is "  " (chars 2..4) + '\n' at 4. `allowed`
    // records an *empty* range at the line's start (as if nothing was
    // copied there, an unindented `o`/`O`), but the line now reads as blank
    // because whitespace was typed past what the session actually owns.
    let (text, sels) = test_fixtures::testing::parse_state("x\n-[ ]> \n");
    let head = hume_editing::selection::EditView::bind(&text, &sels)
        .primary()
        .head()
        .offset();
    let line_start = text.line_to_char(text.char_to_line(head).into());
    let allowed = ExclusiveRange::new(line_start, line_start);
    assert_eq!(owned_trailing_blanks_at(&text, head, Some(allowed)), None);
}

#[test]
fn owned_trailing_blanks_accepts_backspaced_indent_within_owned_range() {
    // Same buffer, but `allowed` records a range wider than the line's
    // *current* whitespace, as if more was typed and then backspaced away.
    // The remaining whitespace is a subset of what the session owns, so
    // ownership still holds: vim's own `<BS>` carve-out, for free.
    let (text, sels) = test_fixtures::testing::parse_state("x\n-[ ]> \n");
    let head = hume_editing::selection::EditView::bind(&text, &sels)
        .primary()
        .head()
        .offset();
    let line_start = text.line_to_char(text.char_to_line(head).into());
    let allowed = ExclusiveRange::new(line_start, line_start.shift(10));
    assert!(owned_trailing_blanks_at(&text, head, Some(allowed)).is_some());
}

#[test]
fn owned_trailing_blanks_rejects_a_different_blank_line() {
    // Buffer "  \n  \n": two identical blank lines. `allowed` records
    // ownership of line 0's indent, but the cursor sits on line 1: blank in
    // its own right, but not the line this session armed. This is the
    // arrow-key-onto-another-blank-line case: a cursor motion never has to
    // clear the record explicitly, because the record's `line_start` simply
    // no longer matches wherever the cursor now is.
    let (text, sels) = test_fixtures::testing::parse_state("  \n-[ ]> \n");
    let head = hume_editing::selection::EditView::bind(&text, &sels)
        .primary()
        .head()
        .offset();
    let allowed = ExclusiveRange::new(CharOffset::new(0), CharOffset::new(2));
    assert_eq!(owned_trailing_blanks_at(&text, head, Some(allowed)), None);
}

// ── clear_owned_trailing_blanks (vim autoindent parity on Insert-mode exit)

#[test]
fn clear_owned_trailing_blanks_clears_whitespace_only_line() {
    // Cursor on a blank, auto-indented line: its whitespace is cleared,
    // cursor lands on the resulting (now truly empty) line's '\n'.
    assert_state!(
        "-[ ]> \n",
        |(text, sels)| clear_trailing_blanks_owning(text, sels),
        "-[\n]>"
    );
}

#[test]
fn clear_owned_trailing_blanks_no_op_on_content_line() {
    // Cursor on a line with real content: identity edit, nothing cleared.
    assert_state!(
        "-[f]>oo\n",
        |(text, sels)| clear_trailing_blanks_owning(text, sels),
        "-[f]>oo\n"
    );
}

#[test]
fn clear_owned_trailing_blanks_multi_cursor_only_clears_blank_line() {
    // One cursor on a content line, one on a blank auto-indented line: only
    // the blank line's whitespace is cleared; the content-line cursor is an
    // identity edit.
    assert_state!(
        "-{f}>oo\n -[ ]>\n",
        |(text, sels)| clear_trailing_blanks_owning(text, sels),
        "-{f}>oo\n-[\n]>"
    );
}

#[test]
fn clear_owned_trailing_blanks_two_cursors_same_line_merge() {
    // Two cursors on the same blank line: both clear it and land on the same
    // spot, so the selections merge into one.
    assert_state!(
        "-{ }> -[ ]>\n",
        |(text, sels)| clear_trailing_blanks_owning(text, sels),
        "-[\n]>"
    );
}

#[test]
fn clear_owned_trailing_blanks_second_cursor_on_blank_line_newline() {
    // The second cursor sits on the blank line's structural '\n'. Both
    // cursors clear the line and land on the same spot, so they merge.
    assert_state!(
        "-{ }> -[\n]>",
        |(text, sels)| clear_trailing_blanks_owning(text, sels),
        "-[\n]>"
    );
}

#[test]
fn clear_owned_trailing_blanks_preserves_non_collapsed_selection() {
    // One collapsed cursor on a blank indented line, plus a non-collapsed
    // selection elsewhere: the blank line is trimmed as usual, but the
    // other selection's anchor and head must both survive, not collapse to
    // its head. "foo\n \nbar\n" (line1 is a single-space blank line);
    // selection B covers "ar" in "bar" on line2.
    assert_state!(
        "foo\n-{ }>\nb-[ar]>\n",
        |(text, sels)| clear_trailing_blanks_owning(text, sels),
        "foo\n-{\n}>b-[ar]>\n"
    );
}

#[test]
fn insert_char_combining_codepoint() {
    // Inserting a bare combining accent (U+0301) before 'h'. Mechanically
    // fine: the accent is stored as its own codepoint at position 0, and
    // the cursor lands on 'h' (now at position 1).
    assert_state!(
        "-[h]>ello\n",
        |(text, sels)| insert_char(test_fixtures::testing::state(text, sels), '\u{0301}'),
        "\u{0301}-[h]>ello\n"
    );
}

// ── Trailing blanks of a line the session wrote whole ─────────────────

/// Each selection's `[line start, head)`, as `arm_autoindent` records it.
fn owns_to_head(text: &BufferText, sels: &SelectionSet) -> Vec<ExclusiveRange<CharOffset>> {
    EditView::bind(text, sels)
        .iter()
        .map(|sel| {
            let head = sel.head().offset();
            ExclusiveRange::new(line_indent_range(text, head).chars().start, head)
        })
        .collect()
}

#[test]
fn clearing_an_untouched_continued_comment_drops_the_blank_after_its_token() {
    assert_state!(
        "    // -[\n]>",
        |(text, sels)| {
            let allowed = owns_to_head(&text, &sels);
            clear_owned_trailing_blanks(test_fixtures::testing::state(text, sels), &allowed)
        },
        "    //-[\n]>"
    );
}

#[test]
fn a_break_on_an_untouched_continued_comment_drops_the_blank_after_its_token() {
    let tokens = LineCommentTokens::from_strs(&["//"]);
    assert_state!(
        "    // -[\n]>",
        |(text, sels)| {
            let allowed = owns_to_head(&text, &sels);
            break_in(
                text,
                sels,
                LineBreak::AtCursor,
                &allowed,
                &[],
                Comments::Tokens(CommentTokens::Line(&tokens)),
                |_| None,
            )
        },
        "    //\n    // -[\n]>"
    );
}

#[test]
fn clearing_keeps_a_line_with_text_past_the_owned_range() {
    // The session wrote "// " (chars 0..3); "x " was typed after it.
    assert_state!(
        "// x -[\n]>",
        |(text, sels)| {
            let allowed = [ExclusiveRange::new(CharOffset::new(0), CharOffset::new(3))];
            clear_owned_trailing_blanks(test_fixtures::testing::state(text, sels), &allowed)
        },
        "// x -[\n]>"
    );
}

// ── Line breaks with a computed indent ────────────────────────────────────

#[test]
fn line_break_after_content_uses_the_computed_width() {
    let asked = std::cell::RefCell::new(Vec::new());
    assert_state!(
        "foo-[\n]>",
        |(text, sels)| break_with(
            text,
            sels,
            LineBreak::AtCursor,
            &[],
            &[],
            indent(4, false),
            &mut asked.borrow_mut()
        ),
        "foo\n    -[\n]>"
    );
    assert_eq!(*asked.borrow(), vec![3]);
}

#[test]
fn line_break_renders_the_computed_width_in_the_tab_style() {
    let (text, sels) = test_fixtures::testing::parse_state("a-[\n]>");
    let plan = plan_line_breaks(
        EditView::bind(&text, &sels),
        LineBreak::AtCursor,
        &[],
        &[],
        HARD_4,
        NewLineIndent::Smart(|_| indent(6, false)),
        &no_comments(&text, &sels),
    );
    let (text, sels) =
        apply_line_break_plan(test_fixtures::testing::state(text, sels), plan).into_test_result();
    assert_eq!(
        test_fixtures::testing::serialize_state(&text, &sels),
        "a\n\t  -[\n]>"
    );
}

#[test]
fn line_break_copies_without_asking_when_the_cursor_is_in_leading_whitespace() {
    let asked = std::cell::RefCell::new(Vec::new());
    assert_state!(
        "   -[ ]>x\n",
        |(text, sels)| break_with(
            text,
            sels,
            LineBreak::AtCursor,
            &[],
            &[],
            indent(8, false),
            &mut asked.borrow_mut()
        ),
        "   \n    -[ ]>x\n"
    );
    assert_eq!(*asked.borrow(), Vec::<usize>::new());
}

#[test]
fn line_break_copies_without_asking_on_the_first_non_blank_char() {
    let asked = std::cell::RefCell::new(Vec::new());
    assert_state!(
        "  -[x]>\n",
        |(text, sels)| break_with(
            text,
            sels,
            LineBreak::AtCursor,
            &[],
            &[],
            indent(8, false),
            &mut asked.borrow_mut()
        ),
        "  \n  -[x]>\n"
    );
    assert_eq!(*asked.borrow(), Vec::<usize>::new());
}

#[test]
fn line_break_copies_without_asking_at_column_zero_of_an_unindented_line() {
    let asked = std::cell::RefCell::new(Vec::new());
    assert_state!(
        "-[f]>oo\n",
        |(text, sels)| break_with(
            text,
            sels,
            LineBreak::AtCursor,
            &[],
            &[],
            indent(8, false),
            &mut asked.borrow_mut()
        ),
        "\n-[f]>oo\n"
    );
    assert_eq!(*asked.borrow(), Vec::<usize>::new());
}

#[test]
fn line_break_on_an_owned_blank_line_vacates_it_and_uses_the_computed_width() {
    let asked = std::cell::RefCell::new(Vec::new());
    assert_state!(
        "x\n  -[\n]>",
        |(text, sels)| {
            let allowed = owns_every_line(&text, &sels);
            break_with(
                text,
                sels,
                LineBreak::AtCursor,
                &allowed,
                &[],
                indent(4, false),
                &mut asked.borrow_mut(),
            )
        },
        "x\n\n    -[\n]>"
    );
    assert_eq!(*asked.borrow(), vec![4]);
}

#[test]
fn line_break_between_a_pair_after_a_token_opens_a_block() {
    let asked = std::cell::RefCell::new(Vec::new());
    assert_state!(
        "x{-[}]>\n",
        |(text, sels)| break_with(
            text,
            sels,
            LineBreak::AtCursor,
            &[],
            DEFAULT_PAIRS,
            indent(0, true),
            &mut asked.borrow_mut()
        ),
        "x{\n    -[\n]>}\n"
    );
    assert_eq!(*asked.borrow(), vec![2]);
}

#[test]
fn line_break_between_a_pair_not_after_a_token_is_plain() {
    assert_state!(
        "x{-[}]>\n",
        |(text, sels)| break_with(
            text,
            sels,
            LineBreak::AtCursor,
            &[],
            DEFAULT_PAIRS,
            indent(0, false),
            &mut Vec::new()
        ),
        "x{\n-[}]>\n"
    );
}

#[test]
fn line_break_between_a_symmetric_pair_does_not_open_a_block() {
    assert_state!(
        "x\"-[\"]>\n",
        |(text, sels)| break_with(
            text,
            sels,
            LineBreak::AtCursor,
            &[],
            DEFAULT_PAIRS,
            indent(4, true),
            &mut Vec::new()
        ),
        "x\"\n    -[\"]>\n"
    );
}

#[test]
fn line_break_between_a_pair_without_a_computed_indent_copies() {
    let asked = std::cell::RefCell::new(Vec::new());
    assert_state!(
        "x{-[}]>\n",
        |(text, sels)| break_with(
            text,
            sels,
            LineBreak::AtCursor,
            &[],
            DEFAULT_PAIRS,
            None,
            &mut asked.borrow_mut()
        ),
        "x{\n-[}]>\n"
    );
    assert_eq!(*asked.borrow(), vec![2]);
}

#[test]
fn line_break_over_a_selection_copies_without_asking() {
    let asked = std::cell::RefCell::new(Vec::new());
    assert_state!(
        "\t-[foo]>\n",
        |(text, sels)| break_with(
            text,
            sels,
            LineBreak::AtCursor,
            &[],
            &[],
            indent(8, false),
            &mut asked.borrow_mut()
        ),
        "\t\n\t-[\n]>"
    );
    assert_eq!(*asked.borrow(), Vec::<usize>::new());
}

#[test]
fn above_line_on_line_zero_copies_without_asking() {
    let asked = std::cell::RefCell::new(Vec::new());
    assert_state!(
        "\t-[f]>oo\n",
        |(text, sels)| break_with(
            text,
            sels,
            LineBreak::AboveLine,
            &[],
            &[],
            indent(8, false),
            &mut asked.borrow_mut()
        ),
        "\t-[\n]>\tfoo\n"
    );
    assert_eq!(*asked.borrow(), Vec::<usize>::new());
}

#[test]
fn above_line_asks_at_the_previous_lines_break() {
    let asked = std::cell::RefCell::new(Vec::new());
    assert_state!(
        "a\nb\n-[c]>\n",
        |(text, sels)| break_with(
            text,
            sels,
            LineBreak::AboveLine,
            &[],
            &[],
            indent(4, false),
            &mut asked.borrow_mut()
        ),
        "a\nb\n    -[\n]>c\n"
    );
    assert_eq!(*asked.borrow(), vec![3]);
}

#[test]
fn above_line_without_a_computed_indent_copies() {
    assert_state!(
        "a\n\t-[b]>\n",
        |(text, sels)| break_with(
            text,
            sels,
            LineBreak::AboveLine,
            &[],
            &[],
            None,
            &mut Vec::new()
        ),
        "a\n\t-[\n]>\tb\n"
    );
}

#[test]
fn line_breaks_at_several_cursors_ask_in_selection_order() {
    let asked = std::cell::RefCell::new(Vec::new());
    assert_state!(
        "a-{\n}>b-[\n]>",
        |(text, sels)| break_with(
            text,
            sels,
            LineBreak::AtCursor,
            &[],
            &[],
            indent(2, false),
            &mut asked.borrow_mut()
        ),
        "a\n  -{\n}>b\n  -[\n]>"
    );
    assert_eq!(*asked.borrow(), vec![1, 3]);
}

#[test]
fn line_break_asks_at_the_cluster_start_after_a_combining_mark_and_cjk() {
    let asked = std::cell::RefCell::new(Vec::new());
    assert_state!(
        "\u{6f22}e\u{301}-[\n]>",
        |(text, sels)| break_with(
            text,
            sels,
            LineBreak::AtCursor,
            &[],
            &[],
            indent(0, false),
            &mut asked.borrow_mut()
        ),
        "\u{6f22}e\u{301}\n-[\n]>"
    );
    assert_eq!(*asked.borrow(), vec![3]);
}

#[test]
fn above_line_asks_at_the_break_of_a_combining_mark_and_cjk_line() {
    let asked = std::cell::RefCell::new(Vec::new());
    assert_state!(
        "\u{6f22}e\u{301}\n-[x]>\n",
        |(text, sels)| break_with(
            text,
            sels,
            LineBreak::AboveLine,
            &[],
            &[],
            indent(0, false),
            &mut asked.borrow_mut()
        ),
        "\u{6f22}e\u{301}\n-[\n]>x\n"
    );
    assert_eq!(*asked.borrow(), vec![3]);
}

#[test]
#[should_panic(expected = "computed for another text")]
fn applying_a_line_break_plan_to_another_text_panics() {
    let (text, sels) = test_fixtures::testing::parse_state("-[a]>\n");
    let plan = plan_line_breaks(
        EditView::bind(&text, &sels),
        LineBreak::AtCursor,
        &[],
        &[],
        SOFT_4,
        NewLineIndent::Smart(|_| None),
        &no_comments(&text, &sels),
    );
    let (other_text, other_sels) = test_fixtures::testing::parse_state("-[b]>\n");
    apply_line_break_plan(test_fixtures::testing::state(other_text, other_sels), plan);
}

#[test]
#[should_panic(expected = "the plan has 2 breaks for 1 selections")]
fn applying_a_line_break_plan_to_another_number_of_selections_panics() {
    let (text, sels) = test_fixtures::testing::parse_state("-{a}>\n-[b]>\n");
    let plan = plan_line_breaks(
        EditView::bind(&text, &sels),
        LineBreak::AtCursor,
        &[],
        &[],
        SOFT_4,
        NewLineIndent::Smart(|_| None),
        &no_comments(&text, &sels),
    );
    let first = text.clusters().first();
    apply_line_break_plan(EditState::with_cursor(text, first), plan);
}
