//! How conceals hide, replace and insert text in a formatted line.

use super::*;

/// Format the first line of `text` with `conceals`, then check what every
/// conceal test relies on: `pos` and `display_col` never decrease along a
/// display line, and a cell standing for buffer bytes inside a hidden run is
/// that run's replacement. Cells with an empty byte range (inserts, `Inserted`
/// conceals, the EOL sentinel) stand for no bytes and fall outside it.
fn format_line0(
    text: &str,
    wrap_mode: WrapMode,
    h_window: Option<Range<DisplayLineCol>>,
    bound: FormatBound,
    inserts: &[InlineInsert],
    conceals: &[Conceal],
) -> LineFormat {
    let rope = Rope::from_str(text);
    let mut fmt = LineFormat::new();
    format_buffer_line(
        &rope,
        RopeyLine::new(0),
        &crate::display_lines::line_store::FormatParams {
            wrap: wrap_mode.resolve(std::num::NonZeroU16::MIN),
            tab_width: 4,
            whitespace: WhitespaceConfig::default(),
        },
        h_window,
        bound,
        inserts,
        conceals,
        &mut fmt,
    );
    for dline in &fmt.display_lines {
        let cells = &fmt.graphemes[dline.graphemes.clone()];
        assert!(
            cells.windows(2).all(|w| w[0].pos <= w[1].pos),
            "pos must be non-decreasing along a display line: {:?}",
            cells.iter().map(|g| g.pos).collect::<Vec<_>>()
        );
        assert!(
            cells
                .windows(2)
                .all(|w| w[0].display_col <= w[1].display_col),
            "display_col must be non-decreasing along a display line: {:?}",
            cells.iter().map(|g| g.display_col).collect::<Vec<_>>()
        );
    }
    for g in fmt.graphemes.iter().filter(|g| !g.byte_range.is_empty()) {
        for c in conceals {
            let ConcealSpan::Hidden { bytes, .. } = c.span else {
                continue;
            };
            if bytes.contains(g.byte_range.start) {
                assert!(
                    g.byte_range == bytes
                        && matches!(
                            g.content,
                            CellContent::Replacement { .. } | CellContent::WidthContinuation
                        ),
                    "a cell inside hidden bytes {bytes:?} must be their replacement: {g:?}"
                );
            }
        }
    }
    fmt
}

fn do_format_with(
    text: &str,
    wrap_mode: WrapMode,
    inserts: &[InlineInsert],
    conceals: &[Conceal],
) -> LineFormat {
    format_line0(text, wrap_mode, None, FormatBound::Full, inserts, conceals)
}

/// What each cell of `fmt` draws, with its column: buffer text read from
/// `line`, virtual text from the arena, `""` for an EOL sentinel or a
/// width continuation.
fn drawn<'a>(fmt: &'a LineFormat, line: &'a str) -> Vec<(&'a str, u32)> {
    fmt.graphemes
        .iter()
        .map(|g| drawn_cell(fmt, line, g))
        .collect()
}

/// [`drawn`] split at the display line breaks.
fn drawn_by_display_line<'a>(fmt: &'a LineFormat, line: &'a str) -> Vec<Vec<(&'a str, u32)>> {
    fmt.display_lines
        .iter()
        .map(|dline| {
            fmt.graphemes[dline.graphemes.clone()]
                .iter()
                .map(|g| drawn_cell(fmt, line, g))
                .collect()
        })
        .collect()
}

fn drawn_cell<'a>(fmt: &'a LineFormat, line: &'a str, g: &Grapheme) -> (&'a str, u32) {
    let text = match g.content {
        CellContent::Grapheme => &line[g.byte_range.as_byte_range()],
        CellContent::Empty | CellContent::WidthContinuation => "",
        other => cell_text(&fmt.virtual_texts, &other),
    };
    (text, g.display_col.get())
}

