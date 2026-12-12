//! How tables draw.

use super::*;

#[test]
fn table_cells_are_padded_to_the_widest_cell_after_inline_conceals() {
    // "| a | **bb** |\n" 0..15, "|---|---|\n" 15..25, "| ccc | d |\n"
    // 25..37. Shown widths: `a` 1, `bb` 2 (its four `*` hidden), `ccc` 3,
    // `d` 1, so the columns are 3 and 2 wide.
    let (p, bid) = rendered("| a | **bb** |\n|---|---|\n| ccc | d |\n");
    assert_eq!(
        p.conceals(bid),
        revealing(
            vec![
                bar(0, 2, "│ "),
                bar(3, 6, "   │ "),
                hidden(6, 7),
                hidden(7, 8),
                hidden(10, 11),
                hidden(11, 12),
                bar(12, 14, " │"),
                bar(15, 24, "├─────┼────┤"),
                bar(25, 27, "│ "),
                bar(30, 33, " │ "),
                bar(34, 36, "  │"),
            ],
            0,
            37
        )
    );
}

#[test]
fn bold_inside_a_link_inside_a_table_cell_sets_without_an_overlap_error() {
    // "| [**b**](u) | x |\n" 0..19, "|---|---|\n" 19..29. The link
    // `[**b**](u)` is 2..12 and shows `b`, so both columns are 1 wide.
    let (p, bid) = rendered("| [**b**](u) | x |\n|---|---|\n");
    assert_eq!(
        p.conceals(bid),
        revealing(
            vec![
                bar(0, 2, "│ "),
                hidden(2, 3),
                hidden(3, 4),
                hidden(4, 5),
                hidden(6, 7),
                hidden(7, 8),
                hidden(8, 12),
                bar(12, 15, " │ "),
                bar(16, 18, " │"),
                bar(19, 28, "├───┼───┤"),
            ],
            0,
            29
        )
    );
}

#[test]
fn a_table_inside_a_quote_keeps_its_quote_bars() {
    // "> | a | b |\n" 0..12, "> |---|---|\n" 12..24, "> | c | d |\n" 24..36: the
    // table's cells start after each line's marker.
    let (p, bid) = rendered("> | a | b |\n> |---|---|\n> | c | d |\n");
    let quote = |at| replaced(at, at + 1, "┃", Some("markup.quote"));
    assert_eq!(
        p.conceals(bid),
        [
            quote(0),
            bar(2, 4, "│ ").revealing(0, 36),
            bar(5, 8, " │ ").revealing(0, 36),
            bar(9, 11, " │").revealing(0, 36),
            quote(12),
            bar(14, 23, "├───┼───┤").revealing(0, 36),
            quote(24),
            bar(26, 28, "│ ").revealing(0, 36),
            bar(29, 32, " │ ").revealing(0, 36),
            bar(33, 35, " │").revealing(0, 36),
        ]
    );
}

#[test]
fn delimiter_row_becomes_a_box_rule() {
    // "| a | b |\n" 0..10, "|---|---|\n" 10..20: two columns one cell wide.
    let (p, bid) = rendered("| a | b |\n|---|---|\n");
    assert_eq!(
        p.conceals(bid),
        revealing(
            vec![
                bar(0, 2, "│ "),
                bar(3, 6, " │ "),
                bar(7, 9, " │"),
                bar(10, 19, "├───┼───┤"),
            ],
            0,
            20
        )
    );
}

#[test]
fn alignment_comes_from_delimiter_colons() {
    let mut p = preview();
    // "| l | c | r |\n" 0..14, "|:--|:-:|--:|\n" 14..28,
    // "| xxx | yyy | zzz |\n" 28..48. Every column is 3 wide, so each
    // header cell has 2 cells of padding: after `l`, one each side of `c`,
    // before `r`.
    let bid = p.open(
        "a.md",
        "| l | c | r |\n|:--|:-:|--:|\n| xxx | yyy | zzz |\n",
    );
    p.render();
    assert_eq!(
        p.conceals(bid),
        revealing(
            vec![
                bar(0, 2, "│ "),
                bar(3, 6, "   │  "),
                bar(7, 10, "  │   "),
                bar(11, 13, " │"),
                bar(14, 27, "├─────┼─────┼─────┤"),
                bar(28, 30, "│ "),
                bar(33, 36, " │ "),
                bar(39, 42, " │ "),
                bar(45, 47, " │"),
            ],
            0,
            48
        )
    );
}

