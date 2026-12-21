use super::*;
use hume_engine::types::ResolvedStyle;
use hume_grid::{Rect, Rgb};

// ── wrap_text ──────────────────────────────────────────────────────────
//
// Production code has no separate `wrap_text`. Plain popup text is its
// lines, each a single default-style run, through `wrap_styled` (see
// `PopupContent::wrap`). This local helper keeps that single-style edge-
// case coverage (word boundaries, hard breaks, explicit newlines) without a
// production wrapper.
fn wrap_text(text: &str, max_width: u16) -> Vec<String> {
    PopupContent::plain(text).wrap(max_width).texts()
}

#[test]
fn wrap_text_short_line_is_unchanged() {
    assert_eq!(wrap_text("hello", 60), vec!["hello"]);
}

#[test]
fn wrap_text_breaks_on_word_boundary() {
    assert_eq!(wrap_text("hello world foo", 11), vec!["hello world", "foo"]);
}

#[test]
fn wrap_text_preserves_explicit_newlines() {
    assert_eq!(
        wrap_text("line one\nline two", 60),
        vec!["line one", "line two"]
    );
}

#[test]
fn wrap_text_hard_breaks_an_overlong_word() {
    assert_eq!(wrap_text("abcdefghij", 4), vec!["abcd", "efgh", "ij"]);
}

#[test]
fn wrap_text_a_final_line_break_ends_the_last_line() {
    assert_eq!(wrap_text("abc\n", 60), vec!["abc"]);
    assert_eq!(wrap_text("abc\n\n", 60), vec!["abc", ""]);
}

#[test]
fn wrap_text_empty_line_preserved() {
    assert_eq!(wrap_text("a\n\nb", 60), vec!["a", "", "b"]);
}

#[test]
fn wrap_text_keeps_leading_indentation() {
    assert_eq!(
        wrap_text("{\n    let x = 1;\n}", 60),
        vec!["{", "    let x = 1;", "}"]
    );
}

#[test]
fn wrap_text_keeps_indentation_on_the_first_row_only() {
    assert_eq!(wrap_text("  aaa bbb", 6), vec!["  aaa", "bbb"]);
}

#[test]
fn wrap_text_hard_breaks_an_indented_word_after_its_indentation() {
    assert_eq!(wrap_text("    abcdef", 6), vec!["    ab", "cdef"]);
}

// ── wrap_styled ────────────────────────────────────────────────────────

fn red() -> ResolvedStyle {
    ResolvedStyle {
        fg: Some(Rgb(255, 0, 0)),
        ..Default::default()
    }
}

fn blue() -> ResolvedStyle {
    ResolvedStyle {
        bg: Some(Rgb(0, 0, 255)),
        ..Default::default()
    }
}

#[test]
fn wrap_styled_gives_every_row_of_a_line_that_lines_fill() {
    let lines = [
        (vec![("aaaa bbbb", ResolvedStyle::default())], blue().bg),
        (vec![("cc", ResolvedStyle::default())], None),
    ];
    let rows = wrap_styled(lines, 4);
    let fills: Vec<_> = rows.iter().map(|row| row.fill).collect();
    assert_eq!(fills, [blue().bg, blue().bg, None]);
}

#[test]
fn wrap_styled_preserves_a_style_boundary_within_one_row() {
    let runs = [("hello ", ResolvedStyle::default()), ("world", red())];
    let rows = wrap_styled([(runs, None)], 60);
    assert_eq!(rows.len(), 1, "both words fit on one row");
    assert_eq!(
        rows[0].runs,
        vec![
            ("hello".to_string(), ResolvedStyle::default()),
            (" world".to_string(), red()),
        ],
        "the style change must land at the word boundary, not bleed into \
         the plain run or get lost (the synthetic separator space carries \
         the *following* word's style, so it coalesces with \"world\")"
    );
}

#[test]
fn wrap_styled_splits_a_style_change_across_two_wrapped_rows() {
    // "aaaa bbbb" at width 4: "aaaa" and "bbbb" each land on their own row
    // (the too-narrow-for-both-words case `wrap_text_breaks_on_word_boundary`
    // already covers for plain text). Here "bbbb" carries a different style,
    // which must survive onto its own row's run list untouched.
    let runs = [("aaaa ", ResolvedStyle::default()), ("bbbb", red())];
    let rows = wrap_styled([(runs, None)], 4);
    assert_eq!(rows.len(), 2);
    assert_eq!(
        rows[0].runs,
        vec![("aaaa".to_string(), ResolvedStyle::default())]
    );
    assert_eq!(rows[1].runs, vec![("bbbb".to_string(), red())]);
}

// ── vertical_slot / horizontal_slot ───────────────────────────────────

fn rect(x: u16, y: u16, w: u16, h: u16) -> Rect {
    Rect::new(x, y, w, h)
}