#[test]
fn hidden_run_emits_no_cells_and_no_width() {
    let fmt = do_format_with(
        "**bold**\n",
        WrapMode::None,
        &[],
        &[hidden(0, 2), hidden(6, 8)],
    );
    assert_eq!(
        drawn(&fmt, "**bold**"),
        [("b", 0), ("o", 1), ("l", 2), ("d", 3), ("", 4)],
        "only `bold` and the sentinel, columns counted over the visible bytes"
    );
    assert_eq!(
        fmt.graphemes.iter().map(off).collect::<Vec<_>>(),
        [2, 3, 4, 5, 8]
    );
}

#[test]
fn replacement_cells_stand_for_the_hidden_bytes() {
    let scope = Some(ScopeId(7));
    let fmt = do_format_with(
        "# Title\n",
        WrapMode::None,
        &[],
        &[replaced(0, 2, "▉ ", scope)],
    );
    let replacement: Vec<&Grapheme> = fmt
        .graphemes
        .iter()
        .filter(|g| matches!(g.content, CellContent::Replacement { .. }))
        .collect();
    assert_eq!(replacement.len(), 2, "one cell per replacement cluster");
    for g in &replacement {
        assert_eq!(off(g), 0, "stands at the first hidden cluster");
        assert_eq!(g.byte_range, ExclusiveRange::new(bc(0), bc(2)));
        assert_eq!(g.scope, scope);
    }
    assert_eq!(drawn(&fmt, "# Title")[..3], [("▉", 0), (" ", 1), ("T", 2)]);
}

#[test]
fn replacement_without_scope_has_none() {
    let fmt = do_format_with(
        "# Title\n",
        WrapMode::None,
        &[],
        &[replaced(0, 2, "▉ ", None)],
    );
    let scopes: Vec<Option<ScopeId>> = fmt
        .graphemes
        .iter()
        .filter(|g| matches!(g.content, CellContent::Replacement { .. }))
        .map(|g| g.scope)
        .collect();
    assert_eq!(scopes, [None, None]);
}

#[test]
fn hidden_without_text_hides_only() {
    let fmt = do_format_with("# Title\n", WrapMode::None, &[], &[hidden(0, 2)]);
    assert!(
        !fmt.graphemes
            .iter()
            .any(|g| matches!(g.content, CellContent::Replacement { .. })),
        "no replacement without text"
    );
    assert_eq!(drawn(&fmt, "# Title")[0], ("T", 0));
}

#[test]
fn wide_replacement_has_a_width_continuation() {
    use test_fixtures::unicode::CJK;
    let fmt = do_format_with(
        "# Title\n",
        WrapMode::None,
        &[],
        &[replaced(0, 2, CJK, None)],
    );
    let g = &fmt.graphemes;
    assert!(matches!(g[0].content, CellContent::Replacement { .. }));
    assert_eq!((g[0].width, g[0].display_col), (2, dc(0)));
    assert!(matches!(g[1].content, CellContent::WidthContinuation));
    assert_eq!(g[1].byte_range, ExclusiveRange::new(bc(0), bc(2)));
    assert_eq!(drawn(&fmt, "# Title")[2], ("T", 2));
}

#[test]
fn replacement_holding_a_combining_mark_is_one_cell() {
    use test_fixtures::unicode::COMBINING;
    let fmt = do_format_with(
        "# Title\n",
        WrapMode::None,
        &[],
        &[replaced(0, 2, COMBINING, None)],
    );
    assert_eq!(drawn(&fmt, "# Title")[..2], [(COMBINING, 0), ("T", 1)]);
}

#[test]
fn cjk_beside_a_hidden_run_keeps_its_column() {
    use test_fixtures::unicode::CJK;
    let line = format!("**{CJK}**");
    let cjk_end = 2 + CJK.len();
    let fmt = do_format_with(
        &format!("{line}\n"),
        WrapMode::None,
        &[],
        &[hidden(0, 2), hidden(cjk_end, cjk_end + 2)],
    );
    assert_eq!(drawn(&fmt, &line), [(CJK, 0), ("", 2), ("", 2)]);
    assert_eq!(fmt.graphemes[0].width, 2);
}

