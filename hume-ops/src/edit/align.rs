//! `align-selections`: align the text of each selection to the primary
//! selection's, by display column.

use hume_core::is_space_char;
use hume_editing::edit::Edited;
use hume_editing::edit::Landing;
use hume_editing::selection::Facing;
use hume_editing::state::EditState;
use hume_rope::cluster::{ClusterBound, ClusterRange, ClusterStart};
use hume_rope::column::BufferLineCol;
use hume_rope::grapheme::ColumnWalk;
use hume_rope::line::ContentLine;

use super::apply_edit;
use crate::text_object::trim_blank;

/// A single-line selection with text, which takes part in alignment.
/// Positions and columns are those of the unedited text.
struct Slotted {
    /// The selection's index in the set.
    index: usize,
    line: ContentLine,
    /// Where the whitespace just before `text` that may be deleted starts,
    /// or `text`'s start when none may. That run stops at the end of the
    /// previous selection and keeps its first cluster.
    run_start: ClusterStart,
    /// The selection without the blanks at its ends.
    text: ClusterRange,
    /// The column `text` starts on.
    col: BufferLineCol,
    /// Cells from the start of `text` to the cluster that aligns: its first
    /// cluster facing forward, its last facing backward.
    anchor_width: u32,
    /// Cells across `text`.
    width: u32,
}

/// What one slotted selection's edit does.
struct Shim {
    /// The whitespace deleted before the text.
    remove: Option<ClusterRange>,
    /// The tabs inside the text that become spaces, each with its width.
    retab: Vec<(ClusterRange, usize)>,
    /// Where the padding goes: the start of the text.
    at: ClusterStart,
    pad: usize,
}

