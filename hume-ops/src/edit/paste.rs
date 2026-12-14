//! `p`/`P`: paste register contents after/before each selection.

use hume_editing::edit::Edited;
use hume_editing::edit::Landing;
use hume_editing::selection::{EditView, Facing, Selection, SelectionView};
use hume_editing::state::EditState;
use hume_rope::cluster::ClusterRange;

use super::apply_edit;
use crate::register::{Piece, Pieces, Placed};

/// `before` governs insert position for cursors (collapsed selections):
///
/// | `before` | charwise piece             | linewise piece                 |
/// |----------|----------------------------|--------------------------------|
/// | `false`  | one past the cursor char, clamped to the line's own `\n` | start of the next line |
/// | `true`   | at the cursor char         | start of the cursor's line     |
///
/// Non-collapsed selections:
/// - **Charwise content**: delete the selected region, insert inline.
/// - **Linewise content**: each selection is replaced independently. The selected
///   fragment is deleted and replaced by the pasted line(s). Retained text before
///   the selection on its line is pushed onto its own line by a leading `\n`; the
///   pasted text's own trailing `\n` pushes retained text after the selection onto
///   the next line. The line's original trailing `\n` is consumed only when the
///   selection ends right before it (avoiding a spurious blank line). Multiple
///   selections on the same line or with overlapping line ranges are each replaced
///   independently; the gap between them becomes its own line.
///
/// A piece with no text leaves its selection as it is.
///
/// The replaced selection is discarded; it is never pushed to the kill ring or
/// clipboard (rule: "when pasting over a selection the replaced text is not copied").
fn paste_impl(state: EditState, placement: &Placed<Piece>, before: bool) -> Edited {
    assert_eq!(
        placement.selections(),
        state.view().len(),
        "a paste needs a piece for each selection"
    );
    // Whether the text right before selection `i` is a linewise paste over
    // the selection touching it: that paste already ended its line, so `i`
    // needs no leading '\n' of its own.
    let follows_pasted_line: Vec<bool> = {
        let view = state.view();
        let mut prev: Option<SelectionView> = None;
        view.iter()
            .enumerate()
            .map(|(i, sel)| {
                let follows = prev.is_some_and(|p| {
                    !p.is_cursor()
                        && placement.get(i - 1).is_linewise()
                        && p.covered().end().offset() == sel.start().offset()
                });
                prev = Some(sel);
                follows
            })
            .collect()
    };

    apply_edit(state, |b, sel| {
        let piece = placement.get(sel.index());
        let content = piece.text();
        if content.is_empty() {
            return Landing::kept(sel.selection());
        }
        let text = b.text();

        if sel.is_cursor() {
            if piece.is_linewise() {
                // Linewise cursor paste: whole new line(s) above or below.
                let line = sel.head_line();
                let insert_at = if before {
                    text.lines().start(line).into()
                } else {
                    text.lines().range(line).end()
                };
                let mark = b.insert(insert_at, content);
                return Landing::covering(mark, Facing::Forward);
            }
            // Charwise: before the cursor, or after it without crossing its
            // line break.
            let insert_at = if before {
                sel.start()
            } else {
                sel.append_point()
            };
            let mark = b.insert(insert_at, content);
            return Landing::covering(mark, Facing::Forward);
        }

        if piece.is_linewise() {
            // Linewise over a selection: the pasted lines replace the selected
            // fragment. Text before it on its line keeps its own line through
            // a leading '\n'; the pasted text's own '\n' pushes text after it
            // onto the next line. A selection ending right before its line's
            // '\n' takes that '\n' too, so no blank line is left.
            let covered = sel.covered();
            let last_line = sel.lines().end;
            let line_break = text.lines().newline(last_line);
            let range = if covered.end() == line_break.into() {
                ClusterRange::through(text.full_slice(), covered.start(), line_break)
                    .expect("a selection starts before the break after it")
            } else {
                covered
            };
            if !sel.starts_line() && !follows_pasted_line[sel.index()] {
                b.insert(sel.start(), "\n");
            }
            let mark = b.replace(range, content);
            return Landing::covering(mark, Facing::Forward);
        }

        // Charwise over a selection: the content takes its place.
        let mark = b.replace(sel.covered(), content);
        Landing::covering(mark, Facing::Forward)
    })
}

/// Paste each selection's piece of `placed` after/onto it (normal-mode `p`).
/// See `paste_impl` for the cursor/non-collapsed × charwise/linewise matrix;
/// the replaced selection is discarded and not written to any register.
/// Panics unless `placed` has a piece for each selection.
pub fn paste_after(state: EditState, placed: &Placed<Piece>) -> Edited {
    paste_impl(state, placed, false)
}

/// Paste each selection's piece of `placed` before/onto it (normal-mode
/// `P`). Mirrors [`paste_after`]; the before/after distinction only applies
/// to cursor selections (see `paste_impl`'s matrix).
pub fn paste_before(state: EditState, placed: &Placed<Piece>) -> Edited {
    paste_impl(state, placed, true)
}

/// The piece each of `selections` gets from `values`, `count` times over:
/// one per selection when the counts match, otherwise all of them joined, in
/// the shape of the last.
pub fn paste_placed(values: &Pieces, selections: usize, count: usize) -> Placed<Piece> {
    let shape = values.last().shape();
    let placed = Placed::new(values, selections, |values| {
        Piece::new(values.iter().map(Piece::text).collect::<String>(), shape)
    });
    if count == 1 {
        return placed;
    }
    match placed {
        Placed::Same { value, selections } => Placed::Same {
            value: value.repeated(count),
            selections,
        },
        Placed::Each(values) => Placed::Each(values.iter().map(|v| v.repeated(count)).collect()),
    }
}

/// `state` with each selection collapsed to a cursor on its last cluster, or
/// its first when `before`, when each selection's text is the piece a paste
/// of `values` places there, once or more times over; otherwise `state`
/// unchanged. A selection whose piece has no text takes no part: the paste
/// leaves it as it is, and so does this. The check is all-or-nothing over the
/// others, since a paste applies one mode to every selection.
pub fn collapse_if_repeat(state: EditState, values: &Pieces, before: bool) -> EditState {
    let placed = paste_placed(values, state.view().len(), 1);
    let repeats = state.view().iter().zip(placed.iter()).all(|(sel, piece)| {
        let (text, unit) = (sel.slice(), piece.text());
        let unit_chars = unit.chars().count();
        unit_chars == 0
            || (text.len_chars() % unit_chars == 0
                && text.chars().zip(unit.chars().cycle()).all(|(a, b)| a == b))
    });
    if !repeats {
        return state;
    }
    state.map(|s| {
        if placed.get(s.index()).is_empty() {
            s.selection()
        } else if before {
            Selection::cursor(s.start())
        } else {
            Selection::cursor(s.last())
        }
    })
}

/// What a paste at each selection of `view` replaces, in document order:
/// `None` for a cursor, which a paste lands beside, otherwise the text the
/// selection covers.
pub fn replaced_texts(view: EditView<'_>) -> Vec<Option<String>> {
    view.iter()
        .map(|sel| (!sel.is_cursor()).then(|| sel.slice().to_string()))
        .collect()
}