#[test]
fn hidden_run_covering_a_combining_sequence() {
    use test_fixtures::unicode::COMBINING;
    let line = format!("a{COMBINING}b");
    let fmt = do_format_with(
        &format!("{line}\n"),
        WrapMode::None,
        &[],
        &[hidden(1, 1 + COMBINING.len())],
    );
    assert_eq!(drawn(&fmt, &line), [("a", 0), ("b", 1), ("", 2)]);
}

#[test]
fn range_starting_inside_a_cluster_leaves_it_shown() {
    use test_fixtures::unicode::COMBINING;
    // The mark starts at byte 2; byte 3 is one byte into it. The cluster
    // starts at byte 1, outside the range, so it shows; `b` starts inside.
    let line = format!("a{COMBINING}b");
    let b = 1 + COMBINING.len();
    let fmt = do_format_with(
        &format!("{line}\n"),
        WrapMode::None,
        &[],
        &[hidden(3, b + 1)],
    );
    assert_eq!(drawn(&fmt, &line), [("a", 0), (COMBINING, 1), ("", 2)]);
}

#[test]
fn range_ending_inside_a_cluster_hides_it() {
    use test_fixtures::unicode::COMBINING;
    // The range ends one byte into the mark: the cluster starting at byte 1
    // is inside it and hides whole, `b` after it shows.
    let line = format!("a{COMBINING}b");
    let fmt = do_format_with(&format!("{line}\n"), WrapMode::None, &[], &[hidden(0, 3)]);
    assert_eq!(drawn(&fmt, &line), [("b", 0), ("", 1)]);
}

#[test]
fn soft_wrap_counts_only_visible_cells() {
    // `abcdefgh` is 8 visible columns: at width 5 it breaks once, before `f`
    // (char 7). The raw 12 columns break twice.
    let text = "**abcdefgh**\n";
    let wrap = WrapMode::Soft { width: 5 };
    let raw = do_format_with(text, wrap, &[], &[]);
    assert_eq!(raw.display_lines.len(), 3, "raw text wraps twice");
    let fmt = do_format_with(text, wrap, &[], &[hidden(0, 2), hidden(10, 12)]);
    assert_eq!(fmt.display_lines.len(), 2, "visible text wraps once");
    let second = &fmt.graphemes[fmt.display_lines[1].graphemes.clone()];
    assert_eq!((off(&second[0]), second[0].display_col), (7, dc(0)));
}

#[test]
fn word_wrap_breaks_on_visible_whitespace() {
    // Visible `aaaa bbbb` at width 6 breaks after the space, before the
    // first `b` (char 9). The raw `**aaaa** bbbb` breaks twice.
    let text = "**aaaa** bbbb\n";
    let wrap = WrapMode::Word { width: 6 };
    let raw = do_format_with(text, wrap, &[], &[]);
    assert_eq!(raw.display_lines.len(), 3, "raw text wraps twice");
    let fmt = do_format_with(text, wrap, &[], &[hidden(0, 2), hidden(6, 8)]);
    assert_eq!(fmt.display_lines.len(), 2, "visible text wraps once");
    let second = &fmt.graphemes[fmt.display_lines[1].graphemes.clone()];
    assert_eq!((off(&second[0]), second[0].display_col), (9, dc(0)));
}

#[test]
fn replacement_that_overflows_soft_wrap_moves_whole_to_the_next_line() {
    // `abc` fills three of four columns, so the two-column `RR` does not fit
    // after it and starts the next display line, with `d` behind it.
    let text = "abc**d\n";
    let fmt = do_format_with(
        text,
        WrapMode::Soft { width: 4 },
        &[],
        &[replaced(3, 5, "RR", None)],
    );
    assert_eq!(
        drawn_by_display_line(&fmt, "abc**d"),
        [
            vec![("a", 0), ("b", 1), ("c", 2)],
            vec![("R", 0), ("R", 1), ("d", 2), ("", 3)],
        ]
    );
}