/// Align selections into slots, using the primary's line as a baseline.
///
/// A selection's text is the selection without the blanks at its
/// ends; it aligns on its first cluster going forward and on its last going
/// backward, which gives left- and right-alignment. The primary's line has
/// `N` single-line selections with text, one slot each, left to right. On
/// every other line the k-th such selection aligns to slot `k`. Extras
/// (slot >= N), multiline selections and selections of whitespace only move
/// with the edits before them.
///
/// Slots are solved left to right, `target[k] = max(baseline[k], reach[k])`.
/// `baseline[k]` is the column the primary line's k-th text aligns on.
/// `reach[k]` is the largest, over all lines, of the column the slot-`k`
/// text aligns on with its removable whitespace gone. A selection can only
/// shrink the whitespace run just before its text, down to one char, so the
/// primary line may move too.
///
/// A text moves as one block and keeps its look: when moving would change
/// its width, each tab inside it becomes the spaces it covered, so every
/// column is reachable. Every column after slot `k-1`
/// is walked again from where that slot landed, because a tab between two
/// slots ends on a tab stop: padding before it can move what follows by a
/// whole stop, or not at all.
pub fn align_selections(state: EditState, tab_width: u8) -> Edited {
    let text = state.text();
    let view = state.view();
    let clusters = text.clusters();
    let columns = text.columns();

    // Selections are sorted, so each line's single-line selections are
    // contiguous, in slot order, and one walk measures a line's slots.
    let mut slotted: Vec<Slotted> = Vec::new();
    let mut previous_end = ClusterBound::TEXT_START;
    let mut line_walk: Option<(ContentLine, ColumnWalk)> = None;
    for sel in view.iter() {
        let covered = sel.covered();
        let floor = previous_end;
        previous_end = covered.end();
        let lines = sel.lines();
        if lines.start != lines.end {
            continue;
        }
        let line = lines.start;
        let Some(sel_text) = trim_blank(text, covered) else {
            continue;
        };
        let line_start = ClusterBound::from(text.lines().start(line));
        let floor = floor.max(line_start);
        let run_start = clusters
            .before(sel_text.start().into())
            .take_while(|c| ClusterBound::from(c.start()) >= floor && is_space_char(c.first()))
            .last()
            .and_then(|kept| clusters.next(kept.start()))
            .unwrap_or(sel_text.start());
        let mut walk = match line_walk.take() {
            Some((walk_line, walk)) if walk_line == line => walk,
            _ => columns.walk(line_start, BufferLineCol::new(0), tab_width),
        };
        let col = walk.advance_to(sel_text.start().into());
        let aligned = match sel.facing() {
            Facing::Forward => sel_text.start(),
            Facing::Backward => sel_text.last(),
        };
        let anchor_col = walk.advance_to(aligned.into());
        let end_col = walk.advance_to(sel_text.end());
        line_walk = Some((line, walk));
        slotted.push(Slotted {
            index: sel.index(),
            line,
            run_start,
            text: sel_text,
            col,
            anchor_width: anchor_col.cells_since(col),
            width: end_col.cells_since(col),
        });
    }

    let lines: Vec<&[Slotted]> = slotted.chunk_by(|a, b| a.line == b.line).collect();

    let primary = view.primary().index();
    let Some(primary_slots) = lines.iter().find(|l| l.iter().any(|s| s.index == primary)) else {
        // The primary is multiline or only whitespace: no slot structure,
        // everything passes through.
        return Edited::unchanged(state);
    };
    let baseline: Vec<BufferLineCol> = primary_slots
        .iter()
        .map(|s| s.col.advance_saturating(s.anchor_width))
        .collect();
    // Each line's walk, on the column it reaches once the slots before it
    // have moved. Text from there to the next slot's removable run is
    // unedited.
    let mut walks: Vec<ColumnWalk> = lines
        .iter()
        .map(|l| {
            columns.walk(
                text.lines().start(l[0].line).into(),
                BufferLineCol::new(0),
                tab_width,
            )
        })
        .collect();
    let mut shims: Vec<Option<Shim>> = (0..view.len()).map(|_| None).collect();

    for (k, &base) in baseline.iter().enumerate() {
        // Each walk stops where its slot-k text starts once its whole
        // removable run is gone.
        for (l, walk) in lines.iter().zip(&mut walks) {
            if let Some(s) = l.get(k) {
                walk.advance_to(s.run_start.into());
            }
        }
        let target = lines
            .iter()
            .zip(&walks)
            .filter_map(|(l, walk)| Some(walk.col().advance_saturating(l.get(k)?.anchor_width)))
            .fold(base, BufferLineCol::max);

        for (l, walk) in lines.iter().zip(&mut walks) {
            let Some(s) = l.get(k) else { continue };
            // Keep as much of the removable run as still fits before target:
            // the walk stops on the first cluster that does not, or on the text.
            let stop = walk
                .find(|c| {
                    c.cluster.start() >= s.text.start()
                        || c.end_col.advance_saturating(s.anchor_width) > target
                })
                .expect("a slot's walk reaches its text");
            let landing = target.retreat_saturating(s.anchor_width);
            let moved_width = columns
                .walk(s.text.start().into(), landing, tab_width)
                .advance_to(s.text.end())
                .cells_since(landing);
            let retab = if moved_width == s.width {
                Vec::new()
            } else {
                columns
                    .walk(s.text.start().into(), s.col, tab_width)
                    .take_while(|c| c.cluster.start() <= s.text.last())
                    .filter(|c| c.cluster.as_char() == Some('\t'))
                    .map(|c| (c.cluster.range(), c.end_col.cells_since(c.col) as usize))
                    .collect()
            };
            shims[s.index] = Some(Shim {
                remove: ClusterRange::between(
                    text.full_slice(),
                    stop.cluster.start(),
                    s.text.start().into(),
                ),
                retab,
                at: s.text.start(),
                pad: landing.cells_since(stop.col) as usize,
            });
            *walk = columns.walk(s.text.end(), landing.advance_saturating(s.width), tab_width);
        }
    }

    apply_edit(state, |b, sel| {
        if let Some(shim) = &shims[sel.index()] {
            if let Some(run) = shim.remove {
                b.delete(run);
            }
            for &(tab, cells) in &shim.retab {
                b.replace(tab, &" ".repeat(cells));
            }
            if shim.pad > 0 {
                b.insert(shim.at, &" ".repeat(shim.pad));
            }
        }
        let mark = b.keep(sel.covered());
        Landing::covering(mark, sel.facing())
    })
}