#[test]
fn geometry_places_below_cursor_by_default() {
    let pane = rect(0, 0, 40, 20);
    assert_eq!(
        vertical_slot(1, 5, pane),
        Ok((6, 1)),
        "one line below the cursor row"
    );
    assert_eq!(
        horizontal_slot(2, 5, pane),
        (5, 2),
        "from the cursor column"
    );
}

/// Content fits below the anchor even though there happens to be *more*
/// room above than below. It must still place it below. Distinguishes the
/// "fits below" condition from a "prefer whichever side has more room"
/// condition, which would flip it above unnecessarily here.
#[test]
fn geometry_stays_below_when_content_fits_even_with_more_room_above() {
    let pane = rect(0, 0, 40, 100);
    let (y, _) = vertical_slot(10, 50, pane).expect("room for the box");
    assert_eq!(
        y, 51,
        "content (height 10) fits in the 49 rows below: must not flip \
             just because 50 rows happen to be available above"
    );
}

#[test]
fn geometry_flips_above_near_bottom_edge() {
    let pane = rect(0, 0, 40, 20);
    // Cursor near the bottom: only 2 rows below, 17 above, so flip.
    let (y, _) = vertical_slot(5, 18, pane).expect("room for the box");
    assert_eq!(y, 13, "flips to render entirely above the cursor row");
}

#[test]
fn geometry_clamps_horizontally_at_right_edge() {
    let width = hume_rope::width::str_width("a very long popup line here", 0, 1) as u16;
    // Pane wide enough to hold the content, but the anchor sits close
    // enough to the right edge that placing the popup there unclamped
    // would overflow.
    let pane = rect(0, 0, 32, 20);
    let (x, w) = horizontal_slot(width, 15, pane);
    assert!(
        x + w <= pane.x + pane.width,
        "popup must not cross the pane's right edge, got x={x}, w={w}"
    );
}

#[test]
fn geometry_never_escapes_pane_bounds_even_at_corner() {
    let pane = rect(2, 2, 10, 10);
    let (x, w) = horizontal_slot(5, 2, pane);
    let (y, _) = vertical_slot(1, 2, pane).expect("room for the box");
    assert!(x >= pane.x && x + w <= pane.x + pane.width);
    assert!(y >= pane.y && y < pane.y + pane.height);
}

/// A box wider than the pane must be clamped to the pane's width, not
/// merely repositioned. An unclamped over-wide box fails
/// `PopupOverlay`'s bounds check and the whole popup is silently
/// dropped instead of painting a clamped one.
#[test]
fn geometry_clamps_width_to_pane_when_content_is_wider() {
    let pane = rect(0, 0, 20, 20);
    let (x, w) = horizontal_slot(50, 5, pane);
    assert_eq!(w, 20, "width must clamp to the full pane width");
    assert_eq!(
        x, 0,
        "clamped box has nowhere to go but the pane's left edge"
    );
}

/// A box taller than either side of its anchor shrinks to the roomier side
/// and leaves the anchor row uncovered. In 8 rows of bounds, the anchor on
/// row 3 has rows 4..8 below it (4 rows) against rows 0..3 above it, and
/// the anchor on row 5 has rows 0..5 above it against rows 6..8 below it.
#[test]
fn geometry_shrinks_into_the_roomier_side() {
    let bounds = rect(0, 0, 40, 8);
    for (anchor_row, expected) in [(3, (4, 4)), (5, (0, 5))] {
        let (y, h) = vertical_slot(20, anchor_row, bounds).expect("room for the box");
        assert_eq!((y, h), expected, "anchor on row {anchor_row}");
        assert!(
            !(y..y + h).contains(&anchor_row),
            "the anchor row {anchor_row} stays visible"
        );
    }
}

/// Five rows of bounds with the anchor on row 2 leave 2 rows on each side:
/// no room for a frame around one row, so no box at all.
#[test]
fn vertical_slot_has_no_room_when_neither_side_holds_a_framed_row() {
    let bounds = rect(0, 0, 40, 5);
    assert_eq!(vertical_slot(12, 2, bounds), Err(NoRoom));
}

/// The anchor on row 1 of the same bounds leaves rows 2..5 below it: room
/// for a frame around one row.
#[test]
fn vertical_slot_takes_three_rows_below_the_anchor() {
    let bounds = rect(0, 0, 40, 5);
    assert_eq!(vertical_slot(12, 1, bounds), Ok((2, 3)));
}

// ── resolve_popup / fits_cursor_box ──────────────────────────────────

fn numbered(n: usize) -> PopupContent {
    let text = (0..n)
        .map(|i| format!("line{i}"))
        .collect::<Vec<_>>()
        .join("\n");
    PopupContent::plain(&text)
}

fn cursor_box(content: &PopupContent, pane_height: u16) -> PopupState {
    cursor_box_at(content, pane_height, 0).expect("row 0 leaves room below")
}