#[test]
fn replacement_that_overflows_word_wrap_carries_its_word() {
    // `RR` does not fit after `cd`, so the break falls on the space before
    // `cd` and the word moves down with the replacement.
    let text = "ab cd**e\n";
    let fmt = do_format_with(
        text,
        WrapMode::Word { width: 6 },
        &[],
        &[replaced(5, 7, "RR", None)],
    );
    assert_eq!(
        drawn_by_display_line(&fmt, "ab cd**e"),
        [
            vec![("a", 0), ("b", 1), (" ", 2)],
            vec![("c", 0), ("d", 1), ("R", 2), ("R", 3), ("e", 4), ("", 5)],
        ]
    );
}

#[test]
fn h_window_clips_after_a_hidden_run() {
    let fmt = format_line0(
        "**abcdefgh\n",
        WrapMode::None,
        Some(dc(0)..dc(4)),
        FormatBound::Full,
        &[],
        &[hidden(0, 2)],
    );
    assert_eq!(
        drawn(&fmt, "**abcdefgh"),
        [("a", 0), ("b", 1), ("c", 2), ("d", 3)],
        "the window's four columns hold the first four visible clusters"
    );
}

#[test]
fn a_window_shows_the_unwindowed_cells_around_a_replacement_left_of_its_start() {
    // `XYZ` stands for `**` at columns 2..5. A window starting inside it, and
    // one starting after it, both hold the columns the unwindowed scan gives.
    let text = "ab**cdef\n";
    let conceals = [replaced(2, 4, "XYZ", None)];
    let full = do_format_with(text, WrapMode::None, &[], &conceals);
    for (window, expected) in [
        (3..7, [("Y", 3), ("Z", 4), ("c", 5), ("d", 6)]),
        (5..9, [("c", 5), ("d", 6), ("e", 7), ("f", 8)]),
    ] {
        let fmt = format_line0(
            text,
            WrapMode::None,
            Some(dc(window.start)..dc(window.end)),
            FormatBound::Full,
            &[],
            &conceals,
        );
        let in_window = |fmt| -> Vec<(&str, u32)> {
            drawn(fmt, "ab**cdef")
                .into_iter()
                .filter(|(_, col)| window.contains(col))
                .collect()
        };
        assert_eq!(in_window(&fmt), expected, "window {window:?}");
        assert_eq!(in_window(&full), expected, "unwindowed, window {window:?}");
    }
}

/// The fields a bounded scan's prefix must share with the full scan's.
fn cell_key(g: &Grapheme) -> (ExclusiveRange<ByteCol>, Option<usize>, DisplayLineCol, u8) {
    (
        g.byte_range,
        g.pos.map(|p| p.offset().index()),
        g.display_col,
        g.width,
    )
}

#[test]
fn to_byte_bound_inside_a_hidden_run_stops_the_scan() {
    let text = "ab**cd\n";
    let conceals = [replaced(2, 4, "▉", None)];
    let full = do_format_with(text, WrapMode::None, &[], &conceals);
    let bounded = format_line0(
        text,
        WrapMode::None,
        None,
        FormatBound::ToByte(bc(3)),
        &[],
        &conceals,
    );
    let full: Vec<_> = full.graphemes.iter().map(cell_key).collect();
    let bounded_cells: Vec<_> = bounded.graphemes.iter().map(cell_key).collect();
    assert_eq!(
        bounded_cells,
        full[..3],
        "`a`, `b`, then the replacement: the scan stops inside the hidden run"
    );
    assert!(matches!(
        bounded.graphemes[2].content,
        CellContent::Replacement { .. }
    ));
}