#[test]
fn empty_cell_escaped_pipe_inline_conceal_and_entity_inside_a_cell() {
    // "| a |  | c\|d |\n" 0..16: cells `a` (2), a blank one (5..7), `c\|d`
    // (9..13) with its backslash at 10. "|---|---|---|\n" 16..30.
    // "|*e*||&amp;|\n" 30..43: cells `*e*` (31..34), an empty one at 35,
    // `&amp;` (36..41). Shown widths: `a` and `e` 1, both blanks 0, `c|d`
    // 3 and `&` 1.
    let (p, bid) = rendered("| a |  | c\\|d |\n|---|---|---|\n|*e*||&amp;|\n");
    assert_eq!(
        p.conceals(bid),
        revealing(
            vec![
                bar(0, 2, "│ "),
                bar(3, 5, " │ "),
                bar(5, 9, " │ "),
                hidden(10, 11),
                bar(13, 15, " │"),
                bar(16, 29, "├───┼──┼─────┤"),
                bar(30, 31, "│ "),
                hidden(31, 32),
                hidden(33, 34),
                bar(34, 35, " │ "),
                bar(35, 36, " │ "),
                replaced(36, 41, "&", None),
                bar(41, 42, "   │"),
            ],
            0,
            43
        )
    );
}

#[test]
fn a_row_of_one_empty_cell_gets_its_borders() {
    // "| a |\n" 0..6, "|---|\n" 6..12, "||\n" 12..15: the last row's one
    // cell is empty, at 13, and its column is 1 wide.
    let (p, bid) = rendered("| a |\n|---|\n||\n");
    assert_eq!(
        p.conceals(bid),
        revealing(
            vec![
                bar(0, 2, "│ "),
                bar(3, 5, " │"),
                bar(6, 11, "├───┤"),
                bar(12, 13, "│ "),
                bar(13, 14, "  │"),
            ],
            0,
            15
        )
    );
}

#[test]
fn rows_without_outer_pipes_get_inserted_edge_conceals() {
    // "a | b\n" 0..6, "--|--:\n" 6..13, "c | dd\n" 13..20. The second
    // column is 2 wide and right-aligned, so `b` gets one cell before it.
    let (p, bid) = rendered("a | b\n--|--:\nc | dd\n");
    assert_eq!(
        p.conceals(bid),
        revealing(
            vec![
                edge(0, "│ "),
                bar(1, 4, " │  "),
                edge(5, " │"),
                bar(6, 12, "├───┼────┤"),
                edge(13, "│ "),
                bar(14, 17, " │ "),
                edge(19, " │"),
            ],
            0,
            20
        )
    );
}

#[test]
fn a_row_with_fewer_cells_gets_its_missing_ones_as_blanks() {
    // "| a | b |\n" 0..10, "|---|---|\n" 10..20, "| c |\n" 20..26: the last
    // row's edge draws the missing second column, one cell wide.
    let (p, bid) = rendered("| a | b |\n|---|---|\n| c |\n");
    assert_eq!(
        p.conceals(bid),
        revealing(
            vec![
                bar(0, 2, "│ "),
                bar(3, 6, " │ "),
                bar(7, 9, " │"),
                bar(10, 19, "├───┼───┤"),
                bar(20, 22, "│ "),
                bar(23, 25, " │   │"),
            ],
            0,
            26
        )
    );
}

#[test]
fn every_table_conceal_reveals_over_the_whole_table() {
    // "x\n" 0..2, "\n" 2, the table "| a |\n|---|\n| *b* |\n" 3..23 on lines
    // 2..=4, "\n" 23, "y\n" 24..26: both borders, the cell bars, the rule
    // and the emphasis delimiters at 17 and 19.
    let (p, bid) = rendered("x\n\n| a |\n|---|\n| *b* |\n\ny\n");
    let table = Some((3, 23));
    assert_eq!(
        p.conceals(bid)
            .iter()
            .map(|c| (c.start, c.reveal))
            .collect::<Vec<_>>(),
        [2, 3, 6, 9, 15, 17, 19, 20, 23].map(|start| (start, table))
    );
}

