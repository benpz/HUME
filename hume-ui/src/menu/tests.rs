use super::*;
use crate::list_row::SpanScopes;
use hume_engine::types::ScopeId;
use hume_grid::Rect;
use hume_rope::spanned::SpannedText;

fn placement(pane: Rect, anchor_row: u16) -> PopupPlacement {
    PopupPlacement {
        anchor: (0, anchor_row),
        bounds: pane,
        content_width: pane.width,
    }
}

/// The two-phase call every production menu makes: resolve the window from
/// counts, slice the list to it, resolve from that slice alone.
fn menu(rows: &[MenuRow], selected: usize, pane: Rect) -> MenuState {
    let window =
        menu_window(rows.len(), Some(selected), placement(pane, 0)).expect("room below row 0");
    resolve_menu(&rows[window.range.clone()], &window, true)
}

/// The composed rows' texts, one per line.
fn texts(state: &MenuState) -> String {
    state
        .rows
        .iter()
        .map(ListRow::text)
        .collect::<Vec<_>>()
        .join("\n")
}

/// A candidate scrolled out of the visible window must never widen the
/// box. `menu_window` resolves the window from counts alone and
/// `resolve_menu` only ever receives that window's rows, so the 100-char
/// row 0 below is never even handed to the resolver.
#[test]
fn resolve_menu_width_reflects_only_the_visible_window_not_the_whole_list() {
    let mut rows: Vec<MenuRow> = (0..15)
        .map(|i| MenuRow::plain(ListRow::plain(format!("r{i}"))))
        .collect();
    rows[0] = MenuRow::plain(ListRow::plain("x".repeat(100)));

    // selected = 14 (the last row) centers the window well past the wide
    // row 0: window_range(15, 14 - 10/2 = 9, 10) clamps to [5, 15).
    let window = menu_window(rows.len(), Some(14), placement(Rect::new(0, 0, 200, 50), 0))
        .expect("room below row 0");
    assert_eq!(window.range, 5..15, "sanity: the wide row 0 is outside");
    let state = menu(&rows, 14, Rect::new(0, 0, 200, 50));
    assert_eq!(
        state.rect.width, 5,
        "widest *visible* row is \"r10\"..\"r14\" (3 chars) + the 2-cell frame, \
         not the 100-char row scrolled out of view"
    );
}

/// With nothing picked the window starts at the top and highlights no row.
#[test]
fn menu_window_with_no_selection_starts_at_the_top_and_highlights_nothing() {
    let window =
        menu_window(15, None, placement(Rect::new(0, 0, 200, 50), 0)).expect("room below row 0");
    assert_eq!(window.range, 0..10);
    assert_eq!(window.selected_rel, None);
}

/// Bounds too short for the menu on either side of its anchor: the window
/// holds the rows the roomier side has. The anchor on row 3 of 8 leaves 4
/// rows below it (4..8) and 3 above, so the box takes the 4 rows below,
/// 2 of them its frame.
#[test]
fn menu_window_fits_the_roomier_side_of_short_bounds() {
    let window = menu_window(12, Some(0), placement(Rect::new(0, 0, 40, 8), 3))
        .expect("4 rows below the anchor");
    assert_eq!(window.range, 0..2);
}

/// Five rows of bounds with the anchor on row 2 leave 2 rows on each side
/// of it, too few for a frame around one row.
#[test]
fn menu_window_has_no_room_on_the_middle_row_of_five() {
    let window = menu_window(12, Some(0), placement(Rect::new(0, 0, 40, 5), 2));
    assert!(matches!(window, Err(NoRoom)));
}

/// The contract's own tripwire: handing `resolve_menu` anything other than
/// the window's exact slice (here, the whole list) is a caller bug, caught
/// in debug builds rather than silently measured.
#[test]
#[cfg(debug_assertions)]
#[should_panic(expected = "must be the window's own slice")]
fn resolve_menu_rejects_rows_that_are_not_the_windows_slice() {
    let rows: Vec<MenuRow> = (0..15)
        .map(|i| MenuRow::plain(ListRow::plain(format!("r{i}"))))
        .collect();
    let pane = Rect::new(0, 0, 200, 50);
    let window = menu_window(rows.len(), Some(0), placement(pane, 0)).expect("room below row 0");
    resolve_menu(&rows, &window, true);
}