#[test]
fn to_byte_bound_inside_a_leading_hidden_run_leaves_zero_cells() {
    let fmt = format_line0(
        "**b\n",
        WrapMode::None,
        None,
        FormatBound::ToByte(bc(1)),
        &[],
        &[hidden(0, 2)],
    );
    assert_eq!(fmt.display_lines.len(), 1);
    assert!(fmt.graphemes.is_empty(), "{:?}", fmt.graphemes);
}

#[test]
fn to_display_col_bound_past_a_hidden_run_emits_the_next_visible_cell() {
    // The tab spans columns 0-3, `**` hides, `b` starts at column 4. A
    // column-3 bound is decided by `b`, the first cell starting past it: a
    // hidden cluster has no column of its own to decide it.
    let fmt = format_line0(
        "\t**b\n",
        WrapMode::None,
        None,
        FormatBound::ToDisplayCol(dc(3)),
        &[],
        &[hidden(1, 3)],
    );
    let cells: Vec<(usize, DisplayLineCol)> = fmt
        .graphemes
        .iter()
        .map(|g| (off(g), g.display_col))
        .collect();
    assert_eq!(cells, [(0, dc(0)), (3, dc(4))]);
}

#[test]
fn inserted_conceal_at_line_start_draws_virtual_cells_before_the_first_cluster() {
    let fmt = do_format_with("abc\n", WrapMode::None, &[], &[inserted(0, "• ")]);
    assert_eq!(
        drawn(&fmt, "abc"),
        [("•", 0), (" ", 1), ("a", 2), ("b", 3), ("c", 4), ("", 5)]
    );
    for g in &fmt.graphemes[..2] {
        assert!(matches!(g.content, CellContent::Virtual { .. }));
        assert_eq!(off(g), 0);
        assert!(g.byte_range.is_empty());
    }
}

#[test]
fn inserted_conceal_mid_line() {
    let fmt = do_format_with("abc\n", WrapMode::None, &[], &[inserted(1, "X")]);
    assert_eq!(
        drawn(&fmt, "abc"),
        [("a", 0), ("X", 1), ("b", 2), ("c", 3), ("", 4)]
    );
    assert!(matches!(
        fmt.graphemes[1].content,
        CellContent::Virtual { .. }
    ));
    assert_eq!(off(&fmt.graphemes[1]), 1, "the cluster it precedes");
}

#[test]
fn inserted_conceal_at_the_line_end_precedes_the_eol_sentinel() {
    let inserts = [inline_insert(2, "Z")];
    let fmt = do_format_with("ab\n", WrapMode::None, &inserts, &[inserted(2, "XY")]);
    assert_eq!(
        drawn(&fmt, "ab"),
        [("a", 0), ("b", 1), ("X", 2), ("Y", 3), ("", 4), ("Z", 4)],
        "the conceal right after `b`, then the sentinel, then the inline insert \
         at the sentinel's column as every trailing insert"
    );
    assert!(matches!(fmt.graphemes[4].content, CellContent::Empty));
    assert_eq!(off(&fmt.graphemes[2]), 2, "at the line break");
}

#[test]
fn inserted_conceal_on_an_empty_line_starts_at_column_0() {
    let fmt = do_format_with("\n", WrapMode::None, &[], &[inserted(0, "--")]);
    assert_eq!(drawn(&fmt, ""), [("-", 0), ("-", 1), ("", 2)]);
    assert!(matches!(fmt.graphemes[2].content, CellContent::Empty));
}

#[test]
fn inserted_conceal_at_the_line_end_wraps_whole_under_soft_wrap() {
    // `XYZ` is wider than the two columns left after `ab`, so it moves down
    // as one run instead of splitting.
    let fmt = do_format_with(
        "ab\n",
        WrapMode::Soft { width: 4 },
        &[],
        &[inserted(2, "XYZ")],
    );
    assert_eq!(
        drawn_by_display_line(&fmt, "ab"),
        [
            vec![("a", 0), ("b", 1)],
            vec![("X", 0), ("Y", 1), ("Z", 2), ("", 3)],
        ]
    );
}

