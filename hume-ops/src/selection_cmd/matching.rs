use regex_cursor::engines::meta::Regex;

use crate::MotionMode;
use crate::search::find_matches_in_range;
use crate::text_object::trim_blank;
use hume_editing::selection::{Facing, Selection};
use hume_editing::state::EditState;
use hume_rope::cluster::ClusterRange;
use hume_rope::offset::ExclusiveRange;

// ── Split on newlines ─────────────────────────────────────────────────────────

/// Split each multi-line selection into one selection per line.
///
/// Single-line selections are left unchanged. For a selection spanning lines
/// L1..L2:
/// - Line L1: from the selection's start to the last non-`\n` char on L1
///   (or the `\n` itself if the line is empty).
/// - Lines L1+1..L2-1: full lines from start to last non-`\n` char.
/// - Line L2: from the line start to the selection's end, or to the last
///   non-`\n` char on L2 when the selection ends on its `\n`.
///
/// The direction (forward/backward) of the original selection is preserved on
/// every piece. The primary becomes the first piece of the original primary.
pub fn cmd_split_selection_on_newlines(
    state: EditState,
    _count: usize,
    _mode: MotionMode,
) -> EditState {
    state.flat_map(|sel| {
        let text = sel.text();
        let lines = sel.lines();
        if lines.start == lines.end {
            return vec![sel.selection()];
        }
        let facing = sel.facing();
        let piece = |first, last| {
            let range = ClusterRange::through(text.full_slice(), first, last)
                .expect("a piece's first cluster precedes its last");
            Selection::covering(range, facing)
        };

        // First line piece: from the selection start to the end of the line
        // content, or the start alone when it is the line's `\n`.
        let mut pieces = vec![piece(
            sel.start(),
            text.lines().content_end(lines.start).max(sel.start()),
        )];
        // Middle lines: full lines.
        pieces.extend(
            ExclusiveRange::new(lines.start.advance(1), lines.end)
                .iter()
                .map(|line| piece(text.lines().start(line), text.lines().content_end(line))),
        );
        // Last line piece: from the line start to the selection's last
        // cluster, stopping before the line's `\n` like the other pieces.
        pieces.push(piece(
            text.lines().start(lines.end),
            sel.last().min(text.lines().content_end(lines.end)),
        ));
        pieces
    })
}

// ── Sift matches within ────────────────────────────────────────────────────────

/// Replace each selection with the regex matches found within it.
///
/// For every selection in `state`, finds all non-overlapping matches of `regex`
/// in that selection's [content](hume_editing::selection::SelectionView::content),
/// searched as a text of its own. A selection covering only a line break has
/// no content and no matches. Each match becomes a new forward
/// `Selection`. The new primary is the first match within the original primary
/// selection's range or, when it has none, the first match in a selection
/// after it, wrapping.
///
/// Returns `None` when no matches are found in any selection; the caller
/// should keep the original selections unchanged.
pub fn sift_matches_within(state: EditState, regex: &Regex) -> Option<EditState> {
    state
        .try_flat_map(|sel| {
            sel.content()
                .into_iter()
                .flat_map(|content| find_matches_in_range(sel.text(), regex, content))
                .map(|span| Selection::covering(span, Facing::Forward))
                .collect::<Vec<_>>()
        })
        .ok()
}

/// Replace each selection with the text between the regex matches within it.
///
/// Matches are found as [`sift_matches_within`] finds them. A selection with
/// no match is left as it was. A selection with matches is split into
/// forward pieces: empty pieces (between adjacent matches, or between a
/// match and an edge) are left out, as is a line break the selection ends
/// on. The primary follows [`EditState::flat_map`]'s rule.
///
/// Returns `None` when matches cover every selection; the caller should keep
/// the original selections unchanged.
pub fn sift_between_matches(state: EditState, regex: &Regex) -> Option<EditState> {
    state
        .try_flat_map(|sel| {
            let text = sel.text();
            let Some((content, matches)) = sel
                .content()
                .map(|content| (content, find_matches_in_range(text, regex, content)))
                .filter(|(_, matches)| !matches.is_empty())
            else {
                return vec![sel.selection()];
            };
            let mut from = content.chars().start;
            let mut pieces = Vec::new();
            for found in matches {
                let found = found.chars();
                pieces.extend(text.covering(ExclusiveRange::new(from, found.start)));
                from = found.end;
            }
            pieces.extend(text.covering(ExclusiveRange::new(from, content.chars().end)));
            pieces
                .into_iter()
                .map(|piece| Selection::covering(piece, Facing::Forward))
                .collect()
        })
        .ok()
}

/// Which selections [`keep_selections`] keeps.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Keep {
    /// Those whose content holds a match.
    Matching,
    /// Those whose content holds none.
    NotMatching,
}

/// Keep the selections that do, or do not, hold a match of `regex`, each
/// left as it was.
///
/// A selection holds a match when [`sift_matches_within`] would find one in
/// it, so a selection covering only a line break holds none. The primary
/// follows [`EditState::flat_map`]'s rule.
///
/// Returns `None` when no selection would remain; the caller should keep
/// the original selections unchanged.
pub fn keep_selections(state: EditState, regex: &Regex, keep: Keep) -> Option<EditState> {
    state
        .try_flat_map(|sel| {
            let matched = sel.content().is_some_and(|content| {
                !find_matches_in_range(sel.text(), regex, content).is_empty()
            });
            let kept = match keep {
                Keep::Matching => matched,
                Keep::NotMatching => !matched,
            };
            kept.then(|| sel.selection())
        })
        .ok()
}

// ── Trim whitespace ───────────────────────────────────────────────────────────

/// Trim leading and trailing whitespace from every selection's range.
///
/// "Whitespace" here is what `blank_class` names: space, tab, no-break space,
/// ideographic space, and newline. The range shrinks inward until both ends
/// sit on non-whitespace characters. A selection of only whitespace is
/// dropped, unless every selection is, and then each collapses to a cursor
/// at its `head`.
pub fn cmd_trim_selection_whitespace(
    state: EditState,
    _count: usize,
    _mode: MotionMode,
) -> EditState {
    state
        .try_flat_map(|sel| {
            trim_blank(sel.text(), sel.covered())
                .map(|range| Selection::covering(range, sel.facing()))
        })
        .unwrap_or_else(|state| state.map(|sel| sel.selection().to_head()))
}

#[cfg(test)]
mod tests;