fn cursor_box_at(
    content: &PopupContent,
    pane_height: u16,
    anchor_row: u16,
) -> Result<PopupState, NoRoom> {
    let pane = rect(0, 0, 80, pane_height);
    let placement = PopupPlacement {
        anchor: (0, anchor_row),
        bounds: pane,
        content_width: 80,
    };
    resolve_popup(content, placement, 0, true)
}

/// A one-line popup on the middle row of a 5-row pane has 2 rows on each
/// side of it: no box.
#[test]
fn cursor_box_has_no_room_on_the_middle_row_of_a_five_row_pane() {
    assert_eq!(cursor_box_at(&numbered(1), 5, 2).err(), Some(NoRoom));
}

/// A third of a 23-row pane is 7 rows, 2 of them the frame.
#[test]
fn cursor_box_on_a_23_row_pane_shows_five_content_rows() {
    assert_eq!(cursor_box(&numbered(30), 23).inner_height(), 5);
}

#[test]
fn fits_cursor_box_agrees_with_what_resolve_popup_shows() {
    for pane_height in [9, 17, 23, 40] {
        for lines in 1..=12 {
            let content = numbered(lines);
            let shown = cursor_box(&content, pane_height).inner_height();
            assert_eq!(
                fits_cursor_box(&content, pane_height, 80),
                lines <= shown,
                "{lines} lines on a {pane_height}-row pane"
            );
        }
    }
}

// ── band_visible_rows ─────────────────────────────────────────────────

/// The overflow-safety guard on the shared arithmetic itself lives in
/// `menu_box::tests` (`band_capacity_clamps_instead_of_overflowing_u16`);
/// this pins the popup band's own 2-row frame against it instead of
/// re-testing the arithmetic.
#[test]
fn band_visible_rows_reserves_the_frame_row_pair_below_the_cap() {
    assert_eq!(
        band_visible_rows(3, 20),
        3,
        "well under the cap: all 3 lines fit"
    );
}

// ── Side popup ───────────────────────────────────────────────────────────────

/// `beside` sits below its anchor row, as a menu opening downward does.
fn side(text: &str, beside: Rect, pane: Rect) -> Option<PopupState> {
    let slot = side_slot(beside, beside.y.saturating_sub(1), pane)?;
    Some(resolve_side_popup(
        &PopupContent::plain(text),
        &slot,
        0,
        true,
    ))
}

#[test]
fn side_popup_beside_a_box_above_its_anchor_grows_upward_from_its_bottom_edge() {
    let text = (0..12)
        .map(|i| format!("line {i}"))
        .collect::<Vec<_>>()
        .join("\n");
    let beside = rect(10, 10, 20, 6);
    let anchor_row = beside.bottom();
    let slot = side_slot(beside, anchor_row, rect(0, 0, 80, 24)).expect("room on the right");
    let state = resolve_side_popup(&PopupContent::plain(&text), &slot, 0, true);
    assert_eq!(state.rect.bottom(), beside.bottom());
    assert_eq!(
        state.rect.height, 8,
        "a third of the pane, taller than the box"
    );
}

#[test]
fn side_popup_sits_right_of_the_box_with_its_top_edge_level() {
    let state =
        side("hello world", rect(10, 5, 20, 6), rect(0, 0, 80, 24)).expect("room on the right");
    assert_eq!(state.rect, rect(30, 5, 13, 3));
}

#[test]
fn side_popup_flips_left_when_the_right_is_too_narrow() {
    let state =
        side("hello world", rect(50, 5, 25, 6), rect(0, 0, 80, 24)).expect("room on the left");
    assert_eq!(state.rect, rect(37, 5, 13, 3));
}

#[test]
fn side_popup_is_absent_when_neither_side_has_room() {
    assert_eq!(side_slot(rect(12, 5, 20, 6), 4, rect(0, 0, 40, 24)), None);
}

#[test]
fn side_popup_wraps_to_the_room_beside_the_box() {
    let text = "word ".repeat(20);
    let state = side(&text, rect(0, 0, 55, 6), rect(0, 0, 80, 24)).expect("25 cells on the right");
    assert_eq!(state.rect.x, 55);
    assert!(
        state.rect.width <= 25,
        "width {} exceeds the room",
        state.rect.width
    );
    assert!(
        state.rows.total_rows > 1,
        "the text wraps instead of overflowing"
    );
}

#[test]
fn side_popup_width_caps_at_120_cells_in_a_wide_pane() {
    let text = "x".repeat(300);
    let state = side(&text, rect(0, 0, 20, 6), rect(0, 0, 300, 40)).expect("room on the right");
    assert_eq!(state.rect.width, 120);
}

#[test]
fn side_popup_height_stops_at_the_pane_bottom() {
    let text = "line\n".repeat(10);
    let state = side(&text, rect(0, 8, 20, 4), rect(0, 0, 80, 12)).expect("room on the right");
    assert_eq!(state.rect.y, 8);
    assert_eq!(state.rect.bottom(), 12);
    assert_eq!(state.rows.visible, 0..2);
}