#[test]
fn inserted_conceal_filling_the_line_end_wraps_the_eol_sentinel() {
    let fmt = do_format_with(
        "ab\n",
        WrapMode::Soft { width: 4 },
        &[],
        &[inserted(2, "XY")],
    );
    assert_eq!(
        drawn_by_display_line(&fmt, "ab"),
        [vec![("a", 0), ("b", 1), ("X", 2), ("Y", 3)], vec![("", 0)],]
    );
}

#[test]
fn insert_then_inserted_conceal_then_replacement_at_one_byte() {
    let inserts = [inline_insert(2, "N")];
    let fmt = do_format_with(
        "ab**c**\n",
        WrapMode::None,
        &inserts,
        &[inserted(2, "I"), replaced(2, 4, "R", None)],
    );
    assert_eq!(
        drawn(&fmt, "ab**c**")[..6],
        [("a", 0), ("b", 1), ("N", 2), ("I", 3), ("R", 4), ("c", 5)]
    );
    assert!(matches!(
        fmt.graphemes[2].content,
        CellContent::Virtual { .. }
    ));
    assert!(matches!(
        fmt.graphemes[3].content,
        CellContent::Virtual { .. }
    ));
    assert!(matches!(
        fmt.graphemes[4].content,
        CellContent::Replacement { .. }
    ));
}

#[test]
#[cfg(debug_assertions)]
#[should_panic(expected = "conceals must be sorted")]
fn unsorted_conceals_fail_the_input_check() {
    do_format_with(
        "abcdef\n",
        WrapMode::None,
        &[],
        &[hidden(4, 6), hidden(0, 2)],
    );
}

#[test]
#[cfg(debug_assertions)]
#[should_panic(expected = "conceals must be sorted")]
fn overlapping_conceals_fail_the_input_check() {
    do_format_with(
        "abcdef\n",
        WrapMode::None,
        &[],
        &[hidden(0, 3), hidden(2, 4)],
    );
}

#[test]
fn insert_strictly_inside_a_conceal_is_dropped() {
    let fmt = do_format_with(
        "**bold**\n",
        WrapMode::None,
        &[inline_insert(1, "X"), inline_insert(7, "Y")],
        &[hidden(0, 2), replaced(6, 8, "R", None)],
    );
    assert_eq!(
        drawn(&fmt, "**bold**"),
        [("b", 0), ("o", 1), ("l", 2), ("d", 3), ("R", 4), ("", 5)]
    );

    // Past the last cluster's start, inside its hidden bytes: the insert is
    // left for the line end, and dropped there too.
    use test_fixtures::unicode::COMBINING;
    let line = format!("a{COMBINING}");
    let fmt = do_format_with(
        &format!("{line}\n"),
        WrapMode::None,
        &[inline_insert(2, "X")],
        &[hidden(1, line.len())],
    );
    assert_eq!(drawn(&fmt, &line), [("a", 0), ("", 1)]);
}

#[test]
fn insert_at_a_conceal_start_comes_first() {
    let fmt = do_format_with(
        "ab**c\n",
        WrapMode::None,
        &[inline_insert(2, "N")],
        &[replaced(2, 4, "R", None)],
    );
    assert_eq!(
        drawn(&fmt, "ab**c"),
        [("a", 0), ("b", 1), ("N", 2), ("R", 3), ("c", 4), ("", 5)]
    );
    assert_eq!(off(&fmt.graphemes[2]), 2, "the first hidden cluster");
}

#[test]
fn insert_after_a_conceal_keeps_its_place() {
    let fmt = do_format_with(
        "ab**c\n",
        WrapMode::None,
        &[inline_insert(4, "N")],
        &[hidden(2, 4)],
    );
    assert_eq!(
        drawn(&fmt, "ab**c"),
        [("a", 0), ("b", 1), ("N", 2), ("c", 3), ("", 4)]
    );
    assert_eq!(off(&fmt.graphemes[2]), 4, "the cluster after the run");
}