#[test]
fn table_borders_land_on_empty_neighbour_lines_with_the_tables_indent() {
    // "- item\n" 0..7, "\n" 7, "  | a |\n" 8..16, "  |---|\n" 16..24,
    // "  | b |\n" 24..32, "\n" 32, "z\n" 33..35. The table sits in the list
    // item, 2 cells in, on lines 2..=4.
    let (p, bid) = rendered("- item\n\n  | a |\n  |---|\n  | b |\n\nz\n");
    let mut expected = vec![replaced(0, 1, "•", None)];
    expected.extend(revealing(
        vec![
            edge(7, "  ┌───┐"),
            bar(10, 12, "│ "),
            bar(13, 15, " │"),
            bar(18, 23, "├───┤"),
            bar(26, 28, "│ "),
            bar(29, 31, " │"),
            edge(32, "  └───┘"),
        ],
        8,
        32,
    ));
    assert_eq!(p.conceals(bid), expected);
}

#[test]
fn table_border_is_skipped_next_to_text_and_at_the_buffer_edges() {
    // "| a |\n|---|\n" 0..12 on the first line, "# h\n" 12..16 below it,
    // "\n" 16, "x\n" 17..19 above the second table "| b |\n|---|\n"
    // 19..31, which ends the buffer.
    let (p, bid) = rendered("| a |\n|---|\n# h\n\nx\n| b |\n|---|\n");
    let mut expected = revealing(
        vec![bar(0, 2, "│ "), bar(3, 5, " │"), bar(6, 11, "├───┤")],
        0,
        12,
    );
    expected.push(replaced(12, 13, "⠈▌", Some("markup.heading.1.marker")));
    expected.extend(revealing(
        vec![bar(19, 21, "│ "), bar(22, 24, " │"), bar(25, 30, "├───┤")],
        19,
        31,
    ));
    assert_eq!(p.conceals(bid), expected);
}

#[test]
fn one_empty_line_between_two_tables_carries_the_upper_tables_bottom_border() {
    // "|a|b|\n|-|-|\n|c|d|\n" 0..18, "\n" 18, "|e|\n|-|\n|f|\n" 19..31.
    let (p, bid) = rendered("|a|b|\n|-|-|\n|c|d|\n\n|e|\n|-|\n|f|\n");
    let mut expected = revealing(
        vec![
            bar(0, 1, "│ "),
            bar(2, 3, " │ "),
            bar(4, 5, " │"),
            bar(6, 11, "├───┼───┤"),
            bar(12, 13, "│ "),
            bar(14, 15, " │ "),
            bar(16, 17, " │"),
            edge(18, "└───┴───┘"),
        ],
        0,
        18,
    );
    expected.extend(revealing(
        vec![
            bar(19, 20, "│ "),
            bar(21, 22, " │"),
            bar(23, 26, "├───┤"),
            bar(27, 28, "│ "),
            bar(29, 30, " │"),
        ],
        19,
        31,
    ));
    assert_eq!(p.conceals(bid), expected);
}

#[test]
fn cjk_and_combining_marks_in_cells_keep_the_columns_aligned() {
    // "| 漢字 | e\u{301} |\n" 0..12: `漢字` (2..4) is 4 cells wide, `é` (7..9,
    // a base and a combining mark) 1. "|---|---|\n" 12..22.
    // "| a | bb |\n" 22..33. The columns are 4 and 2 wide.
    let (p, bid) = rendered("| 漢字 | e\u{301} |\n|---|---|\n| a | bb |\n");
    assert_eq!(
        p.conceals(bid),
        revealing(
            vec![
                bar(0, 2, "│ "),
                bar(4, 7, " │ "),
                bar(9, 11, "  │"),
                bar(12, 21, "├──────┼────┤"),
                bar(22, 24, "│ "),
                bar(25, 28, "    │ "),
                bar(30, 32, " │"),
            ],
            0,
            33
        )
    );
}