/// Two-column composition: `trailing` right-aligned flush against the
/// widest of it in the window, `main` left-aligned and padded to the
/// widest of it: an exact fit, no truncation.
#[test]
fn resolve_menu_right_aligns_trailing_when_it_fits() {
    let rows = vec![
        MenuRow {
            main: ListRow::plain("kitty_support".into()),
            trailing: Some("bool".into()),
        },
        MenuRow {
            main: ListRow::plain("kind".into()),
            trailing: Some("Kind".into()),
        },
    ];
    let state = menu(&rows, 0, Rect::new(0, 0, 200, 50));
    // main padded to the widest main ("kitty_support", 13), a 2-cell gap,
    // then trailing right-aligned to the widest trailing (4).
    insta::assert_snapshot!(texts(&state), @r"
    kitty_support  bool
    kind           Kind
    ");
}

/// A pane too narrow for both columns truncates `trailing` with an
/// ellipsis rather than pushing the box past the pane clamp.
#[test]
fn resolve_menu_truncates_trailing_when_the_pane_is_too_narrow() {
    let rows = vec![MenuRow {
        main: ListRow::plain("assert!".into()),
        trailing: Some("macro_rules! assert".into()),
    }];
    // max_inner = pane.width - 2 = 10; main_col = 7 ("assert!"); trail_col
    // = min(19, 10 - 7 - 2) = 1, just enough for the ellipsis marker.
    let state = menu(&rows, 0, Rect::new(0, 0, 12, 50));
    insta::assert_snapshot!(texts(&state), @"assert!  …");
}

/// When there's no room left for a trailing column at all (`trail_col`
/// clamps to 0), every row's trailing part is dropped uniformly, never a
/// half-truncated fragment with no gap before it.
#[test]
fn resolve_menu_drops_trailing_entirely_when_no_room_is_left() {
    let rows = vec![MenuRow {
        main: ListRow::plain("ab".into()),
        trailing: Some("xy".into()),
    }];
    // max_inner = pane.width - 2 = 2, all consumed by `main` alone.
    let state = menu(&rows, 0, Rect::new(0, 0, 4, 50));
    insta::assert_snapshot!(texts(&state), @"ab");
}

/// A styled main column cut to a narrow pane keeps the part of its span the
/// cut leaves, and the trailing column joins it unstyled.
#[test]
fn resolve_menu_cuts_a_styled_main_column_keeping_its_span_on_what_survives() {
    let scope = ScopeId(7);
    let scopes = SpanScopes {
        scope,
        selected: None,
    };
    let main = SpannedText::new("abcdefgh".to_string(), vec![(2, 8, scopes)]).unwrap();
    let rows = vec![MenuRow {
        main: ListRow::styled(main),
        trailing: Some("xy".into()),
    }];
    // max_inner = 8; trailing needs 2 + the 2-cell gap, so `main` gets the
    // whole width first and the trailing column none.
    let state = menu(&rows, 0, Rect::new(0, 0, 8, 50));
    insta::assert_snapshot!(texts(&state), @"abcde…");
    let expected = SpannedText::new("abcde…".to_string(), vec![(2, 5, scopes)]).unwrap();
    assert_eq!(state.rows, vec![ListRow::styled(expected)]);
}

/// A session narrowed to zero matches must not panic computing `selected`
/// against an empty list. This is a real path (`sync_completion_menu_view` calls
/// `menu_window`/`resolve_menu` unconditionally, whether or not the filter
/// matched anything).
#[test]
fn resolve_menu_on_an_empty_list_does_not_panic() {
    let state = menu(&[], 0, Rect::new(0, 0, 40, 20));
    assert!(state.rows.is_empty());
    assert_eq!(state.selected, None);
}
